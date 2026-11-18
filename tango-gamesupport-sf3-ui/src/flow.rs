//! The Player box's line of parts: the head parts, then the part that
//! can drop below, then the rest, which takes the rest of its line, its
//! text wrapping there; and an end part at the right edge. When the
//! rest's `probe` (the part of it that can't wrap) doesn't fit, the end
//! part goes below first (in its `below` form), then the droppable part;
//! the rest moves to a line of its own only when it doesn't fit even
//! then. Below, the end part sits at the left of a line of its own, or
//! in its `shared` form at the right of the dropped part's line when both
//! fit. The probe is laid out to be measured and never drawn; so are the
//! end part's unused forms.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget};
use iced::advanced::{overlay, renderer, Clipboard, Shell};
use iced::{mouse, Element, Event, Length, Rectangle, Size, Vector};

/// `head` then `dropped` then `rest`, `spacing` apart and `line_spacing`
/// between lines, each line's parts centred on each other; `beside` at
/// the right edge centred on all lines, `below` on a line under them, or
/// `shared` beside the dropped part under them.
#[allow(clippy::too_many_arguments)]
pub fn flow<'a, Message: 'a>(
    head: Vec<Element<'a, Message>>,
    dropped: Element<'a, Message>,
    rest: Element<'a, Message>,
    probe: Element<'a, Message>,
    beside: Element<'a, Message>,
    below: Element<'a, Message>,
    shared: Element<'a, Message>,
    spacing: f32,
    line_spacing: f32,
) -> Element<'a, Message> {
    let heads = head.len();
    let mut items = head;
    items.extend([dropped, rest, beside, below, shared]);
    let hidden = vec![false; items.len()];
    Element::new(Flow {
        items,
        heads,
        probe,
        spacing,
        line_spacing,
        hidden,
    })
}

struct Flow<'a, Message> {
    /// The head parts, then the dropped part, the rest, and the end
    /// part's three forms.
    items: Vec<Element<'a, Message>>,
    heads: usize,
    probe: Element<'a, Message>,
    spacing: f32,
    line_spacing: f32,
    /// The items the last layout didn't use: not drawn, given no events.
    hidden: Vec<bool>,
}

impl<Message> Flow<'_, Message> {
    /// The items of `order` (the last the rest) laid out in `width`: each
    /// with its node, the height, and whether the rest went onto a line
    /// of its own.
    fn place(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        loose: &layout::Limits,
        width: f32,
        probe: f32,
        order: &[usize],
    ) -> (Vec<(usize, layout::Node)>, f32, bool) {
        let mut nodes: Vec<(usize, layout::Node)> = Vec::with_capacity(order.len());
        // The lines as ranges of `nodes`, with their heights.
        let mut lines: Vec<(std::ops::Range<usize>, f32)> = vec![];
        let (mut start, mut x, mut y, mut line_height) = (0, 0.0f32, 0.0f32, 0.0f32);
        let line_spacing = self.line_spacing;
        let spacing = self.spacing;
        let mut rest_moved = false;
        let mut new_line =
            |nodes: &mut Vec<(usize, layout::Node)>, start: &mut usize, x: &mut f32, y: &mut f32, line_height: &mut f32| {
                lines.push((*start..nodes.len(), *line_height));
                *y += *line_height + line_spacing;
                *x = 0.0;
                *start = nodes.len();
                *line_height = 0.0;
            };
        for (k, &i) in order.iter().enumerate() {
            let (item, state) = (&mut self.items[i], &mut tree.children[i]);
            let node = if k + 1 == order.len() {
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
            nodes.push((i, node.move_to((x, y))));
            line_height = line_height.max(size.height);
            x += size.width + spacing;
        }
        let end = nodes.len();
        lines.push((start..end, line_height));
        // Each line's parts centred on the line.
        for (range, line_height) in lines {
            for (_, node) in &mut nodes[range] {
                let h = node.size().height;
                node.translate_mut(Vector::new(0.0, (line_height - h) / 2.0));
            }
        }
        (nodes, y + line_height, rest_moved)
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
        let (dropped, rest, beside, below, shared) =
            (self.heads, self.heads + 1, self.heads + 2, self.heads + 3, self.heads + 4);
        let beside_node = self.items[beside]
            .as_widget_mut()
            .layout(&mut tree.children[beside], renderer, &loose);
        let below_node = self.items[below]
            .as_widget_mut()
            .layout(&mut tree.children[below], renderer, &loose);
        let shared_node = self.items[shared]
            .as_widget_mut()
            .layout(&mut tree.children[shared], renderer, &loose);
        let (beside_size, below_size, shared_size) = (beside_node.size(), below_node.size(), shared_node.size());
        let all: Vec<usize> = (0..self.heads).chain([dropped, rest]).collect();
        let short: Vec<usize> = (0..self.heads).chain([rest]).collect();
        let right = |w: f32| (width - w).max(0.0);

        let mut out: Vec<Option<layout::Node>> = vec![None; n];
        let mut hidden = vec![false; n];
        let height;
        // 1. The end part beside them, taking its width off every line.
        let (nodes, h, moved) = self.place(tree, renderer, &loose, right(beside_size.width + self.spacing), probe, &all);
        if !moved {
            height = h.max(beside_size.height);
            for (i, node) in nodes {
                out[i] = Some(node.translate(Vector::new(0.0, (height - h) / 2.0)));
            }
            out[beside] = Some(beside_node.move_to((right(beside_size.width), (height - beside_size.height) / 2.0)));
            out[below] = Some(below_node);
            out[shared] = Some(shared_node);
            hidden[below] = true;
            hidden[shared] = true;
        } else {
            out[beside] = Some(beside_node);
            hidden[beside] = true;
            // 2. The end part below them; 3. the dropped part too, before
            // it on its line when both fit; 4. the rest on a line of its own.
            let (nodes, h, moved) = self.place(tree, renderer, &loose, width, probe, &all);
            // 2. Below, at the left: when it ends before the rest starts,
            // under the others only, the rest centred on all of it.
            if !moved {
                let rest_x = nodes.iter().find(|(i, _)| *i == rest).map_or(0.0, |(_, n)| n.bounds().x);
                if below_size.width + self.spacing <= rest_x {
                    let left = nodes.iter().filter(|(i, _)| *i != rest);
                    let top = left.clone().map(|(_, n)| n.bounds().y).fold(f32::INFINITY, f32::min);
                    let bottom = left.map(|(_, n)| n.bounds().y + n.bounds().height).fold(0.0, f32::max);
                    let top = if top.is_finite() { top } else { 0.0 };
                    let block = bottom - top + self.line_spacing + below_size.height;
                    let rest_height = nodes.iter().find(|(i, _)| *i == rest).map_or(0.0, |(_, n)| n.bounds().height);
                    let height = block.max(rest_height);
                    let shift = (height - block) / 2.0;
                    for (i, node) in nodes {
                        let b = node.bounds();
                        out[i] = Some(if i == rest {
                            node.move_to((b.x, (height - b.height) / 2.0))
                        } else {
                            node.move_to((b.x, b.y - top + shift))
                        });
                    }
                    out[below] = Some(below_node.move_to((0.0, shift + bottom - top + self.line_spacing)));
                    out[shared] = Some(shared_node);
                    hidden[shared] = true;
                    self.hidden = hidden;
                    let nodes = out.into_iter().map(|n| n.unwrap_or_else(|| layout::Node::new(Size::ZERO))).collect();
                    return layout::Node::with_children(Size::new(width, height), nodes);
                }
            }
            let (nodes, h, dropped_too) = if !moved {
                (nodes, h, false)
            } else {
                let (nodes, h, moved) = self.place(tree, renderer, &loose, width, probe, &short);
                if !moved {
                    (nodes, h, true)
                } else {
                    let (nodes, h, _) = self.place(tree, renderer, &loose, width, probe, &all);
                    (nodes, h, false)
                }
            };
            for (i, node) in nodes {
                out[i] = Some(node);
            }
            let mut y = h + self.line_spacing;
            if dropped_too {
                let node = self.items[dropped]
                    .as_widget_mut()
                    .layout(&mut tree.children[dropped], renderer, &loose);
                let size = node.size();
                if size.width + self.spacing + shared_size.width <= width {
                    let line = size.height.max(shared_size.height);
                    out[dropped] = Some(node.move_to((0.0, y + (line - size.height) / 2.0)));
                    out[shared] = Some(shared_node.move_to((right(shared_size.width), y + (line - shared_size.height) / 2.0)));
                    out[below] = Some(below_node);
                    hidden[below] = true;
                    y += line;
                } else {
                    out[dropped] = Some(node.move_to((0.0, y)));
                    y += size.height + self.line_spacing;
                    out[below] = Some(below_node.move_to((0.0, y)));
                    out[shared] = Some(shared_node);
                    hidden[shared] = true;
                    y += below_size.height;
                }
            } else {
                out[below] = Some(below_node.move_to((0.0, y)));
                out[shared] = Some(shared_node);
                hidden[shared] = true;
                y += below_size.height;
            }
            height = y;
        }
        self.hidden = hidden;
        let nodes = out.into_iter().map(|n| n.unwrap_or_else(|| layout::Node::new(Size::ZERO))).collect();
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
        for (((item, state), layout), hidden) in self.items.iter().zip(&tree.children).zip(layout.children()).zip(&self.hidden) {
            if !hidden {
                item.as_widget().draw(state, renderer, theme, style, layout, cursor, viewport);
            }
        }
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        let hidden = &self.hidden;
        let items = &mut self.items;
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            for (((item, state), layout), hidden) in items.iter_mut().zip(&mut tree.children).zip(layout.children()).zip(hidden) {
                if !hidden {
                    item.as_widget_mut().operate(state, layout, renderer, operation);
                }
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
        for (((item, state), layout), hidden) in
            self.items.iter_mut().zip(&mut tree.children).zip(layout.children()).zip(&self.hidden)
        {
            if !hidden {
                item.as_widget_mut()
                    .update(state, event, layout, cursor, renderer, clipboard, shell, viewport);
            }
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
            .zip(&self.hidden)
            .filter(|(_, hidden)| !**hidden)
            .map(|(((item, state), layout), _)| item.as_widget().mouse_interaction(state, layout, cursor, viewport, renderer))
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
        let children: Vec<_> = self
            .items
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
            .zip(&self.hidden)
            .filter(|(_, hidden)| !**hidden)
            .filter_map(|(((item, state), layout), _)| item.as_widget_mut().overlay(state, layout, renderer, viewport, translation))
            .collect();
        (!children.is_empty()).then(|| overlay::Group::with_children(children).overlay())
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

/// `body` filling the space, and `corner` at its right edge, its top
/// level with the top of what `body` shows: with `centred`, `body` is a
/// container centring one child, and `corner` follows that child down
/// (a Brother card's picker stays on the title's line however tall the
/// card is); else at the top.
pub fn top_right<'a, Message: 'a>(body: Element<'a, Message>, corner: Element<'a, Message>, centred: bool) -> Element<'a, Message> {
    Element::new(TopRight {
        items: vec![body, corner],
        centred,
    })
}

struct TopRight<'a, Message> {
    /// The body, then the corner.
    items: Vec<Element<'a, Message>>,
    centred: bool,
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for TopRight<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        self.items.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.items);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let limits = limits.width(Length::Fill).height(Length::Fill);
        let size = limits.max();
        let body = self.items[0].as_widget_mut().layout(&mut tree.children[0], renderer, &limits);
        let top = if self.centred {
            body.children().first().map_or(0.0, |child| child.bounds().y)
        } else {
            0.0
        };
        let corner = self.items[1]
            .as_widget_mut()
            .layout(&mut tree.children[1], renderer, &limits.loose());
        let x = (size.width - corner.size().width).max(0.0);
        layout::Node::with_children(size, vec![body, corner.move_to((x, top))])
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
        // The corner first: it lies over the body.
        for ((item, state), layout) in self.items.iter_mut().zip(&mut tree.children).zip(layout.children()).rev() {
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
