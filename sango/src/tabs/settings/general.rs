//! General pane: profile, interface, storage, patches, other, updates.

use super::*;
// Explicit: macros reached only through the glob above are ambiguous.
use sweeten::widget::{column, row};

/// A [`config::ThemeMode`] as a pick_list [`Choice`], labeled in the
/// UI language (mirrors [`crate::i18n::LanguageChoice`]).
fn theme_choice(lang: &LanguageIdentifier, mode: config::ThemeMode) -> Choice<config::ThemeMode> {
    Choice::new(
        mode,
        match mode {
            config::ThemeMode::Dark => t!(lang, "settings-theme-dark"),
            config::ThemeMode::Light => t!(lang, "settings-theme-light"),
        },
    )
}

/// A [`config::AccentColor`] as a pick_list [`Choice`], labeled in
/// the UI language.
fn accent_choice(lang: &LanguageIdentifier, accent: config::AccentColor) -> Choice<config::AccentColor> {
    Choice::new(
        accent,
        match accent {
            config::AccentColor::TangoGreen => t!(lang, "settings-accent-tango-green"),
            config::AccentColor::MegaManBlue => t!(lang, "settings-accent-megaman-blue"),
            config::AccentColor::ProtoManRed => t!(lang, "settings-accent-protoman-red"),
            config::AccentColor::RollPink => t!(lang, "settings-accent-roll-pink"),
            config::AccentColor::GutsManYellow => t!(lang, "settings-accent-gutsman-yellow"),
            config::AccentColor::BassPurple => t!(lang, "settings-accent-bass-purple"),
        },
    )
}

fn firmware_color_picker<'a>(lang: &LanguageIdentifier, selected: Option<u8>) -> Element<'a, Message> {
    use crate::ui::theme::DS_FIRMWARE_PALETTE;
    let names = [
        "greyish-blue", "brown", "red", "light-pink", "orange", "yellow", "lime", "light-green", "dark-green",
        "turquoise", "light-blue", "blue", "dark-blue", "dark-purple", "light-purple", "dark-pink",
    ];
    let options: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(index, name)| Choice::new(index as u8, crate::i18n::t(lang, &format!("settings-ds-color-{name}"))))
        .collect();
    let choice = options.iter().find(|c| Some(c.value) == selected).cloned();
    let swatch = selected.and_then(|id| DS_FIRMWARE_PALETTE.get(usize::from(id))).map(|&[r, g, b]| {
        container(Space::new().width(18).height(18)).style(move |_: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Color::from_rgb8(r, g, b).into()),
            border: iced::border::rounded(4),
            ..Default::default()
        })
    });
    row![widgets::picker(options, choice, |c: Choice<u8>| Message::FirmwareColorChanged(c.value))]
        .push_maybe(swatch)
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .into()
}

pub(super) fn settings_general<'a>(lang: &'a LanguageIdentifier, config: &'a config::Config) -> Element<'a, Message> {
    let page = column![
        settings_group(
            t!(lang, "settings-group-profile"),
            vec![
                option_row::<Message>(
                    t!(lang, "settings-nickname"),
                    text_input("", config.nickname.as_deref().unwrap_or(""))
                        .on_input(Message::NicknameChanged)
                        .padding(STANDARD_PADDING)
                        .width(Length::Fixed(240.0))
                        .style(widgets::chunky_text_input),
                ),
                option_row(
                    t!(lang, "settings-streamer-mode"),
                    toggle(config.streamer_mode, Message::ToggleStreamerMode),
                ),
            ],
        ),
        settings_group(
            t!(lang, "settings-group-interface"),
            vec![
                option_row::<Message>(t!(lang, "settings-language"), {
                    // Build the picker options as `LanguageChoice`
                    // wrappers — they Display the endonym from each
                    // locale's `LANGUAGE` Fluent key instead of the
                    // bare locale code.
                    let options: Vec<crate::i18n::LanguageChoice> = SUPPORTED_LANGS
                        .iter()
                        .map(|id| crate::i18n::LanguageChoice::new(id.clone()))
                        .collect();
                    let selected = options.iter().find(|c| c.id == config.language).cloned();
                    widgets::picker(options, selected, |c: crate::i18n::LanguageChoice| {
                        Message::LanguageSelected(c.id)
                    })
                }),
                option_row::<Message>(t!(lang, "settings-theme"), {
                    let options = vec![
                        theme_choice(lang, config::ThemeMode::Dark),
                        theme_choice(lang, config::ThemeMode::Light),
                    ];
                    let selected = options.iter().find(|c| c.value == config.theme).cloned();
                    widgets::picker(options, selected, |c: Choice<config::ThemeMode>| {
                        Message::ThemeChanged(c.value)
                    })
                }),
                option_row::<Message>(t!(lang, "settings-accent"), {
                    let options = vec![
                        accent_choice(lang, config::AccentColor::TangoGreen),
                        accent_choice(lang, config::AccentColor::MegaManBlue),
                        accent_choice(lang, config::AccentColor::ProtoManRed),
                        accent_choice(lang, config::AccentColor::RollPink),
                        accent_choice(lang, config::AccentColor::GutsManYellow),
                        accent_choice(lang, config::AccentColor::BassPurple),
                    ];
                    let selected = options.iter().find(|c| c.value == config.accent).cloned();
                    widgets::picker(options, selected, |c: Choice<config::AccentColor>| {
                        Message::AccentChanged(c.value)
                    })
                }),
                option_row::<Message>(
                    t!(lang, "settings-ds-firmware-color"),
                    firmware_color_picker(lang, config.firmware_color),
                ),
            ],
        ),
        settings_group(
            t!(lang, "settings-group-storage"),
            vec![option_row::<Message>(
                t!(lang, "settings-data-folder"),
                row![
                    // The path is supporting detail next to its
                    // Change action, so it rides muted at caption
                    // size instead of competing with the row label.
                    text(config.data_path.to_string_lossy().into_owned())
                        .size(TEXT_CAPTION)
                        .style(widgets::muted_text_style),
                    button(text(t!(lang, "settings-data-folder-open")))
                        .on_press(Message::OpenDataFolder)
                        .padding(STANDARD_PADDING)
                        .style(widgets::neutral),
                    button(text(t!(lang, "settings-data-folder-change")))
                        .on_press(Message::OpenDataFolderPicker)
                        .padding(STANDARD_PADDING)
                        .style(widgets::neutral),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )],
        ),
        settings_group(
            t!(lang, "settings-group-mods"),
            vec![option_row::<Message>(
                t!(lang, "settings-mod-list"),
                row![
                    text_input(
                        &config.mods_path().join("index.json").to_string_lossy(),
                        &config.mod_list
                    )
                    .on_input(Message::ModListChanged)
                    .padding(STANDARD_PADDING)
                    .width(Length::Fixed(380.0))
                    .style(widgets::chunky_text_input),
                    button(text(t!(lang, "settings-mod-list-reload")))
                        .on_press(Message::ReloadModList)
                        .padding(STANDARD_PADDING)
                        .style(widgets::neutral),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )],
        ),
        settings_group(
            t!(lang, "settings-group-other"),
            vec![option_row(
                t!(lang, "settings-show-first-launch"),
                toggle(config.show_first_launch, Message::ToggleShowFirstLaunch),
            )],
        ),
    ];
    // No Updates group while Sango has no release feed of its own
    // (see `updater::AVAILABLE`).
    let page = if crate::updater::AVAILABLE {
        page.push(settings_group(
            t!(lang, "settings-group-updates"),
            vec![
                option_row(
                    t!(lang, "settings-enable-updater"),
                    toggle(config.enable_updater, Message::ToggleEnableUpdater),
                ),
                option_row(
                    t!(lang, "settings-allow-prerelease-upgrades"),
                    toggle(config.allow_prerelease_upgrades, Message::ToggleAllowPrereleaseUpgrades),
                ),
            ],
        ))
    } else {
        page
    };
    page.spacing(24)
    .padding(style::PANE_PADDING)
    .into()
}
