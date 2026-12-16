//! Glides a horizontal `scrollable` by a requested distance instead of
//! jumping: the sub-tab strip's arrow buttons. Wraps the scrollable and
//! leaves everything else to it.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::operation::{Operation, Scrollable};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{overlay, renderer, Clipboard, Shell};
use iced::time::Instant;
use iced::widget::scrollable::AbsoluteOffset;
use iced::{mouse, window, Element, Event, Length, Rectangle, Size, Vector};

/// How long one glide takes, in seconds.
const DURATION: f32 = 0.22;

/// Wraps `scrollable`. `nudge` is a request counter and a distance: each
/// time the counter changes, the strip glides by that distance (added to
/// whatever a running glide still has to go).
pub fn smooth_scroll<'a, Message: 'a>(scrollable: impl Into<Element<'a, Message>>, nudge: (u32, f32)) -> Element<'a, Message> {
    Element::new(SmoothScroll {
        content: scrollable.into(),
        nudge,
    })
}

struct SmoothScroll<'a, Message> {
    content: Element<'a, Message>,
    nudge: (u32, f32),
}

struct State {
    /// The request counter last acted on.
    seen: u32,
    glide: Option<Glide>,
}

struct Glide {
    start: Option<Instant>,
    total: f32,
    applied: f32,
}

/// Ease-out cubic: quick off the mark, settling into place.
fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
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
        state.scroll_by(AbsoluteOffset { x: self.0, y: 0.0 }, bounds, content_bounds);
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for SmoothScroll<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        // A strip that's just appeared doesn't replay an old request.
        tree::State::new(State {
            seen: self.nudge.0,
            glide: None,
        })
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

        let state = tree.state.downcast_mut::<State>();
        if state.seen != self.nudge.0 {
            state.seen = self.nudge.0;
            let left = state.glide.as_ref().map_or(0.0, |g| g.total - g.applied);
            state.glide = Some(Glide {
                start: None,
                total: left + self.nudge.1,
                applied: 0.0,
            });
            shell.request_redraw();
        }

        // A wheel scroll takes over from a running glide.
        if matches!(event, Event::Mouse(mouse::Event::WheelScrolled { .. })) && cursor.is_over(layout.bounds()) {
            state.glide = None;
            return;
        }

        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return;
        };
        let Some(glide) = state.glide.as_mut() else {
            return;
        };
        let start = *glide.start.get_or_insert(*now);
        let t = (now.saturating_duration_since(start).as_secs_f32() / DURATION).min(1.0);
        let target = glide.total * ease(t);
        let step = target - glide.applied;
        glide.applied = target;
        let done = t >= 1.0;
        if done {
            state.glide = None;
        }
        if step != 0.0 {
            self.content
                .as_widget_mut()
                .operate(&mut tree.children[0], layout, renderer, &mut ScrollBy(step));
        }
        // One more frame after the last step too, so the scrollable reports
        // where it ended (the edge fades and arrows follow that).
        shell.request_redraw();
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
