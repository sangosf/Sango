//! A bar of controls that wraps instead of shrinking: its parts keep
//! their natural size side by side and move, whole, onto further lines
//! when the width runs out. The parts at the bar's end (a Clear all
//! button, the Edit / Play actions) sit against the right edge of their
//! line; one part may stretch over the spare width of its line (a search
//! box), down to a least width before it wraps too.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget};
use iced::advanced::{overlay, renderer, Clipboard, Shell};
use iced::{mouse, Element, Event, Length, Rectangle, Size, Vector};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Start,
    End,
    /// An end part that may be squeezed down to this width.
    EndShrink(f32),
    Stretch(f32),
}

/// See the module docs. Parts go in the order pushed.
pub struct WrapBar<'a, Message> {
    items: Vec<Element<'a, Message>>,
    kinds: Vec<Kind>,
    spacing: f32,
    line_spacing: f32,
}

/// An empty bar, its parts 8 apart and its lines 6.
pub fn wrap_bar<'a, Message>() -> WrapBar<'a, Message> {
    WrapBar {
        items: vec![],
        kinds: vec![],
        spacing: 8.0,
        line_spacing: 6.0,
    }
}

impl<'a, Message: 'a> WrapBar<'a, Message> {
    /// A part at its natural size.
    pub fn push(mut self, item: impl Into<Element<'a, Message>>) -> Self {
        self.items.push(item.into());
        self.kinds.push(Kind::Start);
        self
    }

    pub fn push_maybe(self, item: Option<impl Into<Element<'a, Message>>>) -> Self {
        match item {
            Some(item) => self.push(item),
            None => self,
        }
    }

    pub fn extend(mut self, items: impl IntoIterator<Item = Element<'a, Message>>) -> Self {
        for item in items {
            self = self.push(item);
        }
        self
    }

    /// A part at its natural size, against the right edge of its line
    /// (with the end parts after it).
    pub fn push_end(mut self, item: impl Into<Element<'a, Message>>) -> Self {
        self.items.push(item.into());
        self.kinds.push(Kind::End);
        self
    }

    /// An end part (a tip's text) that gives way before anything moves:
    /// it is squeezed, its text wrapping, down to `min_width`, and only
    /// then do parts go to further lines. With room it has its natural
    /// width.
    pub fn push_end_shrink(mut self, item: impl Into<Element<'a, Message>>, min_width: f32) -> Self {
        self.items.push(item.into());
        self.kinds.push(Kind::EndShrink(min_width));
        self
    }

    /// A part that takes the spare width of its line, and wraps once it
    /// would get less than `min_width`.
    pub fn push_stretch(mut self, item: impl Into<Element<'a, Message>>, min_width: f32) -> Self {
        self.items.push(item.into());
        self.kinds.push(Kind::Stretch(min_width));
        self
    }

    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }

    pub fn line_spacing(mut self, line_spacing: f32) -> Self {
        self.line_spacing = line_spacing;
        self
    }
}

impl<'a, Message: 'a> From<WrapBar<'a, Message>> for Element<'a, Message> {
    fn from(bar: WrapBar<'a, Message>) -> Self {
        Element::new(bar)
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for WrapBar<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        self.items.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.items);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        if self.items.is_empty() {
            return layout::Node::new(Size::ZERO);
        }
        let limits = limits.width(Length::Fill).height(Length::Shrink);
        let width = limits.max().width;
        let loose = layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
        let fixed = |w: f32| layout::Limits::new(Size::new(w, 0.0), Size::new(w, f32::INFINITY));

        let mut nodes: Vec<layout::Node> = Vec::with_capacity(self.items.len());
        // Each part's natural width (what a squeezed part grows back to).
        let mut natural: Vec<f32> = Vec::with_capacity(self.items.len());
        // The lines as ranges of `nodes`, with the width they use.
        let mut lines: Vec<(std::ops::Range<usize>, f32)> = vec![];
        let (mut start, mut x) = (0, 0.0f32);
        for (i, (item, state)) in self.items.iter_mut().zip(&mut tree.children).enumerate() {
            let mut node = item.as_widget_mut().layout(state, renderer, &loose);
            natural.push(node.size().width);
            // A squeezable part counts as its least width (or less, when
            // it is narrower) while the lines are made up.
            if let Kind::EndShrink(min) = self.kinds[i] {
                if node.size().width > min {
                    node = item.as_widget_mut().layout(state, renderer, &fixed(min.min(width)));
                }
            }
            // A stretching part with something in it counts as its least
            // width while the lines are made up.
            if let Kind::Stretch(min) = self.kinds[i] {
                if node.size().width > 0.0 {
                    node = item.as_widget_mut().layout(state, renderer, &fixed(min.min(width)));
                }
            }
            let w = node.size().width;
            // A part of no width (an empty space) neither takes spacing
            // nor starts a line.
            if w <= 0.0 {
                nodes.push(node.move_to((x, 0.0)));
                continue;
            }
            let gap = if x > 0.0 { self.spacing } else { 0.0 };
            if x > 0.0 && x + gap + w > width + 0.01 {
                lines.push((start..nodes.len(), x));
                start = nodes.len();
                x = 0.0;
                nodes.push(node.move_to((0.0, 0.0)));
                x += w;
            } else {
                nodes.push(node.move_to((x + gap, 0.0)));
                x += gap + w;
            }
        }
        lines.push((start..nodes.len(), x));

        let mut y = 0.0f32;
        for (range, used) in lines {
            let mut spare = (width - used).max(0.0);
            // The squeezed parts grow back first, as far as the spare
            // width goes.
            for i in range.clone() {
                let have = nodes[i].size().width;
                let grow = (natural[i] - have).min(spare);
                if matches!(self.kinds[i], Kind::EndShrink(_)) && grow > 0.0 {
                    let at = nodes[i].bounds().position();
                    nodes[i] = self.items[i]
                        .as_widget_mut()
                        .layout(&mut tree.children[i], renderer, &fixed(have + grow))
                        .move_to(at);
                    for node in &mut nodes[i + 1..range.end] {
                        node.translate_mut(Vector::new(grow, 0.0));
                    }
                    spare -= grow;
                }
            }
            // The spare width goes to the line's stretching part, or
            // before its first end part.
            let stretch = range
                .clone()
                .find(|&i| matches!(self.kinds[i], Kind::Stretch(_)) && nodes[i].size().width > 0.0);
            let first_end = range
                .clone()
                .find(|&i| matches!(self.kinds[i], Kind::End | Kind::EndShrink(_)));
            if let Some(i) = stretch {
                let at = nodes[i].bounds().position();
                let w = nodes[i].size().width + spare;
                nodes[i] = self.items[i]
                    .as_widget_mut()
                    .layout(&mut tree.children[i], renderer, &fixed(w))
                    .move_to(at);
                for node in &mut nodes[i + 1..range.end] {
                    node.translate_mut(Vector::new(spare, 0.0));
                }
            } else if let Some(i) = first_end {
                for node in &mut nodes[i..range.end] {
                    node.translate_mut(Vector::new(spare, 0.0));
                }
            }
            // Each line's parts centred on the line.
            let line_height = nodes[range.clone()].iter().map(|n| n.size().height).fold(0.0, f32::max);
            for node in &mut nodes[range] {
                let h = node.size().height;
                node.translate_mut(Vector::new(0.0, y + (line_height - h) / 2.0));
            }
            y += line_height + self.line_spacing;
        }
        let height = (y - self.line_spacing).max(0.0);
        // A bar with end or stretching parts spans the width; one of plain
        // parts is as wide as its widest line, so it can be a part of
        // another bar (a group that wraps by itself, closer together).
        let spans = self.kinds.iter().any(|k| *k != Kind::Start);
        let used = nodes.iter().map(|n| n.bounds().x + n.bounds().width).fold(0.0, f32::max);
        layout::Node::with_children(Size::new(if spans { width } else { used.min(width) }, height), nodes)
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

/// `content` at its natural size, reported no taller than `height`: what
/// is over shows half above and half below. For a picture a little
/// taller than the controls beside it (a bar's title screen marks), which
/// then uses the bar's padding instead of making the bar taller.
pub fn bleed<'a, Message: 'a>(content: impl Into<Element<'a, Message>>, height: f32) -> Element<'a, Message> {
    Element::new(Bleed {
        content: content.into(),
        height,
    })
}

struct Bleed<'a, Message> {
    content: Element<'a, Message>,
    height: f32,
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Bleed<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let free = layout::Limits::new(Size::ZERO, Size::new(limits.max().width, f32::INFINITY));
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, &free);
        let size = child.size();
        let height = size.height.min(self.height);
        layout::Node::with_children(
            Size::new(size.width, height),
            vec![child.move_to((0.0, (height - size.height) / 2.0))],
        )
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
        if let Some(child) = layout.children().next() {
            self.content
                .as_widget()
                .draw(&tree.children[0], renderer, theme, style, child, cursor, viewport);
        }
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        if let Some(child) = layout.children().next() {
            self.content.as_widget_mut().operate(&mut tree.children[0], child, renderer, operation);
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
            self.content
                .as_widget_mut()
                .update(&mut tree.children[0], event, child, cursor, renderer, clipboard, shell, viewport);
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
        layout.children().next().map_or(mouse::Interaction::default(), |child| {
            self.content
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
        self.content
            .as_widget_mut()
            .overlay(&mut tree.children[0], child, renderer, viewport, translation)
    }
}
