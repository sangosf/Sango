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

/// The DS firmware color's dropdown with a swatch of the picked one
/// (also on the welcome screen's Nickname page).
pub(crate) fn firmware_color_picker<'a, M: Clone + 'a>(
    lang: &LanguageIdentifier,
    selected: Option<u8>,
    on_selected: impl Fn(u8) -> M + 'a,
) -> Element<'a, M> {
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
    row![widgets::picker(options, choice, move |c: Choice<u8>| on_selected(c.value))]
        .push_maybe(swatch)
        .spacing(8)
        .align_y(iced::Alignment::Center)
        .into()
}

/// The data folder's path and its two buttons. A long path wraps rather
/// than squeeze the buttons.
fn data_folder_row<'a>(lang: &LanguageIdentifier, config: &config::Config) -> Element<'a, Message> {
    widgets::option_row_fill(
        t!(lang, "settings-data-folder"),
        row![
            // The path is supporting detail next to its Change action, so
            // it rides muted at caption size instead of competing with
            // the row label.
            text(config.data_path.to_string_lossy().into_owned())
                .size(TEXT_CAPTION)
                .style(widgets::muted_text_style)
                .width(Fill)
                .align_x(Alignment::End),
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
        f32::INFINITY,
    )
}

/// The mod list's path box and its Reload button. The box gives up the
/// width when there is too little.
fn mod_list_row<'a>(lang: &LanguageIdentifier, config: &config::Config) -> Element<'a, Message> {
    widgets::option_row_fill(
        t!(lang, "settings-mod-list"),
        row![
            text_input(
                &config.mods_path().join("index.json").to_string_lossy(),
                &config.mod_list
            )
            .on_input(Message::ModListChanged)
            .padding(STANDARD_PADDING)
            .width(Fill)
            .style(widgets::chunky_text_input),
            button(text(t!(lang, "settings-mod-list-reload")))
                .on_press(Message::ReloadModList)
                .padding(STANDARD_PADDING)
                .style(widgets::neutral),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        470.0,
    )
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
                    firmware_color_picker(lang, config.firmware_color, Message::FirmwareColorChanged),
                ),
            ],
        ),
        settings_group(
            t!(lang, "settings-group-storage"),
            vec![data_folder_row(lang, config)],
        ),
        settings_group(
            t!(lang, "settings-group-mods"),
            vec![mod_list_row(lang, config)],
        ),
        settings_group(
            t!(lang, "settings-group-other"),
            vec![option_row(
                t!(lang, "settings-show-first-launch"),
                toggle(config.show_first_launch, Message::ToggleShowFirstLaunch),
            )],
        ),
    ];
    // A build without an updater (see `updater::AVAILABLE`) still shows
    // the settings, saying it doesn't update: what is picked here is
    // kept for a build that does.
    let updater_note = if crate::updater::AVAILABLE {
        t!(lang, "settings-disable-updater-note")
    } else {
        t!(lang, "settings-disable-updater-note-unavailable")
    };
    let page = page.push(settings_group(
        t!(lang, "settings-group-updates"),
        vec![
            widgets::option_row_noted(
                t!(lang, "settings-disable-updater"),
                updater_note,
                true,
                toggle(!config.enable_updater, Message::ToggleDisableUpdater),
            ),
            option_row(
                t!(lang, "settings-allow-prerelease-upgrades"),
                toggle(config.allow_prerelease_upgrades, Message::ToggleAllowPrereleaseUpgrades),
            ),
        ],
    ));
    page.spacing(24)
    .padding(style::PANE_PADDING)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::advanced::{layout, widget::Tree};
    use iced::{Pixels, Size};

    /// The path and the buttons of a row, as (left, width).
    fn parts(mut row: Element<'_, Message>, renderer: &iced::Renderer, width: f32) -> Vec<(f32, f32)> {
        let mut tree = Tree::new(row.as_widget());
        let limits = layout::Limits::new(Size::ZERO, Size::new(width, 1080.0));
        let node = row.as_widget_mut().layout(&mut tree, renderer, &limits);
        let mut left = 0.0;
        let mut at = &node;
        // The row, its control's two containers, the control.
        for child in [1, 0, 0] {
            at = &at.children()[child];
            left += at.bounds().x;
        }
        at.children().iter().map(|part| (left + part.bounds().x, part.bounds().width)).collect()
    }

    /// Opened over a game, Settings had so little width that the path box
    /// left the Reload button a sliver.
    #[test]
    fn a_path_gives_way_to_its_buttons() {
        {
            let mut fonts = iced_graphics::text::font_system().write().unwrap();
            for bytes in [
                crate::FONT_NOTO_SANS,
                crate::FONT_NOTO_SANS_JP,
                crate::FONT_NOTO_SANS_SC,
                crate::FONT_NOTO_SANS_TC,
            ] {
                fonts.load_font(std::borrow::Cow::Borrowed(bytes));
            }
        }
        let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(style::DEFAULT_FONT, Pixels(16.0)));
        let mut config = config::Config::default();
        config.library.data_path = r"C:\Users\Somebody\AppData\Roaming\Sango".into();
        for lang in SUPPORTED_LANGS {
            for (name, row) in [
                ("data folder", data_folder_row as fn(&LanguageIdentifier, &config::Config) -> Element<'static, Message>),
                ("mod list", mod_list_row),
            ] {
                let roomy = parts(row(lang, &config), &renderer, 1600.0);
                for width in [560.0, 640.0, 760.0, 1000.0] {
                    let narrow = parts(row(lang, &config), &renderer, width);
                    for (button, full) in narrow.iter().zip(&roomy).skip(1) {
                        assert_eq!(button.1, full.1, "{lang}, {name} at {width}: a button is squeezed");
                    }
                    let last = narrow.last().unwrap();
                    assert!((last.0 + last.1 - (width - 10.0)).abs() < 0.5, "{lang}, {name} at {width}: {narrow:?}");
                    assert!(narrow[0].1 >= 60.0, "{lang}, {name} at {width}: no room for the path");
                }
            }
        }
    }
}
