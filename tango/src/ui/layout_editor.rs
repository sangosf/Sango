//! The DS screen layout editor: drawn over a game pane (or a stand-in for
//! one), it lets the screens be resized and moved with the mouse.
//!
//! - In melonDS's own layouts (Natural, Vertical, Horizontal), the line
//!   between the screens drags: one screen grows as the other shrinks,
//!   and the sizes land in the Custom sizing's two multipliers.
//! - In Sango's Custom layout, each screen drags anywhere (pulled onto
//!   the pane's edges and the other screen's edges when close), and its
//!   corner handle resizes it. Each kind of session keeps its own places
//!   ([`DsPlacements`](crate::config::DsPlacements)).
//!
//! Whole sizes unless Fractional scaling is on. While the editor is up it
//! takes every mouse event over the pane, so the game gets no touches.
//! Every change is a new [`DsDisplay`], applied and saved at once.

use std::sync::{Arc, Mutex};

use iced::mouse;
use iced::widget::canvas::{self, Path, Stroke};
use iced::{Color, Point, Rectangle, Size};

use crate::config::{DsDisplay, DsLayoutContext};
use crate::platform::video::ds_layout::{self, LayoutType, Placement, Screen, ScreenPlace, Sizing};
use crate::platform::video::framebuffer::Published;

/// How far (in logical pixels) a dragged screen's edge is pulled onto a
/// pane edge or the other screen's edge.
pub const SNAP: f32 = 8.0;
/// How near (in logical pixels) the cursor must be to grab a line or a
/// corner handle.
const GRAB: f32 = 8.0;
/// The corner handle's side, in logical pixels.
const HANDLE: f32 = 12.0;
/// The smallest size a screen can be dragged to with Fractional scaling.
const MIN_FRACTIONAL: f32 = 0.25;

/// How the pane under the editor maps to physical pixels.
#[derive(Clone)]
pub enum Pane {
    /// A live game pane: as it was last drawn.
    Published(Arc<Mutex<Option<Published>>>),
    /// A stand-in box for a pane this many physical pixels big (the
    /// game view as last drawn), shaped like it.
    Stand(f32, f32),
}

/// The pane's geometry for one event or draw.
#[derive(Clone, Copy, Debug)]
struct Geo {
    /// Physical pixels per logical one.
    scale: f32,
    /// Where the laid-out area starts inside the widget, physical.
    origin: (f32, f32),
    /// The laid-out area's size, physical.
    size: (f32, f32),
}

impl Geo {
    fn of(pane: &Pane, bounds: Rectangle) -> Option<Self> {
        match pane {
            Pane::Published(published) => {
                let guard = published.lock().unwrap();
                let p = guard.as_ref()?;
                let s = p.scale;
                // The drawn area: the widget's edges rounded inward to
                // whole pixels, as the framebuffer does.
                let (x0, y0) = ((bounds.x * s).ceil(), (bounds.y * s).ceil());
                let (x1, y1) = (((bounds.x + bounds.width) * s).floor(), ((bounds.y + bounds.height) * s).floor());
                Some(Self {
                    scale: s,
                    origin: p.origin,
                    size: ((x1 - x0).max(1.0), (y1 - y0).max(1.0)),
                })
            }
            Pane::Stand(w, h) => {
                let s = w / bounds.width.max(1.0);
                Some(Self {
                    scale: s,
                    origin: (0.0, 0.0),
                    size: (*w, *h),
                })
            }
        }
    }

    fn to_pane(&self, p: Point) -> (f32, f32) {
        (p.x * self.scale - self.origin.0, p.y * self.scale - self.origin.1)
    }

    fn to_widget(&self, (x, y): (f32, f32)) -> Point {
        Point::new((x + self.origin.0) / self.scale, (y + self.origin.1) / self.scale)
    }
}

/// What a press grabbed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grab {
    /// A screen's body (Custom layout): it moves.
    Move(Screen),
    /// A screen's corner handle (Custom layout): it resizes.
    Resize(Screen),
    /// The line between the screens (melonDS's layouts).
    Line(Line),
}

/// The line between two stacked screens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// The screens stack down (else across).
    pub vertical: bool,
    /// The screen before the line along the stack.
    pub first: Screen,
    /// Where the line is along the stack, physical.
    pub at: f32,
    /// Its span across the stack, physical.
    pub span: (f32, f32),
}

/// A screen's box in the pane.
fn rect(layout: &ds_layout::Layout, screen: Screen) -> Option<(f32, f32, f32, f32)> {
    layout
        .screens
        .iter()
        .find(|(s, _)| *s == screen)
        .map(|(_, m)| ds_layout::screen_bounds(m))
}

/// A screen's scale in a layout (pane pixels per native one).
fn scale_of(layout: &ds_layout::Layout, screen: Screen) -> Option<f32> {
    layout.screen_scale(screen)
}

/// Whether the line between the screens can be dragged in `params`.
fn has_line(params: &ds_layout::Params) -> bool {
    matches!(params.layout, LayoutType::Natural | LayoutType::Vertical | LayoutType::Horizontal)
        && !matches!(params.sizing, Sizing::TopOnly | Sizing::BottomOnly)
}

/// The line between the two screens of a melonDS layout.
pub fn line(layout: &ds_layout::Layout) -> Option<Line> {
    let a = rect(layout, Screen::Top)?;
    let b = rect(layout, Screen::Bottom)?;
    let center = |r: (f32, f32, f32, f32)| ((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0);
    let (ca, cb) = (center(a), center(b));
    let vertical = (cb.1 - ca.1).abs() >= (cb.0 - ca.0).abs();
    let (first, f, s) = if (vertical && ca.1 <= cb.1) || (!vertical && ca.0 <= cb.0) {
        (Screen::Top, a, b)
    } else {
        (Screen::Bottom, b, a)
    };
    Some(if vertical {
        Line {
            vertical,
            first,
            at: (f.3 + s.1) / 2.0,
            span: (f.0.min(s.0), f.2.max(s.2)),
        }
    } else {
        Line {
            vertical,
            first,
            at: (f.2 + s.0) / 2.0,
            span: (f.1.min(s.1), f.3.max(s.3)),
        }
    })
}

/// What the cursor at `q` (physical, in the pane) would grab.
pub fn hit(layout: &ds_layout::Layout, params: &ds_layout::Params, q: (f32, f32), grab: f32, handle: f32) -> Option<Grab> {
    if params.layout == LayoutType::Custom {
        // Last drawn is on top.
        for (screen, m) in layout.screens.iter().rev() {
            let (x0, y0, x1, y1) = ds_layout::screen_bounds(m);
            if (x1 - handle - grab..=x1 + grab).contains(&q.0) && (y1 - handle - grab..=y1 + grab).contains(&q.1) {
                return Some(Grab::Resize(*screen));
            }
            if (x0..=x1).contains(&q.0) && (y0..=y1).contains(&q.1) {
                return Some(Grab::Move(*screen));
            }
        }
        return None;
    }
    if !has_line(params) {
        return None;
    }
    let l = line(layout)?;
    let (along, across) = if l.vertical { (q.1, q.0) } else { (q.0, q.1) };
    ((along - l.at).abs() <= grab && (l.span.0..=l.span.1).contains(&across)).then_some(Grab::Line(l))
}

/// A size as dragged: whole (at least 1) without Fractional scaling,
/// else to the hundredth (at least [`MIN_FRACTIONAL`]).
fn snap_size(s: f32, integer: bool) -> f32 {
    if integer {
        s.round().max(1.0)
    } else {
        ((s * 100.0).round() / 100.0).max(MIN_FRACTIONAL)
    }
}

/// `start`'s places, `screen` moved by `delta` (physical) from where it
/// was in `layout`, pulled onto an edge within `snap` physical pixels.
pub fn moved(
    start: Placement,
    layout: &ds_layout::Layout,
    pane: (f32, f32),
    screen: Screen,
    delta: (f32, f32),
    snap: f32,
) -> Placement {
    let Some((x0, y0, x1, y1)) = rect(layout, screen) else {
        return start;
    };
    let other = rect(
        layout,
        match screen {
            Screen::Top => Screen::Bottom,
            Screen::Bottom => Screen::Top,
        },
    );
    let (w, h) = (x1 - x0, y1 - y0);
    let pull = |lo: f32, size: f32, room: f32, others: &[f32]| {
        let hi = lo + size;
        let mut best: Option<(f32, f32)> = None;
        for &t in [0.0, room].iter().chain(others) {
            for (edge, at) in [(lo, t), (hi, t - size)] {
                let d = (edge - t).abs();
                if d <= snap && best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, at));
                }
            }
        }
        best.map(|(_, at)| at).unwrap_or(lo).clamp(0.0, (room - size).max(0.0))
    };
    let xs: Vec<f32> = other.map(|o| vec![o.0, o.2]).unwrap_or_default();
    let ys: Vec<f32> = other.map(|o| vec![o.1, o.3]).unwrap_or_default();
    let left = pull(x0 + delta.0, w, pane.0, &xs);
    let top = pull(y0 + delta.1, h, pane.1, &ys);
    let share = |at: f32, free: f32| if free > 0.5 { (at / free).clamp(0.0, 1.0) } else { 0.5 };
    let mut out = start;
    let place = out.get_mut(screen);
    place.x = share(left, pane.0 - w);
    place.y = share(top, pane.1 - h);
    out
}

/// `start`'s places, `screen` resized by dragging its corner `delta`
/// (physical) from where it was in `layout`, its top-left corner kept.
pub fn resized(
    start: Placement,
    layout: &ds_layout::Layout,
    pane: (f32, f32),
    screen: Screen,
    delta: (f32, f32),
    integer: bool,
) -> Placement {
    let (Some((x0, y0, x1, y1)), Some(scale)) = (rect(layout, screen), scale_of(layout, screen)) else {
        return start;
    };
    let (w, h) = (x1 - x0, y1 - y0);
    // The corner follows whichever way the cursor went further.
    let grow = ((w + delta.0) / w).max((h + delta.1) / h);
    let mut s = snap_size(scale * grow, integer);
    // At most what the pane holds (the kept corner gives way if needed).
    let most = scale * (pane.0 / w).min(pane.1 / h);
    if s > most {
        s = if integer { most.floor().max(1.0) } else { most };
    }
    let (nw, nh) = (w * s / scale, h * s / scale);
    let share = |at: f32, free: f32| if free > 0.5 { (at / free).clamp(0.0, 1.0) } else { 0.5 };
    let mut out = start;
    let place = out.get_mut(screen);
    place.scale = s;
    place.x = share(x0.min((pane.0 - nw).max(0.0)), pane.0 - nw);
    place.y = share(y0.min((pane.1 - nh).max(0.0)), pane.1 - nh);
    out
}

/// `start` with the line between the screens dragged `delta` (physical,
/// along the stack) from where it was in `layout`: the first screen grows
/// by what the second gives up, both as Custom sizing multipliers.
pub fn line_dragged(start: DsDisplay, layout: &ds_layout::Layout, l: Line, delta: f32, integer: bool) -> DsDisplay {
    let second = match l.first {
        Screen::Top => Screen::Bottom,
        Screen::Bottom => Screen::Top,
    };
    let (Some(fr), Some(sr), Some(fs), Some(ss)) = (
        rect(layout, l.first),
        rect(layout, second),
        scale_of(layout, l.first),
        scale_of(layout, second),
    ) else {
        return start;
    };
    // Each screen's native length along the stack.
    let along = |r: (f32, f32, f32, f32), s: f32| if l.vertical { (r.3 - r.1) / s } else { (r.2 - r.0) / s };
    let (fl, sl) = (along(fr, fs), along(sr, ss));
    let first = snap_size(fs + delta / fl, integer);
    let second_size = snap_size(ss - delta / sl, integer);
    let (top, bottom) = match l.first {
        Screen::Top => (first, second_size),
        Screen::Bottom => (second_size, first),
    };
    let mut out = start;
    out.sizing = Sizing::Custom;
    // "Swap screen emphasis" swaps Custom's two sizes as it draws them.
    if start.swap_emphasis {
        out.custom_top = bottom;
        out.custom_bottom = top;
    } else {
        out.custom_top = top;
        out.custom_bottom = bottom;
    }
    out
}

/// A drag in progress.
#[derive(Clone, Debug)]
struct Drag {
    grab: Grab,
    /// Where the press was, logical, in the widget.
    from: Point,
    /// The settings when it started.
    display: DsDisplay,
    /// The pane laid out when it started.
    layout: ds_layout::Layout,
    geo: Geo,
}

#[derive(Default)]
pub struct State {
    drag: Option<Drag>,
    hover: Option<Grab>,
}

/// The editor over one pane.
pub struct Editor<M> {
    pub display: DsDisplay,
    pub context: DsLayoutContext,
    /// The pane's layout settings as it is drawn (Auto guessed, the
    /// context's places in).
    pub params: ds_layout::Params,
    pub pane: Pane,
    /// Fill the screens (a stand-in pane has no game under them).
    pub stand_in: bool,
    pub labels: [String; 2],
    pub on_change: Box<dyn Fn(DsDisplay) -> M>,
}

impl<M> Editor<M> {
    fn layout(&self, geo: &Geo) -> ds_layout::Layout {
        ds_layout::setup(geo.size.0, geo.size.1, self.params)
    }

    /// The display after a drag from `drag` to `to` (logical).
    fn dragged(&self, drag: &Drag, to: Point) -> DsDisplay {
        let s = drag.geo.scale;
        let delta = ((to.x - drag.from.x) * s, (to.y - drag.from.y) * s);
        let integer = self.params.integer;
        match drag.grab {
            Grab::Line(l) => {
                line_dragged(drag.display, &drag.layout, l, if l.vertical { delta.1 } else { delta.0 }, integer)
            }
            Grab::Move(screen) | Grab::Resize(screen) => {
                let start = drag
                    .display
                    .placements
                    .get(self.context)
                    .unwrap_or_else(|| Placement::from_layout(&drag.layout, drag.geo.size.0, drag.geo.size.1));
                let placement = match drag.grab {
                    Grab::Move(_) => moved(start, &drag.layout, drag.geo.size, screen, delta, SNAP * s),
                    _ => resized(start, &drag.layout, drag.geo.size, screen, delta, integer),
                };
                let mut out = drag.display;
                out.placements.set(self.context, Some(placement));
                out
            }
        }
    }
}

impl<M> canvas::Program<M> for Editor<M> {
    type State = State;

    fn update(
        &self,
        state: &mut State,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<iced::widget::Action<M>> {
        use iced::widget::Action;
        let iced::Event::Mouse(event) = event else {
            return None;
        };
        let geo = Geo::of(&self.pane, bounds)?;
        let at = cursor.position_in(bounds);
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let p = at?;
                let layout = self.layout(&geo);
                state.drag = hit(&layout, &self.params, geo.to_pane(p), GRAB * geo.scale, HANDLE * geo.scale).map(
                    |grab| Drag {
                        grab,
                        from: p,
                        display: self.display,
                        layout,
                        geo,
                    },
                );
                Some(Action::capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) if state.drag.is_some() => {
                state.drag = None;
                Some(Action::capture())
            }
            mouse::Event::CursorMoved { .. } => {
                if let Some(drag) = state.drag.as_ref() {
                    let raw = cursor.position()?;
                    let to = Point::new(raw.x - bounds.x, raw.y - bounds.y);
                    let display = self.dragged(drag, to);
                    if display == self.display {
                        return Some(Action::capture());
                    }
                    return Some(Action::publish((self.on_change)(display)).and_capture());
                }
                let p = at?;
                let layout = self.layout(&geo);
                state.hover = hit(&layout, &self.params, geo.to_pane(p), GRAB * geo.scale, HANDLE * geo.scale);
                Some(Action::request_redraw().and_capture())
            }
            // Every other press, release and scroll over the pane stays
            // here: none reaches the game.
            _ => at.map(|_| Action::capture()),
        }
    }

    fn draw(
        &self,
        state: &State,
        renderer: &iced::Renderer,
        theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let Some(geo) = Geo::of(&self.pane, bounds) else {
            return vec![frame.into_geometry()];
        };
        let accent = theme.extended_palette().primary.base.color;
        let layout = self.layout(&geo);
        let active = state.drag.as_ref().map(|d| d.grab).or(state.hover);
        for (screen, m) in &layout.screens {
            let (x0, y0, x1, y1) = ds_layout::screen_bounds(m);
            let a = geo.to_widget((x0, y0));
            let b = geo.to_widget((x1, y1));
            let size = Size::new(b.x - a.x, b.y - a.y);
            let lit = matches!(active, Some(Grab::Move(s) | Grab::Resize(s)) if s == *screen);
            if self.stand_in {
                frame.fill_rectangle(a, size, Color { a: 0.12, ..accent });
                let label = &self.labels[if *screen == Screen::Top { 0 } else { 1 }];
                frame.fill_text(canvas::Text {
                    content: label.clone(),
                    position: Point::new(a.x + size.width / 2.0, a.y + size.height / 2.0),
                    color: theme.palette().text,
                    size: iced::Pixels(15.0),
                    align_x: iced::alignment::Horizontal::Center.into(),
                    align_y: iced::alignment::Vertical::Center,
                    ..canvas::Text::default()
                });
            } else if lit {
                frame.fill_rectangle(a, size, Color { a: 0.10, ..accent });
            }
            frame.stroke(
                &Path::rectangle(a, size),
                Stroke::default()
                    .with_color(Color {
                        a: if lit { 1.0 } else { 0.7 },
                        ..accent
                    })
                    .with_width(2.0),
            );
            if self.params.layout == LayoutType::Custom {
                let lit = matches!(active, Some(Grab::Resize(s)) if s == *screen);
                frame.fill_rectangle(
                    Point::new(b.x - HANDLE, b.y - HANDLE),
                    Size::new(HANDLE, HANDLE),
                    Color {
                        a: if lit { 1.0 } else { 0.8 },
                        ..accent
                    },
                );
            }
        }
        if has_line(&self.params) {
            if let Some(l) = line(&layout) {
                let lit = matches!(active, Some(Grab::Line(_)));
                let (a, b) = if l.vertical {
                    (geo.to_widget((l.span.0, l.at)), geo.to_widget((l.span.1, l.at)))
                } else {
                    (geo.to_widget((l.at, l.span.0)), geo.to_widget((l.at, l.span.1)))
                };
                frame.stroke(
                    &Path::line(a, b),
                    Stroke::default()
                        .with_color(Color {
                            a: if lit { 1.0 } else { 0.85 },
                            ..accent
                        })
                        .with_width(if lit { 6.0 } else { 4.0 }),
                );
                // A grip in the middle.
                let mid = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                let grip = if l.vertical { Size::new(36.0, 10.0) } else { Size::new(10.0, 36.0) };
                frame.fill_rectangle(
                    Point::new(mid.x - grip.width / 2.0, mid.y - grip.height / 2.0),
                    grip,
                    accent,
                );
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        let grab = state.drag.as_ref().map(|d| d.grab).or(state.hover);
        if state.drag.is_none() && !cursor.is_over(bounds) {
            return mouse::Interaction::default();
        }
        match grab {
            Some(Grab::Move(_)) if state.drag.is_some() => mouse::Interaction::Grabbing,
            Some(Grab::Move(_)) => mouse::Interaction::Grab,
            Some(Grab::Resize(_)) => mouse::Interaction::ResizingDiagonallyDown,
            Some(Grab::Line(l)) if l.vertical => mouse::Interaction::ResizingVertically,
            Some(Grab::Line(_)) => mouse::Interaction::ResizingHorizontally,
            None => mouse::Interaction::default(),
        }
    }
}

/// The settings with the layout reset: the context's Custom places
/// forgotten (back to Natural's), or melonDS's layouts' sizing back to
/// even.
pub fn reset(display: DsDisplay, context: DsLayoutContext) -> DsDisplay {
    let mut out = display;
    if display.layout == LayoutType::Custom {
        out.placements.set(context, None);
    } else {
        out.sizing = Sizing::Even;
    }
    out
}

/// The settings switched to the Custom layout, or back to Natural.
pub fn toggle_custom(display: DsDisplay) -> DsDisplay {
    let mut out = display;
    out.layout = if display.layout == LayoutType::Custom {
        LayoutType::Natural
    } else {
        LayoutType::Custom
    };
    out
}

/// The editor's bar: what to do, the kind of session whose Custom layout
/// is edited (a stand-in pane only: a running session edits its own),
/// the Custom layout switch, Reset and Done.
pub fn bar<'a, M: Clone + 'a>(
    lang: &unic_langid::LanguageIdentifier,
    display: DsDisplay,
    context: DsLayoutContext,
    choose_context: Option<fn(DsLayoutContext) -> M>,
    on_change: impl Fn(DsDisplay) -> M + 'a,
    on_done: M,
) -> iced::Element<'a, M> {
    use crate::ui::style::TEXT_CAPTION;
    use crate::ui::widgets;
    use iced::widget::{button, column, container, row, text};
    let custom = display.layout == LayoutType::Custom;
    let hint = if custom {
        crate::t!(lang, "layout-editor-hint-custom")
    } else if matches!(display.layout, LayoutType::Hybrid) {
        crate::t!(lang, "layout-editor-hint-hybrid")
    } else {
        crate::t!(lang, "layout-editor-hint-line")
    };
    let chip = |label: String, lit: bool, message: M| {
        button(text(label).size(TEXT_CAPTION))
            .padding([4, 10])
            .style(if lit { widgets::primary_button } else { widgets::neutral })
            .on_press(message)
    };
    let mut buttons = row![].spacing(6).align_y(iced::Alignment::Center);
    if let Some(choose) = choose_context {
        for (c, key) in [
            (DsLayoutContext::Matches, "layout-editor-matches"),
            (DsLayoutContext::Replays, "layout-editor-replays"),
            (DsLayoutContext::Spectating, "layout-editor-spectating"),
        ] {
            buttons = buttons.push(chip(crate::i18n::t(lang, key), c == context, choose(c)));
        }
        buttons = buttons.push(iced::widget::Space::new().width(10));
    }
    buttons = buttons
        .push(chip(
            crate::t!(lang, "settings-ds-layout-custom"),
            custom,
            on_change(toggle_custom(display)),
        ))
        .push(chip(
            crate::t!(lang, "layout-editor-reset"),
            false,
            on_change(reset(display, context)),
        ))
        .push(chip(crate::t!(lang, "layout-editor-done"), true, on_done));
    container(
        column![text(hint).size(TEXT_CAPTION), buttons]
            .spacing(6)
            .align_x(iced::Alignment::Center),
    )
    .padding([8, 12])
    .style(widgets::hud_bar)
    .into()
}

/// A screen's place, for tests and callers that build one.
pub fn place(x: f32, y: f32, scale: f32) -> ScreenPlace {
    ScreenPlace { x, y, scale }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ds_layout::{Aspect, Params, Rotation};

    fn params(layout: LayoutType) -> Params {
        Params {
            custom: None,
            layout,
            rotation: Rotation::Deg0,
            sizing: Sizing::Even,
            gap: 0,
            integer: true,
            swap: false,
            aspect_top: Aspect::Native,
            aspect_bottom: Aspect::Native,
            placement: None,
        }
    }

    #[test]
    fn the_line_sits_between_stacked_screens() {
        let laid = ds_layout::setup(512.0, 768.0, params(LayoutType::Natural));
        let l = line(&laid).unwrap();
        assert!(l.vertical);
        assert_eq!(l.first, Screen::Top);
        assert_eq!(l.at, 384.0);
        let p = params(LayoutType::Natural);
        assert_eq!(hit(&laid, &p, (100.0, 388.0), 8.0, 12.0), Some(Grab::Line(l)));
        assert_eq!(hit(&laid, &p, (100.0, 300.0), 8.0, 12.0), None);
        let across = ds_layout::setup(1024.0, 384.0, params(LayoutType::Horizontal));
        let l = line(&across).unwrap();
        assert!(!l.vertical);
        assert_eq!(l.at, 512.0);
    }

    #[test]
    fn dragging_the_line_trades_size_between_the_screens() {
        let laid = ds_layout::setup(1024.0, 1152.0, params(LayoutType::Natural));
        // Even: both 3x (1152 / 384).
        let l = line(&laid).unwrap();
        let d = line_dragged(DsDisplay::default(), &laid, l, 192.0, true);
        assert_eq!(d.sizing, Sizing::Custom);
        assert_eq!((d.custom_top, d.custom_bottom), (4.0, 2.0));
        let d = line_dragged(DsDisplay { swap_emphasis: true, ..DsDisplay::default() }, &laid, l, 192.0, true);
        assert_eq!((d.custom_top, d.custom_bottom), (2.0, 4.0));
        // Never below 1x.
        let d = line_dragged(DsDisplay::default(), &laid, l, 2000.0, true);
        assert_eq!(d.custom_bottom, 1.0);
        // Fractional: to the hundredth.
        let d = line_dragged(DsDisplay::default(), &laid, l, 96.0, false);
        assert_eq!((d.custom_top, d.custom_bottom), (3.5, 2.5));
    }

    fn custom(placement: Placement) -> Params {
        Params {
            placement: Some(placement),
            ..params(LayoutType::Custom)
        }
    }

    #[test]
    fn a_moved_screen_snaps_to_edges_and_stays_inside() {
        let start = Placement {
            top: place(0.0, 0.0, 2.0),
            bottom: place(1.0, 1.0, 1.0),
        };
        let pane = (1000.0, 800.0);
        let laid = ds_layout::setup(pane.0, pane.1, custom(start));
        // Top (512x384 at 0,0) dragged near the right edge: pulled on.
        let p = moved(start, &laid, pane, Screen::Top, (480.0, 3.0), 8.0);
        assert_eq!(p.top.x, 1.0);
        assert_eq!(p.top.y, 0.0);
        // Dragged way off: kept inside.
        let p = moved(start, &laid, pane, Screen::Top, (-500.0, 5000.0), 8.0);
        assert_eq!((p.top.x, p.top.y), (0.0, 1.0));
        // Bottom (256x192 at 744,608) dragged so its right edge nears the
        // top screen's right edge (512): pulled onto it.
        let p = moved(start, &laid, pane, Screen::Bottom, (-491.0, -200.0), 8.0);
        let after = ds_layout::setup(pane.0, pane.1, custom(p));
        let (_, _, x1, _) = rect(&after, Screen::Bottom).unwrap();
        assert_eq!(x1, 512.0);
        assert_eq!(p.top, start.top);
    }

    #[test]
    fn the_corner_handle_resizes_in_whole_steps() {
        let start = Placement {
            top: place(0.0, 0.0, 2.0),
            bottom: place(1.0, 1.0, 1.0),
        };
        let pane = (1000.0, 800.0);
        let p = custom(start);
        let laid = ds_layout::setup(pane.0, pane.1, p);
        assert_eq!(hit(&laid, &p, (510.0, 380.0), 8.0, 12.0), Some(Grab::Resize(Screen::Top)));
        assert_eq!(hit(&laid, &p, (100.0, 100.0), 8.0, 12.0), Some(Grab::Move(Screen::Top)));
        // +200 px across: 512 -> 712, 2.78x -> 3x... which fits (768x576).
        let r = resized(start, &laid, pane, Screen::Top, (200.0, 0.0), true);
        assert_eq!(r.top.scale, 3.0);
        assert_eq!((r.top.x, r.top.y), (0.0, 0.0));
        // Huge: the most whole size the pane holds (4x is 1024 wide: 3x).
        let r = resized(start, &laid, pane, Screen::Top, (5000.0, 5000.0), true);
        assert_eq!(r.top.scale, 3.0);
        // Shrinking never goes below 1x.
        let r = resized(start, &laid, pane, Screen::Top, (-5000.0, -5000.0), true);
        assert_eq!(r.top.scale, 1.0);
    }
}
