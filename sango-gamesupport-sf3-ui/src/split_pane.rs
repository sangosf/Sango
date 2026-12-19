//! Two panes stacked, the gap between them a handle: dragging it up
//! gives the bottom pane more of the height and the top one less (its
//! content scrolls). Undragged, the top pane is as tall as it needs and
//! the bottom one takes the rest. The dragged height lives in the
//! widget's own state, kept while the panes are on screen. A bottom
//! pane given less than its `compact_below` height shows its compact
//! form instead.

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{overlay, Clipboard, Shell};
use iced::{mouse, Border, Color, Element, Event, Length, Rectangle, Size, Vector};

/// `top` over `bottom`, `gap` apart, the top pane kept at least
/// `min_top` tall when the handle is dragged up; `compact` in the bottom
/// pane's place while it is under `compact_below` tall.
pub fn split<'a, Message: 'a>(
    top: Element<'a, Message>,
    bottom: Element<'a, Message>,
    compact: Element<'a, Message>,
    compact_below: f32,
    gap: f32,
    min_top: f32,
) -> Element<'a, Message> {
    Element::new(Split {
        items: vec![top, bottom, compact],
        compact_below,
        gap,
        min_top,
        compact_shown: false,
    })
}

struct Split<'a, Message> {
    /// The top pane, the bottom one and its compact form.
    items: Vec<Element<'a, Message>>,
    compact_below: f32,
    gap: f32,
    min_top: f32,
    /// Whether the last layout showed the compact form.
    compact_shown: bool,
}

#[derive(Default)]
struct State {
    /// The bottom pane's height the handle was dragged to.
    bottom: Option<f32>,
    /// While dragging: where the press was and the bottom pane's height
    /// then.
    drag: Option<(f32, f32)>,
    /// The bottom pane's height range the last layout allowed.
    range: (f32, f32),
    /// The bottom pane's height in the last layout.
    shown: f32,
}

/// How far past the gap, up and down, the handle can be grabbed.
const GRAB: f32 = 3.0;

impl<Message> Split<'_, Message> {
    /// Whether item `i` is the bottom form the last layout didn't use.
    fn hidden(&self, i: usize) -> bool {
        i == if self.compact_shown { 1 } else { 2 }
    }

    /// The handle's area: the gap under the top pane, a little wider.
    fn handle(&self, layout: Layout<'_>) -> Option<Rectangle> {
        let top = layout.children().next()?.bounds();
        let bounds = layout.bounds();
        Some(Rectangle {
            x: bounds.x,
            y: top.y + top.height - GRAB,
            width: bounds.width,
            height: self.gap + 2.0 * GRAB,
        })
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Split<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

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
        let (width, height) = (size.width, size.height);
        let free = (height - self.gap).max(0.0);
        let natural = self.items[0]
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, &layout::Limits::new(Size::ZERO, Size::new(width, free)))
            .size()
            .height;
        // Undragged, the bottom pane takes what the top one leaves; dragged,
        // up to all but the top pane's least.
        let least = (free - natural).max(0.0);
        let most = (free - self.min_top).max(least);
        let state = tree.state.downcast_mut::<State>();
        state.range = (least, most);
        let bottom = state.bottom.unwrap_or(least).clamp(least, most);
        state.shown = bottom;
        let top_height = free - bottom;
        let top = self.items[0].as_widget_mut().layout(
            &mut tree.children[0],
            renderer,
            &layout::Limits::new(Size::new(width, 0.0), Size::new(width, top_height)),
        );
        self.compact_shown = bottom < self.compact_below;
        let shown = if self.compact_shown { 2 } else { 1 };
        let bottom_node = self.items[shown].as_widget_mut().layout(
            &mut tree.children[shown],
            renderer,
            &layout::Limits::new(Size::new(width, bottom), Size::new(width, bottom)),
        );
        let mut nodes = vec![top, layout::Node::new(Size::ZERO), layout::Node::new(Size::ZERO)];
        nodes[shown] = bottom_node.move_to((0.0, top_height + self.gap));
        layout::Node::with_children(size, nodes)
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
        for (i, ((item, state), layout)) in self.items.iter().zip(&tree.children).zip(layout.children()).enumerate() {
            if !self.hidden(i) {
                item.as_widget().draw(state, renderer, theme, style, layout, cursor, viewport);
            }
        }
        // A short grip in the middle of the gap, brighter under the cursor.
        let Some(handle) = self.handle(layout) else { return };
        let active = tree.state.downcast_ref::<State>().drag.is_some() || cursor.is_over(handle);
        let (w, h) = (40.0, 3.0);
        let grip = Rectangle {
            x: handle.center_x() - w / 2.0,
            y: handle.center_y() - h / 2.0,
            width: w,
            height: h,
        };
        let base = sango_gamesupport_common_ui::widgets::muted_color(theme);
        let color = Color {
            a: if active { 0.9 } else { 0.35 },
            ..base
        };
        renderer::Renderer::fill_quad(
            renderer,
            Quad {
                bounds: grip,
                border: Border {
                    radius: (h / 2.0).into(),
                    ..Border::default()
                },
                ..Quad::default()
            },
            color,
        );
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        let hidden = if self.compact_shown { 1 } else { 2 };
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            for (i, ((item, state), layout)) in
                self.items.iter_mut().zip(&mut tree.children).zip(layout.children()).enumerate()
            {
                if i != hidden {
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
        let handle = self.handle(layout);
        let state = tree.state.downcast_mut::<State>();
        let bottom_now = state.shown;
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let (Some(handle), Some(at)) = (handle, cursor.position()) {
                    if handle.contains(at) {
                        state.drag = Some((at.y, bottom_now));
                        shell.capture_event();
                        shell.request_redraw();
                        return;
                    }
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some((from, start)) = state.drag {
                    let (least, most) = state.range;
                    state.bottom = Some((start - (position.y - from)).clamp(least, most));
                    shell.invalidate_layout();
                    shell.request_redraw();
                    shell.capture_event();
                    return;
                }
                // The grip brightens under the cursor.
                if handle.is_some_and(|h| h.expand(16.0).contains(*position)) {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if state.drag.is_some() => {
                state.drag = None;
                shell.request_redraw();
                shell.capture_event();
                return;
            }
            _ => {}
        }
        let hidden = if self.compact_shown { 1 } else { 2 };
        for (i, ((item, state), layout)) in self.items.iter_mut().zip(&mut tree.children).zip(layout.children()).enumerate() {
            if i != hidden {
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
        let dragging = tree.state.downcast_ref::<State>().drag.is_some();
        if dragging || self.handle(layout).is_some_and(|h| cursor.is_over(h)) {
            return mouse::Interaction::ResizingVertically;
        }
        self.items
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .enumerate()
            .filter(|(i, _)| !self.hidden(*i))
            .map(|(_, ((item, state), layout))| item.as_widget().mouse_interaction(state, layout, cursor, viewport, renderer))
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
        let hidden = if self.compact_shown { 1 } else { 2 };
        let children: Vec<_> = self
            .items
            .iter_mut()
            .zip(&mut tree.children)
            .zip(layout.children())
            .enumerate()
            .filter(|(i, _)| *i != hidden)
            .filter_map(|(_, ((item, state), layout))| item.as_widget_mut().overlay(state, layout, renderer, viewport, translation))
            .collect();
        (!children.is_empty()).then(|| overlay::Group::with_children(children).overlay())
    }
}
