//! Netplay pane: matchmaking and spectating endpoints, relay mode, opponent setup.

use super::*;
// Explicit: macros reached only through the glob above are ambiguous.
use sweeten::widget::column;

/// A [`config::RelayMode`] as a pick_list [`Choice`], labeled in the
/// UI language.
fn relay_mode_choice(lang: &LanguageIdentifier, mode: config::RelayMode) -> Choice<config::RelayMode> {
    Choice::new(
        mode,
        match mode {
            config::RelayMode::Auto => t!(lang, "settings-use-relay-auto"),
            config::RelayMode::Always => t!(lang, "settings-use-relay-always"),
            config::RelayMode::Never => t!(lang, "settings-use-relay-never"),
        },
    )
}

pub(super) fn settings_netplay<'a>(lang: &'a LanguageIdentifier, config: &'a config::Config) -> Element<'a, Message> {
    // No frame-delay control here — that knob lives in the lobby
    // (next to the latency it's tuned against, with the Suggest
    // button) and in the in-match settings; both persist to the
    // same `config.frame_delay`.
    let col = column![
        option_row::<Message>(
            t!(lang, "settings-matchmaking-endpoint"),
            text_input("", &config.matchmaking_endpoint)
                .on_input(Message::MatchmakingEndpointChanged)
                .padding(STANDARD_PADDING)
                .width(Length::Fixed(380.0))
                .style(widgets::chunky_text_input),
        ),
        option_row::<Message>(
            t!(lang, "settings-spectate-endpoint"),
            text_input("", &config.spectate_endpoint)
                .on_input(Message::SpectateEndpointChanged)
                .padding(STANDARD_PADDING)
                .width(Length::Fixed(380.0))
                .style(widgets::chunky_text_input),
        ),
        option_row::<Message>(t!(lang, "settings-use-relay"), {
            let options = vec![
                relay_mode_choice(lang, config::RelayMode::Auto),
                relay_mode_choice(lang, config::RelayMode::Always),
                relay_mode_choice(lang, config::RelayMode::Never),
            ];
            let selected = options.iter().find(|c| c.value == config.relay_mode).cloned();
            widgets::picker(options, selected, |c: Choice<config::RelayMode>| {
                Message::RelayModeChanged(c.value)
            })
        }),
        option_row(
            t!(lang, "settings-show-opponent-setup"),
            toggle(config.show_opponent_setup, Message::ToggleShowOpponentSetup),
        ),
    ];
    let mut danger = vec![danger_warning(lang)];
    // Only in builds that carry Star Force 3.
    #[cfg(feature = "gamesupport-sf3")]
    danger.extend([
        option_row(
            t!(lang, "settings-sf3-direct-input"),
            toggle(config.sf3_direct_input, Message::ToggleSf3DirectInput),
        ),
        option_row(
            t!(lang, "settings-sf3-sim15"),
            toggle(config.sf3_sim15, Message::ToggleSf3Sim15),
        ),
    ]);
    danger.push(widgets::option_row_noted(
        t!(lang, "settings-hold-guessed"),
        t!(lang, "settings-hold-guessed-note"),
        true,
        toggle(config.hold_guessed_frames, Message::ToggleHoldGuessed),
    ));
    // Single player only, so it's the last one.
    #[cfg(feature = "gamesupport-sf3")]
    danger.push(widgets::option_row_wrapped(
        t!(lang, "settings-sf3-solo-input"),
        toggle(config.sf3_solo_input, Message::ToggleSf3SoloInput),
    ));
    column![col.spacing(2), settings_group(t!(lang, "settings-danger-area"), danger)]
        .spacing(24)
        .padding(style::PANE_PADDING)
        .into()
}

/// The red warning over the settings that can break netplay.
fn danger_warning<'a>(lang: &LanguageIdentifier) -> Element<'a, Message> {
    row![
        Icon::TriangleAlert.widget().size(16.0).style(widgets::danger_text_style),
        // A long warning wraps beside the icon.
        text(t!(lang, "settings-danger-area-warning"))
            .size(TEXT_BODY)
            .style(widgets::danger_text_style)
            .width(Fill),
    ]
    .spacing(8)
    .padding([4, 10])
    .align_y(Alignment::Center)
    .into()
}
