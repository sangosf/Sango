//! Small controls: the standard pick list, a download's row, and the
//! screen gap field.

use super::*;

/// The standard dropdown: sweeten's `pick_list` with the
/// [`chunky_pick_list`] chrome and [`STANDARD_PADDING`] applied.
/// Callers chain extras (`.placeholder`, `.width`, `.disabled`) on
/// the returned picker; compact in-pane variants (CONTROL_PADDING +
/// smaller text) keep hand-building.
///
/// [`STANDARD_PADDING`]: crate::ui::style::STANDARD_PADDING
pub fn picker<'a, T, L, V, M>(
    options: L,
    selected: Option<V>,
    on_selected: impl Fn(T) -> M + 'a,
) -> sweeten::widget::PickList<'a, T, L, V, M>
where
    T: ToString + PartialEq + Clone + 'a,
    L: std::borrow::Borrow<[T]> + 'a,
    V: std::borrow::Borrow<T> + 'a,
    M: Clone,
{
    sweeten::widget::pick_list(options, selected, on_selected)
        .padding(crate::ui::style::STANDARD_PADDING)
        .style(chunky_pick_list)
}

/// One patch download, as the same row wherever it shows up: the
/// patches tab, the play strip, the lobby band and the replay detail
/// all fetch the same packages, and used to each say so differently.
///
/// Deliberately small — a short bar and a caption on one line, not a
/// full-width meter. Running draws a determinate bar (flat until the
/// server tells us the size); failed drops the bar for the caption in
/// danger colour. `retry` and `cancel` are the surface's own messages;
/// pass `None` to leave the affordance out. Captions arrive
/// pre-resolved: this decides layout, not wording.
pub fn download_row<'a, M: Clone + 'a>(
    caption: String,
    fraction: Option<f32>,
    failed: bool,
    retry: Option<(String, M)>,
    cancel: Option<(String, M)>,
) -> Element<'a, M> {
    let mut controls = row![].spacing(6).align_y(Alignment::Center);
    if !failed {
        controls = controls.push(
            iced::widget::progress_bar(0.0..=1.0, fraction.unwrap_or(0.0))
                .girth(Length::Fixed(3.0))
                .length(Length::Fixed(56.0))
                .style(slim_progress_bar),
        );
    }
    let style: fn(&Theme) -> iced::widget::text::Style = if failed { danger_text_style } else { muted_text_style };
    controls = controls.push(text(caption).size(TEXT_CAPTION).style(style));
    for (icon, action) in [(Icon::RefreshCw, retry), (Icon::X, cancel)] {
        if let Some((label, msg)) = action {
            controls = controls.push(icon_button(icon, label, msg, [1.0, 1.0]));
        }
    }
    controls.into()
}

/// The largest screen gap that can be typed.
pub const MAX_SCREEN_GAP: u32 = 999;

/// A typed screen gap: its digits (anything else dropped), empty as 0,
/// at most [`MAX_SCREEN_GAP`].
pub fn parse_screen_gap(typed: &str) -> u32 {
    let digits: String = typed.chars().filter(char::is_ascii_digit).take(4).collect();
    digits.parse::<u32>().unwrap_or(0).min(MAX_SCREEN_GAP)
}

/// The screen gap as a number to type (in DS pixels, scaled with the
/// screens as melonDS does), with "px" after it.
pub fn screen_gap_field<'a, M: Clone + 'a>(gap: u32, on_change: impl Fn(u32) -> M + 'a) -> Element<'a, M> {
    row![
        sweeten::widget::text_input("8", &gap.to_string())
            .on_input(move |s| on_change(parse_screen_gap(&s)))
            .size(TEXT_BODY)
            .padding([6.0, 10.0])
            .width(Length::Fixed(70.0))
            .style(chunky_text_input),
        text("px").size(TEXT_BODY),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}
