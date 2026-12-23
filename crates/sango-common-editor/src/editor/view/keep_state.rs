//! Keeps a view's widget state while the view is off screen: above all,
//! where each of its panes is scrolled to.
//!
//! iced drops a widget's state with the widget, so the save editor came
//! back from the Patches Selection screen (which takes its place) and
//! from the app's other tabs with every pane scrolled to the top.
//! Wrapped in [`keep_state`], the state is put aside instead, and taken
//! up again when the same view returns.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{overlay, renderer, Clipboard, Shell};
use iced::widget::Id;
use iced::{mouse, Element, Event, Length, Rectangle, Size, Vector};
use std::cell::RefCell;

thread_local! {
    /// The state put aside, and the view it's of. One is enough: only the
    /// Play tab's editor is kept.
    static ASIDE: RefCell<Option<(Id, Tree)>> = const { RefCell::new(None) };
}

/// `content` with its state kept while it's off screen. `id` says which
/// view it is: the state goes back only to a view with the same one.
pub fn keep_state<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
    id: Id,
) -> Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: renderer::Renderer + 'a,
{
    Element::new(KeepState {
        content: content.into(),
        id,
    })
}

struct KeepState<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    id: Id,
}

/// The content's state while it's on screen, put aside when dropped.
struct Shown {
    id: Id,
    /// `None` until the first layout. By then the whole window's widgets
    /// have been compared with the last frame's, so an old copy of this
    /// view elsewhere in the window (an animation wrapped around it) has
    /// been dropped, and its state is there to take.
    content: Option<Tree>,
}

impl Drop for Shown {
    fn drop(&mut self) {
        if let Some(content) = self.content.take() {
            // Nothing to keep it for once the window's thread ends.
            let _ = ASIDE.try_with(|aside| aside.replace(Some((self.id.clone(), content))));
        }
    }
}

/// The state put aside for the view `id`, if it's that view's.
fn take_aside(id: &Id) -> Option<Tree> {
    ASIDE
        .with(|aside| aside.borrow_mut().take_if(|(of, _)| of == id))
        .map(|(_, content)| content)
}

fn shown(tree: &Tree) -> Option<&Tree> {
    tree.state.downcast_ref::<Shown>().content.as_ref()
}

fn shown_mut(tree: &mut Tree) -> Option<&mut Tree> {
    tree.state.downcast_mut::<Shown>().content.as_mut()
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for KeepState<'_, Message, Theme, Renderer>
where
    Renderer: renderer::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Shown>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Shown {
            id: self.id.clone(),
            content: None,
        })
    }

    fn diff(&self, tree: &mut Tree) {
        let shown = tree.state.downcast_mut::<Shown>();
        shown.id = self.id.clone();
        if let Some(content) = &mut shown.content {
            content.diff(&self.content);
        }
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let content = tree
            .state
            .downcast_mut::<Shown>()
            .content
            .get_or_insert_with(|| match take_aside(&self.id) {
                Some(mut content) => {
                    content.diff(&self.content);
                    content
                }
                None => Tree::new(&self.content),
            });
        self.content.as_widget_mut().layout(content, renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if let Some(content) = shown(tree) {
            self.content
                .as_widget()
                .draw(content, renderer, theme, style, layout, cursor, viewport);
        }
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        if let Some(content) = shown_mut(tree) {
            self.content
                .as_widget_mut()
                .operate(content, layout, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Some(content) = shown_mut(tree) {
            self.content
                .as_widget_mut()
                .update(content, event, layout, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        shown(tree).map_or(mouse::Interaction::None, |content| {
            self.content
                .as_widget()
                .mouse_interaction(content, layout, cursor, viewport, renderer)
        })
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(shown_mut(tree)?, layout, renderer, viewport, translation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::advanced::widget::operation::Scrollable;
    use iced::widget::scrollable::AbsoluteOffset;
    use iced::widget::{container, scrollable, Space};

    type View = Element<'static, (), iced::Theme, iced_tiny_skia::Renderer>;

    /// Scrolls the pane by `by`, and notes how far down it was before.
    struct Scroll {
        by: f32,
        was: f32,
    }

    impl Operation for Scroll {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }

        fn scrollable(
            &mut self,
            _id: Option<&Id>,
            bounds: Rectangle,
            content_bounds: Rectangle,
            translation: Vector,
            state: &mut dyn Scrollable,
        ) {
            self.was = translation.y;
            state.scroll_by(AbsoluteOffset { x: 0.0, y: self.by }, bounds, content_bounds);
        }
    }

    fn editor(id: &Id) -> View {
        keep_state(scrollable(Space::new().width(100).height(1000)).height(100), id.clone())
    }

    /// One frame of the window showing `view`, scrolled by `by`: how far
    /// down it was scrolled before.
    fn frame(window: &mut Tree, mut view: View, by: f32) -> f32 {
        window.diff(&view);
        let renderer = iced_tiny_skia::Renderer::new(iced::Font::DEFAULT, iced::Pixels(16.0));
        let limits = layout::Limits::new(Size::ZERO, Size::new(200.0, 200.0));
        let node = view.as_widget_mut().layout(window, &renderer, &limits);
        let mut scroll = Scroll { by, was: 0.0 };
        view.as_widget_mut()
            .operate(window, Layout::new(&node), &renderer, &mut scroll);
        scroll.was
    }

    #[test]
    fn a_view_comes_back_where_it_was_scrolled() {
        let id = Id::unique();
        let mut window = Tree::empty();
        frame(&mut window, editor(&id), 300.0);
        frame(&mut window, Space::new().into(), 0.0);
        assert_eq!(frame(&mut window, editor(&id), 0.0), 300.0);
    }

    #[test]
    fn another_view_starts_at_the_top() {
        let mut window = Tree::empty();
        frame(&mut window, editor(&Id::unique()), 300.0);
        frame(&mut window, Space::new().into(), 0.0);
        assert_eq!(frame(&mut window, editor(&Id::unique()), 0.0), 0.0);
    }

    #[test]
    fn a_view_swapped_on_screen_keeps_its_scroll() {
        let mut window = Tree::empty();
        frame(&mut window, editor(&Id::unique()), 300.0);
        assert_eq!(frame(&mut window, editor(&Id::unique()), 0.0), 300.0);
    }

    #[test]
    fn a_view_moved_in_the_window_keeps_its_scroll() {
        let id = Id::unique();
        let mut window = Tree::empty();
        frame(&mut window, editor(&id), 300.0);
        let moved = iced::widget::row![container(Space::new()), editor(&id)];
        assert_eq!(frame(&mut window, moved.into(), 0.0), 300.0);
    }
}
