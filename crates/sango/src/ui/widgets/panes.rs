//! The standard tab body and an empty pane's prompt.

use super::*;
use sweeten::widget::column;

/// The standard tab body: a full-width `top` strip above a left/right split,
/// with every gap and the outer inset set to [`PANE_GAP`]. Shared by the
/// Patches and Replays tabs.
pub fn top_split_pane<'a, M: 'a>(
    top: impl Into<Element<'a, M>>,
    left: impl Into<Element<'a, M>>,
    right: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let top: Element<'a, M> = top.into();
    let left: Element<'a, M> = left.into();
    let right: Element<'a, M> = right.into();
    column![top, row![left, right].spacing(PANE_GAP).height(Length::Fill)]
        .spacing(PANE_GAP)
        .padding(PANE_GAP)
        .height(Length::Fill)
        .into()
}

/// A detail pane's empty state: `message` centered on the [`pane`] plate.
/// Shown by the Patches / Replays tabs when nothing is selected.
pub fn pane_prompt<'a, M: 'a>(message: String) -> Element<'a, M> {
    container(text(message).size(TEXT_BODY))
        .center(Length::Fill)
        .style(pane)
        .into()
}
