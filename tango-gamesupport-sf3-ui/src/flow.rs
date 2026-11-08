//! A line of parts that wraps onto more lines when they don't fit side
//! by side, like iced's wrapping row, except that the last part takes
//! the rest of its line: it moves to a line of its own only when its
//! `probe` (the part of it that can't wrap) doesn't fit after the
//! others, and otherwise lays out in what is left, its text wrapping
//! there. The probe is laid out to be measured and never drawn.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget};
use iced::advanced::{overlay, renderer, Clipboard, Shell};
use iced::{mouse, Element, Event, Length, Rectangle, Size, Vector};

/// `parts` then `rest`, `spacing` apart and `line_spacing` between
/// lines, each line's parts centred on each other.
pub fn flow<'a, Message: 'a>(
    parts: Vec<Element<'a, Message>>,
    rest: Element<'a, Message>,
    probe: Element<'a, Message>,
    spacing: f32,
    line_spacing: f32,
) -> Element<'a, Message> {
    let mut items = parts;
    items.push(rest);
    Element::new(Flow {
        items,
        probe,
        spacing,
        line_spacing,
    })
}

struct Flow<'a, Message> {
    /// The parts, the last one the rest.
    items: Vec<Element<'a, Message>>,
    probe: Element<'a, Message>,
    spacing: f32,
    line_spacing: f32,
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Flow<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        self.items.iter().chain(std::iter::once(&self.probe)).map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        let all: Vec<&Element<'_, Message>> = self.items.iter().chain(std::iter::once(&self.probe)).collect();
        tree.diff_children(&all);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let limits = limits.width(Length::Fill).height(Length::Shrink);
        let width = limits.max().width;
        let loose = limits.loose();
        let n = self.items.len();
        let probe = self
            .probe
            .as_widget_mut()
            .layout(&mut tree.children[n], renderer, &loose)
            .size()
            .width;

        let mut nodes: Vec<layout::Node> = Vec::with_capacity(n);
        // The lines as ranges of `nodes`, with their heights.
        let mut lines: Vec<(std::ops::Range<usize>, f32)> = vec![];
        let (mut start, mut x, mut y, mut line_height) = (0, 0.0f32, 0.0f32, 0.0f32);
        let line_spacing = self.line_spacing;
        let spacing = self.spacing;
        let mut new_line = |nodes: &mut Vec<layout::Node>, start: &mut usize, x: &mut f32, y: &mut f32, line_height: &mut f32| {
            lines.push((*start..nodes.len(), *line_height));
            *y += *line_height + line_spacing;
            *x = 0.0;
            *start = nodes.len();
            *line_height = 0.0;
        };
        for (i, (item, state)) in self.items.iter_mut().zip(&mut tree.children).enumerate() {
            let last = i + 1 == n;
            let node = if last {
                if x > 0.0 && x + probe > width {
                    new_line(&mut nodes, &mut start, &mut x, &mut y, &mut line_height);
                }
                let rest = layout::Limits::new(Size::ZERO, Size::new((width - x).max(0.0), f32::INFINITY));
                item.as_widget_mut().layout(state, renderer, &rest)
            } else {
                let node = item.as_widget_mut().layout(state, renderer, &loose);
                if x > 0.0 && x + node.size().width > width {
                    new_line(&mut nodes, &mut start, &mut x, &mut y, &mut line_height);
                }
                node
            };
            let size = node.size();
            nodes.push(node.move_to((x, y)));
            line_height = line_height.max(size.height);
            x += size.width + spacing;
        }
        let end = nodes.len();
        lines.push((start..end, line_height));
        let height = y + line_height;
        // Each line's parts centred on the line.
        for (range, line_height) in lines {
            for node in &mut nodes[range] {
                let h = node.size().height;
                node.translate_mut(Vector::new(0.0, (line_height - h) / 2.0));
            }
        }
        layout::Node::with_children(Size::new(width, height), nodes)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        for ((item, state), layout) in self.items.iter().zip(&tree.children).zip(layout.children()) {
            item.as_widget().draw(state, renderer, theme, style, layout, cursor, viewport);
        }
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            for ((item, state), layout) in self.items.iter_mut().zip(&mut tree.children).zip(layout.children()) {
                item.as_widget_mut().operate(state, layout, renderer, operation);
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        for ((item, state), layout) in self.items.iter_mut().zip(&mut tree.children).zip(layout.children()) {
            item.as_widget_mut()
                .update(state, event, layout, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.items
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((item, state), layout)| item.as_widget().mouse_interaction(state, layout, cursor, viewport, renderer))
            .max()
            .unwrap_or_default()
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        overlay::from_children(&mut self.items, tree, layout, renderer, viewport, translation)
    }
}
