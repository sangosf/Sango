//! A dropdown whose lines can mix colors, which sweeten's pick_list (one
//! `Display` string per line) can't: the Folder tab's folder picker
//! draws a Transformation Archive folder's name red and its "(Equipped)"
//! mark in the normal color.
//!
//! The closed field is a real pick_list, drawn for its look only (its
//! plate, border, hover and arrow) with an empty label, the colored
//! label drawn over it. A click opens a scrollable menu beside the field.
//! Picking a line, clicking away or Escape closes it.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{overlay, renderer, Clipboard, Renderer as _, Shell};
use iced::widget::{button, column, row, scrollable, text};
use iced::{keyboard, mouse, Element, Event, Length, Point, Rectangle, Size, Vector};
use sweeten::widget::overlay::menu;
use sweeten::widget::pick_list;
use sango_gamesupport_common_ui::editor::view::Action;
use sango_gamesupport_common_ui::editor::view::folder::game_picture_size_down;
use sango_gamesupport_common_ui::widgets;

/// A color that follows the theme (light or dark).
pub type ThemeColor = fn(&iced::Theme) -> iced::Color;

/// A run of a line's text, in `color` or the line's own; or, with
/// `picture`, a game picture (width, height, handle) at whole screen
/// pixels, its text empty.
pub struct Span {
    pub text: String,
    pub color: Option<ThemeColor>,
    pub picture: Option<(u32, u32, iced::widget::image::Handle)>,
}

impl Span {
    /// Text in the line's own color.
    pub fn plain(text: impl Into<String>) -> Self {
        Span { text: text.into(), color: None, picture: None }
    }
}

/// The empty label the field's pick_list shows.
#[derive(Clone, PartialEq, Eq)]
struct Blank;

impl std::fmt::Display for Blank {
    fn fmt(&self, _f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Ok(())
    }
}

fn spans<'a>(line: Vec<Span>, size: f32, down: u32) -> Element<'a, Action> {
    row(line.into_iter().map(|s| {
        if let Some(picture) = s.picture {
            return sango_gamesupport_common_ui::editor::view::folder::game_picture_down(picture, down);
        }
        let t = text(s.text).size(size);
        match s.color {
            Some(c) => t.style(move |theme: &iced::Theme| iced::widget::text::Style { color: Some(c(theme)) }).into(),
            None => t.into(),
        }
    }))
    .align_y(iced::Alignment::Center)
    .into()
}

/// A width that fits the longest of `lines` at `text_size`, with the
/// field's padding and arrow: an estimate (wide CJK characters a full
/// em, others about 0.6 of one), so a long name or "(Equipped)" isn't cut.
pub fn fit_width(lines: &[Vec<Span>], text_size: f32, padding: [f32; 2]) -> f32 {
    fit_width_down(lines, text_size, padding, 0)
}

/// [`fit_width`] for pictures `down` multiples smaller.
pub fn fit_width_down(lines: &[Vec<Span>], text_size: f32, padding: [f32; 2], down: u32) -> f32 {
    let em = |c: char| if (c as u32) >= 0x2e80 { 1.0 } else { 0.6 };
    let longest = lines
        .iter()
        .map(|line| {
            let pictures: f32 = line.iter().filter_map(|s| s.picture.as_ref()).map(|p| (game_picture_size_down(p.0, p.1, down).0 + 4.0) / text_size).sum();
            line.iter().flat_map(|s| s.text.chars()).map(em).sum::<f32>() + pictures
        })
        .fold(0.0, f32::max);
    (longest * text_size + 2.0 * padding[1] + text_size * 2.0).ceil()
}

/// A dropdown of `lines`, `selected` shown in the field; a line picked
/// sends `on_select` with its index.
pub fn rich_pick_list<'a>(
    lines: Vec<Vec<Span>>,
    selected: Vec<Span>,
    on_select: impl Fn(usize) -> Action,
    width: f32,
    padding: [f32; 2],
    text_size: f32,
) -> Element<'a, Action> {
    rich_pick_list_down(lines, selected, on_select, width, padding, text_size, 0)
}

/// [`rich_pick_list`] with its pictures `down` whole multiples smaller
/// than the element icons' (never under 1×), for a small field.
pub fn rich_pick_list_down<'a>(
    lines: Vec<Vec<Span>>,
    selected: Vec<Span>,
    on_select: impl Fn(usize) -> Action,
    width: f32,
    padding: [f32; 2],
    text_size: f32,
    down: u32,
) -> Element<'a, Action> {
    // A picture taller than the text (the equipped folder's "E", scaled
    // as the element icons are) gets the field and menu lines tall
    // enough for it, with a pixel to spare each side.
    let tallest = lines
        .iter()
        .chain(std::iter::once(&selected))
        .flatten()
        .filter_map(|s| s.picture.as_ref())
        .map(|p| game_picture_size_down(p.0, p.1, down).1)
        .fold(0.0, f32::max);
    let padding = [padding[0].max((tallest + 2.0 - text_size * 1.3) / 2.0), padding[1]];
    let field = pick_list(vec![Blank], Some(Blank), |_| Action::ShowFolder(0))
        .padding(padding)
        .text_size(text_size)
        .width(Length::Fixed(width))
        .style(widgets::chunky_pick_list);
    // What the wheel and Up / Down step through: every line, from the
    // one showing in the field (found by its text).
    let joined = |line: &[Span]| line.iter().map(|s| s.text.as_str()).collect::<String>();
    let current = {
        let shown = joined(&selected);
        lines.iter().position(|l| joined(l) == shown)
    };
    let steps: Vec<Action> = (0..lines.len()).map(&on_select).collect();
    let label = spans(selected, text_size, down);
    let menu_lines = column(lines.into_iter().enumerate().map(|(i, line)| {
        button(spans(line, text_size, down))
            .on_press(on_select(i))
            .padding(padding)
            .width(Length::Fill)
            .style(|theme: &iced::Theme, status| {
                let style = menu::default(theme);
                let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: hovered.then_some(style.selected_background),
                    text_color: if hovered { style.selected_text_color } else { style.text_color },
                    ..Default::default()
                }
            })
            .into()
    }))
    .width(Length::Fill);
    let menu = scrollable(menu_lines).width(Length::Fixed(width));
    Element::new(RichPickList {
        children: [field.into(), label, menu.into()],
        padding_left: padding[1],
        steps,
        current,
    })
}

struct RichPickList<'a> {
    /// The field (a pick_list, drawn only), the colored label over it,
    /// the menu.
    children: [Element<'a, Action>; 3],
    padding_left: f32,
    /// Each line's message, and the line shown.
    steps: Vec<Action>,
    current: Option<usize>,
}

#[derive(Default)]
struct State {
    open: bool,
    /// A touchpad's scroll not yet a whole line.
    wheel_pixels: f32,
}

impl Widget<Action, iced::Theme, iced::Renderer> for RichPickList<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.children.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.children);
    }

    fn size(&self) -> Size<Length> {
        self.children[0].as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let field = self.children[0].as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        let size = field.size();
        let label = self.children[1]
            .as_widget_mut()
            .layout(&mut tree.children[1], renderer, &layout::Limits::new(Size::ZERO, size));
        let y = ((size.height - label.size().height) / 2.0).max(0.0);
        let label = label.move_to(Point::new(self.padding_left, y));
        layout::Node::with_children(size, vec![field, label])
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
        let mut children = layout.children();
        let (Some(field), Some(label)) = (children.next(), children.next()) else {
            return;
        };
        let open = tree.state.downcast_ref::<State>().open;
        self.children[0]
            .as_widget()
            .draw(&tree.children[0], renderer, theme, style, field, cursor, viewport);
        // The field's pick_list gets no events, so it never takes its
        // hovered or open look: its border drawn over it here instead.
        let hovered = cursor.is_over(field.bounds());
        let status = if open {
            Some(pick_list::Status::Opened { is_hovered: hovered })
        } else if hovered {
            Some(pick_list::Status::Hovered)
        } else {
            None
        };
        if let Some(status) = status {
            renderer.fill_quad(
                renderer::Quad {
                    bounds: field.bounds(),
                    border: widgets::chunky_pick_list(theme, status).border,
                    ..Default::default()
                },
                iced::Color::TRANSPARENT,
            );
        }
        let style = renderer::Style { text_color: widgets::chunky_pick_list(theme, pick_list::Status::Active).text_color };
        self.children[1]
            .as_widget()
            .draw(&tree.children[1], renderer, theme, &style, label, cursor, viewport);
    }

    fn operate(&mut self, _tree: &mut Tree, _layout: Layout<'_>, _renderer: &iced::Renderer, _operation: &mut dyn Operation) {}

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &iced::Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Action>,
        _viewport: &Rectangle,
    ) {
        // The wheel over the field and Up / Down step through the lines.
        {
            let state = tree.state.downcast_mut::<State>();
            let over = cursor.is_over(layout.bounds());
            if let Some(steps) = widgets::dropdown_steps(event, over, state.open, &mut state.wheel_pixels) {
                let enabled = vec![true; self.steps.len()];
                if let Some(i) = widgets::dropdown_step_to(&enabled, self.current, steps) {
                    shell.publish(self.steps[i].clone());
                }
                shell.capture_event();
                return;
            }
        }
        // The field's pick_list gets no events: its own menu never opens.
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event {
            if cursor.is_over(layout.bounds()) {
                let state = tree.state.downcast_mut::<State>();
                state.open = !state.open;
                shell.capture_event();
                shell.invalidate_layout();
                shell.request_redraw();
            }
        }
        if let Event::Mouse(mouse::Event::CursorMoved { .. }) = event {
            // The field's hover look follows the mouse.
            shell.request_redraw();
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        _renderer: &iced::Renderer,
        _viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Action, iced::Theme, iced::Renderer>> {
        let Tree { state, children, .. } = tree;
        let state = state.downcast_mut::<State>();
        if !state.open {
            return None;
        }
        let bounds = layout.bounds();
        let [_, _, menu] = &mut self.children;
        Some(overlay::Element::new(Box::new(Menu {
            content: menu,
            tree: &mut children[2],
            open: &mut state.open,
            position: Point::new(bounds.x, bounds.y + bounds.height) + translation,
            field_height: bounds.height,
        })))
    }
}

struct Menu<'a, 'b> {
    content: &'b mut Element<'a, Action>,
    tree: &'b mut Tree,
    open: &'b mut bool,
    /// The field's bottom left corner.
    position: Point,
    field_height: f32,
}

impl Menu<'_, '_> {
    fn close(&mut self, shell: &mut Shell<'_, Action>) {
        *self.open = false;
        shell.invalidate_layout();
        shell.request_redraw();
    }
}

impl overlay::Overlay<Action, iced::Theme, iced::Renderer> for Menu<'_, '_> {
    fn layout(&mut self, renderer: &iced::Renderer, bounds: Size) -> layout::Node {
        let above = (self.position.y - self.field_height).clamp(0.0, bounds.height);
        let below = self.position.y.clamp(0.0, bounds.height);
        let space_below = bounds.height - below;
        let available = Size::new(bounds.width, space_below.max(above));
        let node = self.content.as_widget_mut().layout(
            self.tree,
            renderer,
            &layout::Limits::new(Size::ZERO, available),
        );
        let size = node.size();
        // Prefer below when it fits. Longer menus scroll on the roomier side.
        let y = if size.height <= space_below { below } else { (above - size.height).max(0.0) };
        let x = self.position.x.clamp(0.0, (bounds.width - size.width).max(0.0));
        layout::Node::with_children(size, vec![node]).move_to(Point::new(x, y))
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
        let menu_style = menu::default(theme);
        renderer.fill_quad(
            renderer::Quad {
                bounds,
                border: menu_style.border,
                shadow: menu_style.shadow,
                ..Default::default()
            },
            menu_style.background,
        );
        if let Some(child) = layout.children().next() {
            self.content
                .as_widget()
                .draw(self.tree, renderer, theme, style, child, cursor, &bounds);
        }
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Action>,
    ) {
        let bounds = layout.bounds();
        if let Some(child) = layout.children().next() {
            let mut messages = Vec::new();
            let mut menu_shell = Shell::new(&mut messages);
            self.content
                .as_widget_mut()
                .update(self.tree, event, child, cursor, renderer, clipboard, &mut menu_shell, &bounds);
            let selected = !menu_shell.is_empty();
            shell.merge(menu_shell, |action| action);
            if selected {
                self.close(shell);
                shell.capture_event();
                return;
            }
        }
        match event {
            // A click away closes it, and does nothing else.
            Event::Mouse(mouse::Event::ButtonPressed(_)) if !cursor.is_over(bounds) => {
                self.close(shell);
                shell.capture_event();
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) => {
                self.close(shell);
                shell.capture_event();
            }
            Event::Mouse(_) if cursor.is_over(bounds) => shell.capture_event(),
            _ => {}
        }
    }

    fn mouse_interaction(&self, layout: Layout<'_>, cursor: mouse::Cursor, renderer: &iced::Renderer) -> mouse::Interaction {
        let bounds = layout.bounds();
        layout.children().next().map_or(mouse::Interaction::None, |child| {
            self.content
                .as_widget()
                .mouse_interaction(self.tree, child, cursor, &bounds, renderer)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::advanced::renderer::Headless;
    use sango_gamesupport_common_ui::style::{CONTROL_PADDING, TEXT_BODY};

    #[test]
    fn archive_size_menu_fits_and_can_select_the_last_row() {
        let renderer = iced::futures::executor::block_on(iced::Renderer::new(
            iced::Font::DEFAULT,
            iced::Pixels(TEXT_BODY),
            Some("tiny-skia"),
        ))
        .unwrap();
        let span = |i| Span::plain(format!("Archive {i}"));
        let mut picker = rich_pick_list(
            (0..31).map(|i| vec![span(i)]).collect(),
            vec![span(0)],
            Action::ShowFolder,
            180.0,
            CONTROL_PADDING,
            TEXT_BODY,
        );
        let viewport = Rectangle::with_size(Size::new(600.0, 420.0));
        let mut tree = Tree::new(picker.as_widget());
        let field = picker.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, viewport.size()),
        );
        assert!((field.size().height - crate::BAR_CONTROL_HEIGHT).abs() < 0.1);
        let field = field.move_to(Point::new(490.0, 155.0));
        tree.state.downcast_mut::<State>().open = true;
        let mut overlay = picker
            .as_widget_mut()
            .overlay(&mut tree, Layout::new(&field), &renderer, &viewport, Vector::ZERO)
            .unwrap();
        let menu = overlay.as_overlay_mut().layout(&renderer, viewport.size());
        let bounds = menu.bounds();
        assert!(bounds.height > 100.0);
        assert!(bounds.y >= field.bounds().y + field.bounds().height - 0.1);
        assert!(bounds.y + bounds.height <= viewport.height + 0.1);
        assert!(bounds.x + bounds.width <= viewport.width + 0.1);

        let cursor = mouse::Cursor::Available(Point::new(bounds.x + 15.0, bounds.y + bounds.height - 5.0));
        let mut messages = Vec::new();
        let mut shell = Shell::new(&mut messages);
        for event in [
            mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y: -100.0 } },
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Event::ButtonReleased(mouse::Button::Left),
        ] {
            overlay.as_overlay_mut().update(
                &Event::Mouse(event),
                Layout::new(&menu),
                cursor,
                &renderer,
                &mut iced::advanced::clipboard::Null,
                &mut shell,
            );
        }
        assert!(matches!(messages.as_slice(), [Action::ShowFolder(30)]));
        drop(overlay);
        assert!(!tree.state.downcast_ref::<State>().open);
    }
}

