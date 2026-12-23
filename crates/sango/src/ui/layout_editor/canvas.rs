//! The editor's canvas: the screens drawn as boxes over the game area,
//! and the presses, drags and drops on them.

use iced::mouse;
use iced::widget::canvas::{self, Path, Stroke};
use iced::{Color, Point, Rectangle, Size};

use crate::config::DsDisplay;
use crate::platform::video::ds_layout::{LayoutType, Placement, Screen, Sizing, Spot};
use crate::ui::screen_layout::{key_params, kept_sizing, Scene, SceneScreen};

use super::drag::{
    has_line, hit, line, line_dropped, matching_layout, moved, pip_dragged, resized, with_custom_sizes,
    with_matching_sizing, Grab, GRAB, HANDLE, SNAP,
};

/// A drag in progress.
#[derive(Clone, Debug)]
pub(super) struct Drag {
    pub(super) grab: Grab,
    /// Where the press was, logical, in the widget.
    pub(super) from: Point,
    /// The scene when it started.
    pub(super) scene: Scene,
    pub(super) screens: Vec<SceneScreen>,
    pub(super) places: Vec<Placement>,
}

#[derive(Default)]
pub struct State {
    drag: Option<Drag>,
    hover: Option<Grab>,
}

/// The editor's canvas, sized to the game area.
pub struct Editor<M> {
    pub scene: Scene,
    /// Fill the screens and label them (no game under them).
    pub stand_in: bool,
    /// "Top screen", "Bottom screen", the consoles' names, and Hybrid
    /// mode's large copies of the top and bottom screens.
    pub labels: [String; 6],
    /// Each console's colour for its outlines, handles and lines (the
    /// Export page's: the players' DS colours), else the theme's accent.
    pub accents: Option<[Color; 2]>,
    pub on_change: Box<dyn Fn(DsDisplay) -> M>,
}

/// The picture-in-picture box's label from the editor's `labels`:
/// "Console 2 - Top screen", like the four-screen boxes'.
pub(super) fn pip_label(labels: &[String; 6]) -> String {
    format!("{} - {}", labels[3], labels[0])
}

impl<M> Editor<M> {
    /// Physical pixels per logical one in this widget.
    fn scale(&self, bounds: Rectangle) -> f32 {
        self.scene.area.0 / bounds.width.max(1.0)
    }

    /// The display after a drag from `drag` to `to` (logical).
    pub(super) fn dragged(&self, drag: &Drag, to: Point, scale: f32) -> DsDisplay {
        let delta = ((to.x - drag.from.x) * scale, (to.y - drag.from.y) * scale);
        let scene = drag.scene;
        let integer = scene.params.integer;
        match drag.grab {
            Grab::Line(console, l) => {
                let to = l.at + if l.vertical { delta.1 } else { delta.0 };
                line_dropped(&scene, console, l, to, integer, SNAP * scale)
            }
            Grab::Move(console, spot) | Grab::Resize(console, spot) => {
                let places = match drag.grab {
                    Grab::Move(..) => moved(
                        &drag.places,
                        &drag.screens,
                        scene.area,
                        (console, spot),
                        delta,
                        SNAP * scale,
                        scene.display.gap,
                    ),
                    _ => resized(
                        &drag.places,
                        &drag.screens,
                        scene.area,
                        (console, spot),
                        delta,
                        integer,
                        SNAP * scale,
                        scene.display.gap,
                    ),
                };
                // Set in this area (each Custom pane is the whole area).
                let places: Vec<_> = places
                    .into_iter()
                    .map(|p| Placement {
                        made_in: Some(scene.area),
                        ..p
                    })
                    .collect();
                // Hybrid mode stays on: its large copy keeps the place
                // it was drawn at, and every screen Hybrid drew stays.
                let mut out = scene.display;
                out.layout = LayoutType::Custom;
                out.sizing = kept_sizing(&scene);
                // A screen resized: the sizing is Custom's from here (its
                // sizes the main console's), one screen alone staying so.
                if matches!(drag.grab, Grab::Resize(..)) && !matches!(out.sizing, Sizing::TopOnly | Sizing::BottomOnly) {
                    if let Some(p) = places.first() {
                        out = with_custom_sizes(out, p.top.scale, p.bottom.scale);
                    }
                }
                out.set_placements(scene.key, Some(&places));
                out
            }
            Grab::PipMove | Grab::PipResize => {
                let mut out = scene.display;
                out.pip = pip_dragged(&scene, &drag.screens, drag.grab == Grab::PipResize, delta, scale);
                out
            }
        }
    }
}

/// A screen's (or the picture-in-picture's) box from `a` to `b`
/// (logical): its outline just outside it, so a screen at the area's
/// edge shows none there; filled and labeled as a stand-in, lit while
/// grabbed or hovered; its corner handle inside.
#[allow(clippy::too_many_arguments)]
fn draw_box(
    frame: &mut canvas::Frame,
    a: Point,
    b: Point,
    label: Option<String>,
    lit: bool,
    lit_handle: bool,
    accent: Color,
    text_color: Color,
) {
    let size = Size::new(b.x - a.x, b.y - a.y);
    if let Some(label) = label {
        frame.fill_rectangle(a, size, Color { a: 0.14, ..accent });
        frame.fill_text(canvas::Text {
            content: label,
            position: Point::new(a.x + size.width / 2.0, a.y + size.height / 2.0),
            color: text_color,
            size: iced::Pixels(15.0),
            align_x: iced::alignment::Horizontal::Center.into(),
            align_y: iced::alignment::Vertical::Center,
            ..canvas::Text::default()
        });
    } else if lit {
        frame.fill_rectangle(a, size, Color { a: 0.12, ..accent });
    }
    const WIDTH: f32 = 2.0;
    frame.stroke(
        &Path::rectangle(
            Point::new(a.x - WIDTH / 2.0, a.y - WIDTH / 2.0),
            Size::new(size.width + WIDTH, size.height + WIDTH),
        ),
        Stroke::default()
            .with_color(Color {
                a: if lit { 1.0 } else { 0.75 },
                ..accent
            })
            .with_width(WIDTH),
    );
    frame.fill_rectangle(
        Point::new(b.x - HANDLE, b.y - HANDLE),
        Size::new(HANDLE, HANDLE),
        Color {
            a: if lit_handle { 1.0 } else { 0.8 },
            ..accent
        },
    );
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
        let scale = self.scale(bounds);
        let at = cursor.position_in(bounds);
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let p = at?;
                let screens = self.scene.screens();
                let q = (p.x * scale, p.y * scale);
                state.drag = hit(&self.scene, &screens, q, GRAB * scale, HANDLE * scale).map(|grab| Drag {
                    grab,
                    from: p,
                    scene: self.scene,
                    places: self.scene.places(),
                    screens,
                });
                Some(Action::capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) if state.drag.is_some() => {
                let start = state.drag.take().map(|d| d.scene.display);
                let before = start.map(|d| d.layout);
                // Screens dropped exactly where a built-in layout draws
                // them are that layout again, with what it does (sizing,
                // swaps) rather than places that only look like it.
                if self.scene.display.layout == LayoutType::Custom {
                    if let Some(named) = matching_layout(&self.scene, before) {
                        let mut display = self.scene.display;
                        display.layout = named;
                        // Resized to a Screen sizing's own sizes: that
                        // sizing too.
                        let mut scene = self.scene;
                        scene.display = DsDisplay {
                            sizing: start.map_or(display.sizing, |d| d.sizing),
                            ..display
                        };
                        scene.params = key_params(scene.display, scene.key, scene.view, !scene.params.integer);
                        display = with_matching_sizing(&scene, display);
                        return Some(Action::publish((self.on_change)(display)).and_capture());
                    }
                }
                Some(Action::request_redraw().and_capture())
            }
            mouse::Event::CursorMoved { .. } => {
                if let Some(drag) = state.drag.as_ref() {
                    // Over the options bar too.
                    let raw = cursor.land().position()?;
                    let to = Point::new(raw.x - bounds.x, raw.y - bounds.y);
                    let display = self.dragged(drag, to, scale);
                    if display == self.scene.display {
                        return Some(Action::capture());
                    }
                    return Some(Action::publish((self.on_change)(display)).and_capture());
                }
                let hover = at.and_then(|p| {
                    let screens = self.scene.screens();
                    hit(&self.scene, &screens, (p.x * scale, p.y * scale), GRAB * scale, HANDLE * scale)
                });
                if hover != state.hover {
                    state.hover = hover;
                    return Some(Action::request_redraw());
                }
                None
            }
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
        let scale = self.scale(bounds);
        let to_widget = |(x, y): (f32, f32)| Point::new(x / scale, y / scale);
        let theme_accent = theme.extended_palette().primary.base.color;
        let accent_of = |console: usize| self.accents.map_or(theme_accent, |a| a[console.min(1)]);
        let text_color = theme.palette().text;
        let screens = self.scene.screens();
        let active = state.drag.as_ref().map(|d| d.grab).or(state.hover);
        let consoles = screens.iter().map(|s| s.console + 1).max().unwrap_or(0);
        for s in &screens {
            let (x0, y0, x1, y1) = s.rect;
            let mut label = match (s.spot, s.screen) {
                (Spot::Large, Screen::Top) => self.labels[4].clone(),
                (Spot::Large, Screen::Bottom) => self.labels[5].clone(),
                (_, Screen::Top) => self.labels[0].clone(),
                (_, Screen::Bottom) => self.labels[1].clone(),
            };
            if self.scene.key.joint() {
                // Each console's top screen, laid out as one console's.
                label = format!("{} - {}", self.labels[2 + usize::from(s.screen == Screen::Bottom)], self.labels[0]);
            } else if consoles > 1 {
                label = format!("{} - {label}", self.labels[2 + s.console.min(1)]);
            }
            draw_box(
                &mut frame,
                to_widget((x0, y0)),
                to_widget((x1, y1)),
                self.stand_in.then_some(label),
                matches!(active, Some(Grab::Move(c, sc) | Grab::Resize(c, sc)) if (c, sc) == (s.console, s.spot)),
                matches!(active, Some(Grab::Resize(c, sc)) if (c, sc) == (s.console, s.spot)),
                accent_of(s.console),
                text_color,
            );
        }
        // The other console's picture-in-picture, over the screens.
        if let Some(((x0, y0, x1, y1), _)) = self.scene.pip_rect(self.scene.scale) {
            draw_box(
                &mut frame,
                to_widget((x0, y0)),
                to_widget((x1, y1)),
                // Only the other console's top screen shows there.
                self.stand_in.then(|| pip_label(&self.labels)),
                matches!(active, Some(Grab::PipMove | Grab::PipResize)),
                matches!(active, Some(Grab::PipResize)),
                // The other console's screen.
                accent_of(1),
                text_color,
            );
        }
        if has_line(&self.scene.params) && self.scene.display.layout != LayoutType::Custom {
            for console in 0..consoles {
                let Some(l) = line(&screens, console) else {
                    continue;
                };
                let lit = matches!(active, Some(Grab::Line(c, _)) if c == console);
                let accent = accent_of(console);
                let (a, b) = if l.vertical {
                    (to_widget((l.span.0, l.at)), to_widget((l.span.1, l.at)))
                } else {
                    (to_widget((l.at, l.span.0)), to_widget((l.at, l.span.1)))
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
                let grip = if l.vertical { Size::new(40.0, 10.0) } else { Size::new(10.0, 40.0) };
                frame.fill_rectangle(Point::new(mid.x - grip.width / 2.0, mid.y - grip.height / 2.0), grip, accent);
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &State, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        if state.drag.is_none() && !cursor.is_over(bounds) {
            return mouse::Interaction::default();
        }
        match state.drag.as_ref().map(|d| d.grab).or(state.hover) {
            Some(Grab::Move(..) | Grab::PipMove) if state.drag.is_some() => mouse::Interaction::Grabbing,
            Some(Grab::Move(..) | Grab::PipMove) => mouse::Interaction::Grab,
            Some(Grab::Resize(..) | Grab::PipResize) => mouse::Interaction::ResizingDiagonallyDown,
            Some(Grab::Line(_, l)) if l.vertical => mouse::Interaction::ResizingVertically,
            Some(Grab::Line(..)) => mouse::Interaction::ResizingHorizontally,
            None => mouse::Interaction::default(),
        }
    }
}
