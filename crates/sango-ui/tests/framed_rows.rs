//! A framed list's hovered or picked row shows its outline whole.
//!
//! A `.round_clip()` pane keeps its rounded corners and its border line
//! clear of its contents, and a row spanning the pane has its own
//! outline's sides under that line. From 0.9.8-33-dev to 0.9.8-93-dev they
//! were cut off, so a hovered card in the Folder screen showed two lines
//! instead of a box. The drawing tests draw the app's own pane and rows
//! without a window, at every UI scale, on the GPU (if there is one) and
//! with the software renderer that takes over when no driver works. They
//! also keep what else that cut changed: a card's color stripe as wide as
//! it is, and a hovered row's glow shining out past the frame.

use iced::advanced::graphics::layer::Rounding;
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::advanced::{clipboard, layout, mouse, renderer, Layout, Shell};
use iced::widget::{button, column, container, image, row, scrollable, Space};
use iced::{Background, Border, Color, Element, Event, Fill, Pixels, Point, Rectangle, Shadow, Size, Theme, Vector};
use sango_ui::widgets;

const FRAME: Rounding = Rounding {
    bounds: Rectangle {
        x: 11.0,
        y: 21.0,
        width: 98.0,
        height: 198.0,
    },
    radii: [3.0; 4],
    line: 1.0,
    pixel: 1.0,
};

/// A cut that is not a frame's.
const VIEW: Rounding = Rounding {
    line: 0.0,
    pixel: 0.0,
    ..FRAME
};

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rectangle {
    Rectangle { x, y, width, height }
}

#[test]
fn a_row_under_the_frames_line_is_drawn_inside_it() {
    // A row in the middle: only its sides move, its corners stay square.
    let row = FRAME.fit(rect(10.0, 60.0, 100.0, 30.0), [0.0; 4]);
    assert_eq!(row, (rect(11.0, 60.0, 98.0, 30.0), [0.0; 4]));
    // The last row takes the frame's bottom corners.
    let last = FRAME.fit(rect(10.0, 190.0, 100.0, 30.0), [0.0; 4]);
    assert_eq!(last, (rect(11.0, 190.0, 98.0, 29.0), [0.0, 0.0, 3.0, 3.0]));
    // The first row of a frame without a header takes its top ones.
    let first = FRAME.fit(rect(10.0, 20.0, 100.0, 30.0), [0.0; 4]);
    assert_eq!(first, (rect(11.0, 21.0, 98.0, 29.0), [3.0, 3.0, 0.0, 0.0]));
}

#[test]
fn other_boxes_stay_where_they_are() {
    // Clear of the frame's line, as a button in a row is.
    let inside = (rect(30.0, 60.0, 20.0, 20.0), [10.0; 4]);
    assert_eq!(FRAME.fit(inside.0, inside.1), inside);
    // Scrolled half out of the frame: cut there, not squeezed into it.
    let half_out = FRAME.fit(rect(10.0, 205.0, 100.0, 30.0), [0.0; 4]);
    assert_eq!(half_out, (rect(11.0, 205.0, 98.0, 30.0), [0.0; 4]));
    // A pixel above the frame's edge: not in its corners yet.
    let above = FRAME.fit(rect(10.0, 188.0, 100.0, 30.0), [0.0; 4]);
    assert_eq!(above, (rect(11.0, 188.0, 98.0, 30.0), [0.0; 4]));
    // A scroll area's view has no line to keep clear of.
    let row = (rect(10.5, 60.0, 99.0, 30.0), [0.0; 4]);
    assert_eq!(VIEW.fit(row.0, row.1), row);
}

#[test]
fn a_color_stripe_down_the_frames_side_keeps_its_width() {
    let left = FRAME.fit(rect(10.0, 60.0, 6.0, 30.0), [0.0; 4]);
    assert_eq!(left, (rect(11.0, 60.0, 6.0, 30.0), [0.0; 4]));
    let right = FRAME.fit(rect(104.0, 60.0, 6.0, 30.0), [0.0; 4]);
    assert_eq!(right, (rect(103.0, 60.0, 6.0, 30.0), [0.0; 4]));
}

#[test]
fn a_glow_ends_at_the_frame_only_where_the_list_scrolls() {
    let frame = rect(10.0, 20.0, 100.0, 200.0);
    // The frame's own contents, drawn in the window or page it is in.
    assert!(FRAME.glow(rect(0.0, 0.0, 300.0, 300.0)) > 100.0);
    // A scroll area across the frame, under its header.
    assert_eq!(FRAME.glow(frame), 1.0);
    assert_eq!(FRAME.glow(rect(10.0, 50.0, 100.0, 170.0)), 1.0);
    // Nothing shows outside a scroll area's own view.
    assert_eq!(VIEW.glow(rect(0.0, 0.0, 300.0, 300.0)), 0.0);
}

const WINDOW: Size = Size::new(240.0, 160.0);
const PANE: Rectangle = Rectangle {
    x: 20.0,
    y: 12.0,
    width: 200.0,
    height: 130.0,
};
const HEADER: f32 = 30.0;
const ROW: f32 = 28.0;
const RED: Color = Color::from_rgb(1.0, 0.0, 0.0);
const GREEN: Color = Color::from_rgb(0.0, 1.0, 0.0);
const BLUE: Color = Color::from_rgb(0.0, 0.0, 1.0);
/// The width of a card's color stripe.
const STRIPE: f32 = 6.0;
/// Every UI scale the settings offer, and two on a display at 150%.
const SCALES: [f32; 8] = [0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 3.0];

/// The app's own row look ([`widgets::list_item`]), black, its outline in
/// red so it can be told from the frame's, and its glow (only with `glow`)
/// in green.
fn row_look(picked: bool, i: usize, glow: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    let look = widgets::list_item(picked, i);
    let black = Color::BLACK;
    move |theme, status| {
        let real = look(theme, status);
        let shown = |on: bool, color| if on { color } else { Color::TRANSPARENT };
        button::Style {
            // A picked row's plate is a gradient, which has its own shader.
            background: Some(match real.background {
                Some(Background::Gradient(_)) => {
                    let plate = iced::gradient::Linear::new(0.0)
                        .add_stop(0.0, black)
                        .add_stop(1.0, black);
                    Background::Gradient(plate.into())
                }
                _ => black.into(),
            }),
            border: Border {
                color: shown(real.border.width > 0.0, RED),
                ..real.border
            },
            shadow: Shadow {
                color: if glow && real.shadow.color.a > 0.0 {
                    GREEN
                } else {
                    Color {
                        a: 0.0,
                        ..real.shadow.color
                    }
                },
                ..real.shadow
            },
            ..real
        }
    }
}

/// What the rows of [`framed_list`] are.
#[derive(Default, Clone, Copy)]
struct Rows {
    count: usize,
    header: bool,
    picked: Option<usize>,
    glow: bool,
    stripe: bool,
}

/// A list in a pane as the app builds one: a header (or none) over
/// scrolling rows, a white picture in each, after its card's color stripe
/// (or none). Only its scrollbar is left out, which floats over the rows'
/// right ends.
fn framed_list<'a>(rows: Rows) -> Element<'a, ()> {
    // Of many pixels: the software renderer places a picture on a grid of
    // its own ones.
    let white = image::Handle::from_rgba(64, 160, vec![255u8; 64 * 160 * 4]);
    let list = column((0..rows.count).map(|i| {
        let art = image(white.clone())
            .width(8)
            .height(ROW - 8.0)
            .content_fit(iced::ContentFit::Fill);
        let stripe = container(Space::new())
            .width(STRIPE)
            .height(ROW)
            .style(move |_| container::background(if rows.stripe { BLUE } else { Color::TRANSPARENT }));
        button(row![
            stripe,
            container(art).padding(iced::padding::vertical(4).left(12.0 - STRIPE))
        ])
        .padding(0)
        .width(Fill)
        .style(row_look(rows.picked == Some(i), i, rows.glow))
        .on_press(())
        .into()
    }))
    .spacing(widgets::row_gap());
    container(column![
        Space::new().height(if rows.header { HEADER } else { 0.0 }),
        scrollable(widgets::scroll_snap(list))
            .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::hidden()))
            .width(Fill)
            .height(Fill),
    ])
    .width(Fill)
    .height(Fill)
    .style(widgets::pane)
    .round_clip()
    .into()
}

struct Shot {
    size: Size<u32>,
    scale: f32,
    rgba: Vec<u8>,
}

impl Shot {
    fn color(&self, x: u32, y: u32) -> [u8; 3] {
        let at = ((y * self.size.width + x) * 4) as usize;
        [self.rgba[at], self.rgba[at + 1], self.rgba[at + 2]]
    }

    /// The screen pixel an edge at `v` is drawn at.
    fn pixel(&self, v: f32) -> u32 {
        (v * self.scale + 0.001).round() as u32
    }

    /// Whether red encloses the middle of `row` all around: paint poured
    /// in there doesn't leave the row.
    fn boxed(&self, row: Rectangle) -> bool {
        let left = self.pixel(row.x).saturating_sub(1);
        let top = self.pixel(row.y).saturating_sub(1);
        let (right, bottom) = (self.pixel(row.x + row.width) + 1, self.pixel(row.y + row.height) + 1);
        let mut seen = vec![false; self.rgba.len() / 4];
        let mut pour = vec![(self.pixel(row.center_x()), self.pixel(row.center_y()))];
        while let Some((x, y)) = pour.pop() {
            // At least four tenths of the line in the pixel.
            let [r, g, _] = self.color(x, y);
            if (r >= 100 && g < 60) || std::mem::replace(&mut seen[(y * self.size.width + x) as usize], true) {
                continue;
            }
            if x <= left || y <= top || x >= right || y >= bottom {
                return false;
            }
            pour.extend([(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]);
        }
        true
    }
}

/// Whether two colors look the same.
fn alike(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(&a, b)| a.abs_diff(b) <= 12)
}

thread_local! {
    /// How far [`draw`] slides the pane to where it is wanted, as a page
    /// that is moving in does.
    static SLID: std::cell::Cell<Vector> = const { std::cell::Cell::new(Vector::ZERO) };
}

/// The list drawn in `pane` with the pointer at `pointer`, scrolled down
/// by `scroll` first.
fn draw(gpu: &mut iced::Renderer, mut list: Element<'_, ()>, pane: Rectangle, pointer: Point, scroll: f32) -> Shot {
    let slid = SLID.get();
    let (pane, pointer) = (pane - slid, pointer - slid);
    let theme = Theme::Dark;
    let scale = widgets::pixel_scale();
    let mut tree = Tree::new(&list);
    let node = list
        .as_widget_mut()
        .layout(&mut tree, gpu, &layout::Limits::new(Size::ZERO, pane.size()))
        .move_to(pane.position());
    let window = Rectangle::with_size(WINDOW);
    let cursor = mouse::Cursor::Available(pointer);
    let delta = mouse::ScrollDelta::Pixels { x: 0.0, y: -scroll };
    let events = [
        Event::Mouse(mouse::Event::WheelScrolled { delta }),
        // A button takes its hovered look as the window is redrawn.
        Event::Window(iced::window::Event::RedrawRequested(std::time::Instant::now())),
    ];
    let mut messages = Vec::new();
    for event in &events {
        list.as_widget_mut().update(
            &mut tree,
            event,
            Layout::new(&node),
            cursor,
            gpu,
            &mut clipboard::Null,
            &mut Shell::new(&mut messages),
            &window,
        );
    }
    let size = Size::new((WINDOW.width * scale) as u32, (WINDOW.height * scale) as u32);
    renderer::Renderer::reset(gpu, window);
    let style = renderer::Style {
        text_color: Color::WHITE,
    };
    renderer::Renderer::with_translation(gpu, slid, |gpu| {
        list.as_widget()
            .draw(&tree, gpu, &theme, &style, Layout::new(&node), cursor, &window);
    });
    let rgba = gpu.screenshot(size, scale, theme.palette().background);
    Shot { size, scale, rgba }
}

/// Whether this is the renderer that draws without a GPU.
fn software(renderer: &iced::Renderer) -> bool {
    renderer.name() == "tiny-skia"
}

/// Runs `check` with both renderers at every UI scale, with the pane on
/// whole screen pixels and between them, resting and slid, and fails with
/// what it found.
fn at_every_scale(check: impl Fn(&mut iced::Renderer, Rectangle, &mut dyn FnMut(String))) {
    // The UI scale is one for the whole process, so one test at a time.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut found = Vec::new();
    for backend in ["wgpu", "tiny-skia"] {
        let new = <iced::Renderer as Headless>::new(iced::Font::DEFAULT, Pixels(16.0), Some(backend));
        let Some(mut renderer) = iced::futures::executor::block_on(new) else {
            eprintln!("no GPU adapter: only the software renderer is tested");
            continue;
        };
        for scale in SCALES {
            widgets::set_ui_scale(scale);
            // Slid by a page's last hundredths of a pixel, and halfway in.
            let places = [
                (0.0, 0.0),
                (0.5, 0.0),
                (0.42, -0.08),
                (0.7, 3.3),
                (0.3, 0.0),
                (0.75, 0.0),
            ];
            // The slower one only has to follow the same numbers.
            let places = &places[..if software(&renderer) { 3 } else { places.len() }];
            for &(shift, slid) in places {
                SLID.set(Vector::new(slid, slid));
                let pane = Rectangle {
                    x: PANE.x + shift,
                    y: PANE.y + shift,
                    ..PANE
                };
                check(&mut renderer, pane, &mut |what| {
                    found.push(format!("{backend}, {scale}x, pane at +{shift}, slid {slid}: {what}"))
                });
            }
        }
    }
    assert!(found.is_empty(), "{} wrong:\n{}", found.len(), found.join("\n"));
}

#[test]
fn a_framed_rows_outline_is_a_whole_box() {
    at_every_scale(|gpu, pane, wrong| {
        let step = ROW + widgets::row_gap();
        for header in [true, false] {
            let top = pane.y + if header { HEADER } else { 0.0 };
            for (row, picked) in [0, 1, 2].into_iter().flat_map(|row| [(row, None), (row, Some(row))]) {
                let bounds = rect(pane.x, top + row as f32 * step, pane.width, ROW);
                let rows = Rows {
                    count: 3,
                    header,
                    picked,
                    ..Rows::default()
                };
                if !draw(gpu, framed_list(rows), pane, bounds.center(), 0.0).boxed(bounds) {
                    wrong(format!(
                        "row {row} is open, header {header}, picked {}",
                        picked.is_some()
                    ));
                }
            }
            // The last row of lists too long for the pane, at their bottom:
            // how far it is from the frame's edge varies with their length.
            let last = rect(pane.x, pane.y + pane.height - ROW, pane.width, ROW);
            for (count, glow, picked) in
                (9..=14).flat_map(|n| [(n, false, None), (n, true, None), (n, false, Some(n - 1))])
            {
                // The software renderer never cuts a glow.
                if glow && software(gpu) {
                    continue;
                }
                let rows = Rows {
                    count,
                    header,
                    glow,
                    picked,
                    ..Rows::default()
                };
                let shot = draw(gpu, framed_list(rows), pane, last.center(), 9999.0);
                // Its glow would mix into its outline's red.
                if !glow && !shot.boxed(last) {
                    wrong(format!("the last of {count} rows is open, header {header}"));
                }
                // Neither it nor its glow covers the frame's corner.
                let corner = shot.color(shot.pixel(pane.x), shot.pixel(pane.y + pane.height) - 1);
                if !alike(corner, shot.color(0, 0)) {
                    wrong(format!(
                        "the last of {count} rows covers the frame's corner, header {header}: {corner:?}"
                    ));
                }
            }
        }
    });
}

#[test]
fn a_row_half_out_of_the_frame_leaves_its_line_clear() {
    at_every_scale(|gpu, pane, wrong| {
        // Rows of 28 and a gap in 130: the fifth is cut by the bottom edge.
        let rows = Rows {
            count: 12,
            ..Rows::default()
        };
        let shot = draw(gpu, framed_list(rows), pane, Point::new(1.0, 1.0), 0.0);
        let art = pane.x + 16.0;
        let line = shot.pixel(pane.y + pane.height) - 1;
        let white = |y: u32| shot.color(shot.pixel(art), y)[0] > 200;
        if !white(line - 3 * shot.scale.ceil() as u32) {
            wrong("the fifth row's picture is not at the frame's bottom".into());
        }
        if white(line) {
            wrong("its picture runs over the frame's line".into());
        }
    });
}

#[test]
fn a_framed_rows_color_stripe_is_as_wide_as_elsewhere() {
    at_every_scale(|gpu, pane, wrong| {
        let rows = Rows {
            count: 3,
            stripe: true,
            ..Rows::default()
        };
        let shot = draw(gpu, framed_list(rows), pane, Point::new(1.0, 1.0), 0.0);
        let y = shot.pixel(pane.y + 1.5 * ROW + widgets::row_gap());
        // In screen pixels, one half covered counting half; it is drawn
        // on whole ones.
        let inside = shot.pixel(pane.x) + shot.pixel(1.0);
        let wide: f32 = (inside..shot.pixel(pane.x + 12.0))
            .map(|x| shot.color(x, y))
            .filter(|&[r, g, b]| b > 60 && r.max(g) < 60)
            .map(|[_, _, b]| b as f32 / 255.0)
            .sum();
        if (wide - STRIPE * shot.scale).abs() > 0.6 {
            wrong(format!("the stripe is {wide} px wide, not {}", STRIPE * shot.scale));
        }
    });
}

#[test]
fn a_hovered_rows_glow_passes_the_frame_unless_the_list_scrolls() {
    at_every_scale(|gpu, pane, wrong| {
        if software(gpu) {
            return;
        }
        for (count, scrolls) in [(3, false), (12, true)] {
            let row = rect(pane.x, pane.y + ROW + widgets::row_gap(), pane.width, ROW);
            let rows = Rows {
                count,
                glow: true,
                ..Rows::default()
            };
            let shot = draw(gpu, framed_list(rows), pane, row.center(), 0.0);
            let (y, backdrop) = (shot.pixel(row.center_y()), shot.color(0, 0));
            let (left, right) = (shot.pixel(pane.x), shot.pixel(pane.x + pane.width));
            for (side, out, line) in [("left", left - 2, left), ("right", right + 1, right - 1)] {
                let lit = !alike(shot.color(out, y), backdrop);
                if lit == scrolls {
                    wrong(format!("{side} of the frame, {count} rows: lit {lit}"));
                }
                // The frame's line is lit in both.
                if shot.color(line, y)[1] < 100 {
                    wrong(format!(
                        "the frame's {side} line, {count} rows: {:?}",
                        shot.color(line, y)
                    ));
                }
            }
        }
    });
}
