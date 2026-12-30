//! Labeled option rows and the [`Choice`] a pick list shows.

use super::*;

/// A pick_list option: a value paired with a pre-resolved display
/// label. The picker renders options via `Display`, which can't reach
/// the language or any other formatting context, so labels are built
/// when the option list is constructed. Equality is by value only, so
/// selection-matching survives label differences (e.g. a favorites
/// star prefix).
#[derive(Clone, Debug)]
pub struct Choice<T> {
    pub value: T,
    pub label: String,
}

impl<T> Choice<T> {
    pub fn new(value: T, label: impl Into<String>) -> Self {
        Self {
            value,
            label: label.into(),
        }
    }
}

impl<T: PartialEq> PartialEq for Choice<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T> std::fmt::Display for Choice<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// A caption label stacked over a control — the "form row" shape
/// used by the welcome screen (settings rows use [`option_row`]).
pub fn labeled<'a, M: Clone + 'a>(label: String, ctrl: impl Into<Element<'a, M>>) -> Element<'a, M> {
    sweeten::widget::column![text(label).size(TEXT_CAPTION).style(muted_text_style), ctrl.into(),]
        .spacing(4)
        .into()
}

/// Fixed height of every [`option_row`] — one slot size whatever
/// the control (a text input, a picker, a bare checkbox), so a
/// settings pane reads as an even options list, not a form whose
/// rows breathe with their contents.
const OPTION_ROW_HEIGHT: f32 = 40.0;

/// A full-width "options screen" row: label on the left, control
/// hugging the right edge, every row exactly
/// [`OPTION_ROW_HEIGHT`] tall — the console-menu shape, not a
/// desktop form's caption-over-control. The label is body-sized
/// ink (not a muted caption): on an options screen the setting's
/// name IS the row, not an annotation on it.
pub fn option_row<'a, M: 'a>(label: String, ctrl: impl Into<Element<'a, M>>) -> Element<'a, M> {
    row![
        text(label).size(TEXT_BODY),
        iced::widget::space::horizontal(),
        ctrl.into(),
    ]
    .spacing(12)
    .padding([0, 10])
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .height(Length::Fixed(OPTION_ROW_HEIGHT))
    .into()
}

/// [`option_row`] for a label too long for a narrow window: it wraps
/// beside the control, which stays in line with the other rows'.
pub fn option_row_wrapped<'a, M: 'a>(label: String, ctrl: impl Into<Element<'a, M>>) -> Element<'a, M> {
    row![text(label).size(TEXT_BODY).width(Length::Fill), ctrl.into()]
        .spacing(12)
        .padding([0, 10])
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .height(Length::Fixed(OPTION_ROW_HEIGHT))
        .into()
}

/// [`option_row`] for a control that takes whatever width the label
/// leaves, so its own `Fill` part (a path) gives way in a narrow window
/// and the buttons beside it keep their full size. It never grows past
/// `max_width`.
pub fn option_row_fill<'a, M: 'a>(label: String, ctrl: impl Into<Element<'a, M>>, max_width: f32) -> Element<'a, M> {
    row![
        text(label).size(TEXT_BODY),
        container(container(ctrl).width(Length::Fill).max_width(max_width))
            .width(Length::Fill)
            .align_x(Alignment::End),
    ]
    .spacing(12)
    .padding([0, 10])
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .height(Length::Fixed(OPTION_ROW_HEIGHT))
    .into()
}

/// [`option_row`] with a small muted note under the label: a row a
/// little taller than the rest, for a setting that needs a word of
/// warning. Not `enabled`, the label is grayed out too (the control
/// shows its own disabled look).
pub fn option_row_noted<'a, M: 'a>(
    label: String,
    note: String,
    enabled: bool,
    ctrl: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let mut label = text(label).size(TEXT_BODY);
    if !enabled {
        label = label.style(muted_text_style);
    }
    row![
        iced::widget::column![
            label,
            text(note).size(crate::ui::style::TEXT_CAPTION).style(muted_text_style),
        ]
        .spacing(2)
        // What the control leaves: a long note wraps beside it.
        .width(Length::Fill),
        ctrl.into(),
    ]
    .spacing(12)
    .padding([4, 10])
    .align_y(Alignment::Center)
    .width(Length::Fill)
    .into()
}
