//! Whose view is where: a small card over a replay (or a live match
//! being watched) naming the player on each screen, which the viewer can
//! drag around. It reads as the opponent view lays the screens out: one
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
    view: crate::config::OpponentView,
) -> Option<Element<'a, Message>> {
    use crate::config::OpponentView as V;
    if !shown {
        return None;
    }
    let p = povs(r);
    let (first, second, big) = match view {
        V::Off | V::PictureInPicture => (
            t!(lang, "playback-pov-opponent", name = p.other.as_str()),
            t!(lang, "playback-pov-current", name = p.main.as_str()),
            true,
        ),
        V::StackHorizontally => (
            t!(lang, "playback-pov-left", name = p.main.as_str()),
            t!(lang, "playback-pov-right", name = p.other.as_str()),
            false,
        ),
        V::StackVertically => (
            t!(lang, "playback-pov-up", name = p.main.as_str()),
            t!(lang, "playback-pov-down", name = p.other.as_str()),
            false,
        ),
    };
    // Its size, for keeping it whole inside the pane and starting a drag
    // from: the longer line at its size, the two lines and the padding.
    let (small, large) = (TEXT_CAPTION, if big { TEXT_BODY + 3.0 } else { TEXT_CAPTION });
    let line_w = |s: &str, size: f32| s.chars().count() as f32 * size * 0.6;
    let (cw, ch) = (
        line_w(&first, small).max(line_w(&second, large)) + 24.0,
        small * 1.3 + large * 1.3 + 4.0 + 16.0,
    );
    Some(
        iced::widget::responsive(move |size| {
            let (pw, ph) = (size.width, size.height);
            let dragging = state.scrub.pad_drag.filter(|d| d.press.slot == POV_SLOT);
            let place = dragging.map(|d| d.live).or(place);
            let (x, y) = match place {
                Some(p) => (p.x * pw, p.y * ph),
                None => (MARGIN, MARGIN),
            };
            let x = x.clamp(0.0, (pw - cw).max(0.0));
            let y = y.clamp(0.0, (ph - ch).max(0.0));
            let here = PadPlace {
                x: x / pw.max(1.0),
                y: y / ph.max(1.0),
                scale: 1.0,
            };
            let first_line = text(first.clone()).size(small).wrapping(iced::advanced::text::Wrapping::None);
            let first_line = if big { first_line.style(widgets::muted_text_style) } else { first_line };
            let card = container(
                column![first_line, text(second.clone()).size(large).wrapping(iced::advanced::text::Wrapping::None)].spacing(4),
            )
            .padding([8, 12])
            .style(hud_chip_plate);
            let card = iced::widget::mouse_area(card)
                .on_press(Message::PadPress(PadPress {
                    slot: POV_SLOT,
                    resize: false,
                    place: here,
                    pane: (pw, ph),
                    chip_w: cw,
                    chip_h: ch,
                }))
                .on_double_click(Message::PadReset(POV_SLOT))
                .interaction(if dragging.is_some() {
                    iced::mouse::Interaction::Grabbing
                } else {
                    iced::mouse::Interaction::Grab
                });
            let mut layers = iced::widget::Stack::new()
                .width(Fill)
                .height(Fill)
                .push(iced::widget::pin(card).x(x).y(y));
            // On top: follows the cursor for a drag, and ends it on the
            // button going up anywhere in the pane (as the pads' own).
            let mut tracker = iced::widget::mouse_area(iced::widget::Space::new().width(Fill).height(Fill))
                .on_move(Message::PadCursor);
            if dragging.is_some() {
                tracker = tracker.on_release(Message::PadRelease).interaction(iced::mouse::Interaction::Grabbing);
            }
            layers = layers.push(tracker);
            layers.into()
        })
        .into(),
    )
}
