//! Grayed-out rows: the translucent washes over a switched-off or
//! unavailable row, with a hole for the picture that says it is off.

use super::super::*;

/// A whole row grayed out, as a switched-off card is: a translucent wash
/// of the pane's color over it from edge to edge, stripe and buttons too,
/// as the White Cards tab washes out a set row (owner, 2026-12-14).
pub(super) fn washed_out<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    wash(content, crate::widgets::plate_color)
}

/// `content` under a wash of the theme's background color: a library
/// row that would break a rule, a switched-off [`icon_strip`](super::icon_strip) card.
pub(super) fn background_washed<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    wash(content, |theme| theme.palette().background)
}

/// `content` under a translucent (0.6) layer of `base`'s color from edge
/// to edge.
fn wash<'a, M: 'a>(content: Element<'a, M>, base: fn(&iced::Theme) -> iced::Color) -> Element<'a, M> {
    stack![
        content,
        container(Space::new())
            .width(Fill)
            .height(Fill)
            .style(move |theme: &iced::Theme| container::Style {
                background: Some(iced::Background::Color(iced::Color { a: 0.6, ..base(theme) })),
                ..Default::default()
            }),
    ]
    .into()
}

/// Where an [`unwashed`] picture was drawn, for the [`washed_out_except`]
/// around it to leave out of its wash.
pub(super) type Hole = std::rc::Rc<std::cell::Cell<Option<iced::Rectangle>>>;

/// [`washed_out`], but for the picture [`unwashed`] marks with `hole`:
/// the game picture that says the row is off (the EQUIPD label's blue
/// frame) keeps its own colors (owner, 2026-12-16).
pub(super) fn washed_out_except<'a, M: 'a>(content: Element<'a, M>, hole: Hole) -> Element<'a, M> {
    Element::new(Washed { content, hole })
}

/// `content`, its bounds kept in `hole` each time it is drawn.
pub(super) fn unwashed<'a, M: 'a>(content: Element<'a, M>, hole: Hole) -> Element<'a, M> {
    Element::new(Marked { content, hole })
}

struct Washed<'a, M> {
    content: Element<'a, M>,
    hole: Hole,
}

struct Marked<'a, M> {
    content: Element<'a, M>,
    hole: Hole,
}

macro_rules! delegate_widget {
    ($content:ident) => {
        fn children(&self) -> Vec<iced::advanced::widget::Tree> {
            vec![iced::advanced::widget::Tree::new(&self.$content)]
        }

        fn diff(&self, tree: &mut iced::advanced::widget::Tree) {
            tree.diff_children(std::slice::from_ref(&self.$content));
        }

        fn size(&self) -> iced::Size<Length> {
            self.$content.as_widget().size()
        }

        fn size_hint(&self) -> iced::Size<Length> {
            self.$content.as_widget().size_hint()
        }

        fn layout(
            &mut self,
            tree: &mut iced::advanced::widget::Tree,
            renderer: &iced::Renderer,
            limits: &iced::advanced::layout::Limits,
        ) -> iced::advanced::layout::Node {
            self.$content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
        }

        fn operate(
            &mut self,
            tree: &mut iced::advanced::widget::Tree,
            layout: iced::advanced::Layout<'_>,
            renderer: &iced::Renderer,
            operation: &mut dyn iced::advanced::widget::Operation,
        ) {
            self.$content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
        }

        fn update(
            &mut self,
            tree: &mut iced::advanced::widget::Tree,
            event: &iced::Event,
            layout: iced::advanced::Layout<'_>,
            cursor: iced::mouse::Cursor,
            renderer: &iced::Renderer,
            clipboard: &mut dyn iced::advanced::Clipboard,
            shell: &mut iced::advanced::Shell<'_, M>,
            viewport: &iced::Rectangle,
        ) {
            self.$content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                layout,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }

        fn mouse_interaction(
            &self,
            tree: &iced::advanced::widget::Tree,
            layout: iced::advanced::Layout<'_>,
            cursor: iced::mouse::Cursor,
            viewport: &iced::Rectangle,
            renderer: &iced::Renderer,
        ) -> iced::mouse::Interaction {
            self.$content
                .as_widget()
                .mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
        }

        fn overlay<'b>(
            &'b mut self,
            tree: &'b mut iced::advanced::widget::Tree,
            layout: iced::advanced::Layout<'b>,
            renderer: &iced::Renderer,
            viewport: &iced::Rectangle,
            translation: iced::Vector,
        ) -> Option<iced::advanced::overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
            self.$content
                .as_widget_mut()
                .overlay(&mut tree.children[0], layout, renderer, viewport, translation)
        }
    };
}

impl<M> iced::advanced::Widget<M, iced::Theme, iced::Renderer> for Washed<'_, M> {
    delegate_widget!(content);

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
        use iced::advanced::Renderer as _;
        self.hole.set(None);
        self.content
            .as_widget()
            .draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
        // Out to whole screen pixels, the row and the hole alike: a wash
        // edge part-covering a pixel left the accent strip's edge pixels
        // half washed, brighter (owner, 2026-12-16). Past the row there's
        // only the gap between rows, in the pane's own plate color.
        let scale = crate::widgets::pixel_scale();
        let snap_out = |r: iced::Rectangle| {
            let x0 = (r.x * scale).floor() / scale;
            let y0 = (r.y * scale).floor() / scale;
            let x1 = ((r.x + r.width) * scale).ceil() / scale;
            let y1 = ((r.y + r.height) * scale).ceil() / scale;
            iced::Rectangle::new(iced::Point::new(x0, y0), iced::Size::new(x1 - x0, y1 - y0))
        };
        let bounds = snap_out(layout.bounds());
        // Only where the row can be seen: the layer isn't clipped by the
        // scrolled list around it, so a row half out of the list washed
        // past the list's edge (owner, 2026-12-16).
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        let color = iced::Color {
            a: 0.6,
            ..crate::widgets::plate_color(theme)
        };
        // The wash over all of it but the hole: the bands above and
        // below the hole, and left and right of it.
        let rects = match self.hole.get().map(snap_out).and_then(|h| h.intersection(&bounds)) {
            None => vec![bounds],
            Some(h) => vec![
                iced::Rectangle::new(bounds.position(), iced::Size::new(bounds.width, h.y - bounds.y)),
                iced::Rectangle::new(
                    iced::Point::new(bounds.x, h.y + h.height),
                    iced::Size::new(bounds.width, bounds.y + bounds.height - h.y - h.height),
                ),
                iced::Rectangle::new(iced::Point::new(bounds.x, h.y), iced::Size::new(h.x - bounds.x, h.height)),
                iced::Rectangle::new(
                    iced::Point::new(h.x + h.width, h.y),
                    iced::Size::new(bounds.x + bounds.width - h.x - h.width, h.height),
                ),
            ],
        };
        // A layer of its own, over the content's text and pictures.
        renderer.with_layer(clip, |renderer| {
            for r in rects.into_iter().filter_map(|r| r.intersection(&clip)).filter(|r| r.width > 0.0 && r.height > 0.0) {
                renderer.fill_quad(
                    iced::advanced::renderer::Quad {
                        bounds: r,
                        ..Default::default()
                    },
                    color,
                );
            }
        });
    }
}

impl<M> iced::advanced::Widget<M, iced::Theme, iced::Renderer> for Marked<'_, M> {
    delegate_widget!(content);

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
        self.hole.set(Some(layout.bounds()));
        self.content
            .as_widget()
            .draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }
}
