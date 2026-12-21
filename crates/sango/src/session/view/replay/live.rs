//! A watched live match's parts of the bar: the LIVE badge, the
//! players' setup drawers and the viewer count.

use super::*;

/// Watching a live match: a LIVE status at the bar's left, lit while
/// playback is near the match's newest move, dimmed ("catching up", with
/// how far behind) while it isn't. Status only: playback finds its own
/// way back.
pub(super) fn live_badge<'a>(lang: &'a LanguageIdentifier, r: &'a ReplaySession, state: &State) -> Option<Element<'a, Message>> {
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
/// As the window shows them: a setup shown or hidden mid-match waits for
/// its frames like a change of view (see [`live_setup_seats`]).
pub(crate) fn live_drawer_slots(state: &State, r: &ReplaySession) -> [Option<f32>; 2] {
    live_drawer_slots_as(state, live_setup_seats(state, r))
}

/// Which players' setups a live match's viewer sees as the players'
/// settings have them now.
pub(crate) fn setup_seats_now(state: &State, r: &ReplaySession) -> [bool; 2] {
    std::array::from_fn(|p| state.live.is_some() && r.shows(p, sango_match::spectator::SETUP))
}

/// [`setup_seats_now`] as the window shows them: a change (a player
/// revealing their setup, a password unlocking it) moves the screens, so
/// it waits for their frames with the view (`hold_view`).
pub(crate) fn live_setup_seats(state: &State, r: &ReplaySession) -> [bool; 2] {
    super::super::frame::held_setup(state).unwrap_or_else(|| setup_seats_now(state, r))
}

/// [`live_drawer_slots`] with the setups of `seats` shown.
pub(crate) fn live_drawer_slots_as(state: &State, seats: [bool; 2]) -> [Option<f32>; 2] {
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
pub(super) fn live_viewers_chip<'a>(lang: &'a LanguageIdentifier, state: &State) -> Option<Element<'a, Message>> {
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
