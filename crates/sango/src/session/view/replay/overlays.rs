//! The overlays over a replay or a watched live match: the unlock card,
//! the live status line, "Catching up", the recording's identity and the
//! scrub hover thumbnail.

use super::*;
use sweeten::widget::{column, row};

/// Watching a live match: the unlock details card under the corner
/// buttons, as the players' spectate link and password card. A password
/// per player, one Unlock for both, and how each went.
pub(super) fn unlock_overlay<'a>(lang: &'a LanguageIdentifier, r: &ReplaySession, state: &'a State) -> Option<Element<'a, Message>> {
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
    let panel = iced::widget::mouse_area(panel)
        .on_press(Message::Nothing)
        .interaction(iced::mouse::Interaction::Idle);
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
pub(super) fn live_status_overlay<'a>(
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
pub(super) fn catching_up_overlay<'a>(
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
pub(super) fn replay_info_overlay<'a>(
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

/// Floating keyframe thumbnail + timestamp, hovering above the scrub
/// bar while the cursor rests on it (replay-only). Centered on the
/// cursor and clamped to the window edges (with a small margin so it
/// never sits flush against the border), lifted to the same height as
/// the bottom-anchored popovers. `responsive` is how the clamp learns
/// the window width — the overlay layer spans the whole session view.
/// Pure presentation — no mouse handlers anywhere in the chain, so it
/// never steals events from the transport below.
pub(super) fn scrub_thumbnail_overlay(state: &State) -> Option<Element<'_, Message>> {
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
