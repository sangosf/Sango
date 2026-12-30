use crate::i18n::{t, SUPPORTED_LANGS};
use crate::ui::style::{STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION, TEXT_DISPLAY, TEXT_TITLE};
use crate::ui::widgets;
use crate::ui::widgets::labeled;
use iced::widget::{button, container, scrollable, text, Space};
use iced::{Alignment, Element, Fill, Length, Size};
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
    FirmwareColorChanged(u8),
    OpenRomsFolder,
    OpenSavesFolder,
    /// Rescan the roms and saves folders.
    RescanRoms,
    Next,
    Back,
    /// Debug: a made-up state for an SF3 release (`[region, version]`
    /// as [`RomChecklist::sf3`]); `None` is the scan's.
    DebugRelease(usize, usize, Option<DebugRom>),
    /// Debug: Star Force 1 (0) or 2 (1) found or not; `None` the scan's.
    DebugArt(usize, Option<bool>),
    /// Debug: back to what the scan found.
    DebugReset,
}

/// A made-up state for one SF3 release, to see the ROMs page's texts
/// without the files (the debug buttons). `None` everywhere: the scan's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugRom {
    Clean,
    Modified,
    /// A clean copy and a modified one.
    CleanAndModified,
    Missing,
}

impl DebugRom {
    const CHOICES: [Option<Self>; 5] =
        [None, Some(Self::Clean), Some(Self::Modified), Some(Self::CleanAndModified), Some(Self::Missing)];

    fn label(state: Option<Self>) -> &'static str {
        match state {
            None => "scan",
            Some(Self::Clean) => "clean",
            Some(Self::Modified) => "modified",
            Some(Self::CleanAndModified) => "clean + modified",
            Some(Self::Missing) => "missing",
        }
    }
}

/// The debug buttons' made-up ROMs page state.
#[derive(Debug, Default, Clone)]
pub struct DebugRoms {
    pub sf3: [[Option<DebugRom>; 2]; 2],
    /// Star Force 1 and 2: found or not.
    pub art: [Option<bool>; 2],
}

impl DebugRoms {
    pub fn update(&mut self, message: &Message) {
        match *message {
            Message::DebugRelease(region, version, state) => self.sf3[region][version] = state,
            Message::DebugArt(game, found) => self.art[game] = found,
            Message::DebugReset => *self = Self::default(),
            _ => {}
        }
    }

    /// `roms` as the buttons have made it up.
    fn apply(&self, roms: &mut RomChecklist) {
        for (region, versions) in self.sf3.iter().enumerate() {
            for (version, state) in versions.iter().enumerate() {
                let Some(state) = state else { continue };
                let check = &mut roms.sf3[region][version];
                let example = || vec![format!("example-{region}{version}a.nds"), format!("example-{region}{version}b.nds")];
                *check = match state {
                    DebugRom::Clean => ReleaseCheck { state: RomState::Clean, modified: vec![] },
                    DebugRom::Modified => ReleaseCheck { state: RomState::Modified, modified: example() },
                    DebugRom::CleanAndModified => ReleaseCheck { state: RomState::Clean, modified: example() },
                    DebugRom::Missing => ReleaseCheck { state: RomState::Missing, modified: vec![] },
                };
            }
        }
        if let Some(found) = self.art[0] {
            roms.sf1 = found;
        }
        if let Some(found) = self.art[1] {
            roms.sf2 = found;
        }
        roms.ready = roms
            .sf3
            .iter()
            .any(|versions| versions.iter().all(|c| c.state == RomState::Clean));
    }

    /// Whether setup may go on with `roms` (the scan's) as the buttons
    /// have made them up; `None` with no button picked.
    pub fn ready_over(&self, roms: &RomChecklist) -> Option<bool> {
        self.is_active().then(|| {
            let mut roms = roms.clone();
            self.apply(&mut roms);
            roms.ready
        })
    }

    fn apply_if_active(&self, roms: &mut RomChecklist) {
        if self.is_active() {
            self.apply(roms);
        }
    }

    fn is_active(&self) -> bool {
        self.sf3.iter().flatten().any(Option::is_some) || self.art.iter().any(Option::is_some)
    }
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
    /// The ROMs page's debug buttons' made-up state.
    pub debug: DebugRoms,
}

impl State {
    pub fn from_nickname(nickname: Option<&str>) -> Self {
        Self {
            page: Page::Intro,
            nickname_draft: nickname.unwrap_or_default().to_string(),
            debug: DebugRoms::default(),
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

/// What the ROM scan found of one SF3 release.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RomState {
    #[default]
    Missing,
    /// Only copies that aren't clean (a patched or bad dump).
    Modified,
    Clean,
}

/// One SF3 release on the checklist: its state, and the names of the
/// copies found that aren't clean (also when a clean one is there).
#[derive(Debug, Clone, Default)]
pub struct ReleaseCheck {
    pub state: RomState,
    pub modified: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct RomChecklist {
    /// `[region][version]`: region 0 US, 1 Japan, version
    /// 0 Black Ace, 1 Red Joker.
    pub sf3: [[ReleaseCheck; 2]; 2],
    pub sf1: bool,
    pub sf2: bool,
    /// A clean Black Ace and Red Joker of one region.
    pub ready: bool,
}

impl RomChecklist {
    /// The regions a release of must be fixed to go on: none once a
    /// region has both, else those with a clean copy already (both when
    /// neither has one).
    /// The regions whose found ROMs count as required: the one(s) making
    /// the pair once there is one, else [`Self::required_regions`].
    fn counted_regions(&self) -> [bool; 2] {
        if self.ready {
            self.sf3.clone().map(|r| r.iter().all(|c| c.state == RomState::Clean))
        } else {
            self.required_regions()
        }
    }

    fn required_regions(&self) -> [bool; 2] {
        if self.ready {
            return [false, false];
        }
        let started = self.sf3.clone().map(|r| r.iter().any(|c| c.state == RomState::Clean));
        if started.iter().any(|&s| s) {
            started
        } else {
            [true, true]
        }
    }
}

/// The setup card's width. A narrower window scrolls sideways: squeezed,
/// the card's longer rows were cut off.
const CARD_WIDTH: f32 = 560.0;

/// How many saves of each SF3 version (US or JP) the save scan found.
#[derive(Debug, Clone, Copy)]
pub struct SaveCounts {
    pub black_ace: usize,
    pub red_joker: usize,
}

/// The theme's danger color, for a ROM needed to go on.
fn danger_text_style(theme: &iced::Theme) -> iced::widget::text::Style {
    widgets::danger_text_style(theme)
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
/// nickname and the DS firmware color. The title,
/// language picker and page indicator stay on top of every page, the
/// Back / Next (Finish) buttons at the bottom. A page bigger than the
/// window (a big UI scale) scrolls, so those are always in reach.
pub fn view<'a>(
    lang: &'a LanguageIdentifier,
    state: &'a State,
    window: Size,
    roms: RomChecklist,
    repair_only: bool,
    roms_path: &std::path::Path,
    saves: SaveCounts,
    saves_path: &std::path::Path,
    rescanning: bool,
    // The ROM check Next starts: holds Next, but not Rescan (the page is
    // just moving on).
    checking: bool,
    ui_scale: f32,
    firmware_color: Option<u8>,
    // The Debug tab is on: the ROMs page shows its debug buttons.
    show_debug: bool,
) -> Element<'a, Message> {
    // The debug buttons' made-up ROMs, if any, decide what the page says
    // and whether Next goes on (see `App::welcome_roms_ready`).
    // Only while the Debug tab is on, like the buttons themselves.
    let mut roms = roms;
    if show_debug {
        state.debug.apply_if_active(&mut roms);
    }
    let current_page = state.visible_page(roms.ready, repair_only);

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

    // Step header: status glyph (check once done, the page's own icon
    // while pending) + title. `label` is pre-resolved (t! at the call
    // site).
    let step_header = |done: bool, pending: Icon, label: String| {
        let icon = if done { Icon::Check } else { pending };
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
        step_header(roms.ready, Icon::FolderInput, t!(lang, "welcome-step-roms")),
        text(t!(lang, "welcome-step-roms-clean-only"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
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
    type Style = fn(&iced::Theme) -> iced::widget::text::Style;
    let rom_row = |icon: Icon, style: Style, name: String, note: String, note_style: Style| {
        row![
            icon.widget().size(14.0).style(style),
            text(name).size(TEXT_CAPTION),
            text(note).size(TEXT_CAPTION).style(note_style),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
    };
    // Each region on a line of its own, its Black Ace and Red Joker under
    // it. What keeps setup from going on is red; a modified copy Sango
    // won't use otherwise is yellow.
    let required = roms.required_regions();
    let counted = roms.counted_regions();
    // The names of copies that aren't clean, under their release's row.
    let file_line = |files: String| {
        text(files)
            .size(TEXT_CAPTION)
            .font(iced::Font::MONOSPACE)
            .style(widgets::muted_text_style)
    };
    let mut sf3_list = column![].spacing(4).padding([4, 0]);
    for (region, checks) in roms.sf3.iter().enumerate() {
        // Whether this region can be played: both clean (check), not yet
        // and no pair at all (red X), or not needed beside a pair (dash).
        let (region_icon, region_style): (Icon, Style) = if checks.iter().all(|c| c.state == RomState::Clean) {
            (Icon::Check, widgets::success_text_style)
        } else if roms.ready {
            (Icon::Minus, widgets::muted_text_style)
        } else {
            (Icon::X, danger_text_style)
        };
        sf3_list = sf3_list.push(
            row![
                region_icon.widget().size(14.0).style(region_style),
                text(if region == 0 { t!(lang, "welcome-rom-sf3-us") } else { t!(lang, "welcome-rom-sf3-jp") })
                    .size(TEXT_BODY),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
        let mut releases = column![].spacing(4).padding(iced::Padding { left: 22.0, ..Default::default() });
        for (version, check) in checks.iter().enumerate() {
            let name = if version == 0 {
                t!(lang, "welcome-rom-black-ace")
            } else {
                t!(lang, "welcome-rom-red-joker")
            };
            let count = check.modified.len() as i64;
            let alert: Style = if required[region] { danger_text_style } else { warning_text_style };
            releases = releases.push(match check.state {
                RomState::Clean => rom_row(
                    Icon::Check,
                    widgets::success_text_style,
                    name,
                    if counted[region] {
                        t!(lang, "welcome-rom-clean")
                    } else {
                        t!(lang, "welcome-rom-found-optional")
                    },
                    widgets::muted_text_style,
                ),
                RomState::Modified => rom_row(
                    Icon::TriangleAlert,
                    alert,
                    name,
                    t!(lang, "welcome-rom-modified", count = count),
                    alert,
                ),
                RomState::Missing if required[region] => rom_row(
                    Icon::X,
                    danger_text_style,
                    name,
                    t!(lang, "welcome-rom-missing-required"),
                    danger_text_style,
                ),
                RomState::Missing => rom_row(
                    Icon::Minus,
                    widgets::muted_text_style,
                    name,
                    t!(lang, "welcome-rom-missing-optional"),
                    widgets::muted_text_style,
                ),
            });
            // A modified copy beside the clean one: not used, but said.
            if check.state == RomState::Clean && !check.modified.is_empty() {
                releases = releases.push(
                    row![
                        Icon::TriangleAlert.widget().size(14.0).style(warning_text_style),
                        text(t!(lang, "welcome-rom-modified-ignored", count = count))
                            .size(TEXT_CAPTION)
                            .style(warning_text_style),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
            // Every copy that isn't clean, by file name.
            if !check.modified.is_empty() {
                releases = releases.push(
                    container(file_line(check.modified.join(", ")))
                        .padding(iced::Padding { left: 22.0, ..Default::default() }),
                );
            }
        }
        sf3_list = sf3_list.push(releases);
    }
    let art = |found: bool, name: String| {
        if found {
            rom_row(
                Icon::Check,
                widgets::success_text_style,
                name,
                t!(lang, "welcome-rom-required-art"),
                widgets::muted_text_style,
            )
        } else {
            rom_row(
                Icon::TriangleAlert,
                warning_text_style,
                name,
                t!(lang, "welcome-rom-required-art"),
                warning_text_style,
            )
        }
    };
    roms_block = roms_block.push(sf3_list).push(
        column![art(roms.sf1, t!(lang, "welcome-rom-sf1")), art(roms.sf2, t!(lang, "welcome-rom-sf2"))].spacing(4),
    );
    if !(roms.sf1 && roms.sf2) {
        roms_block = roms_block.push(
            text(t!(lang, "welcome-roms-art-missing"))
                .size(TEXT_CAPTION)
                .style(warning_text_style),
        );
    }
    roms_block = roms_block.push(if roms.ready {
        row![
            Icon::Check.widget().size(14.0).style(widgets::success_text_style),
            text(t!(lang, "welcome-roms-ready")).size(TEXT_CAPTION).style(widgets::success_text_style),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
    } else {
        row![
            Icon::X.widget().size(14.0).style(danger_text_style),
            text(t!(lang, "welcome-roms-pair-needed")).size(TEXT_CAPTION).style(danger_text_style),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
    });

    // Saves: optional to continue, but a game needs a save to play
    // (Sango can't make a new SF3 save).
    let has_saves = saves.black_ace + saves.red_joker > 0;
    let saves_block = column![
        step_header(has_saves, Icon::FilePlusCorner, t!(lang, "welcome-step-saves")),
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
            Icon::RefreshCw,
            t!(lang, "welcome-step-nickname")
        ),
        text(t!(lang, "welcome-step-nickname-description"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
        nickname_row(lang, &state.nickname_draft, firmware_color),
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
        !rescanning && !checking && state.finalize_nickname(roms.ready).is_some()
    } else {
        current_page != Page::Roms || (!rescanning && !checking && roms.ready)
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

    let card = container(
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
            Space::new().height(16),
            page,
            (!repair_only).then_some(Space::new().height(20)),
            (!repair_only).then_some(nav),
        ]
        .spacing(8)
        .align_x(Alignment::Start)
        .padding(24)
        .max_width(CARD_WIDTH),
    )
    .center_x(Fill);
    // At least as tall as the window (the empty strip beside the card; not
    // `width(0)`, a row drops that), with the card in the middle. A taller
    // card makes the page taller, and it scrolls.
    let page = row![Space::new().height(window.height), card]
        .width(window.width.max(CARD_WIDTH))
        .align_y(Alignment::Center);
    let debug = (current_page == Page::Roms && show_debug).then(|| debug_buttons(&state.debug));
    let page = iced::widget::Stack::new().push(page).push(debug);
    let bar = scrollable::Scrollbar::default();
    // Each page has its own scroll: the next one starts at its top.
    sango_ui::scroll_memory::remember_scroll(
        ("welcome", current_page.index()),
        scrollable(widgets::scroll_snap(page))
            .direction(scrollable::Direction::Both { vertical: bar, horizontal: bar })
            .style(widgets::chunky_scrollable)
            .width(Fill)
            .height(Fill),
    )
}

/// The nickname box and, to its right, the DS firmware color. The box
/// takes what width the color's names leave.
fn nickname_row<'a>(lang: &LanguageIdentifier, nickname: &str, firmware_color: Option<u8>) -> Element<'a, Message> {
    row![
        labeled(
            t!(lang, "settings-nickname"),
            text_input("", nickname)
                .on_input(Message::NicknameChanged)
                .on_submit(Message::Continue)
                .padding(STANDARD_PADDING)
                .width(Fill)
                .style(widgets::chunky_text_input),
        ),
        labeled(
            t!(lang, "settings-ds-firmware-color"),
            crate::tabs::settings::firmware_color_picker(lang, firmware_color, Message::FirmwareColorChanged),
        ),
    ]
    .spacing(16)
    .into()
}

/// The ROMs page's debug buttons, top left: a row per SF3 release and
/// for Star Force 1 / 2, one button per state (the scan's first), the
/// picked one lit, to see every text the page can show and when Next
/// lets setup go on. English only, like the Debug tab.
fn debug_buttons<'a>(debug: &DebugRoms) -> Element<'a, Message> {
    let choice = |label: &'static str, picked: bool, message: Message| {
        button(text(label).size(TEXT_CAPTION))
            .padding([2, 6])
            .style(if picked { widgets::primary_button } else { widgets::neutral })
            .on_press(message)
    };
    let line = |name: String, buttons: Vec<Element<'a, Message>>| {
        row![text(name).size(TEXT_CAPTION).width(Length::Fixed(36.0))]
            .extend(buttons)
            .spacing(4)
            .align_y(Alignment::Center)
    };
    let mut list = column![text("Debug: ROMs page").size(TEXT_CAPTION).style(widgets::muted_text_style)].spacing(4);
    for (region, name) in ["US", "JP"].into_iter().enumerate() {
        for (version, version_name) in ["BA", "RJ"].into_iter().enumerate() {
            let current = debug.sf3[region][version];
            let buttons = DebugRom::CHOICES
                .into_iter()
                .map(|state| {
                    choice(DebugRom::label(state), current == state, Message::DebugRelease(region, version, state)).into()
                })
                .collect();
            list = list.push(line(format!("{name} {version_name}"), buttons));
        }
    }
    for (game, name) in ["SF1", "SF2"].into_iter().enumerate() {
        let current = debug.art[game];
        let buttons = [(None, "scan"), (Some(true), "found"), (Some(false), "missing")]
            .into_iter()
            .map(|(found, label)| choice(label, current == found, Message::DebugArt(game, found)).into())
            .collect();
        list = list.push(line(name.to_string(), buttons));
    }
    list = list.push(choice("Reset all", false, Message::DebugReset));
    container(list).padding(8).into()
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
    use iced::advanced::{layout, widget::Tree};
    use iced::Pixels;
    use std::path::Path;

    #[test]
    fn welcome_card_is_centered_in_the_window() {
        let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
            crate::ui::style::DEFAULT_FONT,
            Pixels(16.0),
        ));
        let lang = "en-US".parse().unwrap();
        let state = State::default();
        for repair_only in [false, true] {
            for size in [Size::new(960.0, 620.0), Size::new(1536.0, 864.0)] {
                let mut welcome = view(
                    &lang,
                    &state,
                    size,
                    RomChecklist::default(),
                    repair_only,
                    Path::new("roms"),
                    SaveCounts { black_ace: 0, red_joker: 0 },
                    Path::new("saves"),
                    false,
                    false,
                    1.25,
                    None,
                    false,
                );
                let mut tree = Tree::new(welcome.as_widget());
                let node = welcome.as_widget_mut().layout(&mut tree, &renderer, &layout::Limits::new(Size::ZERO, size));
                let mut panel = &node;
                let mut x = panel.bounds().x;
                while panel.bounds().width > 560.0 {
                    panel = panel.children().last().unwrap();
                    x += panel.bounds().x;
                }
                assert!(
                    (x + panel.bounds().width / 2.0 - size.width / 2.0).abs() < 1.0,
                    "welcome card at x={x}, width={} in a window of width {} (repair={repair_only})",
                    panel.bounds().width, size.width,
                );
            }
        }
    }

    /// However big the UI scale, all of a page (its Back and Next buttons
    /// too) is inside what the page scrolls over.
    #[test]
    fn every_page_can_be_scrolled_to_its_buttons() {
        load_fonts();
        let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
            crate::ui::style::DEFAULT_FONT,
            Pixels(crate::ui::style::TEXT_BODY),
        ));
        let long = Path::new("C:/Users/Somebody With A Long Name/Documents/Games/Nintendo DS/Sango/roms");
        for lang in SUPPORTED_LANGS.iter() {
            for page in Page::ALL {
                let state = State { page, ..State::from_nickname(Some("Player")) };
                for window in [(1536.0, 864.0), (800.0, 600.0), (683.0, 364.0), (400.0, 300.0), (256.0, 192.0)] {
                    let window = Size::from(window);
                    let mut welcome = view(
                        lang,
                        &state,
                        window,
                        RomChecklist { ready: page != Page::Roms, ..Default::default() },
                        false,
                        long,
                        SaveCounts { black_ace: 1, red_joker: 1 },
                        long,
                        false,
                        false,
                        2.0,
                        Some(14),
                        false,
                    );
                    let mut tree = Tree::new(&welcome);
                    let limits = layout::Limits::new(Size::ZERO, window);
                    let node = welcome.as_widget_mut().layout(&mut tree, &renderer, &limits);
                    assert_eq!(node.size(), window);
                    let content = &node.children()[0];
                    let what = format!("{lang} {page:?} in {window:?}, content {:?}", content.size());
                    assert!(content.size().width >= window.width && content.size().height >= window.height, "{what}");
                    let end = far_corner(content, iced::Vector::ZERO);
                    assert!(end.x <= content.size().width + 0.5 && end.y <= content.size().height + 0.5, "{what}: reaches {end:?}");
                    // A roomy window has nothing to scroll.
                    if window.width >= 1536.0 {
                        assert_eq!(content.size(), window, "{what}");
                    }
                }
            }
        }
    }

    /// The bottom right corner of all that's laid out in `node`.
    fn far_corner(node: &layout::Node, offset: iced::Vector) -> iced::Point {
        let bounds = node.bounds() + offset;
        let own = iced::Point::new(bounds.x + bounds.width, bounds.y + bounds.height);
        let offset = iced::Vector::new(bounds.x, bounds.y);
        node.children().iter().map(|child| far_corner(child, offset)).fold(own, |a, b| {
            iced::Point::new(a.x.max(b.x), a.y.max(b.y))
        })
    }

    /// Every language's color names, in the app's own fonts, leave the
    /// nickname box a usable width inside the card.
    #[test]
    fn the_firmware_color_fits_beside_the_nickname() {
        load_fonts();
        let renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(
            crate::ui::style::DEFAULT_FONT,
            Pixels(crate::ui::style::TEXT_BODY),
        ));
        // The card's width less its padding.
        let width = 560.0 - 2.0 * 24.0;
        for lang in SUPPORTED_LANGS.iter() {
            for color in 0..sango_net_protocol::control::DS_FIRMWARE_COLOR_COUNT {
                let mut row = nickname_row(lang, "Player", Some(color));
                let mut tree = Tree::new(&row);
                let limits = layout::Limits::new(Size::ZERO, Size::new(width, 200.0));
                let node = row.as_widget_mut().layout(&mut tree, &renderer, &limits);
                let [nickname, picker] = node.children() else { panic!("two controls") };
                let (nickname, picker) = (nickname.bounds(), picker.bounds());
                assert!(nickname.width >= 200.0, "{lang}, color {color}: nickname box {} wide", nickname.width);
                assert!(picker.x + picker.width <= width, "{lang}, color {color}: past the card's edge");
            }
        }
    }

    fn load_fonts() {
        let mut system = iced_tiny_skia::graphics::text::font_system().write().unwrap();
        for font in [
            crate::FONT_NOTO_SANS,
            crate::FONT_NOTO_SANS_JP,
            crate::FONT_NOTO_SANS_SC,
            crate::FONT_NOTO_SANS_TC,
            lucide_icons::LUCIDE_FONT_BYTES,
        ] {
            system.load_font(std::borrow::Cow::Borrowed(font));
        }
    }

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
