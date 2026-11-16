use crate::i18n::{t, SUPPORTED_LANGS};
use crate::ui::style::{STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION, TEXT_DISPLAY, TEXT_TITLE};
use crate::ui::widgets;
use crate::ui::widgets::labeled;
use iced::widget::{button, container, text, Space};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use sweeten::widget::{column, row, text_input};
use unic_langid::LanguageIdentifier;

#[derive(Debug, Clone)]
pub enum Message {
    NicknameChanged(String),
    /// Finish on the last page (its button, or Enter in the nickname box).
    Continue,
    LanguageSelected(LanguageIdentifier),
    UiScaleChanged(f32),
    OpenRomsFolder,
    OpenSavesFolder,
    /// Rescan the roms and saves folders.
    RescanRoms,
    Next,
    Back,
}

/// The setup screen's pages, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Intro,
    Roms,
    Saves,
    Nickname,
}

impl Page {
    const ALL: [Page; 4] = [Page::Intro, Page::Roms, Page::Saves, Page::Nickname];

    fn index(self) -> usize {
        Self::ALL.iter().position(|&p| p == self).unwrap_or(0)
    }

    pub fn next(self) -> Self {
        Self::ALL.get(self.index() + 1).copied().unwrap_or(self)
    }

    pub fn back(self) -> Self {
        self.index().checked_sub(1).map_or(self, |i| Self::ALL[i])
    }
}

/// Setup-screen state: the page shown and the in-progress nickname
/// draft until the user hits Finish, at which point App copies it into
/// `config.nickname` and the screen isn't shown again (unless Settings'
/// "Show first launch screen" brings it back).
#[derive(Default)]
pub struct State {
    pub page: Page,
    pub nickname_draft: String,
}

impl State {
    pub fn from_nickname(nickname: Option<&str>) -> Self {
        Self {
            page: Page::Intro,
            nickname_draft: nickname.unwrap_or_default().to_string(),
        }
    }

    /// Whether Next may leave `page`: the ROM page needs one SF3 ROM.
    pub fn can_leave(page: Page, roms: RomChecklist) -> bool {
        page != Page::Roms || roms.can_play()
    }

    /// Returns Some(trimmed_nickname) if the user finalized the
    /// welcome step (clicked Continue or pressed Enter on a non-empty
    /// input). The caller is expected to write it to `config.nickname`.
    pub fn finalize_nickname(&self) -> Option<String> {
        let trimmed = self.nickname_draft.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
}

/// Which games the ROM scan found, for the ROM step's checklist. One
/// SF3 version is enough to continue; the rest only add art: the other
/// SF3 version (its icon), Star Force 1 and 2 (the older card pictures
/// some Noise Cards borrow).
#[derive(Debug, Clone, Copy)]
pub struct RomChecklist {
    pub black_ace: bool,
    pub red_joker: bool,
    pub sf1: bool,
    pub sf2: bool,
}

impl RomChecklist {
    pub fn can_play(&self) -> bool {
        self.black_ace || self.red_joker
    }

    fn all_found(&self) -> bool {
        self.black_ace && self.red_joker && self.sf1 && self.sf2
    }
}

/// How many saves of each SF3 version (US or JP) the save scan found.
#[derive(Debug, Clone, Copy)]
pub struct SaveCounts {
    pub black_ace: usize,
    pub red_joker: usize,
}

/// The theme's warning color, for a missing game and the note under the
/// checklist.
fn warning_text_style(theme: &iced::Theme) -> iced::widget::text::Style {
    iced::widget::text::Style {
        color: Some(theme.palette().warning),
    }
}

/// The first-launch setup screen, one page at a time: an introduction
/// (with the UI scale), the ROMs, the saves (optional), then the
/// nickname. The title,
/// language picker and page indicator stay on top of every page, the
/// Back / Next (Finish) buttons at the bottom.
pub fn view<'a>(
    lang: &'a LanguageIdentifier,
    state: &'a State,
    roms: RomChecklist,
    unclean_roms: Vec<String>,
    roms_path: &std::path::Path,
    saves: SaveCounts,
    saves_path: &std::path::Path,
    rescanning: bool,
    ui_scale: f32,
) -> Element<'a, Message> {
    let has_roms = roms.can_play();

    // Language selector — lets the user switch before nickname so the
    // rest of the welcome flow shows in the language they picked.
    // Same `LanguageChoice` wrapper the settings picker uses so the
    // dropdown shows each language's endonym (e.g. "日本語") rather
    // than its locale code.
    let lang_options: Vec<crate::i18n::LanguageChoice> = SUPPORTED_LANGS
        .iter()
        .map(|id| crate::i18n::LanguageChoice::new(id.clone()))
        .collect();
    let lang_selected = lang_options.iter().find(|c| &c.id == lang).cloned();
    let lang_picker = widgets::picker(lang_options, lang_selected, |c: crate::i18n::LanguageChoice| {
        Message::LanguageSelected(c.id)
    });

    // Step header: status glyph (check once done, refresh while
    // pending) + title. `label` is pre-resolved (t! at the call site).
    let step_header = |done: bool, label: String| {
        let icon = if done { Icon::Check } else { Icon::RefreshCw };
        row![icon.widget().size(16.0), text(label).size(TEXT_TITLE)]
            .spacing(8)
            .align_y(Alignment::Center)
    };

    // Introduction, with the UI scale picker beside its advice.
    let scale_options: Vec<widgets::Choice<f32>> = crate::tabs::settings::UI_SCALE_PRESETS
        .iter()
        .copied()
        .map(crate::tabs::settings::ui_scale_choice)
        .collect();
    let scale_selected = scale_options
        .iter()
        .find(|c| (c.value - ui_scale).abs() < f32::EPSILON)
        .cloned();
    let intro_block = column![
        text(t!(lang, "welcome-step-intro")).size(TEXT_TITLE),
        text(t!(lang, "welcome-intro-description")).size(TEXT_BODY),
        text(t!(lang, "welcome-intro-display")).size(TEXT_BODY),
        // The "UI scale" label in body text, not `labeled`'s small gray
        // caption.
        column![
            text(t!(lang, "settings-ui-scale")).size(TEXT_BODY),
            widgets::picker(scale_options, scale_selected, |c: widgets::Choice<f32>| {
                Message::UiScaleChanged(c.value)
            }),
        ]
        .spacing(4),
    ]
    .spacing(6);

    // ROMs.
    let mut roms_block = column![
        step_header(has_roms, t!(lang, "welcome-step-roms")),
        text(t!(lang, "welcome-step-roms-description"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
        text(roms_path.display().to_string())
            .size(TEXT_CAPTION)
            .font(iced::Font::MONOSPACE),
        row![
            widgets::labeled_icon_button(
                Icon::Folder,
                t!(lang, "welcome-open-folder"),
                Message::OpenRomsFolder,
                STANDARD_PADDING,
                widgets::neutral,
            ),
            widgets::labeled_icon_button_maybe(
                Icon::RefreshCw,
                t!(lang, "rescan"),
                (!rescanning).then_some(Message::RescanRoms),
                STANDARD_PADDING,
                widgets::neutral,
            ),
        ]
        .spacing(8),
    ]
    .spacing(6);
    // One row per game: a check when found, a warning sign when
    // missing, and what the game is needed for. A missing SF3 version
    // is "Required" only while no SF3 ROM is there at all; next to the
    // other version it only adds art.
    let rom_row = |found: bool, name: String, note: String| {
        let icon = if found {
            Icon::Check.widget().size(14.0).style(widgets::success_text_style)
        } else {
            Icon::TriangleAlert.widget().size(14.0).style(warning_text_style)
        };
        row![
            icon,
            text(name).size(TEXT_CAPTION),
            text(note)
                .size(TEXT_CAPTION)
                .style(if found {
                    widgets::muted_text_style as fn(&iced::Theme) -> iced::widget::text::Style
                } else {
                    warning_text_style
                }),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
    };
    let sf3_note = |other_found: bool| {
        if other_found {
            t!(lang, "welcome-rom-required-art")
        } else {
            t!(lang, "welcome-rom-required")
        }
    };
    roms_block = roms_block.push(
        column![
            rom_row(
                roms.black_ace,
                t!(lang, "welcome-rom-sf3-black-ace"),
                if roms.black_ace {
                    t!(lang, "welcome-rom-required")
                } else {
                    sf3_note(roms.red_joker)
                },
            ),
            rom_row(
                roms.red_joker,
                t!(lang, "welcome-rom-sf3-red-joker"),
                if roms.red_joker {
                    t!(lang, "welcome-rom-required")
                } else {
                    sf3_note(roms.black_ace)
                },
            ),
            rom_row(roms.sf1, t!(lang, "welcome-rom-sf1"), t!(lang, "welcome-rom-required-art")),
            rom_row(roms.sf2, t!(lang, "welcome-rom-sf2"), t!(lang, "welcome-rom-required-art")),
        ]
        .spacing(4)
        .padding([4, 0]),
    );
    // A ROM that isn't a clean dump is used anyway, with a warning.
    for file in unclean_roms {
        roms_block = roms_block.push(
            text(t!(lang, "welcome-rom-unclean", file = file))
                .size(TEXT_CAPTION)
                .style(warning_text_style),
        );
    }
    if !roms.all_found() {
        roms_block = roms_block.push(
            text(t!(lang, "welcome-roms-art-missing"))
                .size(TEXT_CAPTION)
                .style(warning_text_style),
        );
    }
    if !has_roms {
        roms_block = roms_block.push(
            text(t!(lang, "welcome-roms-needed"))
                .size(TEXT_CAPTION)
                .style(widgets::muted_text_style),
        );
    }

    // Saves: optional to continue, but a game needs a save to play
    // (Sango can't make a new SF3 save).
    let has_saves = saves.black_ace + saves.red_joker > 0;
    let saves_block = column![
        step_header(has_saves, t!(lang, "welcome-step-saves")),
        text(t!(lang, "welcome-step-saves-description"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
        text(saves_path.display().to_string())
            .size(TEXT_CAPTION)
            .font(iced::Font::MONOSPACE),
        row![
            widgets::labeled_icon_button(
                Icon::Folder,
                t!(lang, "welcome-open-saves-folder"),
                Message::OpenSavesFolder,
                STANDARD_PADDING,
                widgets::neutral,
            ),
            widgets::labeled_icon_button_maybe(
                Icon::RefreshCw,
                t!(lang, "rescan"),
                (!rescanning).then_some(Message::RescanRoms),
                STANDARD_PADDING,
                widgets::neutral,
            ),
        ]
        .spacing(8),
        text(t!(lang, "welcome-saves-format"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
        if has_saves {
            text(t!(
                lang,
                "welcome-saves-found",
                black_ace = saves.black_ace as i64,
                red_joker = saves.red_joker as i64
            ))
            .size(TEXT_CAPTION)
            .style(widgets::success_text_style)
        } else {
            text(t!(lang, "welcome-saves-none"))
                .size(TEXT_CAPTION)
                .style(warning_text_style)
        },
    ]
    .spacing(6);

    // Nickname.
    let nickname_block = column![
        step_header(
            !state.nickname_draft.trim().is_empty(),
            t!(lang, "welcome-step-nickname")
        ),
        text(t!(lang, "welcome-step-nickname-description"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
        labeled::<Message>(
            t!(lang, "settings-nickname"),
            text_input("", &state.nickname_draft)
                .on_input(Message::NicknameChanged)
                .on_submit(Message::Continue)
                .padding(STANDARD_PADDING)
                .width(Length::Fixed(280.0))
                .style(widgets::chunky_text_input),
        ),
    ]
    .spacing(6);

    let page: Element<'a, Message> = match state.page {
        Page::Intro => intro_block.into(),
        Page::Roms => roms_block.into(),
        Page::Saves => saves_block.into(),
        Page::Nickname => nickname_block.into(),
    };

    // Page indicator: the current page's number in the accent color,
    // the others muted.
    let indicator = Page::ALL
        .iter()
        .enumerate()
        .fold(row![].spacing(10), |r, (i, &p)| {
            let current = p == state.page;
            r.push(
                text(format!("{}", i + 1))
                    .size(TEXT_BODY)
                    .style(if current {
                        accent_text_style as fn(&iced::Theme) -> iced::widget::text::Style
                    } else {
                        widgets::muted_text_style
                    }),
            )
        });

    // Back (not on the first page) and Next, or Finish on the last.
    let last = state.page == Page::Nickname;
    let forward_enabled = if last {
        !state.nickname_draft.trim().is_empty() && roms.can_play()
    } else {
        State::can_leave(state.page, roms)
    };
    let mut forward = button(text(if last {
        t!(lang, "welcome-finish")
    } else {
        t!(lang, "welcome-next")
    }))
    .padding(STANDARD_PADDING);
    forward = if forward_enabled {
        forward
            .style(widgets::primary_button)
            .on_press(if last { Message::Continue } else { Message::Next })
    } else {
        forward.style(widgets::neutral)
    };
    let mut nav = row![].spacing(8).align_y(Alignment::Center);
    if state.page != Page::Intro {
        nav = nav.push(
            button(text(t!(lang, "welcome-back")))
                .padding(STANDARD_PADDING)
                .style(widgets::neutral)
                .on_press(Message::Back),
        );
    }
    nav = nav.push(Space::new().width(Fill)).push(forward);

    container(
        column![
            row![
                text(t!(lang, "welcome-title")).size(TEXT_DISPLAY),
                Space::new().width(Fill),
                lang_picker
            ]
            .align_y(Alignment::Center),
            text(t!(lang, "welcome-subtitle"))
                .size(TEXT_BODY)
                .style(widgets::muted_text_style),
            indicator,
            Space::new().height(16),
            page,
            Space::new().height(20),
            nav,
        ]
        .spacing(8)
        .align_x(Alignment::Start)
        .padding(24)
        .max_width(560),
    )
    .center(Fill)
    .into()
}

/// The theme's accent color, for the current page's number.
fn accent_text_style(theme: &iced::Theme) -> iced::widget::text::Style {
    iced::widget::text::Style {
        color: Some(theme.palette().primary),
    }
}
