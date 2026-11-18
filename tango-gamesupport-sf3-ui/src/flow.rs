//! A line of parts that wraps onto more lines when they don't fit side
//! by side, like iced's wrapping row, except that the last part takes
//! the rest of its line: it moves to a line of its own only when its
//! `probe` (the part of it that can't wrap) doesn't fit after the
//! others, and otherwise lays out in what is left, its text wrapping
//! there. The probe is laid out to be measured and never drawn.
//! An `end` part sits at the right edge, beside the rest while the rest's
//! probe fits beside it, else on a line of its own below.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget};
use iced::advanced::{overlay, renderer, Clipboard, Shell};
use iced::{mouse, Element, Event, Length, Rectangle, Size, Vector};

/// `parts` then `rest`, then `end` at the right edge, `spacing` apart
/// and `line_spacing` between lines, each line's parts centred on each
/// other; `end`, beside the rest, centred on all lines.
pub fn flow<'a, Message: 'a>(
    parts: Vec<Element<'a, Message>>,
    rest: Element<'a, Message>,
    probe: Element<'a, Message>,
    end: Option<Element<'a, Message>>,
    spacing: f32,
    line_spacing: f32,
) -> Element<'a, Message> {
    let mut items = parts;
    items.push(rest);
    let has_end = end.is_some();
    items.extend(end);
    Element::new(Flow {
        items,
        probe,
        has_end,
        spacing,
        line_spacing,
    })
}

struct Flow<'a, Message> {
    /// The parts, then the rest, then the end part if `has_end`.
    items: Vec<Element<'a, Message>>,
    has_end: bool,
    probe: Element<'a, Message>,
    spacing: f32,
    line_spacing: f32,
}

impl<Message> Flow<'_, Message> {
    /// The first `count` items (the parts, then the rest) laid out in
    /// `width`, and whether the rest went onto a line of its own.
    fn place(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        loose: &layout::Limits,
        width: f32,
        probe: f32,
        count: usize,
    ) -> (layout::Node, bool) {
        let mut nodes: Vec<layout::Node> = Vec::with_capacity(count);
        // The lines as ranges of `nodes`, with their heights.
        let mut lines: Vec<(std::ops::Range<usize>, f32)> = vec![];
        let (mut start, mut x, mut y, mut line_height) = (0, 0.0f32, 0.0f32, 0.0f32);
        let line_spacing = self.line_spacing;
        let spacing = self.spacing;
        let mut rest_moved = false;
        let mut new_line = |nodes: &mut Vec<layout::Node>, start: &mut usize, x: &mut f32, y: &mut f32, line_height: &mut f32| {
            lines.push((*start..nodes.len(), *line_height));
            *y += *line_height + line_spacing;
            *x = 0.0;
            *start = nodes.len();
            *line_height = 0.0;
        };
        for (i, (item, state)) in self.items.iter_mut().zip(&mut tree.children).enumerate().take(count) {
            let last = i + 1 == count;
            let node = if last {
                if x > 0.0 && x + probe > width {
                    rest_moved = true;
                    new_line(&mut nodes, &mut start, &mut x, &mut y, &mut line_height);
                }
                let rest = layout::Limits::new(Size::ZERO, Size::new((width - x).max(0.0), f32::INFINITY));
                item.as_widget_mut().layout(state, renderer, &rest)
            } else {
                let node = item.as_widget_mut().layout(state, renderer, loose);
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
        (layout::Node::with_children(Size::new(width, height), nodes), rest_moved)
    }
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
        let Some(end_index) = self.has_end.then(|| n - 1) else {
            return self.place(tree, renderer, &loose, width, probe, n).0;
        };
        let end = self.items[end_index]
            .as_widget_mut()
            .layout(&mut tree.children[end_index], renderer, &loose);
        let end_size = end.size();
        // Beside the others, the end takes its width off every line.
        let beside_width = (width - end_size.width - self.spacing).max(0.0);
        let (beside, rest_moved) = self.place(tree, renderer, &loose, beside_width, probe, end_index);
        // Below, only when that keeps the rest on the others' line.
        if rest_moved {
            let (below, moved) = self.place(tree, renderer, &loose, width, probe, end_index);
            if !moved {
                let y = below.size().height + self.line_spacing;
                let height = y + end_size.height;
                let mut nodes = below.children().to_vec();
                nodes.push(end.move_to(((width - end_size.width).max(0.0), y)));
                return layout::Node::with_children(Size::new(width, height), nodes);
            }
        }
        let height = beside.size().height.max(end_size.height);
        let mut nodes: Vec<layout::Node> = beside
            .children()
            .iter()
            .map(|node| node.clone().translate(Vector::new(0.0, (height - beside.size().height) / 2.0)))
            .collect();
        nodes.push(end.move_to(((width - end_size.width).max(0.0), (height - end_size.height) / 2.0)));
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

/// `shown` in a box as wide as the wider of it and `ghost` (its height
/// `shown`'s), so swapping the two (view and edit mode) moves nothing
/// beside them. `ghost` is laid out to be measured and never drawn nor
/// given events. `shown` sits at the box's left, or its right with `end`.
pub fn reserve<'a, Message: 'a>(
    shown: Element<'a, Message>,
    ghost: Element<'a, Message>,
    end: bool,
) -> Element<'a, Message> {
    Element::new(Reserve { shown, ghost, end })
}

struct Reserve<'a, Message> {
    shown: Element<'a, Message>,
    ghost: Element<'a, Message>,
    end: bool,
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Reserve<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.shown), Tree::new(&self.ghost)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&[&self.shown, &self.ghost]);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let loose = limits.loose();
        let ghost = self
            .ghost
            .as_widget_mut()
            .layout(&mut tree.children[1], renderer, &loose)
            .size();
        let node = self
            .shown
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, &loose);
        let size = node.size();
        let width = size.width.max(ghost.width).min(limits.max().width);
        let x = if self.end { (width - size.width).max(0.0) } else { 0.0 };
        layout::Node::with_children(Size::new(width, size.height), vec![node.move_to((x, 0.0))])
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
        let Some(child) = layout.children().next() else { return };
        self.shown
            .as_widget()
            .draw(&tree.children[0], renderer, theme, style, child, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(child) = layout.children().next() {
            self.shown
                .as_widget_mut()
                .operate(&mut tree.children[0], child, renderer, operation);
        }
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
        if let Some(child) = layout.children().next() {
            self.shown.as_widget_mut().update(
                &mut tree.children[0],
                event,
                child,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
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
        layout.children().next().map_or_else(Default::default, |child| {
            self.shown
                .as_widget()
                .mouse_interaction(&tree.children[0], child, cursor, viewport, renderer)
        })
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        let child = layout.children().next()?;
        self.shown
            .as_widget_mut()
            .overlay(&mut tree.children[0], child, renderer, viewport, translation)
    }
}
