//! This layer's own widgets, over the shared toolkit in
//! [`tango_ui::widgets`] — re-exported here, so `crate::widgets::*`
//! covers both without call sites caring which side of the boundary a
//! widget lives on. Only what the save editor alone wears is defined
//! here: its sub-tab pill and the data tables' zebra rows.

pub use tango_ui::widgets::*;

use iced::{Element, Theme};
use lucide_icons::Icon;

/// Plain danger-red bullet used beside localized legality errors.
pub fn error_dot<'a, M: 'a>() -> Element<'a, M> {
    iced::widget::text("•")
        .style(|theme: &Theme| iced::widget::text::Style {
            color: Some(theme.palette().danger),
        })
        .into()
}

/// Compact tab pill used by sub-navs (save_view's
/// Navi/Folder/Patch Cards/Auto Battle Data strip, etc).
/// Body-text size, modest padding — meant to sit inside a pane
/// without competing with the global top nav. A legality error adds a
/// danger-red pip at the pill's top-right corner and exposes every localized
/// error in a whole-pill hover tooltip.
pub fn tab_button<'a, M: Clone + 'a>(
    icon: Icon,
    label: String,
    msg: M,
    active: bool,
    legality_errors: Option<&[String]>,
) -> Element<'a, M> {
    use iced::widget::{button, column, container, row, text, tooltip};
    use iced::{Alignment, Length};

    let label = text(label);
    let content = row![icon.widget().size(crate::style::TEXT_BODY), label]
        .spacing(8)
        .align_y(Alignment::Center);
    let button: Element<'a, M> = button(content)
        .padding([6.0, 14.0])
        .style(pill_tab_style(active))
        .on_press(msg)
        .into();

    let Some(errors) = legality_errors.filter(|errors| !errors.is_empty()) else {
        return button;
    };
    let button = pill_tab_badge(button, |theme| theme.palette().danger);
    let mut error_list = column![].spacing(5);
    for error in errors {
        error_list = error_list.push(
            row![
                error_dot::<M>(),
                text(error.clone())
                    .size(crate::style::TEXT_CAPTION)
                    .width(Length::Fixed(360.0)),
            ]
            .spacing(6)
            .align_y(Alignment::Start),
        );
    }
    tooltip(
        button,
        container(error_list).padding(8).style(tooltip_chrome),
        tooltip::Position::FollowCursor,
    )
    .gap(8)
    .into()
}

/// Zebra row style for data tables. Odd rows get a faint text-
/// tinted wash (alpha 0.05 dark / 0.04 light); even rows are
/// transparent and show the pane plate. Flat — no rounded corners
/// — since rows sit flush against the pane edges and rounded
/// per-row corners look like accidental indents.
pub fn zebra_row(idx: usize) -> impl Fn(&Theme) -> iced::widget::container::Style {
    move |theme: &Theme| {
        let p = theme.extended_palette();
        let text = theme.palette().text;
        let stripe = if idx % 2 == 1 {
            Some(iced::Background::Color(iced::Color {
                a: if p.is_dark { 0.05 } else { 0.04 },
                ..text
            }))
        } else {
            None
        };
        iced::widget::container::Style {
            background: stripe,
            text_color: Some(text),
            ..Default::default()
        }
    }
}

/// A list (a column of rows `row_gap` apart) whose gaps belong to the
/// rows beside them, split midway: a cursor in a gap reaches the nearer
/// row as if it were on that row's edge, so moving down the list goes
/// straight from one row's flyout to the next instead of dropping it in
/// the gap between, which flickers. Nothing moves; the gaps still show.
pub fn hover_gaps<'a, M: 'a>(list: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(HoverGaps { content: list.into() })
}

struct HoverGaps<'a, M> {
    content: Element<'a, M>,
}

impl<M> HoverGaps<'_, M> {
    /// `cursor` moved onto the nearer row's edge when it's in a gap
    /// between two of the list's rows (`list` the column's layout).
    fn snapped(list: iced::advanced::Layout<'_>, cursor: iced::mouse::Cursor) -> iced::mouse::Cursor {
        use iced::mouse::Cursor;
        let Cursor::Available(at) = cursor else {
            return cursor;
        };
        if !list.bounds().contains(at) {
            return cursor;
        }
        let rows: Vec<iced::Rectangle> = list.children().map(|r| r.bounds()).collect();
        if rows.iter().any(|r| r.contains(at)) {
            return cursor;
        }
        // The rows just above and just below, both under the cursor's x.
        let across = |r: &&iced::Rectangle| r.x <= at.x && at.x < r.x + r.width;
        let above = rows
            .iter()
            .filter(across)
            .filter(|r| r.y + r.height <= at.y)
            .max_by(|a, b| (a.y + a.height).total_cmp(&(b.y + b.height)));
        let below = rows.iter().filter(across).filter(|r| r.y > at.y).min_by(|a, b| a.y.total_cmp(&b.y));
        let (Some(above), Some(below)) = (above, below) else {
            return cursor;
        };
        let (top, bottom) = (above.y + above.height, below.y);
        // Only a list's own gaps, not a wider space between its parts.
        if bottom - top > 2.0 * row_gap() + 1e-3 {
            return cursor;
        }
        let y = if at.y < (top + bottom) / 2.0 {
            top - 0.01
        } else {
            bottom
        };
        Cursor::Available(iced::Point::new(at.x, y))
    }
}

impl<M> iced::advanced::Widget<M, Theme, iced::Renderer> for HoverGaps<'_, M> {
    fn children(&self) -> Vec<iced::advanced::widget::Tree> {
        vec![iced::advanced::widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut iced::advanced::widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> iced::Size<iced::Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> iced::Size<iced::Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        iced::advanced::layout::Node::with_children(child.size(), vec![child])
    }

    fn draw(
        &self,
        tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        let Some(list) = layout.children().next() else {
            return;
        };
        let cursor = Self::snapped(list, cursor);
        self.content
            .as_widget()
            .draw(&tree.children[0], renderer, theme, style, list, cursor, viewport);
    }

    fn operate(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        if let Some(list) = layout.children().next() {
            self.content
                .as_widget_mut()
                .operate(&mut tree.children[0], list, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        event: &iced::Event,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, M>,
        viewport: &iced::Rectangle,
    ) {
        let Some(list) = layout.children().next() else {
            return;
        };
        let cursor = Self::snapped(list, cursor);
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            list,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
        renderer: &iced::Renderer,
    ) -> iced::mouse::Interaction {
        let Some(list) = layout.children().next() else {
            return iced::mouse::Interaction::None;
        };
        let cursor = Self::snapped(list, cursor);
        self.content
            .as_widget()
            .mouse_interaction(&tree.children[0], list, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &iced::Rectangle,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, M, Theme, iced::Renderer>> {
        let list = layout.children().next()?;
        self.content
            .as_widget_mut()
            .overlay(&mut tree.children[0], list, renderer, viewport, translation)
    }
}

/// Normal library-row chrome with danger-red text for enabled palette choices
/// that would introduce an editor error.
pub fn danger_text_list_item(
    idx: usize,
) -> impl Fn(&Theme, iced::widget::button::Status) -> iced::widget::button::Style {
    move |theme: &Theme, status: iced::widget::button::Status| {
        let mut style = tango_ui::widgets::list_item(false, idx)(theme, status);
        style.text_color = theme.palette().danger;
        style
    }
}

/// Draws `content` moved by under a screen pixel so its top left corner
/// sits 1/8 screen pixel past a whole one. The GPU snaps an image's
/// corners to the pixel grid but samples it from the unsnapped spot;
/// exactly half a pixel off, a 1:1 picture loses one row and doubles
/// another (a 3 px gap drawn as 2). Layouts at 125% land on quarter
/// screen pixels, which from 1/8 never round to a half. Only the drawing
/// moves; layout and hit areas stay.
pub fn pixel_snap<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(PixelSnap { content: content.into() })
}

struct PixelSnap<'a, M> {
    content: Element<'a, M>,
}

impl<M> iced::advanced::Widget<M, Theme, iced::Renderer> for PixelSnap<'_, M> {
    fn children(&self) -> Vec<iced::advanced::widget::Tree> {
        vec![iced::advanced::widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut iced::advanced::widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> iced::Size<iced::Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> iced::Size<iced::Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let scale = pixel_scale();
        let at = layout.bounds().position();
        let nudge = |v: f32| ((v * scale).round() + 0.125 - v * scale) / scale;
        renderer.with_translation(iced::Vector::new(nudge(at.x), nudge(at.y)), |renderer| {
            self.content
                .as_widget()
                .draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
        });
    }

    fn operate(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }
}
