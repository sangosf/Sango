//! Whose view is where: a small card over a replay (or a live match
//! being watched) naming the player on each screen, which the viewer can
//! drag around and resize. It reads as the opponent view lays the screens out: one
//! screen (off, picture-in-picture) names the current POV large and the
//! opponent small; stacked, the left and right (or top and bottom)
//! players. Where it is lives in the config (`replay_pov_place`).

use super::*;
use crate::config::PadPlace;
use sweeten::widget::column;
use crate::session::update::replay::PadPress;

/// The margin its default spot (top left) keeps from the pane's edges.
const MARGIN: f32 = 12.0;

/// The input display's drags carry a slot: the pads are 0 and 1, this
/// card is this one.
pub(crate) const POV_SLOT: usize = 2;

pub(super) fn pov_overlay<'a>(
    lang: &'a LanguageIdentifier,
    r: &'a ReplaySession,
    state: &'a State,
    shown: bool,
    place: Option<PadPlace>,
    (view, main_second): (crate::config::OpponentView, bool),
) -> Option<Element<'a, Message>> {
    use crate::config::OpponentView as V;
    if !shown {
        return None;
    }
    // Stacked, the first line names who shows left or up.
    let p = povs(r).placed(main_second);
    // Each line after an arrow to where that player is: one screen
    // (off, picture-in-picture) shows the current POV's battlefield,
    // where the opponent stands at the far (upper) end.
    let ((first, first_arrow), (second, second_arrow), big) = match view {
        V::Off | V::PictureInPicture => (
            (t!(lang, "playback-pov-opponent", name = p.other.as_str()), Icon::ArrowUp),
            (t!(lang, "playback-pov-current", name = p.main.as_str()), Icon::ArrowDown),
            true,
        ),
        V::StackHorizontally => (
            (t!(lang, "playback-pov-left", name = p.main.as_str()), Icon::ArrowLeft),
            (t!(lang, "playback-pov-right", name = p.other.as_str()), Icon::ArrowRight),
            false,
        ),
        V::StackVertically => (
            (t!(lang, "playback-pov-up", name = p.main.as_str()), Icon::ArrowUp),
            (t!(lang, "playback-pov-down", name = p.other.as_str()), Icon::ArrowDown),
            false,
        ),
    };
    // Its size at scale 1, for keeping it whole inside the pane and
    // starting a drag from: the longer line at its size, the two lines
    // and the padding. The text at least the input display's A B X Y
    // keys' size.
    let (small, large) = (TEXT_BODY, if big { TEXT_BODY + 3.0 } else { TEXT_BODY });
    // The line as drawn (names and labels can be Japanese), and the
    // arrow before it with its gap.
    let line_w = |s: &str, size: f32| {
        widgets::text_width(s, size, crate::ui::style::DEFAULT_FONT) + size * (1.0 + ARROW_GAP)
    };
    let (cw1, ch1) = (
        line_w(&first, small).max(line_w(&second, large)) + 28.0,
        small * 1.3 + large * 1.3 + 4.0 + 16.0,
    );
    Some(
        iced::widget::responsive(move |size| {
            let (pw, ph) = (size.width, size.height);
            let dragging = state.scrub.pad_drag.filter(|d| d.press.slot == POV_SLOT);
            let place = dragging.map(|d| d.live).or(place);
            let scale = place.map_or(1.0, |p| p.scale);
            let (cw, ch) = (cw1 * scale, ch1 * scale);
            let (x, y) = match place {
                Some(p) => (p.x * pw, p.y * ph),
                None => (MARGIN, MARGIN),
            };
            let x = x.clamp(0.0, (pw - cw).max(0.0));
            let y = y.clamp(0.0, (ph - ch).max(0.0));
            let here = PadPlace {
                x: x / pw.max(1.0),
                y: y / ph.max(1.0),
                scale,
            };
            let press = |resize| {
                Message::PadPress(PadPress {
                    slot: POV_SLOT,
                    resize,
                    place: here,
                    pane: (pw, ph),
                    chip_w: cw1,
                    chip_h: ch1,
                })
            };
            let first_line = text(first.clone()).size(small * scale).wrapping(iced::advanced::text::Wrapping::None);
            let first_line = if big { first_line.style(widgets::muted_text_style) } else { first_line };
            let second_line = text(second.clone()).size(large * scale).wrapping(iced::advanced::text::Wrapping::None);
            let body = container(
                column![
                    with_arrow(first_arrow, small * scale, first_line),
                    with_arrow(second_arrow, large * scale, second_line),
                ]
                .spacing(4.0 * scale),
            )
            .padding([8.0 * scale, 12.0 * scale])
            .width(Length::Fixed(cw))
            .height(Length::Fixed(ch))
            .style(hud_chip_plate);
            let hovered = state.scrub.pad_hover == Some(POV_SLOT);
            let card = super::inputs::movable(body, POV_SLOT, (dragging.is_some(), hovered), press, (cw, ch));
            iced::widget::Stack::new()
                .width(Fill)
                .height(Fill)
                .push(iced::widget::pin(card).x(x).y(y))
                .push(super::inputs::drag_tracker(dragging))
                .into()
        })
        .into(),
    )
}

/// The gap between a line's arrow and its text, in the text's size.
const ARROW_GAP: f32 = 0.35;

/// `line` after a white `arrow` of its size (in a light theme, the
/// text's color: white wouldn't show on its plate).
fn with_arrow<'a>(arrow: Icon, size: f32, line: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let arrow = arrow
        .widget()
        .size(size)
        .wrapping(iced::advanced::text::Wrapping::None)
        .style(|theme: &iced::Theme| iced::widget::text::Style {
            color: Some(if theme.extended_palette().is_dark {
                iced::Color::WHITE
            } else {
                theme.palette().text
            }),
        });
    sweeten::widget::row![arrow, line.into()]
        .spacing(size * ARROW_GAP)
        .align_y(Alignment::Center)
        .into()
}
