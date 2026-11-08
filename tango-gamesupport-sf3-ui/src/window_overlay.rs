//! A screen of its own: content drawn over the whole app window, the way
//! a launched game takes the window, instead of inside its tab. The
//! widget itself takes no room where it sits; its content lives in an
//! overlay laid out at the window's size, on the editor's plate color
//! (what the tab body stands on), and takes the window's mouse events and
//! cursor so nothing under it reacts.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, Widget};
use iced::advanced::{overlay, renderer, Clipboard, Renderer as _, Shell};
use iced::{mouse, Element, Event, Length, Rectangle, Size, Vector};
use tango_gamesupport_common_ui::widgets;

/// `content` over the whole window, see the module docs.
pub fn window_overlay<'a, Message: 'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    Element::new(WindowOverlay { content: content.into() })
}

struct WindowOverlay<'a, Message> {
    content: Element<'a, Message>,
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for WindowOverlay<'_, Message> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, _limits: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::ZERO)
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }

    fn overlay<'a>(
        &'a mut self,
        tree: &'a mut Tree,
        _layout: Layout<'a>,
        _renderer: &iced::Renderer,
        _viewport: &Rectangle,
        _translation: Vector,
    ) -> Option<overlay::Element<'a, Message, iced::Theme, iced::Renderer>> {
        Some(overlay::Element::new(Box::new(Screen {
            content: &mut self.content,
            tree: &mut tree.children[0],
        })))
    }
}

struct Screen<'a, 'b, Message> {
    content: &'b mut Element<'a, Message>,
    tree: &'b mut Tree,
}

impl<Message> overlay::Overlay<Message, iced::Theme, iced::Renderer> for Screen<'_, '_, Message> {
    fn layout(&mut self, renderer: &iced::Renderer, bounds: Size) -> layout::Node {
        let child = self
            .content
            .as_widget_mut()
            .layout(self.tree, renderer, &layout::Limits::new(bounds, bounds));
        layout::Node::with_children(bounds, vec![child])
    }

    fn draw(
        &self,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        let bounds = layout.bounds();
        renderer.fill_quad(
            renderer::Quad { bounds, ..Default::default() },
            widgets::plate_color(theme),
        );
        if let Some(child) = layout.children().next() {
            self.content
                .as_widget()
                .draw(self.tree, renderer, theme, style, child, cursor, &bounds);
        }
    }

    fn operate(&mut self, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        if let Some(child) = layout.children().next() {
            self.content.as_widget_mut().operate(self.tree, child, renderer, operation);
        }
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) {
        let bounds = layout.bounds();
        if let Some(child) = layout.children().next() {
            self.content
                .as_widget_mut()
                .update(self.tree, event, child, cursor, renderer, clipboard, shell, &bounds);
        }
        // The screen is opaque: what's under it gets no mouse events.
        if matches!(event, Event::Mouse(_) | Event::Touch(_)) {
            shell.capture_event();
        }
    }

    fn mouse_interaction(&self, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer) -> mouse::Interaction {
        let bounds = layout.bounds();
        let interaction = layout.children().next().map_or(mouse::Interaction::None, |child| {
            self.content
                .as_widget()
                .mouse_interaction(self.tree, child, cursor, &bounds, renderer)
        });
        // None would hand the cursor to the widgets under the screen
        // (iced asks them when an overlay has no opinion), so over the
        // screen's blank parts it is the plain arrow.
        if interaction == mouse::Interaction::None && cursor.is_over(bounds) {
            mouse::Interaction::Idle
        } else {
            interaction
        }
    }

    fn overlay<'c>(
        &'c mut self,
        layout: Layout<'c>,
        renderer: &iced::Renderer,
    ) -> Option<overlay::Element<'c, Message, iced::Theme, iced::Renderer>> {
        let bounds = layout.bounds();
        let child = layout.children().next()?;
        self.content
            .as_widget_mut()
            .overlay(self.tree, child, renderer, &bounds, Vector::ZERO)
    }
}
