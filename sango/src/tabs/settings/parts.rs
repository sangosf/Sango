//! Pieces every settings pane uses: the accent hairline, group
//! headings and groups, and the bare checkbox.

use super::*;
use sweeten::widget::column;

/// Faint accent hairline — the divider register everywhere in the
/// app (group headers here, the About footer). Never a stock
/// `rule`, whose full-opacity gray line reads as dialog chrome.
pub(crate) fn accent_hairline<'a, M: 'a>() -> Element<'a, M> {
    container(Space::new().width(Fill).height(Length::Fixed(1.0)))
        .style(|theme: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(iced::Color {
                a: 0.25,
                ..theme.palette().primary
            })),
            ..Default::default()
        })
        .into()
}

/// A settings caption with an accent tick and hairline.
pub(crate) fn settings_group_heading<'a, M: 'a>(title: String) -> Element<'a, M> {
    // Accent tick ahead of the title — the small "this is a
    // section" mark game menus hang their headers on.
    let tick =
        container(Space::new().width(Length::Fixed(3.0)).height(Length::Fixed(11.0))).style(|theme: &iced::Theme| {
            iced::widget::container::Style {
                background: Some(iced::Background::Color(theme.palette().primary)),
                ..Default::default()
            }
        });
    // Uppercased in code so every locale's Fluent string stays
    // natural-case for reuse elsewhere; CJK passes through
    // unchanged.
    row![
        tick,
        text(title.to_uppercase())
            .size(TEXT_CAPTION)
            .style(widgets::primary_text_style),
        accent_hairline(),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// A titled cluster of related rows inside a settings pane.
pub(crate) fn settings_group<'a, M: 'a>(title: String, rows: Vec<Element<'a, M>>) -> Element<'a, M> {
    // Rows sit tight (they're full-width plates that light up on
    // hover — see [`widgets::option_row`]); the wide gap between
    // GROUPS is the caller's spacing.
    column![settings_group_heading(title), column(rows).spacing(2)].spacing(8).into()
}

/// A bare chunky checkbox for the right slot of an [`option_row`] —
/// the row carries the label, so the box doesn't.
pub(super) fn toggle<'a>(checked: bool, msg: fn(bool) -> Message) -> Element<'a, Message> {
    iced::widget::checkbox(checked)
        .on_toggle(msg)
        .size(style::TEXT_HEADING)
        .style(widgets::chunky_checkbox)
        .into()
}
