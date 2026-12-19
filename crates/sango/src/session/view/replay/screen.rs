//! The replay screen as a whole: the emulator under the bar, the
//! overlays and popovers stacked over it, and the bar's resting heights.

use super::*;

/// The replay bar at rest, from the window's bottom edge: margin +
/// strip padding + scrub bar + the row spacing around the collapsed
/// clip-strip slot + control row + strip padding + plate border.
pub(crate) const REPLAY_BAR_REST: f32 = 12.0 + 8.0 + scrubber::HEIGHT + 4.0 + 4.0 + 32.0 + 8.0 + 2.0;

/// A live match's bar at rest: one row, no scrub bar.
pub(crate) const LIVE_BAR_REST: f32 = 12.0 + 8.0 + 32.0 + 8.0 + 2.0;

/// Vertical clearance that floats a bottom-anchored popover just
/// above the replay transport bar (the bar at rest + a gap). The clip
/// strip's expanded height rides on top via [`clip_lift`].
pub(super) const POPOVER_LIFT: f32 = REPLAY_BAR_REST + 6.0;
/// [`POPOVER_LIFT`] over a live match's shorter bar (no scrubber).
pub(super) const LIVE_POPOVER_LIFT: f32 = LIVE_BAR_REST + 6.0;

/// Replay playback: emulator + click-to-play base, the transport bar,
/// input display, PiP inset, and the scrub hover thumbnail.
pub(crate) fn view<'a>(r: &'a ReplaySession, ctx: Ctx<'a>) -> Element<'a, SessionMessage> {
    let Ctx { lang, state, .. } = ctx;
    let now = iced::time::Instant::now();
    // While the input display is on, a recorded touch draws at its
    // spot on the touch screen — the displayed perspective's touch on
    // the main pane, the other side's on the PiP inset — following
    // the swap toggle like the pad chips do.
    let (touch_spot, pip_touch_spot) = if ctx.show_replay_inputs {
        let (mut local, mut remote) = r.touch_at(playhead_tick(r, state));
        if r.swap_perspective() {
            std::mem::swap(&mut local, &mut remote);
        }
        (local, remote)
    } else {
        (None, None)
    };
    let (main_horizontal, main_vertical) = main_frame_alignment(ctx.opponent_view);
    let frame = framebuffer_view(ctx, touch_spot, main_horizontal, main_vertical);
    // One over the other, the bottom console stays above the bar.
    let frame = stacked_framebuffers(ctx, frame, pip_touch_spot, ctx.opponent_view);
    // Whose view shows where, as the screens are placed.
    let pov = pov_stacking(ctx);
    let seats: [bool; 2] = std::array::from_fn(|p| state.live.is_some() && r.shows(p, sango_match::spectator::SETUP));
    let panes = state.pvp_panes.as_ref().filter(|_| state.live.is_some());
    let slots = live_drawer_slots(state, r);
    let body = emulator_body(frame, slots);
    // Clicking the screen itself plays/pauses, like any video player.
    // This is the stack's bottom layer, and iced dispatches presses
    // topmost-first with capture — so the transport bar's controls
    // (and its plate, via the hover pin's press sink) never leak a
    // click down here.
    let base: Element<'a, SessionMessage> = iced::widget::mouse_area(body)
        .on_press(SessionMessage::Replay(Message::TogglePlay))
        .into();
    let mut stacked = stack![base];
    // PiP: the opponent's screen while that presentation is selected,
    // just over the game and under everything else (the input display,
    // the bar, the badges). Outside the controls gate — it's for
    // watching, so it must not tuck away with the idle cursor.
    if ctx.opponent_view == crate::config::OpponentView::PictureInPicture {
        if let Some(o) = pip_overlay(ctx, pip_touch_spot) {
            stacked = stacked.push(o);
        }
    }
    // The controls live in a floating bar over the emulator (a bottom
    // strip is kept for it only under a vertical stack), sliding away
    // after the cursor sits still — see `replay_controls`. When fully hidden it isn't
    // in the tree at all, so no invisible buttons linger where it
    // used to be.
    if state.controls_anim.visible(now) {
        if let Some(info) = replay_info_overlay(lang, r, state) {
            stacked = stacked.push(info);
        }
        stacked = stacked.push(replay_controls(
            lang,
            r,
            state,
            ctx.show_replay_inputs,
            ctx.show_replay_pov,
            ctx.replay_input_players,
            ctx.opponent_view,
            pov,
            ctx.replay_rendering,
            ctx.clip_export,
            ctx.clip_job,
            ctx.queued,
            ctx.autoplay_queue,
        ));
        if panes.is_some() {
            // Each handle in its player's DS colour, red and blue without one.
            let colors = state.live.as_ref().map(|l| l.status.firmware_colors()).unwrap_or([None; 2]);
            stacked = stacked.push(super::pvp::setup_handles_overlay_with_tints(
                lang,
                state,
                state.controls_anim.progress(now),
                seats,
                move |theme, side| match colors[side] {
                    Some(_) => crate::ui::theme::player_color(theme, colors[side]),
                    None => [widgets::FIELD_RED, widgets::FIELD_BLUE][side],
                },
            ));
        }
        stacked = stacked.push(corner_commands_overlay(lang, state, SessionMessage::Close, slots[1].is_some()));
    }
    if panes.is_some() {
        for pane in super::pvp::setup_drawers_overlay(lang, state, seats) {
            stacked = stacked.push(pane.map(SessionMessage::Pvp));
        }
        // A drawer edge being dragged owns the cursor (as in a match).
        if panes.is_some_and(|p| p.pane_drag.is_some()) {
            stacked = stacked.push(super::pvp::pane_resize_capture().map(SessionMessage::Pvp));
        }
    }
    // A drawer sliding draws in iced's floating layer, over every base
    // layer: the input display and POV indicator are hoisted with it, so
    // they stay over the drawer as they are once it stops.
    let drawer_moving = panes.is_some() && (state.self_panel.is_animating(now) || state.opponent_panel.is_animating(now));
    // Input display, above the transport bar's resting spot.
    // Deliberately outside the floating-controls gate — the whole
    // point is reading inputs during playback, when the cursor (and
    // the bar with it) has gone idle.
    if let Some(o) = input_display_overlay(
        r,
        state,
        ctx.show_replay_inputs,
        ctx.replay_input_pads,
        ctx.replay_input_players,
        ctx.pad_colors,
    ) {
        stacked = stacked.push(super::pvp::keep_above_drawers(o.map(SessionMessage::Replay), drawer_moving));
    }
    // Whose view is where, also outside the controls gate.
    if let Some(o) = pov_overlay(lang, r, state, ctx.show_replay_pov, ctx.replay_pov_place, pov) {
        stacked = stacked.push(super::pvp::keep_above_drawers(o.map(SessionMessage::Replay), drawer_moving));
    }
    if let Some(o) = scrub_thumbnail_overlay(state) {
        stacked = stacked.push(o.map(SessionMessage::Replay));
    }
    if let Some(o) = live_status_overlay(lang, r, state) {
        stacked = stacked.push(o);
    }
    // The bar (and its badge) tucked away: say why the game runs fast.
    if !state.controls_anim.visible(now) {
        if let Some(o) = catching_up_overlay(lang, r, state) {
            stacked = stacked.push(o);
        }
    }
    if let Some(o) = unlock_overlay(lang, r, state) {
        stacked = stacked.push(o.map(SessionMessage::Replay));
    }
    finish_session_stack(ctx, stacked)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popovers_float_just_above_the_resting_bar() {
        assert_eq!(REPLAY_BAR_REST, 96.0);
        assert_eq!(LIVE_BAR_REST, 62.0);
        assert_eq!(POPOVER_LIFT, REPLAY_BAR_REST + 6.0);
        assert_eq!(POPOVER_LIFT, 102.0);
    }
}
