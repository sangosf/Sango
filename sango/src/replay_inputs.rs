//! The replay input display, drawn into exported video frames: each
//! exported player's pad as the player's input display draws it
//! (`session/view/replay/inputs.rs`), with the nickname under it, and
//! the recorded stylus touch on the touch screen.
//!
//! The pads are drawn with iced's own CPU renderer (tiny-skia) in the
//! active theme's colors, one picture per player and pressed-button
//! combination, kept for the rest of the render.

use iced::advanced::graphics::geometry::{self, Path, Stroke};
use iced::{Color, Point, Size};

use crate::replay_render::Placement;
use sango_session::keys;

/// The theme colors a pad is drawn in, taken when the render starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    /// An unpressed key.
    plate: Color,
    /// A pressed key.
    lit: Color,
    /// A key's outline.
    key_border: Color,
    text: Color,
    muted: Color,
    /// The chip behind the pad.
    chip: Color,
    chip_border: Color,
    /// The stylus marker.
    accent: Color,
}

impl Colors {
    pub fn of(theme: &iced::Theme) -> Self {
        let p = theme.extended_palette();
        let palette = theme.palette();
        let plate = crate::ui::widgets::gba_key_plate(theme);
        let text = palette.text;
        Self {
            plate,
            lit: crate::ui::widgets::mix(plate, palette.primary, 0.55),
            key_border: p.background.strong.color,
            text,
            // The player's caption color.
            muted: crate::ui::widgets::muted_color(theme),
            chip: Color {
                a: 0.85,
                ..palette.background
            },
            chip_border: Color {
                a: if p.is_dark { 0.10 } else { 0.08 },
                ..text
            },
            accent: palette.primary,
        }
    }
}

/// The pad's measurements, in the player's pixels.
mod size {
    pub const CELL: f32 = 24.0;
    pub const SEAM: f32 = 2.0;
    pub const PAD_W_GBA: f32 = 160.0;
    pub const PAD_W_DS: f32 = 176.0;
    pub const SHOULDER_H: f32 = 15.0;
    pub const ROW_GAP: f32 = 8.0;
    pub const FACE_KEY: f32 = 32.0;
    pub const DIAMOND: f32 = 90.0;
    pub const PILL_W: f32 = 44.0;
    pub const PILL_H: f32 = 14.0;
    pub const CHIP_PAD_X: f32 = 10.0;
    pub const CHIP_PAD_Y: f32 = 8.0;
    pub const CAPTION: f32 = 11.0;
    pub const CAPTION_GAP: f32 = 4.0;
    /// The touch marker's radius, in touch-screen pixels.
    pub const TOUCH_R: f32 = 6.0;
}

/// One player's chip at 1×: its size.
pub fn chip_size(ds: bool) -> (f32, f32) {
    use size::*;
    let pad_w = if ds { PAD_W_DS } else { PAD_W_GBA };
    let face_h = if ds {
        DIAMOND + 10.0 + PILL_H * 2.0 + 4.0
    } else {
        14.0 + FACE_KEY + 10.0 + PILL_H * 2.0 + 4.0
    };
    let pad_h = SHOULDER_H + ROW_GAP + face_h;
    (
        pad_w + CHIP_PAD_X * 2.0,
        CHIP_PAD_Y * 2.0 + pad_h + CAPTION_GAP + CAPTION * 1.3,
    )
}

/// Draw one chip into `frame` at scale `k`.
fn paint_chip(frame: &mut geometry::Frame<iced_tiny_skia::Renderer>, joy: u16, ds: bool, nick: &str, c: Colors, k: f32) {
    use size::*;
    let at = |x: f32, y: f32| Point::new(x * k, y * k);
    let sz = |w: f32, h: f32| Size::new(w * k, h * k);
    let (cw, ch) = chip_size(ds);
    let chip = Path::rounded_rectangle(at(0.5, 0.5), sz(cw - 1.0, ch - 1.0), (6.0 * k).into());
    frame.fill(&chip, c.chip);
    frame.stroke(&chip, Stroke::default().with_width(k).with_color(c.chip_border));

    let text = |frame: &mut geometry::Frame<iced_tiny_skia::Renderer>,
                s: &str,
                center: Point,
                size: f32,
                color: Color,
                font: iced::Font| {
        frame.fill_text(geometry::Text {
            content: s.to_string(),
            position: center,
            color,
            size: (size * k).into(),
            font,
            align_x: iced::advanced::text::Alignment::Center,
            align_y: iced::alignment::Vertical::Center,
            ..Default::default()
        });
    };
    // One key: plate or lit, outlined, with its label centered.
    let key = |frame: &mut geometry::Frame<iced_tiny_skia::Renderer>,
               x: f32,
               y: f32,
               w: f32,
               h: f32,
               radius: iced::border::Radius,
               bit: u32,
               label: &str,
               label_size: f32,
               font: iced::Font| {
        let lit = joy as u32 & bit != 0;
        let r = iced::border::Radius {
            top_left: radius.top_left * k,
            top_right: radius.top_right * k,
            bottom_right: radius.bottom_right * k,
            bottom_left: radius.bottom_left * k,
        };
        let path = Path::rounded_rectangle(at(x, y), sz(w, h), r);
        frame.fill(&path, if lit { c.lit } else { c.plate });
        frame.stroke(&path, Stroke::default().with_width(k).with_color(c.key_border));
        if !label.is_empty() {
            text(frame, label, at(x + w / 2.0, y + h / 2.0), label_size, c.text, font);
        }
    };
    let ui = crate::ui::style::DEFAULT_FONT;
    let icons = iced::Font::with_name("lucide");
    let pill = |r: f32| -> iced::border::Radius { r.into() };

    let (x0, y0) = (CHIP_PAD_X, CHIP_PAD_Y);
    let pad_w = if ds { PAD_W_DS } else { PAD_W_GBA };

    // Shoulders, and the mic between them on a DS.
    key(frame, x0, y0, 56.0, SHOULDER_H, pill(999.0), keys::L, "L", 9.0, ui);
    key(frame, x0 + pad_w - 56.0, y0, 56.0, SHOULDER_H, pill(999.0), keys::R, "R", 9.0, ui);
    if ds {
        key(
            frame,
            x0 + (pad_w - 44.0) / 2.0,
            y0,
            44.0,
            SHOULDER_H,
            pill(999.0),
            keys::MIC,
            "BLOW",
            9.0,
            ui,
        );
    }

    // The face: D-pad left, buttons and Start/Select right, centered on
    // each other.
    let face_y = y0 + SHOULDER_H + ROW_GAP;
    let cluster_h = if ds { DIAMOND } else { 14.0 + FACE_KEY };
    let right_h = cluster_h + 10.0 + PILL_H * 2.0 + 4.0;
    let dpad_h = CELL * 3.0 + SEAM * 2.0;
    let dpad_y = face_y + (right_h - dpad_h) / 2.0;
    let step = CELL + SEAM;
    let (ro, ri) = (7.0, 3.0);
    let corners = |a: [f32; 4]| iced::border::Radius {
        top_left: a[0],
        top_right: a[1],
        bottom_right: a[2],
        bottom_left: a[3],
    };
    let arm = |frame: &mut geometry::Frame<iced_tiny_skia::Renderer>, cx: f32, cy: f32, r: [f32; 4], bit: u32, icon: lucide_icons::Icon| {
        key(
            frame,
            x0 + cx * step,
            dpad_y + cy * step,
            CELL,
            CELL,
            corners(r),
            bit,
            &icon.unicode().to_string(),
            11.0,
            icons,
        );
    };
    arm(frame, 1.0, 0.0, [ro, ro, ri, ri], keys::UP, lucide_icons::Icon::ChevronUp);
    arm(frame, 0.0, 1.0, [ro, ri, ri, ro], keys::LEFT, lucide_icons::Icon::ChevronLeft);
    arm(frame, 2.0, 1.0, [ri, ro, ro, ri], keys::RIGHT, lucide_icons::Icon::ChevronRight);
    arm(frame, 1.0, 2.0, [ri, ri, ro, ro], keys::DOWN, lucide_icons::Icon::ChevronDown);
    // The inert hub.
    key(frame, x0 + step, dpad_y + step, CELL, CELL, 3.0.into(), 0, "", 0.0, ui);

    let right_w = if ds { DIAMOND } else { FACE_KEY * 2.0 + 6.0 };
    let rx = x0 + pad_w - right_w;
    let face = |frame: &mut geometry::Frame<iced_tiny_skia::Renderer>, x: f32, y: f32, bit: u32, label: &str| {
        key(frame, x, y, FACE_KEY, FACE_KEY, pill(999.0), bit, label, 13.0, ui);
    };
    if ds {
        let mid = (DIAMOND - FACE_KEY) / 2.0;
        face(frame, rx + mid, face_y, keys::X, "X");
        face(frame, rx, face_y + mid, keys::Y, "Y");
        face(frame, rx + DIAMOND - FACE_KEY, face_y + mid, keys::A, "A");
        face(frame, rx + mid, face_y + DIAMOND - FACE_KEY, keys::B, "B");
    } else {
        face(frame, rx, face_y + 14.0, keys::B, "B");
        face(frame, rx + FACE_KEY + 6.0, face_y, keys::A, "A");
    }
    let px = rx + (right_w - PILL_W) / 2.0;
    let py = face_y + cluster_h + 10.0;
    key(frame, px, py, PILL_W, PILL_H, pill(999.0), keys::START, "START", 8.0, ui);
    key(frame, px, py + PILL_H + 4.0, PILL_W, PILL_H, pill(999.0), keys::SELECT, "SELECT", 8.0, ui);

    // The nickname, centered under the pad.
    let pad_h = SHOULDER_H + ROW_GAP + right_h;
    text(
        frame,
        nick,
        at(cw / 2.0, y0 + pad_h + CAPTION_GAP + CAPTION * 0.65),
        CAPTION,
        c.muted,
        ui,
    );
}

/// One chip as an RGBA picture at scale `k`.
fn rasterize_chip(joy: u16, ds: bool, nick: &str, c: Colors, k: f32) -> (u32, u32, Vec<u8>) {
    let (cw, ch) = chip_size(ds);
    let (w, h) = ((cw * k).ceil().max(1.0) as u32, (ch * k).ceil().max(1.0) as u32);
    rasterize(w, h, |frame| paint_chip(frame, joy, ds, nick, c, k))
}

/// A `w` × `h` picture of what `paint` draws, premultiplied RGBA.
fn rasterize(w: u32, h: u32, paint: impl FnOnce(&mut geometry::Frame<iced_tiny_skia::Renderer>)) -> (u32, u32, Vec<u8>) {
    let mut renderer = iced_tiny_skia::Renderer::new(crate::ui::style::DEFAULT_FONT, iced::Pixels(16.0));
    {
        use iced::advanced::graphics::geometry::Renderer as _;
        let mut frame = geometry::Frame::new(&renderer, Size::new(w as f32, h as f32));
        paint(&mut frame);
        let geom = frame.into_geometry();
        renderer.draw_geometry(geom);
    }
    let mut pixmap = tiny_skia::Pixmap::new(w, h).expect("input display pixmap");
    let mut mask = tiny_skia::Mask::new(w, h).expect("input display mask");
    let viewport = iced::advanced::graphics::Viewport::with_physical_size(Size::new(w, h), 1.0);
    let full = iced::Rectangle {
        x: 0.0,
        y: 0.0,
        width: w as f32,
        height: h as f32,
    };
    renderer.draw(&mut pixmap.as_mut(), &mut mask, &viewport, &[full], Color::TRANSPARENT);
    // tiny-skia's surface is premultiplied BGRA.
    let mut px = pixmap.data().to_vec();
    for p in px.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    (w, h, px)
}

/// One chip as straight (not premultiplied) RGBA at scale `k`, for
/// showing as an image: the replay viewer draws its pads with the same
/// code as the video.
pub fn chip_rgba(joy: u16, ds: bool, nick: &str, c: Colors, k: f32) -> (u32, u32, Vec<u8>) {
    let (w, h, mut px) = rasterize_chip(joy, ds, nick, c, k);
    for p in px.chunks_exact_mut(4) {
        let a = p[3] as u32;
        if a > 0 && a < 255 {
            for v in &mut p[..3] {
                *v = ((*v as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    (w, h, px)
}

/// Blend a premultiplied RGBA picture onto `frame` with its corner at
/// `(x, y)`, clipped.
fn blend(frame: &mut [u8], fw: u32, fh: u32, (w, h, px): &(u32, u32, Vec<u8>), x: i32, y: i32) {
    for row in 0..*h as i32 {
        let fy = y + row;
        if fy < 0 || fy >= fh as i32 {
            continue;
        }
        for col in 0..*w as i32 {
            let fx = x + col;
            if fx < 0 || fx >= fw as i32 {
                continue;
            }
            let s = ((row * *w as i32 + col) * 4) as usize;
            let a = px[s + 3] as u32;
            if a == 0 {
                continue;
            }
            let d = ((fy as u32 * fw + fx as u32) * 4) as usize;
            for c in 0..3 {
                frame[d + c] = (px[s + c] as u32 + frame[d + c] as u32 * (255 - a) / 255).min(255) as u8;
            }
        }
    }
}

/// A filled, outlined circle onto `frame` (the stylus marker).
fn spot(frame: &mut [u8], fw: u32, fh: u32, (cx, cy): (f32, f32), r: f32, c: Color) {
    let fill = [c.r, c.g, c.b].map(|v| v * 255.0);
    let ring = 2.0f32;
    let (x0, x1) = ((cx - r - 1.0).floor().max(0.0) as u32, ((cx + r + 1.0).ceil().max(0.0) as u32).min(fw));
    let (y0, y1) = ((cy - r - 1.0).floor().max(0.0) as u32, ((cy + r + 1.0).ceil().max(0.0) as u32).min(fh));
    for y in y0..y1 {
        for x in x0..x1 {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let a = if d > r + ring / 2.0 {
                continue;
            } else if d > r - ring / 2.0 {
                1.0
            } else {
                0.35
            };
            let at = ((y * fw + x) * 4) as usize;
            for i in 0..3 {
                frame[at + i] = (fill[i] * a + frame[at + i] as f32 * (1.0 - a)).round() as u8;
            }
        }
    }
}

/// The POV indicator, as the replay viewer's card draws it
/// (`session/view/replay/pov.rs`): two lines, each after an arrow
/// pointing to where that player's screens are; the second line larger
/// (and the first muted) when one console's screens fill the video.
pub struct PovCard {
    pub lines: [(lucide_icons::Icon, String); 2],
    /// The second line larger, the first muted.
    pub big: bool,
}

/// The card's text sizes at 1×: the viewer's body text, and a step up
/// for the larger line.
const POV_TEXT: f32 = 13.0;
/// The gap between a line's arrow and its text, in the text's size.
const POV_ARROW_GAP: f32 = 0.35;

impl PovCard {
    /// The card for a video showing `main`'s screens first (and
    /// `other`'s as `view` says), its lines as the viewer's card words
    /// them.
    pub fn new(lang: &unic_langid::LanguageIdentifier, view: crate::config::OpponentView, main: &str, other: &str) -> Self {
        use crate::config::OpponentView as V;
        use lucide_icons::Icon;
        let (lines, big) = match view {
            V::Off | V::PictureInPicture => (
                [
                    (Icon::ArrowUp, crate::t!(lang, "playback-pov-opponent", name = other)),
                    (Icon::ArrowDown, crate::t!(lang, "playback-pov-current", name = main)),
                ],
                true,
            ),
            V::StackHorizontally => (
                [
                    (Icon::ArrowLeft, crate::t!(lang, "playback-pov-left", name = main)),
                    (Icon::ArrowRight, crate::t!(lang, "playback-pov-right", name = other)),
                ],
                false,
            ),
            V::StackVertically => (
                [
                    (Icon::ArrowUp, crate::t!(lang, "playback-pov-up", name = main)),
                    (Icon::ArrowDown, crate::t!(lang, "playback-pov-down", name = other)),
                ],
                false,
            ),
        };
        Self { lines, big }
    }

    fn sizes(&self) -> [f32; 2] {
        [POV_TEXT, if self.big { POV_TEXT + 3.0 } else { POV_TEXT }]
    }

    /// Its size at 1×, as the viewer measures its card.
    pub fn size(&self) -> (f32, f32) {
        let [small, large] = self.sizes();
        let line_w = |s: &str, size: f32| s.chars().count() as f32 * size * 0.62 + size * (1.0 + POV_ARROW_GAP);
        (
            line_w(&self.lines[0].1, small).max(line_w(&self.lines[1].1, large)) + 28.0,
            small * 1.3 + large * 1.3 + 4.0 + 16.0,
        )
    }

    fn paint(&self, frame: &mut geometry::Frame<iced_tiny_skia::Renderer>, c: Colors, k: f32) {
        let (cw, ch) = self.size();
        let plate = Path::rounded_rectangle(Point::new(0.5 * k, 0.5 * k), Size::new((cw - 1.0) * k, (ch - 1.0) * k), (6.0 * k).into());
        frame.fill(&plate, c.chip);
        frame.stroke(&plate, Stroke::default().with_width(k).with_color(c.chip_border));
        let sizes = self.sizes();
        let mut y = 8.0;
        for (i, (arrow, line)) in self.lines.iter().enumerate() {
            let size = sizes[i];
            let middle = (y + size * 0.65) * k;
            let color = if self.big && i == 0 { c.muted } else { c.text };
            let put = |frame: &mut geometry::Frame<iced_tiny_skia::Renderer>, s: String, x: f32, font: iced::Font, color: Color| {
                frame.fill_text(geometry::Text {
                    content: s,
                    position: Point::new(x * k, middle),
                    color,
                    size: (size * k).into(),
                    font,
                    align_x: iced::advanced::text::Alignment::Left,
                    align_y: iced::alignment::Vertical::Center,
                    ..Default::default()
                });
            };
            put(frame, char::from(*arrow).to_string(), 12.0, iced::Font::with_name("lucide"), c.text);
            put(frame, line.clone(), 12.0 + size * (1.0 + POV_ARROW_GAP), crate::ui::style::DEFAULT_FONT, color);
            y += size * 1.3 + 4.0;
        }
    }
}

/// The POV indicator as an RGBA picture (premultiplied) at scale `k`.
pub fn rasterize_pov(card: &PovCard, c: Colors, k: f32) -> (u32, u32, Vec<u8>) {
    let (cw, ch) = card.size();
    rasterize((cw * k).ceil().max(1.0) as u32, (ch * k).ceil().max(1.0) as u32, |frame| card.paint(frame, c, k))
}

/// One exported player's input display.
pub struct Seat {
    /// Which of the video's players it is (0 = the shown one): whose
    /// screens its stylus marker goes on.
    pub slot: usize,
    /// Recorded keys and touch per input pair, this player's.
    pub inputs: Vec<(u16, Option<(u16, u16)>)>,
    pub nickname: String,
    /// The chip's top-left corner in the video.
    pub at: (f32, f32),
    /// The chip's scale.
    pub scale: f32,
}

/// The input display as the renderer draws it over each frame.
pub struct Overlay {
    pub seats: Vec<Seat>,
    pub ds: bool,
    pub colors: Colors,
    /// Which screen index is the touch screen.
    pub touch_screen: Option<usize>,
    /// Pictures already drawn, by seat and keys.
    pub cache: std::collections::HashMap<(usize, u16), (u32, u32, Vec<u8>)>,
    /// The POV indicator: its top-left corner and its picture
    /// ([`rasterize_pov`]), drawn over every frame.
    pub pov: Option<((f32, f32), (u32, u32, Vec<u8>))>,
}

impl Overlay {
    /// A chip's size in the video, for laying them out.
    pub fn chip_size(ds: bool, scale: f32) -> (f32, f32) {
        let (w, h) = chip_size(ds);
        (w * scale, h * scale)
    }
}

impl crate::replay_render::Overlay for Overlay {
    fn draw(&mut self, tick: u32, frame: &mut [u8], width: u32, height: u32, screens: &[&[Placement]]) {
        // The pair behind the frame at `tick` is index `tick - 1`, as
        // the player reads it.
        let Some(i) = tick.checked_sub(1) else { return };
        for seat in &self.seats {
            let slot = seat.slot;
            let (joy, touch) = seat.inputs.get(i as usize).copied().unwrap_or((0, None));
            // The stylus, through the touch screen's placement.
            if let (Some((tx, ty)), Some(screen)) = (touch, self.touch_screen) {
                let placements = screens.get(slot).copied().unwrap_or(&[]);
                if let Some(Placement { transform: m, .. }) = placements.iter().find(|p| p.screen == screen) {
                    let (x, y) = (tx as f32 + 0.5, ty as f32 + 0.5);
                    let at = (x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5]);
                    let k = m[0].hypot(m[1]);
                    spot(frame, width, height, at, (size::TOUCH_R * k).max(4.0), self.colors.accent);
                }
            }
            let picture = self
                .cache
                .entry((slot, joy))
                .or_insert_with(|| rasterize_chip(joy, self.ds, &seat.nickname, self.colors, seat.scale));
            blend(frame, width, height, picture, seat.at.0.round() as i32, seat.at.1.round() as i32);
        }
        if let Some((at, picture)) = &self.pov {
            blend(frame, width, height, picture, at.0.round() as i32, at.1.round() as i32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chip comes out at its measured size, with something drawn in
    /// it. `INPUT_CHIP_PNG=path` also writes it out for a look.
    #[test]
    fn a_chip_rasterizes_at_its_size() {
        // The app registers its fonts at startup; a test has to.
        {
            let mut fonts = iced::advanced::graphics::text::font_system().write().unwrap();
            fonts.load_font(std::borrow::Cow::Borrowed(lucide_icons::LUCIDE_FONT_BYTES));
        }
        let colors = Colors::of(&iced::Theme::Dark);
        let joy = (keys::A | keys::LEFT | keys::L) as u16;
        let (w, h, px) = rasterize_chip(joy, true, "Player", colors, 2.0);
        let (cw, ch) = chip_size(true);
        assert_eq!((w, h), ((cw * 2.0).ceil() as u32, (ch * 2.0).ceil() as u32));
        assert!(px.chunks_exact(4).any(|p| p[3] > 0));
        if let Ok(path) = std::env::var("INPUT_CHIP_PNG") {
            // Premultiplied over black, which is how it lands on a video.
            let img = image::RgbaImage::from_fn(w, h, |x, y| {
                let i = ((y * w + x) * 4) as usize;
                image::Rgba([px[i], px[i + 1], px[i + 2], 255])
            });
            img.save(path).unwrap();
        }
    }
}
