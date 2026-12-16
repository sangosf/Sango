//! Scrolls a pane while one of its rows is dragged near the top or bottom
//! edge, and keeps the drag going wherever the cursor goes. Wraps the pane's
//! `scrollable`, and leaves everything else to it.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::operation::{Operation, Scrollable};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{overlay, renderer, Clipboard, Renderer as _, Shell};
use iced::time::Instant;
use iced::widget::scrollable::AbsoluteOffset;
use iced::{mouse, window, Element, Event, Length, Point, Rectangle, Size, Vector};

/// How far inside the pane's edge the scrolling starts, in pixels.
const EDGE: f32 = 40.0;
/// The speed at the very edge and past it, in pixels per second.
const MAX_SPEED: f32 = 700.0;
/// The longest step one frame may take, in seconds, so a stalled frame
/// doesn't jump the list.
const MAX_STEP: f32 = 0.05;
/// The width kept clear on the pane's right for its scrollbar, in pixels.
const SCROLLBAR: f32 = 12.0;
/// How far the cursor moves before a press is a drag; sweeten's `Column`
/// has the same default.
const DEADBAND: f32 = 5.0;

/// Lets `scrollable` follow a drag, see the module docs.
pub fn drag_scrolling<'a, Message: 'a>(scrollable: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    Element::new(DragScrolling {
        content: scrollable.into(),
    })
}

struct DragScrolling<'a, Message> {
    content: Element<'a, Message>,
}

#[derive(Default)]
struct State {
    /// The last frame of a running drag.
    last_frame: Option<Instant>,
    /// The last place the cursor was seen, for when it leaves the window.
    position: Option<Point>,
}

/// Moves the wrapped scrollable, the first one the operation meets.
struct ScrollBy(f32);

impl Operation for ScrollBy {
    fn traverse(&mut self, _operate: &mut dyn FnMut(&mut dyn Operation)) {}

    fn scrollable(
        &mut self,
        _id: Option<&iced::widget::Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        _translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        state.scroll_by(AbsoluteOffset { x: 0.0, y: self.0 }, bounds, content_bounds);
    }
}

/// The cursor the list sees during a drag: it cancels a drag on a cursor
/// that's left the scrollable, so this one stays inside, off the scrollbar.
fn pinned(bounds: Rectangle, position: Point) -> mouse::Cursor {
    mouse::Cursor::Available(Point::new(
        position.x.clamp(bounds.x, bounds.x + bounds.width - SCROLLBAR),
        position.y.clamp(bounds.y, bounds.y + bounds.height - 1.0),
    ))
}

/// The signed speed for a cursor at height `y`: none away from the edges,
/// growing to [`MAX_SPEED`] at the edge itself.
fn speed(y: f32, bounds: Rectangle) -> f32 {
    let top = bounds.y + EDGE;
    let bottom = bounds.y + bounds.height - EDGE;
    let depth = if y < top {
        y - top
    } else if y > bottom {
        y - bottom
    } else {
        0.0
    };
    (depth / EDGE).clamp(-1.0, 1.0) * MAX_SPEED
}

impl<Message> DragScrolling<'_, Message> {
    /// sweeten's `Column` keeps its drag to itself, but shows it: nothing
    /// else in a pane's list closes the hand.
    fn dragging(&self, tree: &Tree, layout: Layout<'_>, viewport: &Rectangle, renderer: &iced::Renderer) -> bool {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            mouse::Cursor::Unavailable,
            viewport,
            renderer,
        ) == mouse::Interaction::Grabbing
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for DragScrolling<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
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
        let position = tree.state.downcast_ref::<State>().position;
        let cursor = match position {
            Some(position) if self.dragging(tree, layout, viewport, renderer) => pinned(layout.bounds(), position),
            _ => cursor,
        };
        self.content
            .as_widget()
            .draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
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
        let state = tree.state.downcast_mut::<State>();
        if let Some(position) = cursor.land().position() {
            state.position = Some(position);
        }
        let position = state.position;
        let dragging = self.dragging(tree, layout, viewport, renderer);
        let list_cursor = match position {
            Some(position) if dragging => pinned(layout.bounds(), position),
            _ => cursor,
        };

        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            list_cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        let state = tree.state.downcast_mut::<State>();
        if !dragging {
            state.last_frame = None;
            return;
        }
        let Some(position) = position else {
            return;
        };

        let scrolled = match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                let step = state
                    .last_frame
                    .map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32())
                    .min(MAX_STEP);
                let speed = speed(position.y, layout.bounds());
                // Kept only while scrolling: frames stop away from the
                // edges, and the first one back at an edge takes no step.
                state.last_frame = (speed != 0.0).then_some(*now);
                let distance = speed * step;
                if distance != 0.0 {
                    self.content
                        .as_widget_mut()
                        .operate(&mut tree.children[0], layout, renderer, &mut ScrollBy(distance));
                }
                // At an edge the list keeps scrolling with the cursor
                // still, so it asks for its own frames: the list asks only
                // while its rows slide.
                if speed != 0.0 {
                    sweeten::request_frame(shell, *now);
                }
                distance != 0.0
            }
            Event::Mouse(mouse::Event::WheelScrolled { .. }) => true,
            _ => false,
        };

        // The list only looks at the cursor when the mouse moves, so a row
        // scrolled in under a still cursor needs a move to open its gap. On
        // its own shell: the list ignores an event that's already captured,
        // and the wheel's is.
        if scrolled {
            let mut messages = Vec::new();
            let mut moved = Shell::new(&mut messages);
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                &Event::Mouse(mouse::Event::CursorMoved { position }),
                layout,
                list_cursor,
                renderer,
                clipboard,
                &mut moved,
                viewport,
            );
            shell.merge(moved, |message| message);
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
        self.content
            .as_widget()
            .mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Message, iced::Theme, iced::Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

/// One row of a reorder list. The list draws a dragged row moved away from
/// its slot, in a layer of its own that the pane's scrollable doesn't cut,
/// with the row itself skipping the draw once its slot is out of view. So
/// the row draws itself here: always, and cut to the pane. It follows the
/// list's gesture from the same press and [`DEADBAND`].
pub fn dragged_row<'a, Message: 'a>(row: Element<'a, Message>) -> Element<'a, Message> {
    Element::new(DraggedRow { content: row })
}

struct DraggedRow<'a, Message> {
    content: Element<'a, Message>,
}

#[derive(Default)]
struct RowState {
    /// Where the row was pressed, in the list's coordinates.
    pressed_at: Option<Point>,
    dragged: bool,
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for DraggedRow<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<RowState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(RowState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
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
        let content = self.content.as_widget();
        let state = tree.state.downcast_ref::<RowState>();
        let (true, Some(pressed_at), Some(position)) = (state.dragged, state.pressed_at, cursor.position()) else {
            content.draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
            return;
        };
        // The list has moved the renderer by this much, the pane hasn't.
        let moved = position - pressed_at;
        let bounds = layout.bounds();
        let pane = Rectangle::new(viewport.position() - moved, viewport.size());
        if let Some(visible) = bounds.intersection(&pane) {
            renderer.with_layer(visible, |renderer| {
                content.draw(&tree.children[0], renderer, theme, style, layout, cursor, &bounds);
            });
        }
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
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
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        let state = tree.state.downcast_mut::<RowState>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if !shell.is_event_captured() => {
                state.pressed_at = cursor.position_over(layout.bounds());
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                if let (Some(pressed_at), Some(position)) = (state.pressed_at, cursor.position()) {
                    state.dragged |= position.distance(pressed_at) > DEADBAND;
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                *state = RowState::default();
            }
            _ => {}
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
        self.content
            .as_widget()
            .mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        layout: Layout<'a>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'a, Message, iced::Theme, iced::Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}
