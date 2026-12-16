//! The replay input display: each side's recorded pad state at the
//! playhead, drawn as a console face, which the viewer can drag around
//! and resize.
//!
//! The pads are pictures drawn by the same code as an exported video's
//! ([`crate::replay_inputs`]), so the viewer shows exactly what a video
//! will. Where they are lives in the config (`replay_input_pads`), as a
//! share of the pane and a size, which an export reads too.

use super::*;
use crate::config::PadPlace;
use crate::session::update::replay::PadPress;

/// The resize grip's size, in the pane's pixels.
const GRIP: f32 = 14.0;

/// The margin a default spot keeps from the pane's edges.
const MARGIN: f32 = 12.0;

/// How sharp the pads' pictures are drawn: twice their size, then shown
/// smoothed, so they stay crisp on a high-density screen or a UI scale.
const DRAW_SCALE: f32 = 2.0;

/// Replay-only: the input display overlay — one pad chip per side,
/// the shown player's bottom-left and the other's bottom-right (the
/// recording side's navi is on the left of the battle screen), each
/// captioned with the side's nickname and lit with the recorded buttons
/// at the playhead, unless dragged elsewhere. Sampled through
/// [`playhead_tick`] so scrubbing previews inputs along with the
/// readout.
///
/// A pad drags by its body, resizes by the grip on its bottom-right
/// corner (showing while the cursor is on it), and goes back to its
/// default spot and size on a double-click. A press on a pad doesn't
/// reach the screen beneath (which would pause), so nothing needs
/// unlocking first.
pub(super) fn input_display_overlay<'a>(
    r: &'a ReplaySession,
    state: &'a State,
    show_replay_inputs: bool,
    pads: [Option<PadPlace>; 2],
    // Which players' pads show, by player number.
    players: [bool; 2],
    colors: crate::replay_inputs::Colors,
) -> Option<Element<'a, Message>> {
    if !show_replay_inputs {
        return None;
    }
    let (mut local, mut remote) = r.input_at(playhead_tick(r, state));
    let (mut local_nick, mut remote_nick) = r.nicknames();
    // While the perspective is swapped, the main screen is the opponent's
    // — the pads follow it, so the left chip always belongs to whoever is
    // on the big screen.
    if r.swap_perspective() {
        std::mem::swap(&mut local, &mut remote);
        std::mem::swap(&mut local_nick, &mut remote_nick);
    }
    // X and Y mean a DS, and the pads draw the full face diamond for
    // one. Asked of the console rather than counted off the screens:
    // a session composes only the screens its mode uses, so a DS can
    // present one.
    let ds = {
        use sango_session::keys;
        r.local_game().pvp.keys_mask() & (keys::X | keys::Y) != 0
    };
    let joys = [local, remote];
    // Slot 0 is the shown player, slot 1 the other: by player number,
    // which each is.
    let shown_player = if r.swap_perspective() {
        1 - r.local_player()
    } else {
        r.local_player()
    };
    let slot_shown = [players[shown_player], players[1 - shown_player]];
    let nicks = [local_nick.to_string(), remote_nick.to_string()];
    // The default spots sit above the transport bar's resting place, and
    // ride up with the clip strip.
    let lift = POPOVER_LIFT + clip_lift(state);

    Some(
        iced::widget::responsive(move |size| {
            let (pw, ph) = (size.width, size.height);
            let (cw1, ch1) = crate::replay_inputs::chip_size(ds);
            let mut layers = iced::widget::Stack::new().width(Fill).height(Fill);
            for slot in 0..2 {
                if !slot_shown[slot] {
                    continue;
                }
                let dragging = state.scrub.pad_drag.filter(|d| d.press.slot == slot);
                let place = dragging.map(|d| d.live).or(pads[slot]);
                let scale = place.map_or(1.0, |p| p.scale);
                let (cw, ch) = (cw1 * scale, ch1 * scale);
                let (x, y) = match place {
                    Some(p) => (p.x * pw, p.y * ph),
                    None if slot == 0 => (MARGIN, ph - lift - ch),
                    None => (pw - MARGIN - cw, ph - lift - ch),
                };
                // Always whole inside the pane (a smaller window included):
                // past an edge, the pane would squeeze it instead.
                let x = x.clamp(0.0, (pw - cw).max(0.0));
                let y = y.clamp(0.0, (ph - ch).max(0.0));
                // Where the pad is, as a place a drag starts from.
                let here = PadPlace {
                    x: x / pw.max(1.0),
                    y: y / ph.max(1.0),
                    scale,
                };
                let press = |resize| {
                    Message::PadPress(PadPress {
                        slot,
                        resize,
                        place: here,
                        pane: (pw, ph),
                        chip_w: cw1,
                        chip_h: ch1,
                    })
                };
                let picture = pad_image(state, slot, joys[slot], ds, &nicks, colors, scale);
                let body = iced::widget::mouse_area(
                    iced::widget::image(picture)
                        .width(Length::Fixed(cw))
                        .height(Length::Fixed(ch))
                        .filter_method(iced::widget::image::FilterMethod::Linear),
                )
                .on_press(press(false))
                .on_double_click(Message::PadReset(slot))
                .interaction(if dragging.is_some() {
                    iced::mouse::Interaction::Grabbing
                } else {
                    iced::mouse::Interaction::Grab
                });
                let active = dragging.is_some() || state.scrub.pad_hover == Some(slot);
                // The outline and the grip are always laid out, just
                // invisible at rest: a grip that came and went with the
                // hover would take the hover away from the pad under it.
                let outline = container(iced::widget::Space::new().width(Fill).height(Fill))
                    .width(Fill)
                    .height(Fill)
                    .style(move |theme: &iced::Theme| iced::widget::container::Style {
                        border: iced::Border {
                            radius: 6.0.into(),
                            width: 1.5,
                            color: if active {
                                theme.palette().primary
                            } else {
                                iced::Color::TRANSPARENT
                            },
                        },
                        ..Default::default()
                    });
                let grip = container(
                    iced::widget::mouse_area(container(iced::widget::Space::new().width(GRIP).height(GRIP)).style(
                        move |theme: &iced::Theme| iced::widget::container::Style {
                            background: active.then(|| theme.palette().primary.into()),
                            border: iced::Border {
                                radius: iced::border::Radius {
                                    top_left: GRIP,
                                    top_right: 0.0,
                                    bottom_right: 6.0,
                                    bottom_left: 0.0,
                                },
                                ..Default::default()
                            },
                            ..Default::default()
                        },
                    ))
                    .on_press(press(true))
                    .interaction(iced::mouse::Interaction::ResizingDiagonallyDown),
                )
                .width(Fill)
                .height(Fill)
                .align_x(iced::alignment::Horizontal::Right)
                .align_y(iced::alignment::Vertical::Bottom);
                let pad = iced::widget::Stack::new()
                    .width(Length::Fixed(cw))
                    .height(Length::Fixed(ch))
                    .push(body)
                    .push(outline)
                    .push(grip);
                // Hover is the whole pad's, grip included, so moving onto
                // the grip doesn't count as leaving.
                let pad = iced::widget::mouse_area(pad)
                    .on_enter(Message::PadHover(Some(slot)))
                    .on_exit(Message::PadHover(None));
                layers = layers.push(iced::widget::pin(pad).x(x).y(y));
            }
            // On top: follows the cursor for a drag, and ends it on the
            // button going up anywhere in the pane. It never takes a
            // press, so everything beneath stays clickable.
            let mut tracker = iced::widget::mouse_area(iced::widget::Space::new().width(Fill).height(Fill))
                .on_move(Message::PadCursor);
            if state.scrub.pad_drag.is_some() {
                tracker = tracker.on_release(Message::PadRelease).interaction(
                    if state.scrub.pad_drag.is_some_and(|d| d.press.resize) {
                        iced::mouse::Interaction::ResizingDiagonallyDown
                    } else {
                        iced::mouse::Interaction::Grabbing
                    },
                );
            }
            layers.push(tracker).into()
        })
        .into(),
    )
}

/// The picture of `slot`'s pad with `joy` held at `scale`, drawn once and
/// kept until the theme or the nicknames change.
fn pad_image(
    state: &State,
    slot: usize,
    joy: u16,
    ds: bool,
    nicks: &[String; 2],
    colors: crate::replay_inputs::Colors,
    scale: f32,
) -> iced::widget::image::Handle {
    let mut cache = state.scrub.pad_images.borrow_mut();
    if cache.colors != Some(colors) || &cache.nicks != nicks || cache.images.len() > 1024 {
        cache.images.clear();
        cache.colors = Some(colors);
        cache.nicks = nicks.clone();
    }
    // Scales a hair apart draw alike; a resize drag passes through many.
    let key = (slot, joy, (scale * 100.0).round() as u32);
    cache
        .images
        .entry(key)
        .or_insert_with(|| {
            let (w, h, px) = crate::replay_inputs::chip_rgba(joy, ds, &nicks[slot], colors, scale * DRAW_SCALE);
            iced::widget::image::Handle::from_rgba(w, h, px)
        })
        .clone()
}
