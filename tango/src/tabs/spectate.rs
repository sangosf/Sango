//! The Spectate tab: the public list of matches to watch, joining one
//! by its spectate link or code, and this player's spectator settings.
//! Every match can be watched by whoever has its spectate link; what
//! spectators see of a player's screens is that player's own choice,
//! set here.

use crate::config;
use crate::i18n::t;
use crate::ui::style::{self, STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION, TEXT_HEADING};
use crate::ui::widgets::{self, option_row, Choice};
use iced::widget::{button, container, scrollable, text};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use sweeten::widget::{column, row, text_input};
use tango_net_protocol::control::SpectatorPreset;
use unic_langid::LanguageIdentifier;

/// One match in the public list, with what this library lacks to watch
/// it (empty: it can be watched).
#[derive(Debug, Clone)]
pub struct ListEntry {
    pub m: tango_spectate::proto::LiveMatch,
    pub missing: Vec<String>,
}

/// Where joining a match stands, for the line under the Watch button.
#[derive(Debug, Clone, Default)]
enum Joining {
    #[default]
    Idle,
    Joining,
    Failed(String),
}

#[derive(Default)]
pub struct State {
    /// What is in the "spectate link or code" field.
    pub code_input: String,
    /// What is in the password field.
    pub password_input: String,
    /// The public list, once fetched (or why it couldn't be).
    list: Option<Result<Vec<ListEntry>, String>>,
    joining: Joining,
    /// "Your spectator settings" opened (closed at first).
    settings_open: bool,
}

impl State {
    /// A `sango://spectate/<code>` link the OS handed over: fill the
    /// field with it.
    pub fn open_link(&mut self, code: &str) {
        self.code_input = crate::spectate_link::link(code);
    }

    pub fn set_list(&mut self, list: Result<Vec<ListEntry>, String>) {
        self.list = Some(list);
    }

    pub fn watch_started(&mut self) {
        self.joining = Joining::Joining;
    }

    pub fn watch_opened(&mut self) {
        self.joining = Joining::Idle;
    }

    pub fn watch_failed(&mut self, why: String) {
        self.joining = Joining::Failed(why);
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    SetDontAllow(bool),
    SetPreset {
        with_password: bool,
        preset: SpectatorPreset,
    },
    /// An advanced toggle: show (or not) one item.
    SetShown(u32, bool),
    /// Watching: a hidden Noise number as its range, not question marks.
    SetNoiseRanges(bool),
    CodeChanged(String),
    PasswordChanged(String),
    /// Watch the match the link/code field names.
    WatchField,
    /// Watch a match from the list.
    WatchCode(String),
    Refresh,
    /// Open or close "Your spectator settings".
    ToggleSettings,
}

/// What the app does with a message: settings go to the config (and
/// the lobby, if one is up), watching and the list are the app's; the
/// fields are the tab's own.
pub enum Effect {
    SetDontAllow(bool),
    SetPreset { with_password: bool, preset: SpectatorPreset },
    SetShown(u32, bool),
    SetNoiseRanges(bool),
    Watch { code: String, password: String },
    Refresh,
}

impl State {
    pub fn update(&mut self, msg: Message) -> Option<Effect> {
        match msg {
            Message::SetDontAllow(v) => Some(Effect::SetDontAllow(v)),
            Message::SetPreset { with_password, preset } => Some(Effect::SetPreset { with_password, preset }),
            Message::SetShown(item, on) => Some(Effect::SetShown(item, on)),
            Message::SetNoiseRanges(v) => Some(Effect::SetNoiseRanges(v)),
            Message::CodeChanged(s) => {
                self.code_input = s;
                None
            }
            Message::PasswordChanged(s) => {
                self.password_input = s;
                None
            }
            Message::WatchField => crate::spectate_link::parse(&self.code_input).map(|code| Effect::Watch {
                code,
                password: self.password_input.trim().to_string(),
            }),
            Message::WatchCode(code) => Some(Effect::Watch {
                code,
                password: self.password_input.trim().to_string(),
            }),
            Message::Refresh => Some(Effect::Refresh),
            Message::ToggleSettings => {
                self.settings_open = !self.settings_open;
                None
            }
        }
    }

    pub fn view<'a>(&'a self, lang: &'a LanguageIdentifier, config: &'a config::Config) -> Element<'a, Message> {
        let note = |s: String| text(s).size(TEXT_CAPTION).style(widgets::muted_text_style);
        let heading = |icon: Icon, s: String| {
            row![icon.widget().size(TEXT_HEADING), text(s).size(TEXT_HEADING)]
                .spacing(8)
                .align_y(Alignment::Center)
        };
        let joining = !matches!(self.joining, Joining::Idle | Joining::Failed(_));

        // --- watch by link or code ---
        let parsed = crate::spectate_link::parse(&self.code_input);
        let status: Element<'a, Message> = match &self.joining {
            Joining::Joining => note(t!(lang, "spectate-watch-joining")).into(),
            Joining::Failed(why) => text(t!(lang, "spectate-watch-failed", error = why.clone()))
                .size(TEXT_CAPTION)
                .style(widgets::danger_text_style)
                .into(),
            Joining::Idle if self.code_input.trim().is_empty() => note(t!(lang, "spectate-watch-tip")).into(),
            Joining::Idle if parsed.is_some() => note(t!(lang, "spectate-watch-ready")).into(),
            Joining::Idle => text(t!(lang, "spectate-watch-not-a-code"))
                .size(TEXT_CAPTION)
                .style(widgets::danger_text_style)
                .into(),
        };
        // The Play tab's bottom bar, for watching: the link field takes
        // the slack, then the password, then Watch where Fight stands.
        const BAR_SIZE: f32 = 15.0;
        const BAR_PAD: [f32; 2] = [10.0, 16.0];
        const BAR_CTA_PAD: [f32; 2] = [10.0, 22.0];
        let mut watch_button = button(
            row![Icon::MonitorPlay.widget().size(BAR_SIZE), text(t!(lang, "spectate-watch-button")).size(BAR_SIZE)]
                .spacing(8)
                .align_y(Alignment::Center),
        )
        .padding(BAR_CTA_PAD)
        .height(Length::Fixed(style::BAR_CONTROL_HEIGHT))
        .style(|theme: &iced::Theme, status| {
            crate::tabs::play::ready_button_style(theme, status, crate::tabs::play::ReadyPalette::Idle)
        });
        if parsed.is_some() && !joining {
            watch_button = watch_button.on_press(Message::WatchField);
        }
        let bar_input = |placeholder: String, value: &'a str, on_input: fn(String) -> Message, width: Length| -> Element<'a, Message> {
            container(
                text_input(&placeholder, value)
                    .on_input(on_input)
                    .on_submit(Message::WatchField)
                    .size(BAR_SIZE)
                    .padding(BAR_PAD)
                    .width(Length::Fill)
                    .style(widgets::chunky_text_input),
            )
            .height(Length::Fixed(style::BAR_CONTROL_HEIGHT))
            .width(width)
            .into()
        };
        let bar = container(
            row![
                bar_input(t!(lang, "spectate-watch-placeholder"), &self.code_input, Message::CodeChanged, Length::Fill),
                bar_input(
                    t!(lang, "spectate-password-placeholder"),
                    &self.password_input,
                    Message::PasswordChanged,
                    Length::Fixed(220.0)
                ),
                watch_button,
            ]
            .spacing(10)
            .align_y(Alignment::Center)
            .padding([10, 8]),
        )
        .width(Fill)
        .style(widgets::hud_bar);
        // What the field holds, or how joining goes, just above it.
        let watch = container(status).padding([4, 12]).width(Fill);

        // --- the public list ---
        let refresh = widgets::icon_button_maybe(
            Icon::RefreshCw,
            t!(lang, "spectate-list-refresh"),
            Some(Message::Refresh),
            STANDARD_PADDING,
        );
        let mut list_col = column![row![
            heading(Icon::Eye, t!(lang, "spectate-list")),
            iced::widget::space::horizontal(),
            refresh
        ]
        .align_y(Alignment::Center)]
        .spacing(8);
        match &self.list {
            None => list_col = list_col.push(note(t!(lang, "spectate-list-loading"))),
            Some(Err(e)) => {
                list_col = list_col.push(
                    text(t!(lang, "spectate-list-failed", error = e.clone()))
                        .size(TEXT_CAPTION)
                        .style(widgets::danger_text_style),
                )
            }
            Some(Ok(entries)) if entries.is_empty() => list_col = list_col.push(note(t!(lang, "spectate-list-empty"))),
            Some(Ok(entries)) => {
                for e in entries {
                    list_col = list_col.push(list_row(lang, e, joining));
                }
            }
        }
        let list = container(list_col)
            .padding(style::PANE_PADDING)
            .width(Fill)
            .style(widgets::pane);

        // --- this player's settings ---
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
        let shown = config.spectate_shown();
        // The preset shown is the one the toggles match, if any.
        let preset = crate::config::preset_of(shown);
        let picker = {
            let selected = preset.and_then(|p| options.iter().find(|c| c.value == p).cloned());
            widgets::picker(options.clone(), selected, move |c: Choice<SpectatorPreset>| Message::SetPreset {
                with_password: false,
                preset: c.value,
            })
        };
        use tango_match::spectator as item;
        let toggles = [
            (item::CUSTOM_SCREEN, t!(lang, "spectate-show-custom-screen")),
            (item::CUSTOM_DONE, t!(lang, "spectate-show-custom-done")),
            (item::HAND_WHEN_DONE, t!(lang, "spectate-show-hand-when-done")),
            (item::HAND, t!(lang, "spectate-show-hand-cards")),
            (item::HAND_COUNT, t!(lang, "spectate-show-hand-count")),
            (item::CARD_CLASS, t!(lang, "spectate-show-card-class")),
            (item::LOCK_ON, t!(lang, "spectate-show-lock-on")),
            (item::LOCK_ON_TYPE, t!(lang, "spectate-show-lock-on-type")),
            (item::NOISE_NUMBER, t!(lang, "spectate-show-noise-number")),
        ];
        let mut advanced = column![].spacing(6);
        for (bit, label) in toggles {
            let on = shown & bit != 0;
            // Done with the Custom Screen always shows while the Custom
            // Screen does, or the cards when done.
            let forced = bit == item::CUSTOM_DONE && shown & (item::CUSTOM_SCREEN | item::HAND_WHEN_DONE) != 0;
            let mut cb = iced::widget::checkbox(on).size(TEXT_BODY).style(widgets::chunky_checkbox);
            if !forced {
                cb = cb.on_toggle(move |v| Message::SetShown(bit, v));
            }
            advanced = advanced.push(option_row(label, cb));
        }
        // A header to open and close it by, then (opened) the settings.
        let settings_header = button(
            row![
                heading(Icon::SlidersHorizontal, t!(lang, "spectate-settings")),
                iced::widget::space::horizontal(),
                if self.settings_open { Icon::ChevronUp } else { Icon::ChevronDown }
                    .widget()
                    .size(TEXT_HEADING)
                    .style(widgets::muted_text_style),
            ]
            .align_y(Alignment::Center),
        )
        .width(Fill)
        .padding(0)
        .style(iced::widget::button::text)
        .on_press(Message::ToggleSettings);
        let settings_body = self.settings_open.then(|| {
            column![
                option_row(
                    t!(lang, "spectate-dont-allow"),
                    iced::widget::checkbox(config.spectate_dont_allow)
                        .on_toggle(Message::SetDontAllow)
                        .size(TEXT_HEADING)
                        .style(widgets::chunky_checkbox),
                ),
                note(t!(lang, "spectate-dont-allow-tip")),
                option_row(t!(lang, "spectate-public-preset"), picker),
                note(t!(lang, "spectate-advanced")),
                advanced,
                note(t!(lang, "spectate-presets-tip")),
                option_row(
                    t!(lang, "spectate-noise-ranges"),
                    iced::widget::checkbox(config.spectate_noise_ranges)
                        .on_toggle(Message::SetNoiseRanges)
                        .size(TEXT_HEADING)
                        .style(widgets::chunky_checkbox),
                ),
                note(t!(lang, "spectate-noise-ranges-tip")),
            ]
            .spacing(8)
        });
        let settings = container(column![settings_header].push_maybe(settings_body).spacing(8))
        .padding(style::PANE_PADDING)
        .width(Fill)
        .style(widgets::pane);

        column![
            scrollable(
                column![settings, list]
                    .spacing(style::PANE_GAP)
                    .padding(style::PANE_GAP)
                    .max_width(1000),
            )
            .style(widgets::chunky_scrollable)
            .height(Fill),
            watch,
            widgets::hud_scanline_bottom(),
            bar,
        ]
        .width(Fill)
        .into()
    }
}

/// One public match: who plays, the game and Mods and Patches, how long
/// it has run and how many watch; Watch, or (greyed out) what this
/// library lacks to play it.
fn list_row<'a>(lang: &'a LanguageIdentifier, e: &'a ListEntry, joining: bool) -> Element<'a, Message> {
    let info = e.m.info.clone().unwrap_or_default();
    let name = |i: usize| info.players.get(i).map(|p| p.name.clone()).unwrap_or_default();
    let game = |i: usize| {
        info.players
            .get(i)
            .and_then(|p| tango_library::game::find_by_family_and_variant(&p.game, p.variant as u8))
            .map(|g| tango_library::game::display_name(lang, g))
            .unwrap_or_else(|| info.game.clone())
    };
    let (g1, g2) = (game(0), game(1));
    let games = if g1 == g2 { g1 } else { format!("{g1} / {g2}") };
    let mods: Vec<String> = info.mods.iter().map(|m| format!("{} {}", m.name, m.version)).collect();
    let minutes = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|now| (now.as_millis() as u64).saturating_sub(e.m.started_at_ms) / 60_000)
        .unwrap_or(0);
    let can_watch = e.missing.is_empty();
    let style: fn(&iced::Theme) -> iced::widget::text::Style = if can_watch {
        |_| iced::widget::text::Style { color: None }
    } else {
        widgets::muted_text_style
    };
    let mut details = column![
        text(format!("{} vs {}", name(0), name(1))).size(TEXT_BODY).style(style),
        text(t!(
            lang,
            "spectate-list-details",
            game = games,
            minutes = minutes,
            viewers = e.m.viewers
        ))
        .size(TEXT_CAPTION)
        .style(widgets::muted_text_style),
    ]
    .spacing(2);
    if !mods.is_empty() {
        details = details.push(
            text(t!(lang, "spectate-list-mods", mods = mods.join(", ")))
                .size(TEXT_CAPTION)
                .style(widgets::muted_text_style),
        );
    }
    if !can_watch {
        details = details.push(
            text(t!(lang, "spectate-list-missing", missing = e.missing.join(", ")))
                .size(TEXT_CAPTION)
                .style(widgets::danger_text_style),
        );
    }
    let mut watch = button(text(t!(lang, "spectate-watch-button")).size(TEXT_BODY))
        .padding(STANDARD_PADDING)
        .style(widgets::primary_button);
    if can_watch && !joining {
        watch = watch.on_press(Message::WatchCode(e.m.match_id.clone()));
    }
    container(
        row![container(details).width(Fill), watch]
            .spacing(12)
            .align_y(Alignment::Center),
    )
    .padding([6.0, 0.0])
    .width(Fill)
    .into()
}
