//! The red team bars from the Brothers on Mega Man's team to his card,
//! drawn under the Brother screen's cards.

use iced::{Element, Length};
use sango_gamesupport_common_ui::editor::view::Action;
use sango_gamesupport_common_ui::widgets;

use super::cards::{card_height, CARD_RADIUS, CARD_WIDTH};

/// The room between the Brother screen's columns, which the team bars
/// cross.
pub(super) const SCREEN_GAP: f32 = 24.0;
/// How thick a team bar is, its dark edges included.
const TEAM_BAR_WIDTH: f32 = 20.0;
/// How far past Mega Man's card's side a higher or lower bar turns.
const TEAM_BAR_KNEE: f32 = 4.0;
/// The team bars' colors, the game's Brother screen's: the red and its
/// dark edge (two screen pixels).
pub(super) const TEAM_BAR_RED: iced::Color = iced::Color::from_rgb8(0xcb, 0x00, 0x00);
const TEAM_BAR_EDGE: iced::Color = iced::Color::from_rgb8(0x79, 0x18, 0x28);

/// The Brother screen's three columns (`screen`: Brothers 1-3, Mega Man,
/// Brothers 4-6) with a red bar from each card in `linked` (slots 1-6) to
/// Mega Man's, after the game's Brother screen: a card level with his
/// goes straight across; a higher or lower one goes straight out to just
/// past his card's side, then at 45 degrees into its top or bottom edge.
/// Drawn under the cards.
pub(super) fn team_lines<'a>(columns: impl Into<Element<'a, Action>>, linked: [bool; 6]) -> Element<'a, Action> {
    Element::new(TeamLines { content: columns.into(), linked })
}

struct TeamLines<'a> {
    content: Element<'a, Action>,
    linked: [bool; 6],
}

/// The bounds of the first card (a node of a card's size) in `layout`,
/// looking from the outside in: a card with its copy and paste buttons
/// (or Mega Man's, with the room above and below it) is bigger, the card
/// itself is next.
fn card_bounds(layout: iced::advanced::Layout<'_>) -> Option<iced::Rectangle> {
    let b = layout.bounds();
    if (b.width - CARD_WIDTH).abs() < 0.5 && (b.height - card_height()).abs() < 0.5 {
        return Some(b);
    }
    layout.children().find_map(card_bounds)
}

impl TeamLines<'_> {
    /// Draw the bars for the cards' layout (`row`, the content's).
    fn draw_lines(&self, renderer: &mut iced::Renderer, row: iced::advanced::Layout<'_>) {
        let area = row.bounds();
        let columns: Vec<_> = row.children().collect();
        let [left, middle, right] = columns[..] else {
            return;
        };
        let Some(mega_man) = card_bounds(middle) else {
            return;
        };
        let scale = widgets::pixel_scale();
        // Card edges on whole screen pixels, so the cut bars meet them
        // without a blended pixel.
        let snap = |v: f32| (v * scale).round() / scale;
        // Each bar's middle line, in the frame's coordinates, and the
        // lines it is cut at (`a x + b y <= c` kept): the cards' edges.
        let mut bars: Vec<(Vec<iced::Point>, Vec<(f32, f32, f32)>)> = vec![];
        for (column, first, left_side) in [(left, 0, true), (right, 3, false)] {
            let toward = if left_side { 1.0 } else { -1.0 };
            let into = if left_side { mega_man.x } else { mega_man.x + mega_man.width };
            for (i, card) in column.children().filter_map(card_bounds).enumerate() {
                if !self.linked.get(first + i).copied().unwrap_or(false) {
                    continue;
                }
                let out = snap(if left_side { card.x + card.width } else { card.x });
                let into = snap(into);
                let (top, bottom) = (snap(mega_man.y), snap(mega_man.y + mega_man.height));
                // A card wholly above Mega Man's sends its bar from its
                // bottom edge, one wholly below from its top edge (the
                // bar where that corner's rounding ends), so the bars stay
                // short; a
                // card level with his, from its middle.
                let half = TEAM_BAR_WIDTH / 2.0;
                let y = if card.center_y() < top {
                    card.y + card.height - CARD_RADIUS - half
                } else if card.center_y() > bottom {
                    card.y + CARD_RADIUS + half
                } else {
                    card.center_y()
                };
                // Both ends run on past the cards' edges and are cut there,
                // so nothing of the bars is under a card (its faint border
                // and rounded corners would show it).
                let tuck = TEAM_BAR_WIDTH;
                let (ox, oy) = (area.x, area.y);
                let mut cuts = vec![(-toward, 0.0, -toward * (out - ox))];
                let points: Vec<(f32, f32)> = if y < top + TEAM_BAR_WIDTH || y > bottom - TEAM_BAR_WIDTH {
                    // A card higher or lower than Mega Man's: straight out
                    // to just past his card's side, then at 45 degrees
                    // over the space above or below his card into its top
                    // or bottom edge.
                    let (edge, down) = if y < top { (top, 1.0) } else { (bottom, -1.0) };
                    let knee = into + toward * TEAM_BAR_KNEE;
                    let enter = knee + toward * (edge - y).abs();
                    cuts.push((0.0, down, down * (edge - oy)));
                    vec![(out - toward * tuck, y), (knee, y), (enter, edge), (enter + toward * tuck, edge + down * tuck)]
                } else {
                    // Level with his card: straight across.
                    cuts.push((toward, 0.0, toward * (into - ox)));
                    vec![(out - toward * tuck, y), (into + toward * tuck, y)]
                };
                let line = points.iter().map(|&(x, y)| iced::Point::new(x - ox, y - oy)).collect();
                bars.push((line, cuts));
            }
        }
        fill_bars(renderer, area, &bars);
    }
}

/// A team bar: its middle line and the lines it is cut at (`a x + b y <=
/// c` kept), in its area's coordinates.
type Bar = (Vec<iced::Point>, Vec<(f32, f32, f32)>);

/// Draw `bars` over `area`: their dark edges, then the red over them.
fn fill_bars(renderer: &mut iced::Renderer, area: iced::Rectangle, bars: &[Bar]) {
    use iced::advanced::graphics::geometry::Renderer as _;
    use iced::advanced::Renderer as _;
    use iced::widget::canvas::{Frame, Path};
    if bars.is_empty() {
        return;
    }
    let mut frame = Frame::new(renderer, area.size());
    let edge = 2.0 / widgets::pixel_scale();
    {
        // A bar `width` wide around its line, cut at the cards' edges.
        let shape = |(line, cuts): &Bar, width: f32| {
            let mut polygon = thick_line(line, width / 2.0);
            for &cut in cuts {
                polygon = cut_polygon(&polygon, cut);
            }
            Path::new(|b| {
                if let Some((&first, rest)) = polygon.split_first() {
                    b.move_to(first);
                    for &p in rest {
                        b.line_to(p);
                    }
                    b.close();
                }
            })
        };
        // The dark edges, then the red over them.
        for bar in bars {
            frame.fill(&shape(bar, TEAM_BAR_WIDTH), TEAM_BAR_EDGE);
        }
        for bar in bars {
            frame.fill(&shape(bar, TEAM_BAR_WIDTH - 2.0 * edge), TEAM_BAR_RED);
        }
        let geometry = frame.into_geometry();
        renderer.with_translation(iced::Vector::new(area.x, area.y), |renderer| {
            renderer.draw_geometry(geometry);
        });
    }
}

/// The outline of a line through `points`, `half` to each side, with
/// square ends and mitred bends: down one side, back up the other.
fn thick_line(points: &[iced::Point], half: f32) -> Vec<iced::Point> {
    let normal = |a: iced::Point, b: iced::Point| {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
        (-dy / len, dx / len)
    };
    let n = points.len();
    let offsets: Vec<(f32, f32)> = (0..n)
        .map(|i| {
            let before = (i > 0).then(|| normal(points[i - 1], points[i]));
            let after = (i + 1 < n).then(|| normal(points[i], points[i + 1]));
            match (before, after) {
                (Some(a), Some(b)) => {
                    // The miter: along the two normals' mean, long enough
                    // to stay `half` from both sides.
                    let (mx, my) = (a.0 + b.0, a.1 + b.1);
                    let len = (mx * mx + my * my).sqrt().max(1e-6);
                    let (mx, my) = (mx / len, my / len);
                    let k = half / (mx * a.0 + my * a.1).max(0.1);
                    (mx * k, my * k)
                }
                (Some(a), None) | (None, Some(a)) => (a.0 * half, a.1 * half),
                (None, None) => (0.0, 0.0),
            }
        })
        .collect();
    let side = |sign: f32| {
        points
            .iter()
            .zip(&offsets)
            .map(move |(p, o)| iced::Point::new(p.x + sign * o.0, p.y + sign * o.1))
    };
    side(1.0).chain(side(-1.0).rev()).collect()
}

/// `polygon` with what lies past a line cut off: kept is where
/// `a x + b y <= c` (Sutherland-Hodgman, one edge).
fn cut_polygon(polygon: &[iced::Point], (a, b, c): (f32, f32, f32)) -> Vec<iced::Point> {
    let inside = |p: iced::Point| a * p.x + b * p.y <= c;
    let cross = |p: iced::Point, q: iced::Point| {
        let (fp, fq) = (a * p.x + b * p.y - c, a * q.x + b * q.y - c);
        let t = fp / (fp - fq);
        iced::Point::new(p.x + t * (q.x - p.x), p.y + t * (q.y - p.y))
    };
    let mut out = vec![];
    for (i, &p) in polygon.iter().enumerate() {
        let q = polygon[(i + 1) % polygon.len()];
        match (inside(p), inside(q)) {
            (true, true) => out.push(q),
            (true, false) => out.push(cross(p, q)),
            (false, true) => {
                out.push(cross(p, q));
                out.push(q);
            }
            (false, false) => {}
        }
    }
    out
}

impl iced::advanced::Widget<Action, iced::Theme, iced::Renderer> for TeamLines<'_> {
    fn children(&self) -> Vec<iced::advanced::widget::Tree> {
        vec![iced::advanced::widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut iced::advanced::widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> iced::Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> iced::Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        iced::advanced::layout::Node::with_children(child.size(), vec![child])
    }

    fn draw(
        &self,
        tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        let Some(row) = layout.children().next() else {
            return;
        };
        self.draw_lines(renderer, row);
        // The cards in a layer of their own over the bars: in one layer
        // iced draws meshes (the bars) over quads (the cards' plates).
        use iced::advanced::Renderer as _;
        renderer.with_layer(*viewport, |renderer| {
            self.content
                .as_widget()
                .draw(&tree.children[0], renderer, theme, style, row, cursor, viewport);
        });
    }

    fn operate(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        if let Some(row) = layout.children().next() {
            self.content.as_widget_mut().operate(&mut tree.children[0], row, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        event: &iced::Event,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Action>,
        viewport: &iced::Rectangle,
    ) {
        if let Some(row) = layout.children().next() {
            self.content
                .as_widget_mut()
                .update(&mut tree.children[0], event, row, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
        renderer: &iced::Renderer,
    ) -> iced::mouse::Interaction {
        layout.children().next().map_or(iced::mouse::Interaction::None, |row| {
            self.content
                .as_widget()
                .mouse_interaction(&tree.children[0], row, cursor, viewport, renderer)
        })
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &iced::Rectangle,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Action, iced::Theme, iced::Renderer>> {
        let row = layout.children().next()?;
        self.content
            .as_widget_mut()
            .overlay(&mut tree.children[0], row, renderer, viewport, translation)
    }
}
