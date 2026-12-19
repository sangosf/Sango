//! Replay-playback session view: the transport bar (play/pause +
//! scrubber + speed and display toggles), the input-display overlay,
//! the opponent-screen presentation, and the scrub hover thumbnail. The
//! [`Message`]s those controls emit are handled in
//! [`crate::session::update::replay`].

use super::*;
use crate::session::replay::ReplaySession;
use crate::session::scrubber;
use crate::session::update::replay::{playhead_tick, Message, SPEED_STEPS};
use crate::session::Message as SessionMessage;
// Explicit so these win over iced's prelude `column!`/`row!` macros (see mod.rs).
use sweeten::widget::{column, row};

mod clip;
mod inputs;
mod pov;
use clip::{clip_lift, clip_strip};
use inputs::input_display_overlay;
pub(crate) use pov::POV_SLOT;
use pov::pov_overlay;

/// The replay bar at rest, from the window's bottom edge: margin +
/// strip padding + scrub bar + the row spacing around the collapsed
/// clip-strip slot + control row + strip padding + plate border.
pub(crate) const REPLAY_BAR_REST: f32 = 12.0 + 8.0 + scrubber::HEIGHT + 4.0 + 4.0 + 32.0 + 8.0 + 2.0;

/// A live match's bar at rest: one row, no scrub bar.
pub(crate) const LIVE_BAR_REST: f32 = 12.0 + 8.0 + 32.0 + 8.0 + 2.0;

/// Vertical clearance that floats a bottom-anchored popover just
/// above the replay transport bar (the bar at rest + a gap). The clip
/// strip's expanded height rides on top via [`clip_lift`].
const POPOVER_LIFT: f32 = REPLAY_BAR_REST + 6.0;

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
        stacked = stacked.push(o.map(SessionMessage::Replay));
    }
    // Whose view is where, also outside the controls gate.
    if let Some(o) = pov_overlay(lang, r, state, ctx.show_replay_pov, ctx.replay_pov_place, pov) {
        stacked = stacked.push(o.map(SessionMessage::Replay));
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

/// Watching a live match: the unlock details card under the corner
/// buttons, as the players' spectate link and password card. A password
/// per player, one Unlock for both, and how each went.
fn unlock_overlay<'a>(lang: &'a LanguageIdentifier, r: &ReplaySession, state: &'a State) -> Option<Element<'a, Message>> {
    use sango_spectate::watch::UnlockState;
    let live = state.live.as_ref().filter(|l| l.unlock_open)?;
    let joined = live.status.joined();
    let name = |i: usize| -> String {
        joined
            .as_ref()
            .and_then(|j| j.info.players.get(i))
            .map(|p| p.name.clone())
            .unwrap_or_default()
    };
    let results = live.status.unlock();
    let colors = live.status.firmware_colors();
    let main_seat = if r.swap_perspective() { 1 - r.local_player() } else { r.local_player() };
    let player = |i: usize| -> Element<'a, Message> {
        let arrow = if i == main_seat { Icon::ArrowDown } else { Icon::ArrowUp };
        // The arrow and seat, followed by the name with its text separator.
        let small = container(iced::widget::Space::new().width(Length::Fixed(3.0)).height(Length::Fixed(3.0))).style(
            |theme: &iced::Theme| iced::widget::container::Style {
                background: Some(iced::Background::Color(widgets::muted_color(theme))),
                border: iced::Border {
                    radius: 999.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            },
        );
        let who = row![
            player_arrow(arrow, colors[i]),
            text(format!("P{}", i + 1)).size(TEXT_CAPTION).font(iced::Font::MONOSPACE),
            small,
            text(name(i)).size(TEXT_CAPTION),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .width(Length::Fixed(110.0));
        let input: Element<'a, Message> = if live.unlocked(i) {
            // Unlocked: say so, and a way to lock it again.
            row![
                Icon::LockOpen.widget().size(TEXT_CAPTION).style(widgets::success_text_style),
                text(t!(lang, "session-spectate-unlock-done")).size(TEXT_CAPTION).style(widgets::success_text_style),
                iced::widget::space::horizontal(),
                button(
                    row![Icon::Lock.widget().size(TEXT_CAPTION), text(t!(lang, "session-spectate-lock")).size(TEXT_CAPTION)]
                        .spacing(4)
                        .align_y(Alignment::Center),
                )
                .padding([4.0, 8.0])
                .style(widgets::neutral)
                .on_press(Message::LockPlayer(i)),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .width(Fill)
            .into()
        } else if live.status.known(i) {
            // Locked again here, the password known: unlock with a click.
            row![
                Icon::Lock.widget().size(TEXT_CAPTION).style(widgets::muted_text_style),
                text(t!(lang, "session-spectate-locked")).size(TEXT_CAPTION).style(widgets::muted_text_style),
                iced::widget::space::horizontal(),
                button(
                    row![Icon::LockOpen.widget().size(TEXT_CAPTION), text(t!(lang, "session-spectate-unlock-ok")).size(TEXT_CAPTION)]
                        .spacing(4)
                        .align_y(Alignment::Center),
                )
                .padding([4.0, 8.0])
                .style(widgets::neutral)
                .on_press(Message::RevealPlayer(i)),
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .width(Fill)
            .into()
        } else {
            sweeten::widget::text_input(&t!(lang, "session-spectate-unlock-field"), &live.unlock_text[i])
                .size(TEXT_BODY)
                .padding([6.0, 10.0])
                .width(Fill)
                .style(widgets::chunky_text_input)
                .on_input(move |s| Message::UnlockText(i, s))
                .on_submit(Message::UnlockSubmit)
                .into()
        };
        row![who, input].spacing(8).align_y(Alignment::Center).into()
    };
    let unlock = button(
        row![Icon::LockOpen.widget().size(TEXT_BODY), text(t!(lang, "session-spectate-unlock-ok")).size(TEXT_BODY)]
            .spacing(6)
            .align_y(Alignment::Center),
    )
        .padding([6.0, 12.0])
        .style(widgets::neutral)
        .on_press_maybe((!(live.unlocked(0) && live.unlocked(1))).then_some(Message::UnlockSubmit));
    // How each went.
    let mut notes = column![].spacing(2);
    for (i, result) in results.into_iter().enumerate() {
        let line = match result {
            UnlockState::Unlocked => Some((t!(lang, "session-spectate-unlock-success", name = name(i)), widgets::success_text_style as fn(&iced::Theme) -> iced::widget::text::Style)),
            UnlockState::Wrong => Some((t!(lang, "session-spectate-unlock-wrong", name = name(i)), widgets::danger_text_style as _)),
            UnlockState::Waiting => Some((t!(lang, "session-spectate-unlock-checking"), widgets::muted_text_style as _)),
            UnlockState::TooSoon => Some((t!(lang, "session-spectate-unlock-too-soon"), widgets::muted_text_style as _)),
            UnlockState::Idle => None,
        };
        if let Some((line, style)) = line {
            notes = notes.push(text(line).size(TEXT_CAPTION).style(style));
        }
    }
    let body = column![
        row![
            Icon::Lock.widget().size(TEXT_BODY),
            text(t!(lang, "session-spectate-unlock-title")).size(TEXT_BODY),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        text(t!(lang, "session-spectate-unlock-tip")).size(TEXT_CAPTION).style(widgets::muted_text_style),
        row![column![player(0), player(1)].spacing(6).width(Fill), unlock]
            .spacing(8)
            .align_y(Alignment::Center),
        notes,
    ]
    .spacing(8)
    .width(Length::Fixed(380.0));
    // The theme's panel, as the players' spectate card.
    let panel = container(body).padding(14).style(widgets::panel);
    // A press on the card stays on it; anywhere else closes it.
    let panel = iced::widget::mouse_area(panel).on_press(Message::Nothing);
    let away = iced::widget::mouse_area(iced::widget::Space::new().width(Fill).height(Fill)).on_press(Message::ToggleUnlock);
    Some(
        iced::widget::stack![
            away,
            container(panel)
                .width(Fill)
                .height(Fill)
                .align_x(iced::alignment::Horizontal::Right)
                .align_y(iced::alignment::Vertical::Top)
                .padding(iced::Padding {
                    top: 56.0,
                    right: 12.0,
                    ..Default::default()
                }),
        ]
        .into(),
    )
}

/// Spectating a live match: a line at the top saying what the match is
/// doing when it isn't simply playing (waiting for more, the sending
/// player reconnecting, this viewer reconnecting, over). Outside the
/// controls gate: it is news, not a control.
fn live_status_overlay<'a>(
    lang: &'a LanguageIdentifier,
    r: &'a ReplaySession,
    state: &'a State,
) -> Option<Element<'a, SessionMessage>> {
    use sango_spectate::watch::WatchState;
    let live = state.live.as_ref()?;
    let line = match live.status.state() {
        WatchState::HostReconnecting => t!(lang, "spectate-live-host-reconnecting"),
        WatchState::Reconnecting => t!(lang, "spectate-live-reconnecting"),
        WatchState::Failed => t!(
            lang,
            "spectate-live-failed",
            error = live.status.error().unwrap_or_default()
        ),
        WatchState::Ended if r.current_tick() >= r.total_ticks() => t!(lang, "spectate-live-ended"),
        _ if r.waiting_for_live() => t!(lang, "spectate-live-waiting"),
        _ => return None,
    };
    Some(
        container(
            container(text(line).size(TEXT_BODY))
                .padding([6.0, 12.0])
            .style(hud_chip_plate),
        )
        .width(Fill)
        .align_x(iced::alignment::Horizontal::Center)
        .padding(iced::Padding {
            top: 12.0,
            ..Default::default()
        })
        .into(),
    )
}

/// Spectating a live match that plays faster to catch up (during a
/// Custom Screen): "Catching up" at the bottom left, for while the bar
/// with its LIVE badge is hidden, so the speed-up has a reason on screen.
fn catching_up_overlay<'a>(
    lang: &'a LanguageIdentifier,
    r: &'a ReplaySession,
    state: &'a State,
) -> Option<Element<'a, SessionMessage>> {
    state.live.as_ref()?;
    if !r.is_live() || r.live_trim() <= 1.0 {
        return None;
    }
    Some(
        container(
            container(
                row![
                    Icon::FastForward.widget().size(TEXT_BODY),
                    text(t!(lang, "spectate-live-catching-up-speed", speed = format!("{}", r.live_trim()))).size(TEXT_BODY)
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6.0, 12.0])
                .style(hud_chip_plate),
        )
        .width(Fill)
        .height(Fill)
        .align_x(iced::alignment::Horizontal::Left)
        .align_y(iced::alignment::Vertical::Bottom)
        .padding(12.0)
        .into(),
    )
}

/// The watched recording's identity, top-left opposite the session
/// commands. It rides the controls' auto-hide transition: visible while the
/// viewer is being operated, then clear of the game once the cursor rests.
/// The filename leads; the denser replay header is one muted line beneath it.
/// The plate may use all room left of the corner commands, wrapping only when
/// the window genuinely cannot fit the name on one line.
fn replay_info_overlay<'a>(
    lang: &'a LanguageIdentifier,
    r: &'a ReplaySession,
    state: &'a State,
) -> Option<Element<'a, SessionMessage>> {
    let path = state.replay_path.as_ref()?;
    let filename = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());

    let metadata = r.metadata();
    let game = crate::library::game::short_name(lang, r.local_game());
    let family = r.local_game().family_and_variant().0;
    let match_type =
        crate::library::game::match_type_name(lang, family, metadata.match_type as u8, metadata.match_subtype as u8);
    let (local, remote) = r.nicknames();
    let players = match (local.is_empty(), remote.is_empty()) {
        (false, false) => Some(format!("{local} vs {remote}")),
        (false, true) => Some(local.to_owned()),
        (true, false) => Some(remote.to_owned()),
        (true, true) => None,
    };
    let recorded_at = std::time::UNIX_EPOCH
        .checked_add(std::time::Duration::from_millis(metadata.ts))
        .map(|time| {
            chrono::DateTime::<chrono::Local>::from(time)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        });
    let detail = std::iter::once(game)
        .chain(std::iter::once(match_type))
        .chain(players)
        .chain(recorded_at)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");

    let copy = column![
        text(filename)
            .size(TEXT_BODY)
            .wrapping(iced::advanced::text::Wrapping::WordOrGlyph),
        text(detail).size(TEXT_CAPTION).style(widgets::muted_text_style),
    ]
    .spacing(2);
    let plate = container(copy).padding([8, 12]).style(hud_chip_plate);
    let slid = anim::slide_in(
        plate,
        state.controls_anim.progress(iced::time::Instant::now()),
        iced::Vector::new(0.0, -CONTROLS_SLIDE),
    );
    Some(
        container(slid)
            .width(Fill)
            .height(Fill)
            .align_x(iced::alignment::Horizontal::Left)
            .align_y(iced::alignment::Vertical::Top)
            .padding(iced::Padding {
                top: 12.0,
                // Two 32 px command buttons, their 6 px gap, and breathing
                // room: the title can grow across the rest without colliding.
                right: 94.0,
                bottom: 12.0,
                left: 12.0,
            })
            .into(),
    )
}

/// The floating replay transport: the transport / toggles strip in a
/// [`widgets::panel`] plate, bottom-anchored over the emulator and
/// spanning the window (the scrubber is Fill-width). Hiding slides it
/// past the window's bottom edge — iced has no subtree opacity to
/// fade with, but fully clearing the edge reads the same. The bar's
/// own hover pin keeps it up while the cursor rests on it.
fn replay_controls<'a>(
    lang: &'a LanguageIdentifier,
    r: &'a ReplaySession,
    state: &'a State,
    show_replay_inputs: bool,
    show_replay_pov: bool,
    input_players: [bool; 2],
    opponent_view: crate::config::OpponentView,
    pov: (crate::config::OpponentView, bool),
    rendering: crate::config::DsRendering,
    clip_export: ClipExport,
    clip_job: Option<ClipJob<'a>>,
    queued: usize,
    autoplay_queue: bool,
) -> Element<'a, SessionMessage> {
    let now = iced::time::Instant::now();
    let hide_progress = state.controls_anim.progress(now);
    let panel = container(replay_bar(
        lang,
        r,
        state,
        show_replay_inputs,
        show_replay_pov,
        input_players,
        opponent_view,
        pov,
        rendering,
        clip_export,
        clip_job,
        queued,
        autoplay_queue,
    ))
    .width(Fill)
    .style(hud_chip_plate);
    // The bar's own messages are replay-local; lift them into the
    // session message space before the shared hover-pin wrapper.
    let panel = Element::from(panel).map(SessionMessage::Replay);
    // iced's mouse_area — sweeten's `on_exit` never fires (see the
    // note in `finish_session_stack`), which left the hover pin stuck
    // and the bar permanently visible. `on_press` is a capture sink: a click on
    // the bar's plate (between controls) re-asserts the pin instead
    // of falling through to the screen's play/pause toggle.
    let hover_pin = iced::widget::mouse_area(panel)
        .on_enter(SessionMessage::ControlsHovered(true))
        .on_exit(SessionMessage::ControlsHovered(false))
        .on_press(SessionMessage::ControlsHovered(true));
    let slid = anim::slide_in(hover_pin, hide_progress, iced::Vector::new(0.0, CONTROLS_SLIDE));
    container(slid)
        .width(Fill)
        .height(Fill)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Bottom)
        .padding(12)
        .into()
}

/// The replay bar's strip: full transport (play/pause + scrubber +
/// tick readouts), the clip strip when it's open, and the speed and
/// display toggles. Other session kinds have no transport; their few
/// controls live in the corner commands ([`corner_commands_overlay`]).
/// A transport bar button's tooltip, empty while one of the bar's menus
/// is open: drawn later, a tooltip covered the open menu.
struct BarTip<'a>(Element<'a, Message>);

impl<'a> BarTip<'a> {
    fn gap(self, _gap: impl Into<iced::Pixels>) -> Self {
        self
    }
}

impl<'a> From<BarTip<'a>> for Element<'a, Message> {
    fn from(tip: BarTip<'a>) -> Self {
        tip.0
    }
}

fn bar_tip<'a>(
    menu_open: bool,
    content: impl Into<Element<'a, Message>>,
    bubble: impl Into<Element<'a, Message>>,
    position: iced::widget::tooltip::Position,
) -> BarTip<'a> {
    // The tooltip stays (the widget tree keeps its shape, so an open
    // menu keeps its state); only what it shows goes.
    let bubble: Element<'a, Message> = if menu_open { iced::widget::Space::new().into() } else { bubble.into() };
    BarTip(iced::widget::tooltip(content, bubble, position).gap(4).into())
}

fn replay_bar<'a>(
    lang: &'a LanguageIdentifier,
    r: &'a ReplaySession,
    state: &'a State,
    show_replay_inputs: bool,
    show_replay_pov: bool,
    input_players: [bool; 2],
    opponent_view: crate::config::OpponentView,
    pov: (crate::config::OpponentView, bool),
    rendering: crate::config::DsRendering,
    clip_export: ClipExport,
    clip_job: Option<ClipJob<'a>>,
    queued: usize,
    autoplay_queue: bool,
) -> Element<'a, Message> {
    // No ellipsis popover for replays — the speed picker sits
    // directly in the bar, and Settings + Close float top-right
    // (see `corner_commands_overlay`).
    // Speed: a dropdown of the steps, triggered by a chip wearing the
    // same plate chrome as the toggles beside it. The current step
    // carries the menu's check and the tooltip names it; the plate
    // lights up while off realtime.
    let current = r.speed();
    let speed_idx = SPEED_STEPS
        .iter()
        .position(|&v| current == v)
        .expect("replay speed is always a transport preset");
    let speed_step_label = |v: f32| {
        if v.fract() == 0.0 {
            format!("{}×", v as i32)
        } else {
            format!("{:.1}×", v)
        }
    };
    let custom_screen_speedup = r.custom_screen_speedup();
    let speed_engaged = speed_idx != 1 || custom_screen_speedup;
    let speed_style = lit_plate_button(speed_engaged);
    let mut speed_items: Vec<widgets::MenuItem<Message>> = SPEED_STEPS
        .iter()
        .enumerate()
        .map(|(i, &v)| widgets::MenuItem::toggle(speed_step_label(v), Message::SetSpeed(v), i == speed_idx))
        .collect();
    let custom_screen_speedup_label = t!(lang, "playback-speed-custom-screen");
    speed_items.push(widgets::MenuItem::toggle(
        custom_screen_speedup_label.clone(),
        Message::ToggleCustomScreenSpeedup,
        custom_screen_speedup,
    ));
    let speed_tooltip = if custom_screen_speedup {
        format!(
            "{}: {} · {}",
            t!(lang, "playback-speed"),
            speed_step_label(SPEED_STEPS[speed_idx]),
            custom_screen_speedup_label,
        )
    } else {
        format!(
            "{}: {}",
            t!(lang, "playback-speed"),
            speed_step_label(SPEED_STEPS[speed_idx]),
        )
    };
    let speed_menu = bar_tip(state.bar_menu_open, 
        widgets::MenuButton::new(
            container(Icon::Gauge.widget().size(16.0))
                .width(iced::Length::Fixed(18.0))
                .height(iced::Length::Fixed(18.0))
                .center(Fill),
            speed_items,
            true,
            [7.0, 7.0],
            crate::ui::style::STANDARD_PADDING,
            speed_style,
        )
        // Short labels + a check: the default pane would be mostly air.
        .menu_width(240.0)
        // Pin the bar + keep the strip expanded while the pane is up:
        // iced hides the cursor from the base tree while any overlay
        // is open (Cursor::Unavailable), so the hover pin goes blind —
        // and gets actively cleared by its own on_exit — exactly when
        // the chrome must not hide or collapse under the open menu.
        .on_toggle(Message::BarMenuToggled),
        widgets::tooltip_bubble(speed_tooltip),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4);

    // Input display toggle: quiet plate at rest, lit glyph + tinted
    // hairline while the overlay is on — the setup handles'
    // "identity in the glyph" treatment, not a full CTA fill.
    // Input display: a menu with the display itself (also `I`) and which
    // players' pads it shows, named by player number and nickname.
    let input_toggle_style = lit_plate_button(show_replay_inputs);
    let mut input_items = vec![widgets::MenuItem::toggle(
        t!(lang, "playback-input-display-show"),
        Message::ToggleInputDisplay,
        show_replay_inputs,
    )
    .shortcut("I")];
    for player in 0..2usize {
        let name = r
            .metadata()
            .side(player as u8)
            .map(|s| s.nickname.clone())
            .filter(|n| !n.is_empty());
        let mut label = t!(lang, "playback-input-display-player", number = (player + 1) as i64);
        if let Some(name) = name {
            label = format!("{label} · {name}");
        }
        if player == r.local_player() {
            label = format!("{label} ({})", t!(lang, "playback-input-display-recorder"));
        }
        input_items.push(widgets::MenuItem::toggle(
            label,
            Message::SetInputPlayer(player, !input_players[player]),
            input_players[player],
        ));
    }
    // The whose-view card, left of the input display.
    let pov_toggle = bar_tip(
        state.bar_menu_open,
        button(
            container(Icon::Eye.widget().size(16.0))
                .width(iced::Length::Fixed(18.0))
                .height(iced::Length::Fixed(18.0))
                .center(Fill),
        )
        // Sized as the bar's other buttons: unsized, its centred icon
        // filled the whole bar.
        .padding(0)
        .width(iced::Length::Fixed(32.0))
        .height(iced::Length::Fixed(32.0))
        .style(lit_plate_button(show_replay_pov))
        .on_press(Message::TogglePovCard),
        widgets::tooltip_bubble(t!(lang, "playback-pov-card")),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4);
    let input_toggle = bar_tip(state.bar_menu_open, 
        widgets::MenuButton::new(
            container(Icon::Gamepad2.widget().size(16.0))
                .width(iced::Length::Fixed(18.0))
                .height(iced::Length::Fixed(18.0))
                .center(Fill),
            input_items,
            true,
            [7.0, 7.0],
            crate::ui::style::STANDARD_PADDING,
            input_toggle_style,
        )
        .menu_width(300.0)
        .on_toggle(Message::BarMenuToggled),
        widgets::tooltip_bubble(t!(lang, "playback-input-display")),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4);

    // Opponent view: one menu replaces the old binary PiP toggle. The
    // selected row owns both whether the auxiliary renderer runs and how its
    // surface is laid out; non-Off choices light the trigger like the other
    // display controls.
    let opponent_view_style = lit_plate_button(opponent_view != crate::config::OpponentView::Off);
    let opponent_view_menu = bar_tip(state.bar_menu_open, 
        widgets::MenuButton::new(
            container(opponent_view_icon(opponent_view).widget().size(16.0))
                .width(iced::Length::Fixed(18.0))
                .height(iced::Length::Fixed(18.0))
                .center(Fill),
            opponent_view_items(lang, opponent_view, Message::SetOpponentView, true),
            true,
            [7.0, 7.0],
            crate::ui::style::STANDARD_PADDING,
            opponent_view_style,
        )
        // Room for the longest label ("(top screen)" added) beside its key.
        .menu_width(380.0)
        .on_toggle(Message::BarMenuToggled),
        widgets::tooltip_bubble(format!(
            "{} ({}): {}",
            t!(lang, "playback-opponent-view"),
            opponent_view_shortcut(opponent_view),
            opponent_view_label(lang, opponent_view)
        )),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4);

    // 3D renderer: the player's own choice, apart from the one matches
    // use. One menu picks the renderer (and its one option); while an
    // OpenGL renderer is picked, a second picks its internal resolution.
    let renderer_menu = {
        use crate::config::DsRenderer3d as R;
        let with = |f: fn(&mut crate::config::DsRendering)| {
            let mut r = rendering;
            f(&mut r);
            Message::SetRendering(r)
        };
        let kind_label = |kind: R| match kind {
            R::Software => t!(lang, "settings-ds-renderer-software"),
            R::OpenGl => t!(lang, "settings-ds-renderer-opengl"),
            R::OpenGlCompute => t!(lang, "settings-ds-renderer-opengl-compute"),
        };
        let mut items: Vec<widgets::MenuItem<Message>> = [R::Software, R::OpenGl, R::OpenGlCompute]
            .into_iter()
            .map(|kind| {
                let mut r = rendering;
                r.renderer = kind;
                widgets::MenuItem::toggle(kind_label(kind), Message::SetRendering(r), rendering.renderer == kind)
            })
            .collect();
        match rendering.renderer {
            R::Software => {}
            R::OpenGl => items.push(widgets::MenuItem::toggle(
                t!(lang, "settings-ds-better-polygons"),
                with(|r| r.better_polygons = !r.better_polygons),
                rendering.better_polygons,
            )),
            R::OpenGlCompute => items.push(widgets::MenuItem::toggle(
                t!(lang, "settings-ds-hires-coordinates"),
                with(|r| r.hires_coordinates = !r.hires_coordinates),
                rendering.hires_coordinates,
            )),
        }
        bar_tip(state.bar_menu_open, 
            widgets::MenuButton::new(
                container(Icon::Box.widget().size(16.0))
                    .width(iced::Length::Fixed(18.0))
                    .height(iced::Length::Fixed(18.0))
                    .center(Fill),
                items,
                true,
                [7.0, 7.0],
                crate::ui::style::STANDARD_PADDING,
                lit_plate_button(rendering.renderer != R::Software),
            )
            .menu_width(300.0)
            .on_toggle(Message::BarMenuToggled),
            widgets::tooltip_bubble(format!(
                "{}: {}",
                t!(lang, "settings-ds-renderer"),
                kind_label(rendering.renderer)
            )),
            iced::widget::tooltip::Position::Top,
        )
        .gap(4)
    };
    let resolution_menu: Option<Element<'a, Message>> =
        (rendering.renderer != crate::config::DsRenderer3d::Software).then(|| {
            let scale = rendering.scale.clamp(1, 16);
            let items: Vec<widgets::MenuItem<Message>> = (1..=16u8)
                .map(|s| {
                    let mut r = rendering;
                    r.scale = s;
                    widgets::MenuItem::toggle(
                        format!("{s}× ({}×{})", 256 * s as u32, 192 * s as u32),
                        Message::SetRendering(r),
                        s == scale,
                    )
                })
                .collect();
            bar_tip(state.bar_menu_open, 
                widgets::MenuButton::new(
                    container(text(format!("{scale}×")).size(TEXT_CAPTION))
                        .height(iced::Length::Fixed(18.0))
                        .center_y(Fill),
                    items,
                    true,
                    [7.0, 9.0],
                    crate::ui::style::STANDARD_PADDING,
                    lit_plate_button(true),
                )
                .menu_width(200.0)
                .on_toggle(Message::BarMenuToggled),
                widgets::tooltip_bubble(match super::frame::needed_scale(state, opponent_view).filter(|&n| n < scale) {
                    // Lowered to what the screens are drawn at.
                    Some(lowered) => t!(lang, "session-resolution-lowered", scale = scale as i64, lowered = lowered as i64),
                    None => t!(lang, "session-resolution", scale = scale as i64),
                }),
                iced::widget::tooltip::Position::Top,
            )
            .gap(4)
            .into()
        });

    // Perspective swap: the main screen shows the opponent's re-simulated
    // view; the PiP (if on) carries the local screen. Same chip recipe.
    let swapped = r.swap_perspective();
    let swap_toggle_style = lit_plate_button(swapped);
    let swap_toggle = bar_tip(state.bar_menu_open, 
        button(
            container(Icon::ArrowLeftRight.widget().size(16.0))
                .width(iced::Length::Fixed(18.0))
                .height(iced::Length::Fixed(18.0))
                .center(Fill),
        )
        .padding(0)
        .width(iced::Length::Fixed(32.0))
        .height(iced::Length::Fixed(32.0))
        .style(swap_toggle_style)
        .on_press(Message::ToggleSwapPerspective),
        widgets::tooltip_bubble(t!(lang, "playback-swap-perspective")),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4);

    // Clip tools live behind one scissors toggle so the resting bar
    // stays a transport, not an editor: toggling expands the clip
    // strip (see [`clip_strip`]) between the scrubber and this row.
    let tools_open = state.scrub.tools_open;
    let (mark_in, mark_out) = (state.scrub.mark_in, state.scrub.mark_out);
    let clip_toggle_style = lit_plate_button(tools_open);
    let clip_toggle = bar_tip(state.bar_menu_open, 
        button(
            container(Icon::Scissors.widget().size(16.0))
                .width(iced::Length::Fixed(18.0))
                .height(iced::Length::Fixed(18.0))
                .center(Fill),
        )
        .padding(0)
        .width(iced::Length::Fixed(32.0))
        .height(iced::Length::Fixed(32.0))
        .style(clip_toggle_style)
        .on_press(Message::ToggleClipTools),
        widgets::tooltip_bubble(t!(lang, "playback-clip-tools")),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4);

    // YouTube-style rows: [scrubber, full width] / [play + readout +
    // spacer + chips].
    let total = r.total_ticks().max(1);
    // A replay's clicks are held to what the keyframe pass has covered;
    // a live match can be sought anywhere it has received: a seek ahead
    // walks from the playhead, one back lands on the nearest keyframe.
    let seekable = if r.is_live() { total } else { r.prefetch_progress().min(total) };
    let scrub = scrubber::Scrubber::new(
        playhead_tick(r, state),
        total,
        seekable,
        Message::ScrubPreview,
        Message::ScrubCommit,
        Message::ScrubHover,
    )
    .round_boundaries(r.round_boundaries())
    .clip_marks((mark_in, mark_out))
    .view();

    // The clip strip's slot is always in the tree, collapsed to a
    // sliver rather than unmounted: iced diffs widget state by tree
    // position, so mounting it on toggle would shift the controls
    // subtree and reset its widget state mid-interaction — the speed
    // menu's open dropdown died exactly that way.
    let clip_row: Element<'a, Message> = if tools_open {
        clip_strip(lang, state, clip_export, clip_job)
    } else {
        iced::widget::Space::new().height(0.001).into()
    };

    let controls = row![].spacing(10).align_y(Alignment::Center);
    // A live match plays forward only: no scrub bar, transport, speed or
    // clips; the LIVE status and the display toggles.
    if state.live.is_some() {
        let controls = controls
            .push_maybe(live_badge(lang, r, state))
            .push(
                text(format_tick(r.current_tick()))
                    .size(14)
                    .font(iced::Font::MONOSPACE)
                    .style(widgets::muted_text_style),
            )
            .push(pov_line(lang, r, pov))
            .push_maybe(live_viewers_chip(lang, state))
            .push(iced::widget::space::horizontal())
            .push(pov_toggle)
            .push(input_toggle)
            .push(opponent_view_menu)
            .push(swap_toggle)
            .push(renderer_menu)
            .push_maybe(resolution_menu);
        return column![].spacing(4).padding([8, 8]).width(Fill).push(controls).into();
    }
    let controls = replay_transport(lang, r, state, controls, queued, autoplay_queue, pov_line(lang, r, pov))
        .push(clip_toggle)
        .push(speed_menu)
        .push(pov_toggle)
        .push(input_toggle)
        .push(opponent_view_menu)
        .push(swap_toggle)
        .push(renderer_menu)
        .push_maybe(resolution_menu);

    column![]
        .spacing(4)
        .padding([8, 8])
        .width(Fill)
        .push(scrub)
        .push(clip_row)
        .push(controls)
        .into()
}

/// The replay transport: circular play/pause, current tick, scrubber,
/// total tick — pushed onto the strip in that order.
fn replay_transport<'a>(
    lang: &'a LanguageIdentifier,
    r: &'a ReplaySession,
    state: &State,
    controls: sweeten::widget::Row<'a, Message>,
    queued: usize,
    autoplay_queue: bool,
    pov: Element<'a, Message>,
) -> sweeten::widget::Row<'a, Message> {
    let total = r.total_ticks().max(1);
    let cur = playhead_tick(r, state);
    // The emu thread is paused for the duration of a scrub drag and
    // the seek chase that follows it, but when playback resumes on
    // landing the session is logically still *playing* — flipping the
    // button to "Play" mid-scrub reads as a stuck pause.
    let logically_playing = (state.scrub.preview.is_some() && state.scrub.resume) || r.seek_will_resume();
    let (play_pause_icon, play_pause_label, paused) = if r.is_paused() && !logically_playing {
        (Icon::Play, t!(lang, "playback-play"), true)
    } else {
        (Icon::Pause, t!(lang, "playback-pause"), false)
    };

    // Play/Pause is the transport's centerpiece — promote to
    // the primary-button style when paused (the affordance
    // the user is most likely looking for at rest) and keep
    // it neutral while playing. Either way it sits a notch
    // bigger than the other strip controls and is rendered
    // as a perfect circle (square padding + huge radius) so
    // it reads as a console transport button instead of a
    // generic pill.
    let base_style: fn(&iced::Theme, iced::widget::button::Status) -> iced::widget::button::Style = if paused {
        // Paused keeps the one accent in the bar — Play is the
        // affordance the user is looking for at rest.
        widgets::primary_button
    } else {
        // Playing rides the same flat plate as the floating chips.
        telemetry_plate_button
    };
    let play_pause_style = move |theme: &iced::Theme, status: iced::widget::button::Status| {
        let mut style = base_style(theme, status);
        style.border.radius = 999.0.into();
        style
    };
    // Compact circle, a notch bigger than the chip buttons so it
    // still reads as the transport's centerpiece.
    let play_pause_btn = bar_tip(state.bar_menu_open, 
        button(
            iced::widget::container(play_pause_icon.widget().size(16.0))
                .width(iced::Length::Fixed(18.0))
                .height(iced::Length::Fixed(18.0))
                .center(Fill),
        )
        .padding(0)
        .width(iced::Length::Fixed(32.0))
        .height(iced::Length::Fixed(32.0))
        .style(play_pause_style)
        .on_press(Message::TogglePlay),
        widgets::tooltip_bubble(play_pause_label),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4);

    // Tick readout, YouTube-style "cur / total" beside the play
    // button: monospaced + bumped one tier above caption so it reads
    // as digital-clock numerals, the current tick primary-tinted so
    // the eye picks it up as playback state.
    let tick_style = |theme: &iced::Theme| iced::widget::text::Style {
        color: Some(theme.palette().primary),
    };
    // Skip-to-next, immediately right of Play — it's transport, not a
    // display toggle, so it belongs in this cluster rather than out with
    // the chips. Icon only: the count is a detail, so it rides the
    // tooltip instead of putting a live number in the bar. Absent
    // entirely when nothing is queued.
    let skip_btn: Option<Element<'a, Message>> = (queued > 0).then(|| {
        bar_tip(state.bar_menu_open, 
            button(
                iced::widget::container(Icon::SkipForward.widget().size(16.0))
                    .width(iced::Length::Fixed(18.0))
                    .height(iced::Length::Fixed(18.0))
                    .center(Fill),
            )
            .padding(0)
            .width(iced::Length::Fixed(32.0))
            .height(iced::Length::Fixed(32.0))
            .style(telemetry_plate_button)
            .on_press(Message::SkipToQueued),
            widgets::tooltip_bubble(t!(lang, "replays-queue-up-next", n = queued as i64)),
            iced::widget::tooltip::Position::Top,
        )
        .gap(4)
        .into()
    });
    // Autoplay toggle, right of the skip and shown with it: lit while a
    // finished replay hands over to the next queued one on its own.
    let autoplay_btn: Option<Element<'a, Message>> = (queued > 0).then(|| {
        bar_tip(state.bar_menu_open, 
            button(
                iced::widget::container(Icon::ListVideo.widget().size(16.0))
                    .width(iced::Length::Fixed(18.0))
                    .height(iced::Length::Fixed(18.0))
                    .center(Fill),
            )
            .padding(0)
            .width(iced::Length::Fixed(32.0))
            .height(iced::Length::Fixed(32.0))
            .style(lit_plate_button(autoplay_queue))
            .on_press(Message::ToggleQueueAutoplay),
            widgets::tooltip_bubble(t!(lang, "playback-queue-autoplay")),
            iced::widget::tooltip::Position::Top,
        )
        .gap(4)
        .into()
    });
    let controls = controls.push(play_pause_btn);
    let controls = skip_btn
        .into_iter()
        .chain(autoplay_btn)
        .fold(controls, |c, b| c.push(b));
    controls
        .push(
            row![
                text(format_tick(cur))
                    .size(14)
                    .font(iced::Font::MONOSPACE)
                    .style(tick_style),
                text("/").size(14).style(widgets::muted_text_style),
                text(format_tick(total))
                    .size(14)
                    .font(iced::Font::MONOSPACE)
                    .style(widgets::muted_text_style),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .push(pov)
        // The chips ride the bar's right edge; the transport cluster
        // stays left, split apart by this filler.
        .push(iced::widget::space::horizontal())
}

/// Who plays, and whose view is where: P1's and P2's names, the side
/// shown on the main screen, the other one.
pub(super) struct Povs {
    pub p1: String,
    pub p2: String,
    pub main: String,
    pub other: String,
}

impl Povs {
    /// The main and other screens' names in the order they show: the
    /// other first when the main console comes second (right or under).
    pub(super) fn placed(self, main_second: bool) -> Self {
        if main_second {
            Self {
                main: self.other,
                other: self.main,
                ..self
            }
        } else {
            self
        }
    }
}

pub(super) fn povs(r: &ReplaySession) -> Povs {
    let (local, remote) = r.nicknames();
    let (p1, p2) = if r.local_player() == 0 { (local, remote) } else { (remote, local) };
    let (main, other) = if r.swap_perspective() { (remote, local) } else { (local, remote) };
    Povs {
        p1: p1.to_string(),
        p2: p2.to_string(),
        main: main.to_string(),
        other: other.to_string(),
    }
}

/// After the time in the bar: "| P1 vs P2 | " and whose view shows
/// where, by the opponent view (one screen: the current POV; stacked:
/// left and right, or up and down), as [`pov_stacking`] places them.
fn pov_line<'a>(
    lang: &'a LanguageIdentifier,
    r: &ReplaySession,
    (view, main_second): (crate::config::OpponentView, bool),
) -> Element<'a, Message> {
    use crate::config::OpponentView as V;
    let p = povs(r).placed(main_second);
    let where_ = match view {
        V::Off | V::PictureInPicture => t!(lang, "playback-pov-current", name = p.main.as_str()),
        V::StackHorizontally => t!(lang, "playback-pov-left-right", left = p.main.as_str(), right = p.other.as_str()),
        V::StackVertically => t!(lang, "playback-pov-up-down", up = p.main.as_str(), down = p.other.as_str()),
    };
    let bar = || text("|").size(14).style(widgets::muted_text_style);
    row![
        bar(),
        text(t!(lang, "playback-pov-versus", a = p.p1.as_str(), b = p.p2.as_str()))
            .size(14)
            .style(widgets::muted_text_style)
            .wrapping(iced::advanced::text::Wrapping::None),
        bar(),
        text(where_)
            .size(14)
            .style(widgets::muted_text_style)
            .wrapping(iced::advanced::text::Wrapping::None),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .into()
}

/// Watching a live match: a LIVE status at the bar's left, lit while
/// playback is near the match's newest move, dimmed ("catching up", with
/// how far behind) while it isn't. Status only: playback finds its own
/// way back.
fn live_badge<'a>(lang: &'a LanguageIdentifier, r: &'a ReplaySession, state: &State) -> Option<Element<'a, Message>> {
    state.live.as_ref()?;
    if !r.is_live() {
        return None;
    }
    let behind = r.total_ticks().saturating_sub(r.current_tick());
    let at_live = state.live.as_ref().is_some_and(|l| l.at_live);
    let dot = iced::widget::container(iced::widget::Space::new().width(8).height(8)).style(move |theme: &iced::Theme| {
        iced::widget::container::Style {
            background: Some(if at_live {
                iced::Color::from_rgb8(0xe5, 0x39, 0x35).into()
            } else {
                theme.extended_palette().background.strong.color.into()
            }),
            border: iced::Border {
                radius: 999.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    });
    // Behind: catching up only while playing faster (a Custom Screen, or
    // a Custom Gauge left full too long); until then, just behind.
    let catching_up = r.live_trim() > 1.0;
    let seconds = format!("{:.1}", behind as f32 / 60.0);
    let label = if at_live {
        text(t!(lang, "spectate-live-badge")).size(TEXT_BODY)
    } else if catching_up {
        text(t!(lang, "spectate-live-catching-up")).size(TEXT_BODY).style(widgets::muted_text_style)
    } else {
        text(t!(lang, "spectate-live-behind-badge")).size(TEXT_BODY).style(widgets::muted_text_style)
    };
    let tip = if at_live {
        t!(lang, "spectate-live-watching")
    } else if catching_up {
        t!(lang, "spectate-live-behind", seconds = seconds.as_str())
    } else {
        t!(lang, "spectate-live-behind-waiting", seconds = seconds.as_str())
    };
    Some(
        iced::widget::tooltip(
            container(row![dot, label].spacing(6).align_y(Alignment::Center))
                .padding([4, 10])
                .style(hud_chip_plate),
            widgets::tooltip_bubble(tip),
            iced::widget::tooltip::Position::Top,
        )
        .gap(4)
        .into(),
    )
}

/// A live match's viewer: the players' setup drawers, each as its
/// player lets spectators see it (or a password unlocked it): the width
/// each open one takes from the game area (`[left, right]`).
pub(crate) fn live_drawer_slots(state: &State, r: &ReplaySession) -> [Option<f32>; 2] {
    let seats: [bool; 2] = std::array::from_fn(|p| state.live.is_some() && r.shows(p, sango_match::spectator::SETUP));
    let panes = state.pvp_panes.as_ref().filter(|_| state.live.is_some());
    [
        panes
            .filter(|p| seats[0] && p.local_loaded.is_some() && state.self_panel.shown())
            .map(|p| p.pane_width(0)),
        panes
            .filter(|p| seats[1] && p.opponent_loaded.is_some() && state.opponent_panel.shown())
            .map(|p| p.pane_width(1)),
    ]
}

/// Watching a live match: how many are watching (this viewer too),
/// after another bar past where each player's view is, as the players'
/// own spectator count reads; who they are on hover. Nothing until the
/// relay says (an older relay never does).
fn live_viewers_chip<'a>(lang: &'a LanguageIdentifier, state: &State) -> Option<Element<'a, Message>> {
    let status = &state.live.as_ref()?.status;
    let (count, names) = status.viewers()?;
    let tip = viewers_tip(lang, count, &names, status.own_name());
    let count = iced::widget::tooltip(
        row![
            Icon::Eye.widget().size(14.0).style(widgets::muted_text_style),
            text(count.to_string()).size(14).style(widgets::muted_text_style),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        widgets::tooltip_bubble(tip),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4);
    Some(
        row![text("|").size(14).style(widgets::muted_text_style), count]
            .spacing(10)
            .align_y(Alignment::Center)
            .into(),
    )
}

/// Floating keyframe thumbnail + timestamp, hovering above the scrub
/// bar while the cursor rests on it (replay-only). Centered on the
/// cursor and clamped to the window edges (with a small margin so it
/// never sits flush against the border), lifted to the same height as
/// the bottom-anchored popovers. `responsive` is how the clamp learns
/// the window width — the overlay layer spans the whole session view.
/// Pure presentation — no mouse handlers anywhere in the chain, so it
/// never steals events from the transport below.
fn scrub_thumbnail_overlay(state: &State) -> Option<Element<'_, Message>> {
    let h = state.scrub.hover?;
    let (_, handle) = state.scrub.thumb.as_ref()?;
    let handle = handle.clone();
    // Native 240×160 at 0.75 — big enough to read the scene, small
    // enough not to feel like a second screen.
    const THUMB_W: f32 = 180.0;
    const THUMB_H: f32 = 120.0;
    const CARD_PAD: f32 = 4.0;
    const EDGE_MARGIN: f32 = 8.0;
    // Lift the card over the bar (and over the clip strip, when open)
    // so they never overlap.
    let lift = POPOVER_LIFT + clip_lift(state);
    Some(
        iced::widget::responsive(move |size| {
            let img = iced::widget::image(handle.clone())
                .width(Length::Fixed(THUMB_W))
                .height(Length::Fixed(THUMB_H));
            // Same numeral treatment as the transport's tick readouts
            // so the hover timestamp reads as playback state.
            let stamp = text(format_tick(h.tick))
                .size(TEXT_CAPTION)
                .font(iced::Font::MONOSPACE)
                .style(|theme: &iced::Theme| iced::widget::text::Style {
                    color: Some(theme.palette().primary),
                });
            // Same flat scrim plate as the transport bar below it.
            let card = container(column![img, stamp].spacing(2).align_x(Alignment::Center))
                .padding(CARD_PAD)
                .style(hud_chip_plate);
            let card_w = THUMB_W + CARD_PAD * 2.0;
            let hi = (size.width - EDGE_MARGIN - card_w).max(EDGE_MARGIN);
            let left = (h.x - card_w / 2.0).clamp(EDGE_MARGIN.min(hi), hi);
            container(card)
                .width(Fill)
                .height(Fill)
                .align_x(iced::alignment::Horizontal::Left)
                .align_y(iced::alignment::Vertical::Bottom)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: lift,
                    left,
                })
                .into()
        })
        .into(),
    )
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
