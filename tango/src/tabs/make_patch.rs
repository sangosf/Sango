//! "Package a Mod or Patch": a package from the player's own ROM edits,
//! without leaving Sango. Pick the edited ROMs (Sango compares each with
//! the clean one already imported), fill in what the package is, and it's
//! diffed, checked, packed and added to the mod list
//! ([`crate::library::mod_maker`]). Saving again with the same name and
//! version replaces it, so edit, save, test, repeat.
//!
//! The basic fields are what every package needs; Advanced holds the rest
//! of what a `sango.toml` can say. With no edited ROM, the package is
//! only rules ([editor] / [display]) for the versions ticked.

use crate::i18n::t;
use crate::library::game;
use crate::library::mod_maker::{self, Made, Request};
use crate::library::mods::{self, HiddenLabel, Kind, Netplay, Package};
use crate::library::rom::GameRef;
use crate::ui::style::{self, STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION, TEXT_HEADING, TEXT_TITLE};
use crate::ui::widgets;
use iced::widget::{container, scrollable, text, text_editor};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use std::path::PathBuf;
use std::sync::Arc;
use sweeten::widget::{column, row, text_input};
use unic_langid::LanguageIdentifier;

/// Width of the text fields.
const FIELD: f32 = 420.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetplayChoice {
    Isolated,
    Vanilla,
    Group,
}

/// A setting left to the default, or set either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tri {
    Default,
    Yes,
    No,
}

impl Tri {
    fn value(self) -> Option<bool> {
        match self {
            Tri::Default => None,
            Tri::Yes => Some(true),
            Tri::No => Some(false),
        }
    }

    fn from(value: Option<bool>) -> Tri {
        match value {
            None => Tri::Default,
            Some(true) => Tri::Yes,
            Some(false) => Tri::No,
        }
    }
}

/// A package to start from, by name and version, or a new one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartFrom {
    New,
    Package(String, semver::Version),
}

#[derive(Debug, Clone)]
pub enum Message {
    Close,
    AddRoms,
    /// The picked files, each with the game its header names (none when
    /// it isn't a supported version).
    RomsPicked(Vec<(PathBuf, Option<GameRef>)>),
    RemoveRom(usize),
    StartFromPicked(StartFrom),
    Title(String),
    Name(String),
    Version(String),
    Description(String),
    Authors(String),
    KindChanged(Kind),
    NetplayChanged(NetplayChoice),
    ToggleAdvanced,
    GameToggled(GameRef, bool),
    Source(String),
    Group(String),
    IncompatibleWith(String),
    OnlyWith(String),
    StandardLetters(bool),
    ReloadEditor(Tri),
    HiddenLabelPicked(Option<HiddenLabel>),
    AnyVersionCards(bool),
    UnobtainableCards(bool),
    Readme(text_editor::Action),
    Save,
    Saved(Result<Made, String>),
    ShowInList,
    Reveal,
}

pub enum Effect {
    Close,
    PickRoms,
    Make(Request),
    /// Read the packages again: the new one is in.
    Rescan,
    ShowInList(String),
    Reveal(PathBuf),
}

enum Status {
    Idle,
    Working,
    Done(Made),
    Failed(String),
}

pub struct State {
    roms: Vec<(PathBuf, Option<GameRef>)>,
    start_from: StartFrom,
    title: String,
    name: String,
    /// The player typed a name: the title no longer suggests one.
    name_edited: bool,
    version: String,
    description: String,
    authors: String,
    kind: Kind,
    netplay: NetplayChoice,
    advanced: bool,
    /// The versions a rules-only package (no edited ROM) is for.
    games: Vec<GameRef>,
    source: String,
    group: String,
    incompatible_with: String,
    only_with: String,
    standard_letters: bool,
    reload_editor: Tri,
    hidden_label: Option<HiddenLabel>,
    any_version_cards: bool,
    unobtainable_cards: bool,
    /// The card types of the package the form started from, kept as
    /// they are: the form shows them but doesn't edit them.
    card_types: Vec<mods::CardType>,
    readme: text_editor::Content,
    status: Status,
}

impl Default for State {
    fn default() -> Self {
        State {
            roms: Vec::new(),
            start_from: StartFrom::New,
            title: String::new(),
            name: mod_maker::suggest_name("", &[]),
            name_edited: false,
            version: "1.0.0".into(),
            description: String::new(),
            authors: String::new(),
            kind: Kind::Patch,
            netplay: NetplayChoice::Isolated,
            advanced: false,
            games: Vec::new(),
            source: String::new(),
            group: String::new(),
            incompatible_with: String::new(),
            only_with: String::new(),
            standard_letters: false,
            reload_editor: Tri::Default,
            hidden_label: None,
            any_version_cards: false,
            unobtainable_cards: false,
            card_types: Vec::new(),
            readme: text_editor::Content::new(),
            status: Status::Idle,
        }
    }
}

/// The four Star Force 3 versions, for a rules-only package.
fn sf3_games() -> Vec<GameRef> {
    game::GAMES
        .iter()
        .copied()
        .filter(|g| g.rom_code_and_revision().0.starts_with(b"CR"))
        .collect()
}

fn list(raw: &str) -> Vec<String> {
    raw.split(',').map(|a| a.trim().to_owned()).filter(|a| !a.is_empty()).collect()
}

/// Packages that came from a file, newest version of each first.
fn startable() -> Vec<Arc<Package>> {
    let mut out: Vec<_> = mods::all().iter().filter(|p| p.file.is_some()).cloned().collect();
    out.sort_by(|a, b| {
        a.manifest
            .title
            .cmp(&b.manifest.title)
            .then_with(|| b.manifest.version.cmp(&a.manifest.version))
    });
    out
}

impl State {
    fn rom_games(&self) -> Vec<GameRef> {
        self.roms.iter().filter_map(|(_, g)| *g).collect()
    }

    fn suggest(&mut self) {
        if !self.name_edited {
            let games = if self.roms.is_empty() { self.games.clone() } else { self.rom_games() };
            self.name = mod_maker::suggest_name(&self.title, &games);
        }
    }

    fn working(&self) -> bool {
        matches!(self.status, Status::Working)
    }

    /// Fill the form from a package's manifest and README. The ROMs stay
    /// as picked: a package doesn't keep the ROM it came from.
    fn load(&mut self, package: &Package) {
        let m = &package.manifest;
        self.title = m.title.clone();
        self.name = m.name.clone();
        self.name_edited = true;
        self.version = m.version.to_string();
        self.description = m.description.clone();
        self.authors = m.authors.join(", ");
        self.kind = m.kind;
        (self.netplay, self.group) = match &m.netplay {
            Netplay::Isolated => (NetplayChoice::Isolated, String::new()),
            Netplay::Vanilla => (NetplayChoice::Vanilla, String::new()),
            Netplay::Group(g) => (NetplayChoice::Group, g.clone()),
        };
        self.source = m.source.clone().unwrap_or_default();
        self.incompatible_with = m.incompatible_with.join(", ");
        self.only_with = m.only_with.join(", ");
        self.standard_letters = m.display.standard_letters;
        self.reload_editor = Tri::from(m.display.reload_editor);
        self.hidden_label = m.display.hidden_label;
        self.any_version_cards = !m.editor.version_exclusive_cards;
        self.unobtainable_cards = m.editor.unobtainable_cards;
        self.card_types = m.editor.card_types.clone();
        self.games = sf3_games()
            .into_iter()
            .filter(|g| m.games.contains(&mods::target(g)))
            .collect();
        self.readme = text_editor::Content::with_text(package.readme.as_deref().unwrap_or_default());
        // Anything past the basics shows.
        self.advanced = self.advanced
            || !self.source.is_empty()
            || !self.incompatible_with.is_empty()
            || !self.only_with.is_empty()
            || m.display != Default::default()
            || m.editor != Default::default()
            || package.readme.is_some()
            || self.netplay == NetplayChoice::Group;
    }

    pub fn update(&mut self, msg: Message) -> Option<Effect> {
        // Any edit after a result makes it old news.
        let editing = !matches!(
            msg,
            Message::Saved(_) | Message::ShowInList | Message::Reveal | Message::Close | Message::Save | Message::ToggleAdvanced
        );
        if editing && !self.working() {
            self.status = Status::Idle;
        }
        match msg {
            Message::Close => return Some(Effect::Close),
            Message::AddRoms => return Some(Effect::PickRoms),
            Message::RomsPicked(picked) => {
                for (path, game) in picked {
                    if !self.roms.iter().any(|(p, _)| *p == path) {
                        self.roms.push((path, game));
                    }
                }
                self.suggest();
            }
            Message::RemoveRom(i) => {
                if i < self.roms.len() {
                    self.roms.remove(i);
                }
                self.suggest();
            }
            Message::StartFromPicked(from) => {
                if let StartFrom::Package(name, version) = &from {
                    if let Some(p) = mods::find(name, version) {
                        self.load(&p);
                    }
                } else {
                    let roms = std::mem::take(&mut self.roms);
                    *self = State {
                        roms,
                        advanced: self.advanced,
                        ..State::default()
                    };
                    self.suggest();
                }
                self.start_from = from;
            }
            Message::Title(s) => {
                self.title = s;
                self.suggest();
            }
            Message::Name(s) => {
                self.name = s.to_lowercase();
                self.name_edited = !self.name.is_empty();
                if self.name.is_empty() {
                    self.suggest();
                }
            }
            Message::Version(s) => self.version = s,
            Message::Description(s) => self.description = s,
            Message::Authors(s) => self.authors = s,
            Message::KindChanged(k) => self.kind = k,
            Message::NetplayChanged(n) => self.netplay = n,
            Message::ToggleAdvanced => self.advanced = !self.advanced,
            Message::GameToggled(g, on) => {
                self.games.retain(|x| *x != g);
                if on {
                    self.games.push(g);
                }
                self.suggest();
            }
            Message::Source(s) => self.source = s,
            Message::Group(s) => self.group = s,
            Message::IncompatibleWith(s) => self.incompatible_with = s,
            Message::OnlyWith(s) => self.only_with = s,
            Message::StandardLetters(b) => self.standard_letters = b,
            Message::ReloadEditor(t) => self.reload_editor = t,
            Message::HiddenLabelPicked(h) => self.hidden_label = h,
            Message::AnyVersionCards(b) => self.any_version_cards = b,
            Message::UnobtainableCards(b) => self.unobtainable_cards = b,
            Message::Readme(action) => self.readme.perform(action),
            Message::Save => {
                if self.working() {
                    return None;
                }
                self.status = Status::Working;
                let readme = self.readme.text();
                return Some(Effect::Make(Request {
                    roms: self.roms.iter().map(|(p, _)| p.clone()).collect(),
                    name: self.name.trim().to_owned(),
                    version: self.version.clone(),
                    kind: self.kind,
                    title: self.title.clone(),
                    description: self.description.clone(),
                    authors: list(&self.authors),
                    netplay: match self.netplay {
                        NetplayChoice::Isolated => Netplay::Isolated,
                        NetplayChoice::Vanilla => Netplay::Vanilla,
                        NetplayChoice::Group => Netplay::Group(self.group.trim().to_owned()),
                    },
                    games: if self.roms.is_empty() { self.games.clone() } else { Vec::new() },
                    source: Some(self.source.trim().to_owned()).filter(|s| !s.is_empty()),
                    incompatible_with: list(&self.incompatible_with),
                    only_with: list(&self.only_with),
                    display: mods::Display {
                        standard_letters: self.standard_letters,
                        reload_editor: self.reload_editor.value(),
                        hidden_label: self.hidden_label,
                    },
                    editor: mods::Editor {
                        version_exclusive_cards: !self.any_version_cards,
                        unobtainable_cards: self.unobtainable_cards,
                        card_types: self.card_types.clone(),
                    },
                    readme: Some(readme).filter(|r| !r.trim().is_empty()),
                }));
            }
            Message::Saved(result) => {
                let made = result.is_ok();
                self.status = match result {
                    Ok(m) => Status::Done(m),
                    Err(e) => Status::Failed(e),
                };
                return made.then_some(Effect::Rescan);
            }
            Message::ShowInList => {
                if let Status::Done(made) = &self.status {
                    return Some(Effect::ShowInList(made.key.0.clone()));
                }
            }
            Message::Reveal => {
                if let Status::Done(made) = &self.status {
                    return Some(Effect::Reveal(made.file.clone()));
                }
            }
        }
        None
    }

    pub fn view<'a>(&'a self, lang: &'a LanguageIdentifier) -> Element<'a, Message> {
        let header = container(
            row![
                widgets::labeled_icon_button(
                    Icon::ArrowLeft,
                    t!(lang, "make-patch-back"),
                    Message::Close,
                    [4.0, 10.0],
                    widgets::neutral,
                ),
                text(t!(lang, "make-patch-heading")).size(TEXT_TITLE),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding(style::PANE_PADDING)
        .width(Fill)
        .style(widgets::pane);

        let section = |title: String, hint: String| -> Element<'a, Message> {
            column![
                text(title).size(TEXT_BODY),
                text(hint).size(TEXT_CAPTION).style(widgets::muted_text_style),
            ]
            .spacing(2)
            .padding([0, 10])
            .into()
        };
        let field = |value: &'a str, placeholder: String, on: fn(String) -> Message| {
            text_input(&placeholder, value)
                .on_input(on)
                .padding(STANDARD_PADDING)
                .width(Length::Fixed(FIELD))
                .style(widgets::chunky_text_input)
        };
        fn toggle<'a>(checked: bool, on: impl Fn(bool) -> Message + 'a) -> iced::widget::Checkbox<'a, Message> {
            iced::widget::checkbox(checked)
                .on_toggle(on)
                .size(TEXT_HEADING)
                .style(widgets::chunky_checkbox)
        }

        // Start from.
        let mut starts = vec![widgets::Choice::new(StartFrom::New, t!(lang, "make-patch-start-new"))];
        for p in startable() {
            let m = &p.manifest;
            starts.push(widgets::Choice::new(
                StartFrom::Package(m.name.clone(), m.version.clone()),
                format!("{} {}", m.title, m.version),
            ));
        }
        let current = starts.iter().find(|c| c.value == self.start_from).cloned();
        let start_from = widgets::option_row_noted(
            t!(lang, "make-patch-start-from"),
            t!(lang, "make-patch-start-from-hint"),
            true,
            widgets::picker(starts, current, |c: widgets::Choice<StartFrom>| Message::StartFromPicked(c.value))
                .width(Length::Fixed(FIELD)),
        );

        // The edited ROMs.
        let mut roms = column![].spacing(2);
        for (i, (path, game)) in self.roms.iter().enumerate() {
            let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let which: Element<'_, Message> = match game {
                Some(g) => text(game::display_name(lang, g)).size(TEXT_BODY).into(),
                None => text(t!(lang, "make-patch-unknown-rom"))
                    .size(TEXT_BODY)
                    .style(widgets::danger_text_style)
                    .into(),
            };
            roms = roms.push(
                container(
                    row![
                        container(which).width(Length::Fixed(200.0)),
                        text(file).size(TEXT_CAPTION).style(widgets::muted_text_style).width(Fill),
                        widgets::icon_button(Icon::X, t!(lang, "make-patch-remove-rom"), Message::RemoveRom(i), [4.0, 6.0]),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding([4, 10]),
            );
        }
        roms = roms.push(
            container(widgets::labeled_icon_button(
                Icon::Plus,
                t!(lang, "make-patch-add-rom"),
                Message::AddRoms,
                [4.0, 10.0],
                widgets::neutral,
            ))
            .padding([4, 10]),
        );

        let kinds = [Kind::Patch, Kind::Mod].map(|k| widgets::Choice::new(k, kind_label(lang, k)));
        let kind = widgets::picker(
            kinds.to_vec(),
            Some(widgets::Choice::new(self.kind, kind_label(lang, self.kind))),
            |c: widgets::Choice<Kind>| Message::KindChanged(c.value),
        )
        .width(Length::Fixed(FIELD));
        let netplay_label = |n: NetplayChoice| match n {
            NetplayChoice::Isolated => t!(lang, "patches-netplay-isolated"),
            NetplayChoice::Vanilla => t!(lang, "patches-netplay-vanilla"),
            NetplayChoice::Group => t!(lang, "make-patch-netplay-group"),
        };
        let netplay = widgets::picker(
            [NetplayChoice::Isolated, NetplayChoice::Vanilla, NetplayChoice::Group]
                .map(|n| widgets::Choice::new(n, netplay_label(n)))
                .to_vec(),
            Some(widgets::Choice::new(self.netplay, netplay_label(self.netplay))),
            |c: widgets::Choice<NetplayChoice>| Message::NetplayChanged(c.value),
        )
        .width(Length::Fixed(FIELD));

        let mut details = column![
            widgets::option_row(t!(lang, "make-patch-kind"), kind),
            widgets::option_row(t!(lang, "make-patch-field-title"), field(&self.title, String::new(), Message::Title)),
            widgets::option_row_noted(
                t!(lang, "make-patch-name"),
                t!(lang, "make-patch-name-hint"),
                true,
                field(&self.name, String::new(), Message::Name),
            ),
            widgets::option_row(t!(lang, "make-patch-version"), field(&self.version, "1.0.0".into(), Message::Version)),
            widgets::option_row(
                t!(lang, "make-patch-description"),
                field(&self.description, String::new(), Message::Description),
            ),
            widgets::option_row(
                t!(lang, "make-patch-authors"),
                field(&self.authors, t!(lang, "make-patch-authors-placeholder"), Message::Authors),
            ),
            widgets::option_row_noted(
                t!(lang, "make-patch-netplay"),
                t!(lang, "make-patch-netplay-hint"),
                true,
                netplay,
            ),
        ]
        .spacing(2);
        if self.netplay == NetplayChoice::Group {
            details = details.push(widgets::option_row_noted(
                t!(lang, "make-patch-group"),
                t!(lang, "make-patch-group-hint"),
                true,
                field(&self.group, String::new(), Message::Group),
            ));
        }

        // Advanced: the rest of a sango.toml.
        let advanced_toggle = container(widgets::labeled_icon_button(
            if self.advanced { Icon::ChevronDown } else { Icon::ChevronRight },
            t!(lang, "make-patch-advanced"),
            Message::ToggleAdvanced,
            [4.0, 10.0],
            widgets::flat,
        ))
        .padding([0, 4]);
        let mut advanced = column![].spacing(2);
        if self.advanced {
            if self.roms.is_empty() {
                let mut boxes = row![].spacing(14).align_y(Alignment::Center);
                for g in sf3_games() {
                    boxes = boxes.push(
                        row![
                            toggle(self.games.contains(&g), move |on| Message::GameToggled(g, on)),
                            text(format!("{} {}", game::short_name(lang, g), game::variant_short_name(lang, g)))
                                .size(TEXT_CAPTION)
                                .wrapping(iced::widget::text::Wrapping::None),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    );
                }
                advanced = advanced.push(widgets::option_row_noted(
                    t!(lang, "make-patch-versions"),
                    t!(lang, "make-patch-versions-hint"),
                    true,
                    boxes,
                ));
            }
            advanced = advanced
                .push(widgets::option_row(
                    t!(lang, "make-patch-source"),
                    field(&self.source, t!(lang, "make-patch-source-placeholder"), Message::Source),
                ))
                .push(widgets::option_row_noted(
                    t!(lang, "make-patch-incompatible"),
                    t!(lang, "make-patch-incompatible-hint"),
                    true,
                    field(&self.incompatible_with, t!(lang, "make-patch-names-placeholder"), Message::IncompatibleWith),
                ))
                .push(widgets::option_row_noted(
                    t!(lang, "make-patch-only-with"),
                    t!(lang, "make-patch-only-with-hint"),
                    true,
                    field(&self.only_with, t!(lang, "make-patch-names-placeholder"), Message::OnlyWith),
                ))
                .push(section(t!(lang, "make-patch-editor-rules"), t!(lang, "make-patch-editor-rules-hint")))
                .push(widgets::option_row(
                    t!(lang, "make-patch-any-version-cards"),
                    toggle(self.any_version_cards, Message::AnyVersionCards),
                ))
                .push(widgets::option_row(
                    t!(lang, "make-patch-unobtainable-cards"),
                    toggle(self.unobtainable_cards, Message::UnobtainableCards),
                ));
            if !self.card_types.is_empty() {
                let names = self.card_types.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(", ");
                advanced = advanced.push(widgets::option_row_noted(
                    t!(lang, "make-patch-card-types"),
                    t!(lang, "make-patch-card-types-hint"),
                    true,
                    text(names),
                ));
            }
            advanced = advanced
                .push(widgets::option_row_noted(
                    t!(lang, "make-patch-standard-letters"),
                    t!(lang, "make-patch-standard-letters-hint"),
                    true,
                    toggle(self.standard_letters, Message::StandardLetters),
                ));
            let tri_label = |t: Tri| match t {
                Tri::Default => t!(lang, "make-patch-reload-default"),
                Tri::Yes => t!(lang, "make-patch-yes"),
                Tri::No => t!(lang, "make-patch-no"),
            };
            advanced = advanced.push(widgets::option_row(
                t!(lang, "make-patch-reload-editor"),
                widgets::picker(
                    [Tri::Default, Tri::Yes, Tri::No].map(|t| widgets::Choice::new(t, tri_label(t))).to_vec(),
                    Some(widgets::Choice::new(self.reload_editor, tri_label(self.reload_editor))),
                    |c: widgets::Choice<Tri>| Message::ReloadEditor(c.value),
                )
                .width(Length::Fixed(FIELD)),
            ));
            let hidden_label = |h: Option<HiddenLabel>| match h {
                None => t!(lang, "make-patch-hidden-default"),
                Some(h) => h.text().to_owned(),
            };
            let labels = [None, Some(HiddenLabel::Standard), Some(HiddenLabel::FullWidth), Some(HiddenLabel::Japanese)];
            advanced = advanced
                .push(widgets::option_row(
                    t!(lang, "make-patch-hidden-label"),
                    widgets::picker(
                        labels.map(|h| widgets::Choice::new(h, hidden_label(h))).to_vec(),
                        Some(widgets::Choice::new(self.hidden_label, hidden_label(self.hidden_label))),
                        |c: widgets::Choice<Option<HiddenLabel>>| Message::HiddenLabelPicked(c.value),
                    )
                    .width(Length::Fixed(FIELD)),
                ))
                .push(section(t!(lang, "make-patch-readme"), t!(lang, "make-patch-readme-hint")))
                .push(
                    container(
                        text_editor(&self.readme)
                            .on_action(Message::Readme)
                            .height(Length::Fixed(180.0))
                            .padding(STANDARD_PADDING)
                            .size(TEXT_BODY),
                    )
                    .padding([0, 10]),
                );
        }

        // Save, and what came of it.
        let has_input = if self.roms.is_empty() { !self.games.is_empty() } else { self.roms.iter().all(|(_, g)| g.is_some()) };
        let can_save = !self.working() && has_input;
        let mut result = column![].spacing(4);
        match &self.status {
            Status::Idle => {}
            Status::Working => {
                result = result.push(text(t!(lang, "make-patch-working")).size(TEXT_CAPTION).style(widgets::muted_text_style))
            }
            Status::Failed(e) => {
                result = result.push(
                    row![
                        Icon::AlertTriangle.widget().size(TEXT_CAPTION).style(widgets::danger_text_style),
                        text(e.clone()).size(TEXT_CAPTION).style(widgets::danger_text_style),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
            }
            Status::Done(made) => {
                let mut done = t!(
                    lang,
                    "make-patch-done",
                    name = made.key.0.clone(),
                    version = made.key.1.to_string(),
                    edits = made.edits as i64,
                    files = made.replaced_files as i64,
                    added = made.added_files as i64
                );
                if made.replaced {
                    done = format!("{done} {}", t!(lang, "make-patch-done-replaced"));
                }
                if !made.listed {
                    done = format!("{done} {}", t!(lang, "make-patch-done-loose"));
                }
                result = result.push(text(done).size(TEXT_CAPTION).style(widgets::success_text_style));
                for what in &made.not_carried {
                    result = result.push(
                        text(t!(lang, "make-patch-not-carried", what = what.clone()))
                            .size(TEXT_CAPTION)
                            .style(widgets::danger_text_style),
                    );
                }
                result = result.push(
                    row![
                        widgets::labeled_icon_button(
                            Icon::List,
                            t!(lang, "make-patch-show"),
                            Message::ShowInList,
                            [4.0, 10.0],
                            widgets::neutral,
                        ),
                        widgets::labeled_icon_button(
                            Icon::FolderOpen,
                            t!(lang, "make-patch-reveal"),
                            Message::Reveal,
                            [4.0, 10.0],
                            widgets::neutral,
                        ),
                    ]
                    .spacing(8),
                );
            }
        }
        let save = row![
            widgets::labeled_icon_button_maybe(
                Icon::Package,
                t!(lang, "make-patch-save"),
                can_save.then_some(Message::Save),
                [6.0, 14.0],
                widgets::primary_button,
            ),
            result.width(Fill),
        ]
        .spacing(12)
        .padding([4, 10])
        .align_y(Alignment::Start);

        let body = column![
            start_from,
            section(t!(lang, "make-patch-roms"), t!(lang, "make-patch-roms-hint")),
            roms,
            section(t!(lang, "make-patch-details"), t!(lang, "make-patch-details-hint")),
            details,
            advanced_toggle,
            advanced,
            save,
        ]
        .spacing(10)
        // Controls clear of the scrollbar.
        .padding(iced::Padding { top: 12.0, right: 16.0, bottom: 12.0, left: 0.0 });
        let form = container(scrollable(body).style(widgets::chunky_scrollable).height(Fill))
            .width(Fill)
            .height(Fill)
            .style(widgets::pane);
        column![header, form].spacing(style::PANE_GAP).width(Fill).height(Fill).into()
    }
}

fn kind_label(lang: &LanguageIdentifier, kind: Kind) -> String {
    match kind {
        Kind::Mod => t!(lang, "patches-kind-mod"),
        Kind::Patch => t!(lang, "patches-kind-patch"),
    }
}

/// What `make` failed with, in the player's language.
pub fn error_text(lang: &LanguageIdentifier, error: &mod_maker::Error) -> String {
    use mod_maker::Error as E;
    let file = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match error {
        E::Read(p, e) | E::Write(p, e) => format!("{}: {e}", p.display()),
        E::NotARom(p) => t!(lang, "make-patch-error-not-a-rom", file = file(p)),
        E::Unsupported(p) => t!(lang, "make-patch-error-unsupported", file = file(p)),
        E::NoCleanRom(game) => t!(lang, "make-patch-error-no-clean-rom", game = game.clone()),
        E::SameVersionTwice(game) => t!(lang, "make-patch-error-twice", game = game.clone()),
        E::NoDifferences(p) => t!(lang, "make-patch-error-no-differences", file = file(p)),
        E::NoRoms => t!(lang, "make-patch-error-no-roms"),
        E::BadVersion(v) => t!(lang, "make-patch-error-version", version = v.clone()),
        E::WouldNotRebuild(what) => t!(lang, "make-patch-error-rebuild", what = what.clone()),
        E::Build(e) => crate::tabs::play::mod_build_problem_text(lang, e),
    }
}
