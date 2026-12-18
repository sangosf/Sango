//! A dropdown whose lines can lead with a small picture, which sweeten's
//! pick_list (one `Display` string per line) can't: the save picker puts
//! each save's DS cartridge banner icon before its name.
//!
//! The closed field is a real pick_list, drawn for its look only (its
//! plate, border, hover and arrow) with an empty label, the icon and
//! label drawn over it. A click opens this widget's own menu under it
//! (scrolling when long), drawn like the pick_list's; picking a line,
//! clicking away or Escape closes it. Same shape as the SF3 editor's
//! folder picker (`sango-gamesupport-sf3-ui` `rich_pick_list`).

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{overlay, renderer, Clipboard, Renderer as _, Shell};
use iced::widget::{button, column, image, row, scrollable, text};
use iced::{keyboard, mouse, Alignment, Element, Event, Length, Point, Rectangle, Size, Vector};
use sweeten::widget::overlay::menu;
use sweeten::widget::pick_list;

/// The tallest the open menu gets before it scrolls, in logical pixels.
const MENU_MAX_HEIGHT: f32 = 360.0;

/// One line: its picture (if any), its text, and what picking it sends
/// (`None`: greyed out, not pickable).
pub struct Line<M> {
    pub icon: Option<image::Handle>,
    pub label: String,
    pub on_select: Option<M>,
}

/// The empty label the field's pick_list shows.
#[derive(Clone, PartialEq, Eq)]
struct Blank;

impl std::fmt::Display for Blank {
    fn fmt(&self, _f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        Ok(())
    }
}

/// A picture `size` logical pixels (width, height), centred on the line, or the
/// width of one when there is no picture but other lines have one. It
/// takes (almost) no height in the line: it reaches over the padding
/// instead of making the field and the menu rows thicker than the other
/// pickers. One pixel, not zero: a row draws only the children whose
/// bounds meet the viewport, and an empty rectangle meets nothing.
fn icon_cell<'a, M: 'a>(icon: Option<image::Handle>, size: Option<Size>) -> Option<Element<'a, M>> {
    Some(Element::new(IconCell { handle: icon, size: size? }))
}

struct IconCell {
    handle: Option<image::Handle>,
    size: Size,
}

impl<M> Widget<M, iced::Theme, iced::Renderer> for IconCell {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.size.width), Length::Shrink)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &iced::Renderer, _limits: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(self.size.width, 1.0))
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::image::Renderer as _;
        let Some(handle) = &self.handle else {
            return;
        };
        let at = layout.bounds();
        let centre = at.y + at.height / 2.0;
        // Its corner 1/8 screen pixel past a whole one, as
        // `pixel_snap` places pictures: from exactly half a pixel off the
        // renderer's snap could drop a row of the icon and double another.
        let scale = sango_ui::widgets::pixel_scale();
        let grid = |v: f32| ((v * scale).round() + 0.125) / scale;
        let bounds = Rectangle::new(Point::new(grid(at.x), grid(centre - self.size.height / 2.0)), self.size);
        renderer.draw_image(
            iced::advanced::image::Image {
                handle: handle.clone(),
                filter_method: image::FilterMethod::Nearest,
                rotation: iced::Radians(0.0),
                border_radius: Default::default(),
                opacity: 1.0,
                snap: true,
            },
            bounds,
            *viewport,
        );
    }
}

fn line_content<'a, M: 'a>(icon: Option<image::Handle>, label: String, icon_size: Option<Size>, muted: bool) -> Element<'a, M> {
    let mut label = text(label).size(crate::ui::style::TEXT_BODY).wrapping(text::Wrapping::None);
    if muted {
        label = label.style(super::muted_text_style);
    }
    let mut line = row![].spacing(8).align_y(Alignment::Center);
    if let Some(cell) = icon_cell(icon, icon_size) {
        line = line.push(cell);
    }
    line.push(label).into()
}

/// A dropdown of `lines`, `selected` (icon and label) shown in the field,
/// `placeholder` when nothing is. Icons are drawn at `icon_size` logical
/// pixels; every line gets that much room when any line has an icon.
/// `padding` is the field's and each menu line's, as a pick_list's.
pub fn icon_pick_list<'a, M: Clone + 'a>(
    lines: Vec<Line<M>>,
    selected: Option<(Option<image::Handle>, String)>,
    placeholder: String,
    icon_size: Size,
    padding: [f32; 2],
) -> Element<'a, M> {
    let any_icon = lines.iter().any(|l| l.icon.is_some()) || selected.as_ref().is_some_and(|(i, _)| i.is_some());
    let icon_size = any_icon.then_some(icon_size);
    let field = pick_list(vec![Blank], Some(Blank), |_: Blank| -> M { unreachable!("the field gets no events") })
        .padding(padding)
        .text_size(crate::ui::style::TEXT_BODY)
        .width(Length::Fill)
        .style(super::chunky_pick_list);
    // What the wheel and Up / Down step through: each line's message,
    // from the line showing in the field (found by its label).
    let current = selected
        .as_ref()
        .and_then(|(_, label)| lines.iter().position(|l| &l.label == label));
    let steps: Vec<Option<M>> = lines.iter().map(|l| l.on_select.clone()).collect();
    let label = match selected {
        Some((icon, label)) => line_content(icon, label, icon_size, false),
        None => line_content(None, placeholder, icon_size, true),
    };
    let menu_lines = column(lines.into_iter().map(|line| {
        let muted = line.on_select.is_none();
        button(line_content(line.icon, line.label, icon_size, muted))
            .on_press_maybe(line.on_select)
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
    let menu: Element<'a, M> = scrollable(sango_ui::widgets::scroll_snap(menu_lines)).height(Length::Shrink).into();
    Element::new(IconPickList {
        children: [field.into(), label, menu],
        padding,
        steps,
        current,
    })
}

struct IconPickList<'a, M> {
    /// The field (a pick_list, drawn only), the icon and label over it,
    /// the menu.
    children: [Element<'a, M>; 3],
    padding: [f32; 2],
    /// Each line's message (`None`: greyed out), and the line shown.
    steps: Vec<Option<M>>,
    current: Option<usize>,
}

#[derive(Default)]
struct State {
    open: bool,
}

impl<M: Clone> Widget<M, iced::Theme, iced::Renderer> for IconPickList<'_, M> {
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
        let width = field.size().width;
        let label = self.children[1].as_widget_mut().layout(
            &mut tree.children[1],
            renderer,
            &layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY)),
        );
        // The pick_list's own height: the icon reaches over the padding.
        let size = field.size();
        let y = (size.height - label.size().height) / 2.0;
        let label = label.move_to(Point::new(self.padding[1], y));
        layout::Node::with_children(size, vec![layout::Node::new(size), label])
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
                    border: super::chunky_pick_list(theme, status).border,
                    ..Default::default()
                },
                iced::Color::TRANSPARENT,
            );
        }
        let style = renderer::Style { text_color: super::chunky_pick_list(theme, pick_list::Status::Active).text_color };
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
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        // The wheel over the field and Up / Down step through the lines.
        {
            let state = tree.state.downcast_mut::<State>();
            let over = cursor.is_over(layout.bounds());
            if let Some(steps) = super::dropdown_steps(event, over, state.open) {
                let enabled: Vec<bool> = self.steps.iter().map(Option::is_some).collect();
                if let Some(i) = super::dropdown_step_to(&enabled, self.current, steps) {
                    if let Some(message) = self.steps[i].clone() {
                        shell.publish(message);
                    }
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
    ) -> Option<overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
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
            field_size: bounds.size(),
        })))
    }
}

struct Menu<'a, 'b, M> {
    content: &'b mut Element<'a, M>,
    tree: &'b mut Tree,
    open: &'b mut bool,
    /// The field's bottom left corner, and its size (the menu is as
    /// wide as the field).
    position: Point,
    field_size: Size,
}

impl<M> Menu<'_, '_, M> {
    fn close(&mut self, shell: &mut Shell<'_, M>) {
        *self.open = false;
        shell.invalidate_layout();
        shell.request_redraw();
    }
}

impl<M: Clone> overlay::Overlay<M, iced::Theme, iced::Renderer> for Menu<'_, '_, M> {
    fn layout(&mut self, renderer: &iced::Renderer, bounds: Size) -> layout::Node {
        let width = self.field_size.width;
        // Under the field, or above it when there's more room there.
        let below = (bounds.height - self.position.y).max(0.0);
        let above = (self.position.y - self.field_size.height).max(0.0);
        let room = below.max(above).min(MENU_MAX_HEIGHT);
        let node = self.content.as_widget_mut().layout(
            self.tree,
            renderer,
            &layout::Limits::new(Size::new(width, 0.0), Size::new(width, room)),
        );
        let size = node.size();
        let mut position = self.position;
        if size.height > below && above > below {
            position.y -= self.field_size.height + size.height;
        }
        position.x = position.x.min((bounds.width - size.width).max(0.0));
        let child = node.move_to(Point::ORIGIN);
        layout::Node::with_children(size, vec![child]).move_to(position)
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
        shell: &mut Shell<'_, M>,
    ) {
        let bounds = layout.bounds();
        if let Some(child) = layout.children().next() {
            self.content
                .as_widget_mut()
                .update(self.tree, event, child, cursor, renderer, clipboard, shell, &bounds);
        }
        match event {
            // A line picked (its button fires on release) closes the
            // menu; a greyed-out one leaves it open.
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if cursor.is_over(bounds) && shell.is_event_captured() =>
            {
                self.close(shell);
            }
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
