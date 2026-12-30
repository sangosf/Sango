//! The star of a favorite Mod or Patch.

use iced::widget::canvas::{self, Frame, LineJoin, Path, Stroke};
use iced::{mouse, Color, Element, Length, Point, Rectangle, Renderer, Theme};

/// Hardcoded (not from the theme palette) so it reads as "this is a
/// favorite" on both light and dark themes, whatever the accent.
const GOLD: Color = Color::from_rgb(1.0, 0.78, 0.0);

/// Around the gold, so the star also shows on a selected row, whose fill
/// is as yellow as the star with the default accent.
const OUTLINE: Color = Color::from_rgb(0.1, 0.08, 0.0);

struct Star {
    filled: bool,
}

/// A star `size` across: gold with a dark outline, or, not `filled`, only
/// its lines in the theme's text color.
pub fn favorite_star<'a, M: 'a>(size: f32, filled: bool) -> Element<'a, M> {
    canvas::Canvas::new(Star { filled })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

impl<M> canvas::Program<M> for Star {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let size = bounds.width.min(bounds.height);
        let line = (size / 14.0).max(1.0);
        // The lines stay inside the canvas, which cuts what leaves it. A
        // star reaches less far down than up: shifted to sit centered.
        let outer = size / 2.0 - line;
        let center = Point::new(bounds.width / 2.0, bounds.height / 2.0 + outer * 0.05);
        let star = Path::new(|p| {
            for i in 0..10 {
                let radius = if i % 2 == 0 { outer } else { outer * 0.45 };
                let (sin, cos) = (std::f32::consts::PI * i as f32 / 5.0).sin_cos();
                let at = Point::new(center.x + radius * sin, center.y - radius * cos);
                if i == 0 {
                    p.move_to(at);
                } else {
                    p.line_to(at);
                }
            }
            p.close();
        });
        let stroke = |width, color| {
            Stroke::default()
                .with_width(width)
                .with_color(color)
                .with_line_join(LineJoin::Round)
        };
        if self.filled {
            // The fill covers the inner half of the line.
            frame.stroke(&star, stroke(line * 2.0, OUTLINE));
            frame.fill(&star, GOLD);
        } else {
            frame.stroke(&star, stroke(line, theme.extended_palette().background.weak.text));
        }
        vec![frame.into_geometry()]
    }
}
