//! The Spectate tab: this player's spectator settings, and (to come) the
//! matches to watch. Every match can be watched by whoever has its
//! spectate link; what spectators see of a player's screens is that
//! player's own choice, set here.

use crate::config;
use crate::i18n::t;
use crate::ui::style::{self, STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION, TEXT_HEADING};
use crate::ui::widgets::{self, option_row, Choice};
use iced::widget::{container, scrollable, text};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use sweeten::widget::{column, row, text_input};
use tango_net_protocol::control::SpectatorPreset;
use unic_langid::LanguageIdentifier;

#[derive(Default)]
pub struct State {
    /// What is in the "spectate link or code" field.
    pub code_input: String,
}

impl State {
    /// A `sango://spectate/<code>` link the OS handed over: fill the
    /// field with it.
    pub fn open_link(&mut self, code: &str) {
        self.code_input = crate::spectate_link::link(code);
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    SetDontAllow(bool),
    SetPreset {
        with_password: bool,
        preset: SpectatorPreset,
    },
    CodeChanged(String),
}

/// What the app does with a message: settings go to the config (and
/// the lobby, if one is up); the field is the tab's own.
pub enum Effect {
    SetDontAllow(bool),
    SetPreset { with_password: bool, preset: SpectatorPreset },
}

impl State {
    pub fn update(&mut self, msg: Message) -> Option<Effect> {
        match msg {
            Message::SetDontAllow(v) => Some(Effect::SetDontAllow(v)),
            Message::SetPreset { with_password, preset } => Some(Effect::SetPreset { with_password, preset }),
            Message::CodeChanged(s) => {
                self.code_input = s;
                None
            }
        }
    }

    pub fn view<'a>(&'a self, lang: &'a LanguageIdentifier, config: &'a config::Config) -> Element<'a, Message> {
        let preset_label = |p: SpectatorPreset| match p {
            SpectatorPreset::ShowEverything => t!(lang, "spectate-show-everything"),
            SpectatorPreset::ShowHand => t!(lang, "spectate-show-hand"),
            SpectatorPreset::ShowNothing => t!(lang, "spectate-show-nothing"),
        };
        let options: Vec<Choice<SpectatorPreset>> = [
            SpectatorPreset::ShowNothing,
            SpectatorPreset::ShowHand,
            SpectatorPreset::ShowEverything,
        ]
        .into_iter()
        .map(|p| Choice::new(p, preset_label(p)))
        .collect();
        let picker = |with_password: bool, value: SpectatorPreset| {
            let selected = options.iter().find(|c| c.value == value).cloned();
            widgets::picker(options.clone(), selected, move |c: Choice<SpectatorPreset>| Message::SetPreset {
                with_password,
                preset: c.value,
            })
        };
        let note = |s: String| text(s).size(TEXT_CAPTION).style(widgets::muted_text_style);
        let heading = |icon: Icon, s: String| {
            row![
                icon.widget().size(TEXT_HEADING),
                text(s).size(TEXT_HEADING),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
        };

        let settings = container(
            column![
                heading(Icon::Eye, t!(lang, "spectate-settings")),
                option_row(
                    t!(lang, "spectate-dont-allow"),
                    iced::widget::checkbox(config.spectate_dont_allow)
                        .on_toggle(Message::SetDontAllow)
                        .size(TEXT_HEADING)
                        .style(widgets::chunky_checkbox),
                ),
                note(t!(lang, "spectate-dont-allow-tip")),
                option_row(
                    t!(lang, "spectate-public-preset"),
                    picker(false, config.spectate_public_preset)
                ),
                option_row(
                    t!(lang, "spectate-password-preset"),
                    picker(true, config.spectate_password_preset)
                ),
                note(t!(lang, "spectate-presets-tip")),
            ]
            .spacing(8),
        )
        .padding(style::PANE_PADDING)
        .width(Fill)
        .style(widgets::pane);

        let parsed = crate::spectate_link::parse(&self.code_input);
        let status: Element<'a, Message> = if self.code_input.trim().is_empty() {
            note(t!(lang, "spectate-watch-tip")).into()
        } else if parsed.is_some() {
            row![
                Icon::Check.widget().size(TEXT_BODY).style(widgets::success_text_style),
                note(t!(lang, "spectate-watch-soon")),
            ]
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
        } else {
            text(t!(lang, "spectate-watch-not-a-code"))
                .size(TEXT_CAPTION)
                .style(widgets::danger_text_style)
                .into()
        };
        let watch = container(
            column![
                heading(Icon::Play, t!(lang, "spectate-watch")),
                text_input(&t!(lang, "spectate-watch-placeholder"), &self.code_input)
                    .on_input(Message::CodeChanged)
                    .padding(STANDARD_PADDING)
                    .width(Length::Fixed(480.0))
                    .style(widgets::chunky_text_input),
                status,
            ]
            .spacing(8),
        )
        .padding(style::PANE_PADDING)
        .width(Fill)
        .style(widgets::pane);

        scrollable(
            column![settings, watch]
                .spacing(style::PANE_GAP)
                .padding(style::PANE_GAP)
                .max_width(900),
        )
        .style(widgets::chunky_scrollable)
        .height(Fill)
        .into()
    }
}
