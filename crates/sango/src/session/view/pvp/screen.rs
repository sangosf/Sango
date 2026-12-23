//! The live PvP screen: the game with its drawers, telemetry, warning
//! cards and modals stacked over it.

use super::*;
use sweeten::widget::column;

/// Live PvP: emulator with setup-drawer slots, the drawer edge
/// handles, the drawers themselves, telemetry, and the
/// disconnect / reconnect modals.
pub(crate) fn view<'a>(p: &'a PvpSession, ctx: Ctx<'a>) -> Element<'a, SessionMessage> {
    match_screen(super::telemetry::MatchLook::of(p), Some(p), ctx)
}

/// A replay shown as the match its player played (Debug tab, see
/// `State::match_look`): the match screen, its netgraph made up from the
/// network conditions tester, nothing of a replay's own.
pub(crate) fn replay_as_match<'a>(
    r: &'a crate::session::replay::ReplaySession,
    frame_delay: u32,
    ctx: Ctx<'a>,
) -> Element<'a, SessionMessage> {
    use sango_session::Session as _;
    let local = r.local_player() as u8;
    let look = super::telemetry::MatchLook {
        local,
        // This side's, then the other's, as a match has them.
        colors: [local, 1 - local].map(|seat| {
            r.metadata()
                .side(seat)
                .and_then(|side| side.firmware_color)
                .and_then(|color| u8::try_from(color).ok())
                .and_then(sango_net_protocol::control::ds_firmware_color)
        }),
        frame_delay,
        // As a match's link: up from the start.
        latency: Some(std::time::Duration::from_millis(
            ctx.state.metric_history.back().and_then(|s| s.ping_ms).unwrap_or(0) as u64,
        )),
        game: r.local_game(),
    };
    match_screen(look, None, ctx)
}

/// The match screen: `p` the match being played, if it is one (its
/// warnings, disconnect and reconnect cards).
fn match_screen<'a>(
    look: super::telemetry::MatchLook,
    p: Option<&'a PvpSession>,
    ctx: Ctx<'a>,
) -> Element<'a, SessionMessage> {
    let Ctx { lang, state, .. } = ctx;
    let now = iced::time::Instant::now();
    let show_netgraph = !ctx.hide_netgraph;
    let frame = framebuffer_view(
        ctx,
        None,
        iced::alignment::Horizontal::Center,
        iced::alignment::Vertical::Center,
    );
    // The telemetry bar takes its height off the bottom of the game
    // region; the same off the top keeps the screen centred in the window
    // rather than pushed up by the bar, unless the user lets it move.
    let top = if show_netgraph && !ctx.netgraph_moves_screen { state.telemetry_height } else { 0.0 };
    let frame = container(frame)
        .padding(iced::Padding {
            top,
            ..Default::default()
        })
        .width(Fill)
        .height(Fill)
        .into();
    let panes = state.pvp_panes.as_ref();
    // A claimed slot reserves its drawer's current width, so a resize
    // drag walks the emulator's edge along with the pane's.
    let slots = [
        panes
            .filter(|p| p.local_loaded.is_some() && state.self_panel.shown())
            .map(|p| p.pane_width(0)),
        panes
            .filter(|p| p.opponent_loaded.is_some() && state.opponent_panel.shown())
            .map(|p| p.pane_width(1)),
    ];
    let body = emulator_body(frame, slots);
    let mut game_stack = stack![body];
    // A drawer pane mid-animation draws in iced's floating layer, above every
    // base stack layer. The build warning is hoisted alongside it so the
    // warning stays explicit; the top-right commands remain below the drawer.
    let drawer_moving = state.self_panel.is_animating(now) || state.opponent_panel.is_animating(now);
    if state.controls_anim.visible(now) {
        // The setup toggles ride the screen edges as drawer handles
        // (the replay transport's slot in the layer order).
        let colors = look.colors;
        game_stack = game_stack.push(setup_handles_overlay_with_tints(
            lang,
            state,
            state.controls_anim.progress(now),
            [true; 2],
            move |theme, side| player_color(theme, colors[side]),
        ));
        // Settings + tear-down, top-right; a live link routes the
        // tear-down through the disconnect confirm (whose copy
        // carries the unplug framing); once the link is already gone
        // (`latency()` = None ⇒ remote dropped) there's nothing left
        // to protect, so it closes directly. Pushed BEFORE the setup
        // drawers so an open drawer layers over them rather than the
        // buttons intruding on the pane.
        // A replay shown as a match: as a match whose link is up.
        let tear_down_msg = if p.map_or(look.latency.is_some(), |p| p.latency().is_some()) {
            SessionMessage::Pvp(Message::OpenDisconnectConfirm)
        } else {
            SessionMessage::Close
        };
        game_stack = game_stack.push(corner_commands_overlay(lang, state, tear_down_msg, slots[1].is_some()));
    }
    // Setup drawers — above the corner commands, within the game region. The
    // telemetry panel occupies its own layout region below this whole stack.
    for pane in setup_drawers_overlay(lang, state, [true; 2]) {
        game_stack = game_stack.push(pane.map(SessionMessage::Pvp));
    }
    // Drag capture, above the drawers: a Stack takes the topmost
    // non-None mouse interaction, so this has to outrank the pane's
    // own `Idle` for the resize cursor to hold across the drawer the
    // user is sizing (see `pane_resize_capture`).
    if panes.is_some_and(|p| p.pane_drag.is_some()) {
        game_stack = game_stack.push(pane_resize_capture().map(SessionMessage::Pvp));
    }
    // Advisory only: invalid committed builds never alter the running
    // session, but remain explicit until the player dismisses this card.
    // The match's result can't be trusted: shown whether or not the
    // netgraph is, until dismissed. Both at the top of the game, one
    // under the other: in the usual layouts the top is the battle view,
    // and the touch screen below stays clear.
    if let Some(p) = p {
        if let Some(o) = warning_cards_overlay(
            build_warning_card(lang, state),
            match_warning_card(lang, p.console_split(), p.desync(), state),
        ) {
            game_stack = game_stack.push(keep_above_drawers(o.map(SessionMessage::Pvp), drawer_moving));
        }
    }
    if let Some(o) = spectate_details_overlay(lang, state) {
        game_stack = game_stack.push(keep_above_drawers(o.map(SessionMessage::Pvp), drawer_moving));
    }

    // The enabled netgraph has its own status region below the game stack.
    let game = container(game_stack).width(Fill).height(Fill);
    let layout = column![game]
        .push_maybe(
            show_netgraph.then(|| {
                // Its own `Idle`: the cursor doesn't hide over it.
                iced::widget::mouse_area(
                    telemetry_panel(lang, look, state, ctx.net_sim_tester).map(SessionMessage::Pvp),
                )
                .interaction(iced::mouse::Interaction::Idle)
            }),
        )
        .width(Fill)
        .height(Fill);
    let mut stacked = stack![layout];

    if show_netgraph {
        if let Some(o) = frame_delay_overlay(lang, look, state) {
            stacked = stacked.push(o.map(SessionMessage::Pvp));
        }
        if ctx.net_sim_tester {
            if let Some(o) = telemetry::net_sim_overlay(lang, state) {
                stacked = stacked.push(o.map(SessionMessage::Pvp));
            }
        }
    }

    if let Some(o) = disconnect_overlay(lang, state) {
        stacked = stacked.push(o);
    }
    // The auto-reconnect modal. Above the disconnect-confirm so that if
    // the link drops while that prompt is open, "Reconnecting…" reads over it.
    if let Some(o) = p.and_then(|p| reconnecting_overlay(lang, p)) {
        stacked = stacked.push(o);
    }
    finish_session_stack(ctx, stacked)
}
