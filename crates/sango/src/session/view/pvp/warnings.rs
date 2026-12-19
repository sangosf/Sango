//! The build and match warning cards over a live match.

use super::*;
use sweeten::widget::column;

/// A non-modal, height-capped warning for the opponent's invalid committed
/// build. Their save is validated locally from the exact bytes the match runs,
/// so a modified peer cannot suppress the warning by lying on the wire.
/// Exact opponent details are shown even when their setup drawer is blinded:
/// once the build violates the rules, the violations take precedence over the
/// setup-privacy preference.
pub(super) fn build_warning_card(lang: &LanguageIdentifier, state: &State) -> Option<Element<'static, Message>> {
    const WARNING_WIDTH: f32 = 600.0;
    const WARNING_MAX_HEIGHT: f32 = 360.0;

    let panes = state.pvp_panes.as_ref()?;
    if panes.build_warning_dismissed {
        return None;
    }
    let warnings = panes.opponent_build_warnings.as_ref()?;

    let warning_text_style = |theme: &iced::Theme| iced::widget::text::Style {
        color: Some(theme.palette().warning),
    };
    let header = row![
        Icon::AlertTriangle
            .widget()
            .size(TEXT_BODY + 2.0)
            .style(warning_text_style),
        text(t!(lang, "session-build-warning-title"))
            .size(TEXT_BODY + 2.0)
            .style(warning_text_style),
        horizontal_space(),
        widgets::icon_button(
            Icon::X,
            t!(lang, "session-build-warning-dismiss"),
            Message::DismissBuildWarning,
            [4.0, 4.0],
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let expanded = panes.build_warning_violations_expanded;
    let toggle = widgets::labeled_icon_button(
        if expanded { Icon::ChevronUp } else { Icon::ChevronDown },
        if expanded {
            t!(lang, "session-build-warning-hide-violations")
        } else {
            t!(lang, "session-build-warning-show-violations")
        },
        Message::ToggleBuildWarningViolations,
        [6.0, 8.0],
        widgets::neutral,
    );
    let mut body = column![header, toggle].spacing(10).width(Fill);
    if expanded {
        let violations = build_warning_violations(warnings, lang);
        body = body.push(
            iced::widget::scrollable(sango_ui::widgets::scroll_snap(violations))
                .style(widgets::chunky_scrollable)
                .height(Length::Shrink)
                .width(Fill),
        );
    }
    let panel = container(body)
        .width(Length::Fixed(WARNING_WIDTH))
        .max_height(WARNING_MAX_HEIGHT)
        .padding(16)
        .style(build_warning_plate);

    // Claim only the card's own mouse region (see `warning_cards_overlay`).
    Some(iced::widget::mouse_area(panel).interaction(iced::mouse::Interaction::Idle).into())
}

/// The warning cards, top-centre of the game region, one under the other.
/// Each card claims only its own mouse region; the rest of this
/// full-region placement stays transparent, so controls and gameplay input
/// outside the cards remain usable while they are visible.
pub(super) fn warning_cards_overlay(
    build: Option<Element<'static, Message>>,
    match_: Option<Element<'static, Message>>,
) -> Option<Element<'static, Message>> {
    if build.is_none() && match_.is_none() {
        return None;
    }
    Some(
        container(column![].push_maybe(build).push_maybe(match_).spacing(8))
            .width(Fill)
            .height(Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Top)
            .padding(16)
            .into(),
    )
}

/// A non-modal warning that the match's result can't be trusted: the
/// pair's two consoles split (player 1's console and player 2's are
/// showing two different fights, on both PCs alike), or the two PCs'
/// simulations desynced. The match plays on either way. Under the build
/// warning, until dismissed; a finding that turns up after a dismiss
/// brings it back.
pub(super) fn match_warning_card(
    lang: &LanguageIdentifier,
    split: Option<sango_session::pvp::ConsoleSplit>,
    desync: Option<sango_session::pvp::Desync>,
    state: &State,
) -> Option<Element<'static, Message>> {
    const WARNING_WIDTH: f32 = 600.0;

    let panes = state.pvp_panes.as_ref()?;
    let [split_dismissed, desync_dismissed] = panes.match_warning_dismissed;
    let split = split.filter(|_| !split_dismissed);
    let desync = desync.filter(|_| !desync_dismissed);
    if split.is_none() && desync.is_none() {
        return None;
    }

    let warning_text_style = |theme: &iced::Theme| iced::widget::text::Style {
        color: Some(theme.palette().warning),
    };
    let mut findings: Vec<(String, String)> = Vec::new();
    if let Some(s) = split {
        findings.push((
            t!(lang, "session-console-split-title"),
            t!(lang, "session-console-split-body", round = s.round as i64),
        ));
    }
    if let Some(d) = desync {
        findings.push((
            t!(lang, "session-desync-title"),
            t!(lang, "session-desync-body", time = match_time(d.first_tick)),
        ));
    }
    let mut body = column![].spacing(10).width(Fill);
    for (i, (title, detail)) in findings.into_iter().enumerate() {
        let mut header = row![
            Icon::AlertTriangle
                .widget()
                .size(TEXT_BODY + 2.0)
                .style(warning_text_style),
            text(title).size(TEXT_BODY + 2.0).style(warning_text_style),
            horizontal_space(),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if i == 0 {
            header = header.push(widgets::icon_button(
                Icon::X,
                t!(lang, "session-match-warning-dismiss"),
                Message::DismissMatchWarning,
                [4.0, 4.0],
            ));
        }
        body = body.push(header).push(text(detail).size(TEXT_BODY));
    }
    let panel = container(body)
        .width(Length::Fixed(WARNING_WIDTH))
        .padding(16)
        .style(build_warning_plate);
    // Only the card's own region takes the mouse, as with the build
    // warning.
    Some(iced::widget::mouse_area(panel).interaction(iced::mouse::Interaction::Idle).into())
}

/// How far into the match tick `tick` is, `m:ss` (the DS's 59.8261 frames
/// a second, one tick each).
fn match_time(tick: u32) -> String {
    let secs = (f64::from(tick) / 59.8261) as u32;
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn build_warning_violations(warnings: &OpaqueBuildWarnings, lang: &LanguageIdentifier) -> Element<'static, Message> {
    let mut rows = column![].spacing(4);
    for violation in warnings.format(lang) {
        rows = rows.push(
            row![
                text("•").size(TEXT_CAPTION),
                text(violation).size(TEXT_CAPTION).width(Fill),
            ]
            .spacing(7)
            .align_y(Alignment::Start),
        );
    }
    rows.into()
}

fn build_warning_plate(theme: &iced::Theme) -> iced::widget::container::Style {
    let warning = theme.palette().warning;
    let background = widgets::mix(
        theme.palette().background,
        warning,
        if theme.extended_palette().is_dark { 0.13 } else { 0.08 },
    );
    iced::widget::container::Style {
        background: Some(iced::Background::Color(background)),
        text_color: Some(theme.palette().text),
        border: iced::Border {
            radius: widgets::tech_radius(12.0),
            width: 1.5,
            color: iced::Color { a: 0.85, ..warning },
        },
        shadow: iced::Shadow {
            color: iced::Color { a: 0.22, ..warning },
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
        snap: false,
    }
}

#[cfg(test)]
mod build_warning_tests {
    use super::*;
    use sango_library::lang::FALLBACK_LANG;

    #[derive(Debug)]
    struct TestBuildWarnings;

    impl sango_gamesupport::BuildWarnings for TestBuildWarnings {
        fn format(&self, lang: &LanguageIdentifier) -> Vec<String> {
            vec![if lang.language.as_str() == "ja" {
                "シークレットチップ：使用不可".to_string()
            } else {
                "SecretChip: illegal".to_string()
            }]
        }
    }

    #[test]
    fn warning_chrome_is_translated_in_every_supported_language() {
        let english = [
            t!(&FALLBACK_LANG, "session-build-warning-title"),
            t!(&FALLBACK_LANG, "session-build-warning-show-violations"),
            t!(&FALLBACK_LANG, "session-build-warning-hide-violations"),
        ];
        for language in crate::i18n::SUPPORTED_LANGS.iter().skip(1) {
            assert_ne!(t!(language, "session-build-warning-title"), english[0]);
            assert_ne!(t!(language, "session-build-warning-show-violations"), english[1]);
            assert_ne!(t!(language, "session-build-warning-hide-violations"), english[2]);
        }
    }

    #[test]
    fn match_warning_is_translated_in_every_supported_language() {
        let keys = [
            "session-console-split-title",
            "session-desync-title",
            "session-match-warning-dismiss",
        ];
        fn split(language: &LanguageIdentifier) -> String {
            t!(language, "session-console-split-body", round = 7i64)
        }
        fn desync(language: &LanguageIdentifier) -> String {
            t!(language, "session-desync-body", time = match_time(25_000))
        }
        let english = (keys.map(|key| crate::i18n::t(&FALLBACK_LANG, key)), split(&FALLBACK_LANG), desync(&FALLBACK_LANG));
        for language in crate::i18n::SUPPORTED_LANGS.iter() {
            let (body, detail) = (split(language), desync(language));
            assert!(body.contains('7') && body.contains("logs/netplay"), "{language}: {body}");
            assert!(detail.contains("6:57") && detail.contains("logs/netplay"), "{language}: {detail}");
            if *language != FALLBACK_LANG {
                for (key, english) in keys.iter().zip(&english.0) {
                    assert_ne!(&crate::i18n::t(language, key), english, "{language}: {key}");
                }
                assert_ne!(body, english.1, "{language}");
                assert_ne!(detail, english.2, "{language}");
            }
        }
    }

    #[test]
    fn match_warning_shows_until_dismissed() {
        let mut state = State::new();
        state.pvp_panes = Some(crate::session::update::pvp::PvpPanes {
            local_loaded: None,
            opponent_loaded: None,
            opponent_build_warnings: None,
            build_warning_dismissed: false,
            build_warning_violations_expanded: false,
            match_warning_dismissed: [false; 2],
            pane_widths: [320.0, 320.0],
            pane_drag: None,
            spectate: None,
            spectate_details_shown: false,
            viewer_names: None,
        });
        let split = Some(sango_session::pvp::ConsoleSplit {
            first_tick: 24870,
            round: 2,
            frames: 3,
        });
        let desync = Some(sango_session::pvp::Desync { first_tick: 600, checks: 1 });
        assert!(match_warning_card(&FALLBACK_LANG, None, None, &state).is_none());
        assert!(match_warning_card(&FALLBACK_LANG, split, None, &state).is_some());
        // Dismissed for the split: a desync found later brings it back.
        state.pvp_panes.as_mut().unwrap().match_warning_dismissed = [true, false];
        assert!(match_warning_card(&FALLBACK_LANG, split, None, &state).is_none());
        assert!(match_warning_card(&FALLBACK_LANG, split, desync, &state).is_some());
        // No card, no overlay.
        assert!(warning_cards_overlay(None, None).is_none());
        assert!(warning_cards_overlay(None, match_warning_card(&FALLBACK_LANG, split, desync, &state)).is_some());
    }

    #[test]
    fn match_time_reads_as_minutes_and_seconds() {
        assert_eq!(match_time(0), "0:00");
        assert_eq!(match_time(59), "0:00");
        assert_eq!(match_time(60), "0:01");
        assert_eq!(match_time(25_000), "6:57");
        assert_eq!(match_time(24870), "6:55");
    }

    #[test]
    fn blinded_opponent_still_gets_an_exact_warning() {
        let mut state = State::new();
        state.pvp_panes = Some(crate::session::update::pvp::PvpPanes {
            local_loaded: None,
            // `None` is exactly how a blinded opponent is represented.
            opponent_loaded: None,
            opponent_build_warnings: Some(std::sync::Arc::new(TestBuildWarnings)),
            build_warning_dismissed: false,
            build_warning_violations_expanded: false,
            match_warning_dismissed: [false; 2],
            pane_widths: [320.0, 320.0],
            pane_drag: None,
            spectate: None,
            spectate_details_shown: false,
            viewer_names: None,
        });

        assert!(build_warning_card(&FALLBACK_LANG, &state).is_some());
        assert_eq!(
            state
                .pvp_panes
                .as_ref()
                .unwrap()
                .opponent_build_warnings
                .as_ref()
                .unwrap()
                .format(&FALLBACK_LANG),
            ["SecretChip: illegal"]
        );
        assert_eq!(
            state
                .pvp_panes
                .as_ref()
                .unwrap()
                .opponent_build_warnings
                .as_ref()
                .unwrap()
                .format(&"ja-JP".parse().unwrap()),
            ["シークレットチップ：使用不可"]
        );

        assert!(!state.pvp_panes.as_ref().unwrap().build_warning_violations_expanded);
        let _ = crate::session::update::pvp::update(&mut state, Message::ToggleBuildWarningViolations, &FALLBACK_LANG);
        assert!(state.pvp_panes.as_ref().unwrap().build_warning_violations_expanded);
    }
}
