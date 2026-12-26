//! What a press grabs and where a drag takes it: screens moved and
//! resized, the line between a console's screens, the
//! picture-in-picture, and the built-in layout a drop lands on.

use crate::config::DsDisplay;
use crate::platform::video::ds_layout::{self, gap_between, LayoutType, Placement, Screen, ScreenPlace, Sizing, Spot};
use crate::ui::screen_layout::{find, key_params, lay_out, scene_screens, Scene, SceneScreen};

/// How far (in logical pixels) a dragged screen's edge is pulled onto an
/// edge or a middle.
pub const SNAP: f32 = 8.0;
/// How near (in logical pixels) the cursor must be to grab a line or a
/// corner handle.
pub(super) const GRAB: f32 = 8.0;
/// The corner handle's side, in logical pixels.
pub(super) const HANDLE: f32 = 14.0;
/// The smallest size a screen can be dragged to with Fractional scaling.
const MIN_FRACTIONAL: f32 = 0.25;

/// What a press grabbed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grab {
    /// A screen's body: it moves.
    Move(usize, Spot),
    /// A screen's corner handle: it resizes.
    Resize(usize, Spot),
    /// The line between a console's screens (melonDS's layouts).
    Line(usize, Line),
    /// The other console's picture-in-picture: it moves.
    PipMove,
    /// The picture-in-picture's corner handle: it resizes.
    PipResize,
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

/// Whether the line between the screens can be dragged in `params`
/// (Hybrid mode sizes its screens itself).
pub(super) fn has_line(params: &ds_layout::Params) -> bool {
    matches!(params.layout, LayoutType::Natural | LayoutType::Vertical | LayoutType::Horizontal)
        && !params.hybrid
        && !matches!(params.sizing, Sizing::TopOnly | Sizing::BottomOnly)
}

/// The line between a console's two screens.
pub fn line(screens: &[SceneScreen], console: usize) -> Option<Line> {
    let a = find(screens, console, Screen::Top)?.rect;
    let b = find(screens, console, Screen::Bottom)?.rect;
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

/// What the cursor at `q` (physical, in the area) would grab: a line
/// first (it sits between screens), then a corner handle, then a screen.
pub fn hit(scene: &Scene, screens: &[SceneScreen], q: (f32, f32), grab: f32, handle: f32) -> Option<Grab> {
    // The picture-in-picture is drawn over everything.
    if let Some(((x0, y0, x1, y1), _)) = scene.pip_rect(scene.scale) {
        if (x1 - handle - grab..=x1 + grab).contains(&q.0) && (y1 - handle - grab..=y1 + grab).contains(&q.1) {
            return Some(Grab::PipResize);
        }
        if (x0..=x1).contains(&q.0) && (y0..=y1).contains(&q.1) {
            return Some(Grab::PipMove);
        }
    }
    if has_line(&scene.params) && !scene.four_screens() && scene.display.layout != LayoutType::Custom {
        let consoles = screens.iter().map(|s| s.console + 1).max().unwrap_or(0);
        for console in 0..consoles {
            if let Some(l) = line(screens, console) {
                let (along, across) = if l.vertical { (q.1, q.0) } else { (q.0, q.1) };
                if (along - l.at).abs() <= grab && (l.span.0..=l.span.1).contains(&across) {
                    return Some(Grab::Line(console, l));
                }
            }
        }
    }
    // Last drawn is on top: its corner handle, then its body. Hybrid's
    // large copy is a screen of its own.
    for s in screens.iter().rev() {
        let (x0, y0, x1, y1) = s.rect;
        if (x1 - handle - grab..=x1 + grab).contains(&q.0) && (y1 - handle - grab..=y1 + grab).contains(&q.1) {
            return Some(Grab::Resize(s.console, s.spot));
        }
        if (x0..=x1).contains(&q.0) && (y0..=y1).contains(&q.1) {
            return Some(Grab::Move(s.console, s.spot));
        }
    }
    None
}

fn thousandth(s: f32) -> f32 {
    (s * 1000.0).round() / 1000.0
}

/// A size as dragged: whole (at least 1) without Fractional scaling,
/// else to the thousandth, finer than a pixel (at least
/// [`MIN_FRACTIONAL`]).
fn snap_size(s: f32, integer: bool) -> f32 {
    if integer {
        s.round().max(1.0)
    } else {
        thousandth(s).max(MIN_FRACTIONAL)
    }
}

/// Where a box `size` long whose near edge was dragged to `lo` goes along
/// one axis of a room `room` long: pulled onto the room's edges and
/// middle, onto each other box `(start, end, gap)`'s far edge plus its
/// gap and near edge minus it (side by side, the gap apart), and onto
/// their edges and middles (lined up), when one is within `snap`; always
/// inside the room.
fn pull(lo: f32, size: f32, room: f32, others: &[(f32, f32, f32)], snap: f32) -> f32 {
    let mut best: Option<(f32, f32)> = None;
    let mut offer = |edge: f32, target: f32, at: f32| {
        let d = (edge - target).abs();
        if d <= snap && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, at));
        }
    };
    let (hi, mid) = (lo + size, lo + size / 2.0);
    offer(lo, 0.0, 0.0);
    offer(hi, room, room - size);
    offer(mid, room / 2.0, room / 2.0 - size / 2.0);
    for &(o0, o1, gap) in others {
        // Side by side.
        offer(lo, o1 + gap, o1 + gap);
        offer(hi, o0 - gap, o0 - gap - size);
        // Lined up.
        offer(lo, o0, o0);
        offer(hi, o1, o1 - size);
        offer(mid, (o0 + o1) / 2.0, (o0 + o1) / 2.0 - size / 2.0);
    }
    best.map(|(_, at)| at).unwrap_or(lo).clamp(0.0, (room - size).max(0.0))
}

/// `start`'s places, one screen moved by `delta` (physical) from where
/// it was in `screens`, pulled onto an edge or middle within `snap`
/// physical pixels; side by side with another screen, the `gap` apart
/// that melonDS would put between the two at their sizes.
pub fn moved(
    start: &[Placement],
    screens: &[SceneScreen],
    area: (f32, f32),
    which: (usize, impl Into<Spot>),
    delta: (f32, f32),
    snap: f32,
    gap: u32,
) -> Vec<Placement> {
    let which = (which.0, which.1.into());
    let mut out = start.to_vec();
    let Some(s) = find(screens, which.0, which.1) else {
        return out;
    };
    let (x0, y0, x1, y1) = s.rect;
    let (w, h) = (x1 - x0, y1 - y0);
    let own = ds_layout::down_scale(&s.m);
    let others: Vec<_> = screens
        .iter()
        .filter(|o| (o.console, o.spot) != which)
        .map(|o| (o.rect, gap_between(gap, own, ds_layout::down_scale(&o.m))))
        .collect();
    let xs: Vec<_> = others.iter().map(|(r, g)| (r.0, r.2, *g)).collect();
    let ys: Vec<_> = others.iter().map(|(r, g)| (r.1, r.3, *g)).collect();
    let left = pull(x0 + delta.0, w, area.0, &xs, snap);
    let top = pull(y0 + delta.1, h, area.1, &ys, snap);
    if let Some(place) = out.get_mut(which.0).and_then(|p| p.place_mut(which.1)) {
        place.x = ds_layout::share_of_room(left, area.0 - w);
        place.y = ds_layout::share_of_room(top, area.1 - h);
    }
    out
}

/// `start`'s places, one screen resized by dragging its corner `delta`
/// (physical) from where it was in `screens`, its top-left corner kept
/// where the area allows. With Fractional scaling, the dragged edges are
/// pulled onto the area's edges and middle and the other screens' edges
/// (short of a screen beside it by the `gap` melonDS would put between
/// the two) within `snap`, else follow the cursor pixel by pixel.
#[allow(clippy::too_many_arguments)]
pub fn resized(
    start: &[Placement],
    screens: &[SceneScreen],
    area: (f32, f32),
    which: (usize, impl Into<Spot>),
    delta: (f32, f32),
    integer: bool,
    snap: f32,
    gap: u32,
) -> Vec<Placement> {
    let which = (which.0, which.1.into());
    let mut out = start.to_vec();
    let Some(s) = find(screens, which.0, which.1) else {
        return out;
    };
    let (x0, y0, x1, y1) = s.rect;
    let scale = ds_layout::down_scale(&s.m);
    let (w, h) = (x1 - x0, y1 - y0);
    // The corner follows whichever way the cursor went further.
    let (across, down) = ((w + delta.0) / w, (h + delta.1) / h);
    let mut grow = across.max(down);
    if !integer {
        // The gap at the size the screen is growing to: the edge's
        // targets are found for the current size, close enough within
        // `snap`.
        let others: Vec<_> = screens
            .iter()
            .filter(|o| (o.console, o.spot) != which)
            .map(|o| (o.rect, gap_between(gap, scale * grow, ds_layout::down_scale(&o.m))))
            .collect();
        // The far edge (at `lo + len`) pulled onto a target within
        // `snap`: the growth that puts it there, and how far it moved.
        let edge = |lo: f32, len: f32, room: f32, targets: &mut dyn Iterator<Item = f32>| {
            let hi = lo + len * grow;
            let mut best: Option<(f32, f32)> = None;
            for t in std::iter::once(room).chain(std::iter::once(room / 2.0)).chain(targets) {
                let d = (hi - t).abs();
                if t > lo && d <= snap && best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, (t - lo) / len));
                }
            }
            best
        };
        let xs = edge(x0, w, area.0, &mut others.iter().flat_map(|(r, g)| [r.0 - g, r.0, r.2]));
        let ys = edge(y0, h, area.1, &mut others.iter().flat_map(|(r, g)| [r.1 - g, r.1, r.3]));
        if let Some((_, g)) = [xs, ys].into_iter().flatten().min_by(|a, b| a.0.total_cmp(&b.0)) {
            grow = g;
        } else if across >= down {
            // The edge that follows the cursor, on a whole pixel.
            grow = ((x0 + w * grow).round() - x0) / w;
        } else {
            grow = ((y0 + h * grow).round() - y0) / h;
        }
    }
    let mut size = snap_size(scale * grow, integer);
    // At most what the area holds (the kept corner gives way if needed).
    let most = scale * (area.0 / w).min(area.1 / h);
    if size > most {
        size = if integer { most.floor().max(1.0) } else { most };
    }
    let (nw, nh) = (w * size / scale, h * size / scale);
    if let Some(place) = out.get_mut(which.0).and_then(|p| p.place_mut(which.1)) {
        place.scale = size;
        place.x = ds_layout::share_of_room(x0.min((area.0 - nw).max(0.0)), area.0 - nw);
        place.y = ds_layout::share_of_room(y0.min((area.1 - nh).max(0.0)), area.1 - nh);
    }
    out
}

/// `display` with Custom sizing at these drawn sizes of the top and
/// bottom screens ("Swap screen emphasis" swaps Custom's two sizes as it
/// draws them).
pub(super) fn with_custom_sizes(display: DsDisplay, top: f32, bottom: f32) -> DsDisplay {
    let mut out = display;
    out.sizing = Sizing::Custom;
    if display.swap_emphasis {
        out.custom_top = bottom;
        out.custom_bottom = top;
    } else {
        out.custom_top = top;
        out.custom_bottom = bottom;
    }
    out
}

/// The biggest sizes the screens on either side of a console's line
/// can have with the line nearest `target` (physical, along the stack):
/// for each size of the first screen, the biggest second screen that
/// still fits (kept when the first can't grow beside it either), and of
/// those the pair whose line lands nearest (the bigger pair on a tie). Every pair that fills the room can be reached
/// this way, back and forth. Whole sizes, else thousandths: less than a
/// pixel.
pub fn line_dragged(scene: &Scene, console: usize, l: Line, target: f32, integer: bool) -> DsDisplay {
    if scene.panes().len() <= console {
        return scene.display;
    }
    let second = match l.first {
        Screen::Top => Screen::Bottom,
        Screen::Bottom => Screen::Top,
    };
    let at = |first: f32, other: f32| -> Option<(DsDisplay, f32)> {
        let (top, bottom) = match l.first {
            Screen::Top => (first, other),
            Screen::Bottom => (other, first),
        };
        let display = with_custom_sizes(scene.display, top, bottom);
        let (sizing, custom) = display.resolve(Sizing::Custom);
        // The pane at these sizes: consoles packed one over the other
        // move as their screens grow.
        let sized = Scene {
            params: ds_layout::Params {
                sizing,
                custom,
                ..scene.params
            },
            ..*scene
        };
        let pane = sized.panes().into_iter().nth(console)?;
        let laid = lay_out(scene.key, pane.size.0, pane.size.1, pane.params);
        let screens = scene_screens(&laid, console, pane.offset);
        // Drawn at the sizes asked (not shrunk to fit), stacked the same
        // way.
        let fits = |screen: Screen, want: f32| find(&screens, console, screen).is_some_and(|s| (ds_layout::down_scale(&s.m) - want).abs() < 0.001);
        if !fits(l.first, first) || !fits(second, other) {
            return None;
        }
        let now = line(&screens, console).filter(|n| n.vertical == l.vertical && n.first == l.first)?;
        Some((display, now.at))
    };
    // (A screen under half size is dropped by the layout.)
    let (lowest, most) = if integer { (1.0, 16.0) } else { (0.5, 16.0) };
    // The biggest second size that still fits beside a first.
    let beside = |first: f32| -> f32 {
        if integer {
            let mut b = most;
            while b > lowest && at(first, b).is_none() {
                b -= 1.0;
            }
            b
        } else {
            let (mut lo, mut hi) = (lowest, most);
            for _ in 0..20 {
                let mid = (lo + hi) / 2.0;
                if at(first, mid).is_some() {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            // To the thousandth, the one it came up to if that fits.
            let near = thousandth(lo);
            if near <= lo || at(first, near).is_some() {
                near
            } else {
                near - 0.001
            }
        }
    };
    // The best pair with a first size from `from` up to `to`, `step`
    // apart, its line within `tie` of the nearest: (first, line's
    // distance, both sizes, the display).
    type Best = Option<(f32, f32, f32, DsDisplay)>;
    let search = |from: f32, to: f32, step: f32, tie: f32, mut best: Best| -> Best {
        let mut first = from;
        while first <= to + 0.0001 {
            if at(first, lowest).is_none() {
                break;
            }
            let other = beside(first);
            // Only pairs where neither screen could grow: the same ends
            // both ways (a first screen that could still grow beside this
            // second one is the mirror of a second that could, which is
            // never kept).
            let grows = at(thousandth(first + step), other).is_some();
            if let Some((display, line_at)) = at(first, other).filter(|_| !grows) {
                let d = (line_at - target).abs();
                let total = first + other;
                if best.is_none_or(|(_, bd, bt, _)| d < bd - tie || ((d - bd).abs() <= tie && total > bt)) {
                    best = Some((first, d, total, display));
                }
            }
            first = thousandth(first + step);
        }
        best
    };
    let best = if integer {
        search(lowest, most, 1.0, 0.5, None)
    } else {
        // Coarse over them all, then to the pixel around the nearest.
        let coarse = search(lowest, most, 0.02, 0.5, None);
        match coarse {
            Some((near, ..)) => search((near - 0.02).max(lowest), near + 0.02, 0.002, 0.1, coarse),
            None => None,
        }
    };
    best.map(|(.., d)| d).unwrap_or(scene.display)
}

/// Whether both draw the same screens in the same places.
fn same_screens(a: &[SceneScreen], b: &[SceneScreen]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.console == b.console
                && a.spot == b.spot
                && [a.rect.0 - b.rect.0, a.rect.1 - b.rect.1, a.rect.2 - b.rect.2, a.rect.3 - b.rect.3]
                    .iter()
                    .all(|d| d.abs() < 0.5)
        })
}

/// The built-in layout that draws every screen of `scene` (a Custom
/// layout) exactly where it is, the one it was made from (`before`)
/// first; `None` when none does. Hybrid mode's large copies have no
/// built-in match.
pub fn matching_layout(scene: &Scene, before: Option<LayoutType>) -> Option<LayoutType> {
    if scene.params.hybrid {
        return None;
    }
    let screens = scene.screens();
    let candidates = before
        .filter(|&l| l != LayoutType::Custom)
        .into_iter()
        .chain([LayoutType::Natural, LayoutType::Vertical, LayoutType::Horizontal]);
    for layout in candidates {
        let mut named = *scene;
        named.display.layout = layout;
        named.params = key_params(named.display, scene.key, scene.view, !scene.params.integer);
        let theirs = named.screens();
        if same_screens(&screens, &theirs) {
            return Some(layout);
        }
    }
    None
}

/// `start`'s screens with `display`'s settings and this sizing.
fn screens_sized(start: &Scene, display: DsDisplay, sizing: Sizing) -> Vec<SceneScreen> {
    let (sizing, custom) = display.resolve(sizing);
    Scene {
        display,
        params: ds_layout::Params {
            sizing,
            custom,
            ..start.params
        },
        ..*start
    }
    .screens()
}

/// The Screen sizings a drag can land on, each with the screens as it
/// draws them: `start`'s own first (as it was drawn: Auto's guess is the
/// scene's), then the ones that size both screens.
fn landing_sizings(start: &Scene, display: DsDisplay) -> Vec<(Sizing, Vec<SceneScreen>)> {
    let before = start.display.sizing;
    let own = (!matches!(before, Sizing::Custom | Sizing::TopOnly | Sizing::BottomOnly)).then(|| (before, start.screens()));
    own.into_iter()
        .chain(
            [Sizing::Even, Sizing::EmphasizeTop, Sizing::EmphasizeBottom]
                .map(|sizing| (sizing, screens_sized(start, DsDisplay { sizing, ..display }, sizing))),
        )
        .collect()
}

/// `display` (`start`'s layout with Custom sizes) with the Screen sizing
/// that draws every screen exactly where its sizes do, `start`'s own
/// first; as it is when none does.
pub(super) fn with_matching_sizing(start: &Scene, display: DsDisplay) -> DsDisplay {
    if display.sizing != Sizing::Custom || display.layout == LayoutType::Custom || start.params.hybrid {
        return display;
    }
    let ours = screens_sized(start, display, Sizing::Custom);
    landing_sizings(start, display)
        .into_iter()
        .find(|(_, theirs)| same_screens(&ours, theirs))
        .map_or(display, |(sizing, _)| DsDisplay { sizing, ..display })
}

/// [`line_dragged`], the line stopping at the Screen sizings' own places
/// too (whole sizes: Even may leave room no pair of sizes would): the
/// settings are that sizing there, not Custom sizes that look like it.
/// `slack`: how far (physical) the line is pulled onto one, for sizes to
/// the pixel, which hardly ever land on it.
pub(super) fn line_dropped(scene: &Scene, console: usize, l: Line, target: f32, integer: bool, slack: f32) -> DsDisplay {
    let display = line_dragged(scene, console, l, target, integer);
    let off = |screens: &[SceneScreen]| {
        line(screens, console)
            .filter(|n| n.vertical == l.vertical && n.first == l.first)
            .map(|n| (n.at - target).abs())
    };
    let ours = off(&screens_sized(scene, display, Sizing::Custom)).unwrap_or(f32::MAX);
    let slack = if integer { ours + 0.5 } else { slack.max(ours + 0.5) };
    landing_sizings(scene, display)
        .into_iter()
        .filter_map(|(sizing, theirs)| off(&theirs).filter(|&d| d <= slack).map(|d| (sizing, d)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(display, |(sizing, _)| DsDisplay { sizing, ..display })
}

/// The picture-in-picture's place after its body (`resize` false) or
/// corner was dragged `delta` (physical): moved, its edges pulled onto
/// the area's and the screens'; or resized from its corner, in whole
/// steps without Fractional scaling, never bigger than the area.
pub(super) fn pip_dragged(scene: &Scene, screens: &[SceneScreen], resize: bool, delta: (f32, f32), scale: f32) -> Option<ScreenPlace> {
    let ((x0, y0, x1, y1), s) = scene.pip_rect(scene.scale)?;
    let (w, h) = (x1 - x0, y1 - y0);
    let (aw, ah) = scene.area;
    if resize {
        let (nw, nh) = (w / s, h / s);
        let grow = ((w + delta.0) / w).max((h + delta.1) / h);
        // Whole sizes only, as it is drawn.
        let mut size = snap_size(s * grow, true);
        let fit = (aw / nw).min(ah / nh);
        if size > fit {
            size = if fit >= 1.0 { fit.floor() } else { fit };
        }
        let (w, h) = (nw * size, nh * size);
        return Some(ScreenPlace {
            x: ds_layout::share_of_room(x0.min((aw - w).max(0.0)), aw - w),
            y: ds_layout::share_of_room(y0.min((ah - h).max(0.0)), ah - h),
            scale: size,
        });
    }
    // Beside a screen, the screen gap apart, as melonDS would put it
    // between the two at their sizes.
    let gaps: Vec<_> = screens.iter().map(|o| gap_between(scene.display.gap, s, ds_layout::down_scale(&o.m))).collect();
    let xs: Vec<_> = screens.iter().zip(&gaps).map(|(o, g)| (o.rect.0, o.rect.2, *g)).collect();
    let ys: Vec<_> = screens.iter().zip(&gaps).map(|(o, g)| (o.rect.1, o.rect.3, *g)).collect();
    let left = pull(x0 + delta.0, w, aw, &xs, SNAP * scale);
    let top = pull(y0 + delta.1, h, ah, &ys, SNAP * scale);
    Some(ScreenPlace {
        x: ds_layout::share_of_room(left, aw - w),
        y: ds_layout::share_of_room(top, ah - h),
        scale: s,
    })
}
