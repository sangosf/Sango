//! The card flyouts: art, description and legality lines over a row, and
//! their tooltip style.

use super::super::*;
use sweeten::widget::{column, row};

/// Screen pixels per art pixel in the card popover: 2 up to 175% display
/// scale, then one more per 50% (3 from 175%, 4 from 225%, ...).
fn popover_art_multiple() -> f32 {
    (2.0 * crate::widgets::pixel_scale() - 0.5 + 1e-3).floor().max(2.0)
}

/// Build the chip popover — scaled artwork above its description — and wrap
/// `inner` with it as a follow-cursor tooltip. Returns `inner` unchanged when
/// the chip has neither artwork nor a description. `accent` tints the popover
/// background to match the chip's class stripe.
pub fn chip_popover<'a, M: 'a>(
    inner: Element<'a, M>,
    image_handle: Option<(u32, u32, iced_image::Handle)>,
    description: Option<String>,
    accent: Option<iced::Color>,
) -> Element<'a, M> {
    chip_popover_with_issue(inner, image_handle, description, accent, None)
}

/// [`chip_popover`] with a compact dot-led legality message below the normal
/// artwork/description card. The warning is wrapped narrowly so it cannot
/// stretch or rearrange the preview above it.
pub fn chip_popover_with_issue<'a, M: 'a>(
    inner: Element<'a, M>,
    image_handle: Option<(u32, u32, iced_image::Handle)>,
    description: Option<String>,
    accent: Option<iced::Color>,
    issue: Option<String>,
) -> Element<'a, M> {
    detail_popover_with_issue(inner, image_handle, description, accent, issue)
}

/// Shared artwork/description popover with the save editor's standard plain
/// red legality dot. Every editor row uses this so every red subject explains
/// itself the same way on hover.
pub fn detail_popover_with_issue<'a, M: 'a>(
    inner: Element<'a, M>,
    image_handle: Option<(u32, u32, iced_image::Handle)>,
    description: Option<String>,
    accent: Option<iced::Color>,
    issue: Option<String>,
) -> Element<'a, M> {
    if description.is_none() && image_handle.is_none() && issue.is_none() {
        return inner;
    }
    // Every line and gap a whole number of screen pixels, so each line
    // sits the same fraction of a pixel from the flyout's corner. At 125%
    // a caption line (11 x 1.3) and a 6 gap are 17.875 and 7.5 screen
    // pixels: each line landed on its own fraction, and the ones near a
    // half rounded up or down as the pointer moved (a line jiggling).
    let whole = |v: f32| {
        let scale = crate::widgets::pixel_scale();
        (v * scale).round().max(1.0) / scale
    };
    let line = |s: String| text(s).size(TEXT_CAPTION).line_height(iced::Pixels(whole(TEXT_CAPTION * 1.3)));
    let mut tip = column![].spacing(whole(6.0));
    if let Some((w, h, h_handle)) = image_handle {
        tip = tip.push(
            Image::new(h_handle)
                .width(Length::Fixed(w as f32 * popover_art_multiple() / crate::widgets::pixel_scale()))
                .height(Length::Fixed(h as f32 * popover_art_multiple() / crate::widgets::pixel_scale()))
                .filter_method(iced_image::FilterMethod::Nearest)
                .content_fit(ContentFit::Contain),
        );
    }
    if let Some(desc) = description {
        // One text widget per line: a single widget can swallow the
        // newlines depending on shaping, and a description's line
        // breaks are authored.
        for line_text in desc.lines() {
            tip = tip.push(line(line_text.to_string()));
        }
    }
    if let Some(issue) = issue {
        // Callers join distinct legality findings with newlines. Give each
        // finding its own dot, then wrap only that finding's text beneath it.
        for issue in issue.lines() {
            let mut warning = column![].spacing(whole(2.0));
            for wrapped in wrap_issue_line(issue) {
                warning = warning.push(line(wrapped));
            }
            tip = tip.push(
                row![crate::widgets::error_dot::<M>(), warning]
                    .spacing(whole(6.0))
                    .align_y(Alignment::Start),
            );
        }
    }
    tooltip(
        inner,
        // In a layer of its own, so an open dropdown's text doesn't show
        // through it (see `on_top`).
        // Snapped whole: the flyout sits wherever the pointer and its
        // height put it, between screen pixels, so its text, frame and
        // art each rounded to the grid their own way as the pointer
        // moved (a jiggle, and a doubled row of art pixels). The padding
        // is whole screen pixels at every scale, so the art lands on the
        // grid too.
        crate::widgets::pixel_snap(super::super::on_top::on_top(
            container(tip).padding(8).style(chip_tooltip_style(accent)),
        )),
        tooltip::Position::FollowCursor,
    )
    .gap(8)
    .into()
}

/// Wrap one localized warning without forcing the tooltip to a fixed width.
/// Each returned string is its own text widget, matching the authored-line
/// treatment used by chip descriptions below.
fn wrap_issue_line(line: &str) -> Vec<String> {
    const MAX_CHARS: usize = 36;
    let mut lines = vec![];
    let mut current = String::new();
    for word in line.split_whitespace() {
        let word_len = word.chars().count();
        if word_len > MAX_CHARS {
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            // CJK sentences commonly contain no spaces. Chunk such a token by
            // character so localized warnings keep the same compact panel.
            let mut chars = word.chars().peekable();
            while chars.peek().is_some() {
                let chunk: String = chars.by_ref().take(MAX_CHARS).collect();
                if chars.peek().is_some() {
                    lines.push(chunk);
                } else {
                    current = chunk;
                }
            }
            continue;
        }
        let joined_len = current.chars().count() + usize::from(!current.is_empty()) + word_len;
        if !current.is_empty() && joined_len > MAX_CHARS {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Wrap `inner` so hovering anywhere over it shows the chip's full
/// image and description (the read-only list's chip popover). No-op
/// when the chip has neither, or for an empty slot.
pub fn with_chip_tooltip<'a>(
    loaded: &'a OpenSave,
    chip_id: Option<usize>,
    accent: Option<iced::Color>,
    inner: Element<'a, Action>,
) -> Element<'a, Action> {
    with_chip_tooltip_issue(loaded, chip_id, accent, None, inner)
}

/// [`with_chip_tooltip`] with a localized legality explanation prepended.
/// Unlike the ordinary helper, an issue always produces a tooltip even when
/// the chip has no artwork or description.
pub fn with_chip_tooltip_issue<'a>(
    loaded: &'a OpenSave,
    chip_id: Option<usize>,
    accent: Option<iced::Color>,
    issue: Option<String>,
    inner: Element<'a, Action>,
) -> Element<'a, Action> {
    let Some(id) = chip_id else { return inner };
    let info = loaded.assets.chip(id);
    let description = card_description(info.as_ref().and_then(|i| i.description()), id);
    let image_handle = loaded.chip_images.get(id).cloned().flatten();
    detail_popover_with_issue(inner, image_handle, description, accent, issue)
}

/// A card's flyout text: its description, and in Debug mode (the Debug
/// tab unlocked) its ID, in decimal and in hex, below it.
pub fn card_description(description: Option<String>, id: usize) -> Option<String> {
    if !crate::widgets::debug_mode() {
        return description;
    }
    let line = format!("ID: {id}\nHex: 0x{id:03X}");
    Some(match description {
        Some(d) => format!("{d}\n{line}"),
        None => line,
    })
}

/// Tooltip chrome for chip hovers — same shape as
/// [`tooltip_style`](super::super::tooltip_style) but takes the chip's class
/// accent so mega / giga / dark chips get a background that matches
/// the row's left-edge stripe. Standard chips (accent = None) fall
/// back to the default near-black tooltip.
pub fn chip_tooltip_style(accent: Option<iced::Color>) -> impl Fn(&iced::Theme) -> container::Style {
    move |_theme: &iced::Theme| {
        let bg = accent.unwrap_or(iced::Color::BLACK);
        container::Style {
            background: Some(iced::Background::Color(bg)),
            text_color: Some(iced::Color::WHITE),
            border: iced::Border {
                radius: 4.0.into(),
                width: 1.0,
                color: iced::Color::from_rgba8(255, 255, 255, 0.2),
            },
            ..Default::default()
        }
    }
}
