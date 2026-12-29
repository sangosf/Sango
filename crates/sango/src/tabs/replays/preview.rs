//! The Export page's layout preview: the video's frame as the render
//! lays it out ([`super::canvas::canvas`]), letterboxed into the room
//! the page gives it, with each placed screen, the picture-in-picture
//! inset and the input display's pads drawn as labelled boxes in the
//! players' colours. Built from the settings on every view, so it
//! follows them as they change. No picture: the boxes say where things
//! go, which is what the settings beside it decide.

use crate::replay_render::{Canvas, SeatPlacement};
use crate::ui::widgets;
use iced::widget::canvas;
use iced::{mouse, Color, Point, Rectangle, Size};

/// What a box in the preview stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum BoxKind {
    /// A console's screen, the picture-in-picture inset among them.
    Screen,
    /// A player's pad of the input display.
    Inputs,
    /// The POV indicator.
    Pov,
}

/// One labelled box of the preview.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PreviewBox {
    /// Where it is in the video, in video pixels.
    pub rect: Rectangle,
    pub label: String,
    /// Whose it is, by player number (0 or 1).
    pub player: usize,
    pub kind: BoxKind,
    /// An overlay that can be dragged: its slot (see
    /// [`ExportMessage::SetOverlayPlace`](super::export::ExportMessage::SetOverlayPlace))
    /// and its size factor now.
    pub drag: Option<(usize, f32)>,
}

/// The names the preview's boxes go by.
pub(super) struct Labels {
    /// Each player, by player number ("P1").
    pub players: [String; 2],
    /// The top and bottom screens.
    pub screens: [String; 2],
    /// The input display's pad.
    pub inputs: String,
}

/// The input display as the video draws it: each pad's top-left corner
/// and its own size factor, shown player first ([`super::canvas::input_spots`]),
/// the pads' size at a factor of 1, and whose pads are drawn, by player
/// number.
pub(super) struct Pads {
    pub spots: Vec<((f32, f32), f32)>,
    pub chip: (f32, f32),
    pub players: [bool; 2],
}

#[derive(Clone)]
/// The preview's drawing: the video's size, its boxes, each player's
/// DS firmware colour (by player number) when the replay has one, and
/// who recorded it (by player number), whose screens go red without one.
pub(super) struct Preview {
    pub video: (u32, u32),
    pub boxes: Vec<PreviewBox>,
    pub colors: [Option<u8>; 2],
    pub recorder: usize,
}

/// The area a native 256 × 192 screen covers once `m` (a placement's
/// affine transform) puts it in the video. Rotations are quarter turns,
/// so the corners' bounds are the screen itself.
pub(super) fn screen_rect(m: [f32; 6]) -> Rectangle {
    let corners = [(0.0, 0.0), (256.0, 0.0), (0.0, 192.0), (256.0, 192.0)]
        .map(|(x, y)| (x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5]));
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for (x, y) in corners {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    Rectangle {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

/// The video's frame in an `area` of the page: as big as fits at the
/// video's own shape, centered, the rest left empty.
pub(super) fn letterbox(video: (u32, u32), area: Size) -> Rectangle {
    let (vw, vh) = (video.0.max(1) as f32, video.1.max(1) as f32);
    let k = (area.width / vw).min(area.height / vh).max(0.0);
    let (width, height) = (vw * k, vh * k);
    Rectangle {
        x: (area.width - width) / 2.0,
        y: (area.height - height) / 2.0,
        width,
        height,
    }
}

/// `rect` (video pixels) where the letterboxed `frame` of a video
/// `video_width` wide draws it.
pub(super) fn to_preview(frame: Rectangle, video_width: u32, rect: Rectangle) -> Rectangle {
    let k = frame.width / video_width.max(1) as f32;
    Rectangle {
        x: frame.x + rect.x * k,
        y: frame.y + rect.y * k,
        width: rect.width * k,
        height: rect.height * k,
    }
}

/// The boxes of a video drawn on `canvas`: each seat's screens (seat 0
/// is the shown player, `seat_players` says whose each seat is), then
/// the input display's pads on top when it is on.
pub(super) fn boxes(
    canvas: &Canvas,
    seat_players: [usize; 2],
    labels: &Labels,
    pads: Option<&Pads>,
) -> Vec<PreviewBox> {
    let mut out = Vec::new();
    for (seat, placement) in canvas.seats.iter().enumerate() {
        let player = seat_players[seat.min(1)];
        // Auto switches between its sizings as the game goes; the
        // emphasized top is the one the video is shaped for.
        let screens = match placement {
            SeatPlacement::Fixed(p) => p,
            SeatPlacement::Auto { upper, .. } => upper,
        };
        for p in screens {
            out.push(PreviewBox {
                rect: screen_rect(p.transform),
                label: format!("{} - {}", labels.players[player], labels.screens[p.screen.min(1)]),
                player,
                kind: BoxKind::Screen,
                drag: None,
            });
        }
    }
    if let Some(pads) = pads {
        for (slot, &((x, y), scale)) in pads.spots.iter().enumerate() {
            let player = seat_players[slot.min(1)];
            if !pads.players[player] {
                continue;
            }
            out.push(PreviewBox {
                rect: Rectangle {
                    x,
                    y,
                    width: pads.chip.0 * scale,
                    height: pads.chip.1 * scale,
                },
                label: format!("{} - {}", labels.players[player], labels.inputs),
                player,
                kind: BoxKind::Inputs,
                drag: Some((slot, scale)),
            });
        }
    }
    out
}

/// A player's box colours: the lobby's dark fill for their DS colour and
/// the swatch itself for the outline, or, for a recording without one,
/// red for the recorder and blue for their opponent, as the replay's
/// detail colours them.
pub(super) fn player_colors(index: Option<u8>, recorder: bool) -> (Color, Color) {
    let fallback = if recorder {
        widgets::FIELD_RED
    } else {
        widgets::FIELD_BLUE
    };
    let swatch = index
        .and_then(|i| crate::ui::theme::DS_FIRMWARE_PALETTE.get(usize::from(i)))
        .map(|&[r, g, b]| Color::from_rgb8(r, g, b));
    let fill = widgets::matchup_player_fill(index).unwrap_or(Color { a: 0.45, ..fallback });
    (fill, swatch.unwrap_or(fallback))
}

impl<M> canvas::Program<M> for Preview {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let video = letterbox(self.video, bounds.size());
        frame.fill_rectangle(video.position(), video.size(), Color::BLACK);
        for b in &self.boxes {
            let r = to_preview(video, self.video.0, b.rect);
            let (fill, stroke) = player_colors(self.colors[b.player.min(1)], b.player == self.recorder);
            let fill = match b.kind {
                BoxKind::Screen => fill,
                // Pads sit over the screens: see-through, so the screen
                // under one still shows.
                BoxKind::Inputs | BoxKind::Pov => Color { a: 0.55, ..fill },
            };
            frame.fill_rectangle(r.position(), r.size(), fill);
            frame.stroke(
                &canvas::Path::rectangle(r.position(), r.size()),
                canvas::Stroke::default().with_color(stroke).with_width(1.5),
            );
            let Some((size, lines)) = fit_label(&b.label, r.size()) else {
                continue;
            };
            let gap = size * LINE_HEIGHT;
            let first = r.y + r.height / 2.0 - gap * (lines.len() as f32 - 1.0) / 2.0;
            for (i, line) in lines.into_iter().enumerate() {
                frame.fill_text(canvas::Text {
                    content: line,
                    position: Point::new(r.x + r.width / 2.0, first + gap * i as f32),
                    color: Color::WHITE,
                    size: iced::Pixels(size),
                    align_x: iced::alignment::Horizontal::Center.into(),
                    align_y: iced::alignment::Vertical::Center,
                    ..canvas::Text::default()
                });
            }
        }
        vec![frame.into_geometry()]
    }
}

/// A label's full size, the smallest it shrinks to before it gives up
/// on saying what the box is, and its lines' spacing (times the size).
const LABEL_MAX: f32 = 13.0;
const LABEL_MIN: f32 = 7.0;
const LINE_HEIGHT: f32 = 1.25;

/// How a box `room` big shows its label ("P1 - Top screen"): on one
/// line at full size when it fits, else whose box over what it is on
/// two, else whichever of the two fits larger, shrunk as far as needed;
/// only a box too small for that says whose it is alone ("P1"). The
/// text size and its lines, or `None` for a box too small for any.
fn fit_label(label: &str, room: Size) -> Option<(f32, Vec<String>)> {
    // Room inside the outline, and the width a line takes per point of
    // text size.
    let (w, h) = (room.width - 6.0, room.height - 4.0);
    let fits = |s: &str| w * LABEL_MAX / widgets::text_width(s, LABEL_MAX, canvas::Text::default().font).max(1.0);
    let one = LABEL_MAX.min(fits(label)).min(h / LINE_HEIGHT);
    let parts: Vec<&str> = label.splitn(2, " - ").collect();
    let two = (parts.len() == 2).then(|| LABEL_MAX.min(fits(parts[0])).min(fits(parts[1])).min(h / (2.0 * LINE_HEIGHT)));
    let lines = |p: &[&str]| p.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    if one >= LABEL_MAX - 1e-3 {
        return Some((LABEL_MAX, vec![label.to_string()]));
    }
    match two {
        Some(two) if two >= one && two >= LABEL_MIN => return Some((two, lines(&parts))),
        _ if one >= LABEL_MIN => return Some((one, vec![label.to_string()])),
        _ => {}
    }
    let short = parts[0];
    let alone = LABEL_MAX.min(fits(short)).min(h / LINE_HEIGHT);
    (alone >= LABEL_MIN).then(|| (alone, vec![short.to_string()]))
}

/// The corner handle's size (logical pixels) that resizes an overlay.
const HANDLE: f32 = 12.0;
/// The smallest an overlay can be made, times its normal size.
const MIN_FACTOR: f32 = 0.25;

/// Drags the overlays (the input display's pads, the POV indicator)
/// around the preview, over the screens editor: a box's body moves it, its
/// bottom-right corner resizes it. Presses anywhere else go on to the
/// screens editor under it.
pub(super) struct OverlayDrag<M> {
    pub video: (u32, u32),
    /// The draggable boxes, drawn last on top: slot, size factor, box
    /// (video pixels), colour.
    pub items: Vec<(usize, f32, Rectangle, Color)>,
    /// The screens a moved box snaps to (video pixels: left, top, right,
    /// bottom), and the margin it keeps beside them and from the edges.
    pub screens: Vec<(f32, f32, f32, f32)>,
    pub margin: f32,
    pub on_place: Box<dyn Fn(usize, crate::config::PadPlace) -> M>,
    /// A box double-clicked: back to its default place and size.
    pub on_reset: Box<dyn Fn(usize) -> M>,
}

#[derive(Clone, Copy)]
pub(super) struct Grabbed {
    slot: usize,
    factor: f32,
    rect: Rectangle,
    from: Point,
    resize: bool,
}

#[derive(Default)]
pub(super) struct DragState {
    drag: Option<Grabbed>,
    hover: Option<(usize, bool)>,
    /// The last press on a box: its slot and when, for a double click.
    pressed: Option<(usize, std::time::Instant)>,
}

impl<M> OverlayDrag<M> {
    /// The topmost box under `p` (preview pixels) and whether `p` is on
    /// its resize corner.
    fn hit(&self, frame: Rectangle, p: Point) -> Option<(usize, bool)> {
        self.items.iter().enumerate().rev().find_map(|(i, &(_, _, rect, _))| {
            let r = to_preview(frame, self.video.0, rect);
            r.contains(p).then(|| (i, p.x >= r.x + r.width - HANDLE && p.y >= r.y + r.height - HANDLE))
        })
    }

    /// The place `g` is dragged to with the cursor at `to`.
    fn dragged(&self, frame: Rectangle, g: &Grabbed, to: Point) -> crate::config::PadPlace {
        let (vw, vh) = (self.video.0.max(1) as f32, self.video.1.max(1) as f32);
        let k = frame.width / vw;
        let (dx, dy) = ((to.x - g.from.x) / k, (to.y - g.from.y) / k);
        let r = g.rect;
        if g.resize {
            let grow = ((r.width + dx) / r.width).max((r.height + dy) / r.height);
            // No smaller than a quarter, no bigger than fits from its corner.
            let most = ((vw - r.x) / r.width).min((vh - r.y) / r.height);
            let grow = grow.max(MIN_FACTOR / g.factor).min(most.max(MIN_FACTOR / g.factor));
            crate::config::PadPlace {
                x: r.x / vw,
                y: r.y / vh,
                scale: g.factor * grow,
            }
        } else {
            // Snapped within 8 preview pixels, then kept inside.
            let (x, y) = super::canvas::snapped(
                (r.x + dx, r.y + dy),
                (r.width, r.height),
                &self.screens,
                (vw, vh),
                self.margin,
                8.0 / k,
            );
            let x = x.clamp(0.0, (vw - r.width).max(0.0));
            let y = y.clamp(0.0, (vh - r.height).max(0.0));
            crate::config::PadPlace {
                x: x / vw,
                y: y / vh,
                scale: g.factor,
            }
        }
    }
}

impl<M> canvas::Program<M> for OverlayDrag<M> {
    type State = DragState;

    fn update(
        &self,
        state: &mut DragState,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<iced::widget::Action<M>> {
        use iced::widget::Action;
        let iced::Event::Mouse(event) = event else {
            return None;
        };
        let frame = letterbox(self.video, bounds.size());
        let at = cursor.position_in(bounds);
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let p = at?;
                let (i, resize) = self.hit(frame, p)?;
                let (slot, factor, rect, _) = self.items[i];
                // A double click, as in the replay viewer: the default
                // place.
                let now = std::time::Instant::now();
                if state.pressed.take().is_some_and(|(s, t)| s == slot && now.duration_since(t).as_millis() < 400) {
                    state.drag = None;
                    return Some(Action::publish((self.on_reset)(slot)).and_capture());
                }
                state.pressed = Some((slot, now));
                state.drag = Some(Grabbed {
                    slot,
                    factor,
                    rect,
                    from: p,
                    resize,
                });
                Some(Action::capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) if state.drag.is_some() => {
                state.drag = None;
                Some(Action::request_redraw().and_capture())
            }
            mouse::Event::CursorMoved { .. } => {
                if let Some(g) = state.drag {
                    // Past the preview's edge too.
                    let raw = cursor.land().position()?;
                    let to = Point::new(raw.x - bounds.x, raw.y - bounds.y);
                    return Some(Action::publish((self.on_place)(g.slot, self.dragged(frame, &g, to))).and_capture());
                }
                let hover = at.and_then(|p| self.hit(frame, p)).map(|(i, r)| (self.items[i].0, r));
                if hover != state.hover {
                    state.hover = hover;
                    return Some(Action::request_redraw());
                }
                None
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &DragState,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let video = letterbox(self.video, bounds.size());
        let active = state.drag.map(|g| g.slot).or(state.hover.map(|(s, _)| s));
        for &(slot, _, rect, color) in &self.items {
            let r = to_preview(video, self.video.0, rect);
            let lit = active == Some(slot);
            // The corner handle, always there; the outline brightens
            // while it is hovered or dragged.
            frame.fill_rectangle(
                Point::new(r.x + r.width - HANDLE, r.y + r.height - HANDLE),
                Size::new(HANDLE, HANDLE),
                Color { a: if lit { 1.0 } else { 0.8 }, ..color },
            );
            if lit {
                frame.stroke(
                    &canvas::Path::rectangle(r.position(), r.size()),
                    canvas::Stroke::default().with_color(color).with_width(2.5),
                );
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(&self, state: &DragState, bounds: Rectangle, cursor: mouse::Cursor) -> mouse::Interaction {
        match state.drag {
            Some(g) if g.resize => return mouse::Interaction::ResizingDiagonallyDown,
            Some(_) => return mouse::Interaction::Grabbing,
            None => {}
        }
        if !cursor.is_over(bounds) {
            return mouse::Interaction::default();
        }
        match state.hover {
            Some((_, true)) => mouse::Interaction::ResizingDiagonallyDown,
            Some(_) => mouse::Interaction::Grab,
            None => mouse::Interaction::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{OpponentView, ReplayExportLayout};

    /// Without DS colours the recorder's boxes are red and their
    /// opponent's blue, whichever player number recorded, as the
    /// replay's detail colours the two sides.
    #[test]
    fn without_ds_colours_the_recorder_is_red() {
        assert_eq!(player_colors(None, true).1, widgets::FIELD_RED);
        assert_eq!(player_colors(None, false).1, widgets::FIELD_BLUE);
    }

    fn labels() -> Labels {
        Labels {
            players: ["P1".into(), "P2".into()],
            screens: ["Top screen".into(), "Bottom screen".into()],
            inputs: "Inputs".into(),
        }
    }

    /// A wide video in a square area is as wide as the area and centered
    /// up and down; a tall one the other way.
    #[test]
    fn the_video_is_letterboxed_at_its_shape() {
        let r = letterbox((1920, 1080), Size::new(400.0, 400.0));
        assert_eq!((r.x, r.width, r.height), (0.0, 400.0, 225.0));
        assert_eq!(r.y, (400.0 - 225.0) / 2.0);
        let r = letterbox((1080, 1920), Size::new(400.0, 400.0));
        assert_eq!((r.y, r.height, r.width), (0.0, 400.0, 225.0));
        assert_eq!(r.x, (400.0 - 225.0) / 2.0);
        // A box in the video lands at the same share of the frame.
        let frame = letterbox((1920, 1080), Size::new(960.0, 1000.0));
        let half = to_preview(
            frame,
            1920,
            Rectangle {
                x: 960.0,
                y: 540.0,
                width: 960.0,
                height: 540.0,
            },
        );
        assert_eq!((half.x, half.width), (480.0, 480.0));
        assert_eq!(half.y, frame.y + 270.0);
        assert_eq!(half.height, 270.0);
    }

    /// A placement's transform covers the screen's 256 × 192 at its scale
    /// and offset, turned or not.
    #[test]
    fn a_screen_covers_its_scaled_rectangle() {
        let r = screen_rect([3.0, 0.0, 0.0, 3.0, 10.0, 20.0]);
        assert_eq!((r.x, r.y, r.width, r.height), (10.0, 20.0, 768.0, 576.0));
        // A quarter turn swaps the sides.
        let r = screen_rect([0.0, 2.0, -2.0, 0.0, 384.0, 0.0]);
        assert_eq!((r.x, r.y, r.width, r.height), (0.0, 0.0, 384.0, 512.0));
    }

    /// Two consoles side by side: the shown player's screens first and
    /// named after them, then the other player's; the pads only for the
    /// players picked.
    #[test]
    fn the_boxes_name_each_players_screens_and_pads() {
        let mut layout = ReplayExportLayout::default();
        layout.opponent = OpponentView::StackHorizontally;
        let canvas = super::super::canvas::canvas(&layout, 1);
        let pads = Pads {
            spots: vec![((10.0, 300.0), 1.0), ((400.0, 300.0), 1.0)],
            chip: (80.0, 60.0),
            players: [true, false],
        };
        // The second player is shown (their seat comes first).
        let b = boxes(&canvas, [1, 0], &labels(), Some(&pads));
        let names: Vec<&str> = b.iter().map(|b| b.label.as_str()).collect();
        assert_eq!(
            names,
            [
                "P2 - Top screen",
                "P2 - Bottom screen",
                "P1 - Top screen",
                "P1 - Bottom screen",
                "P1 - Inputs"
            ]
        );
        // Player 1's pad is the other seat's: the second spot.
        let pad = b.last().unwrap();
        assert_eq!((pad.kind, pad.player), (BoxKind::Inputs, 0));
        assert_eq!((pad.rect.x, pad.rect.width), (400.0, 80.0));
        // The second seat is the right half of the video.
        assert!(b[2].rect.x >= canvas.width as f32 / 2.0);
    }

    /// The picture-in-picture inset is the other player's top screen.
    #[test]
    fn the_inset_is_the_other_players_top_screen() {
        let mut layout = ReplayExportLayout::default();
        layout.opponent = OpponentView::PictureInPicture;
        layout.size = Some((1920, 1080));
        let canvas = super::super::canvas::canvas(&layout, 1);
        let b = boxes(&canvas, [0, 1], &labels(), None);
        assert_eq!(b.len(), 3);
        assert_eq!(b[2].label, "P2 - Top screen");
        // Unmoved, beside the main top screen, their tops lined up.
        assert_eq!(b[2].rect.y, b[0].rect.y);
        assert!(b[2].rect.x >= b[0].rect.x + b[0].rect.width);
    }

    /// A label that doesn't fit on one line goes on two before it
    /// shrinks, and only a box too small for that says whose it is alone.
    #[test]
    fn labels_wrap_before_they_shrink() {
        let label = "P1 - Bottom screen";
        let (size, lines) = fit_label(label, Size::new(400.0, 100.0)).unwrap();
        assert_eq!((size, lines.len()), (LABEL_MAX, 1));
        let (size, lines) = fit_label(label, Size::new(90.0, 60.0)).unwrap();
        assert_eq!(lines, vec!["P1".to_string(), "Bottom screen".to_string()]);
        assert!(size <= LABEL_MAX && size >= LABEL_MIN);
        let (_, lines) = fit_label(label, Size::new(30.0, 60.0)).unwrap();
        assert_eq!(lines, vec!["P1".to_string()]);
        assert!(fit_label(label, Size::new(8.0, 8.0)).is_none());
    }
}
