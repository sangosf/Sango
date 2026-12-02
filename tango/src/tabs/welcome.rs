use crate::i18n::{t, SUPPORTED_LANGS};
use crate::ui::style::{STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION, TEXT_DISPLAY, TEXT_TITLE};
use crate::ui::widgets;
use crate::ui::widgets::labeled;
use iced::widget::{button, container, scrollable, text, Space};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use sweeten::widget::{column, row, text_input};
use tango_library::rom::{self, Rejection, Sf3Checklist, SF3_RELEASES};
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
/// `config.nickname`.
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

    pub fn visible_page(&self, roms_ready: bool, repair_only: bool) -> Page {
        if repair_only || (!roms_ready && matches!(self.page, Page::Saves | Page::Nickname)) {
            Page::Roms
        } else {
            self.page
        }
    }

    /// Returns Some(trimmed_nickname) if the user finalized the
/// welcome step (clicked Continue or pressed Enter on a non-empty
    /// input). The caller is expected to write it to `config.nickname`.
    pub fn finalize_nickname(&self, roms_ready: bool) -> Option<String> {
        let trimmed = self.nickname_draft.trim();
        (roms_ready && self.page == Page::Nickname && !trimmed.is_empty()).then(|| trimmed.to_owned())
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
    roms: Sf3Checklist,
    repair_only: bool,
    roms_path: &std::path::Path,
    saves: SaveCounts,
    saves_path: &std::path::Path,
    rescanning: bool,
    ui_scale: f32,
) -> Element<'a, Message> {
    let has_roms = roms.complete();
    let current_page = state.visible_page(has_roms, repair_only);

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
        text(t!(lang, "welcome-sf3-rom-folder"))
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
        text(t!(lang, "welcome-sf3-retail-required"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
    ]
    .spacing(6);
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
    for (i, release) in SF3_RELEASES.iter().enumerate() {
        let found = roms.verified[i];
        let rejected = &roms.rejected[i];
        let status = if found {
            t!(lang, "welcome-rom-verified")
        } else if rescanning {
            t!(lang, "welcome-rom-checking")
        } else if rejected.is_empty() {
            t!(lang, "welcome-rom-missing")
        } else {
            t!(lang, "welcome-rom-invalid")
        };
        roms_block = roms_block.push(rom_row(found, t(lang, release.label), status));
        for item in rejected {
            let file = item.path.strip_prefix(roms_path).unwrap_or(&item.path).display().to_string();
            let detail = match item.reason {
                Rejection::Revision(Some(revision)) => t!(
                    lang, "welcome-rom-invalid-revision",
                    file = file, revision = i64::from(revision), expected = i64::from(release.revision)
                ),
                Rejection::Revision(None) | Rejection::Checksum => t!(lang, "welcome-rom-invalid-checksum", file = file),
            };
            roms_block = roms_block.push(
                text(detail).size(TEXT_CAPTION).style(warning_text_style),
            );
        }
    }
    let [sf1, sf2] = rom::older_star_force_found();
    let art_note = t!(lang, "welcome-rom-optional-art");
    roms_block = roms_block
        .push(rom_row(sf1, t!(lang, "welcome-rom-sf1"), art_note.clone()))
        .push(rom_row(sf2, t!(lang, "welcome-rom-sf2"), art_note));
    if !rescanning && (!sf1 || !sf2) {
        roms_block = roms_block.push(
            text(t!(lang, "welcome-roms-art-missing"))
                .size(TEXT_CAPTION)
                .style(warning_text_style),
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

    let page: Element<'a, Message> = match current_page {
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
            let current = p == current_page;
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
    let last = current_page == Page::Nickname;
    let forward_enabled = if last {
        !rescanning && state.finalize_nickname(has_roms).is_some()
    } else {
        current_page != Page::Roms || (!rescanning && has_roms)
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
    if current_page != Page::Intro {
        nav = nav.push(
            button(text(t!(lang, "welcome-back")))
                .padding(STANDARD_PADDING)
                .style(widgets::neutral)
                .on_press(Message::Back),
        );
    }
    nav = nav.push(Space::new().width(Fill)).push(forward);

    let content = container(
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
            (!repair_only).then_some(indicator),
            Space::new().height(12),
            page,
            (!repair_only).then_some(nav),
        ]
        .spacing(8)
        .align_x(Alignment::Start)
        .padding(24)
        .max_width(560),
    );
    container(scrollable(container(content).center_x(Fill)).height(Length::Shrink))
        .center(Fill)
        .into()
}

/// The theme's accent color, for the current page's number.
fn accent_text_style(theme: &iced::Theme) -> iced::widget::text::Style {
    iced::widget::text::Style {
        color: Some(theme.palette().primary),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_with_a_saved_nickname_still_requires_the_roms() {
        let mut state = State::from_nickname(Some("Player"));
        assert_eq!(state.visible_page(false, true), Page::Roms);
        state.page = Page::Nickname;
        assert_eq!(state.visible_page(false, false), Page::Roms);
        assert_eq!(state.finalize_nickname(false), None);
        assert_eq!(state.visible_page(true, false), Page::Nickname);
        assert_eq!(state.finalize_nickname(true).as_deref(), Some("Player"));
    }
}
