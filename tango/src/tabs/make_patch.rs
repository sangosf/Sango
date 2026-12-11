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
use crate::ui::style::{self, STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION, TEXT_HEADING};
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
    AddCardType,
    RemoveCardType(usize),
    CardTypeEdited(usize, CardTypeEdit),
    AddCardRule,
    RemoveCardRule(usize),
    CardRuleEdited(usize, CardRuleEdit),
    Readme(text_editor::Action),
    Changelog(text_editor::Action),
    Save,
    Saved(Result<Made, String>),
    ShowInList,
    Reveal,
}

/// One field of a card type in the form.
#[derive(Debug, Clone)]
pub enum CardTypeEdit {
    Name(String),
    Color(String),
    Strip(bool),
    Limit(String),
    Copies(bool),
    DefReg(bool),
    Tag(bool),
    ColorOrder(Option<mods::ColorOrder>),
    BrotherRoulette(bool),
    Byte(String),
    Mask(String),
    Values(String),
}

/// A card type as the form holds it: the numbers as typed, read when
/// the package is made.
#[derive(Debug, Clone, Default)]
struct CardTypeForm {
    name: String,
    color: String,
    strip: bool,
    limit: String,
    copies: bool,
    def_reg: bool,
    tag: bool,
    color_order: Option<mods::ColorOrder>,
    brother_roulette: bool,
    byte: String,
    mask: String,
    values: String,
}

impl CardTypeForm {
    fn new() -> Self {
        CardTypeForm { byte: "0".into(), brother_roulette: true, ..Default::default() }
    }

    fn from_type(t: &mods::CardType) -> Self {
        CardTypeForm {
            name: t.name.clone(),
            color: t.color.clone().unwrap_or_default(),
            strip: t.strip,
            limit: t.folder_limit.map(|l| l.to_string()).unwrap_or_default(),
            copies: t.copies,
            def_reg: t.def_reg,
            tag: t.tag,
            color_order: t.color_order,
            brother_roulette: t.brother_roulette,
            byte: t.when.byte.to_string(),
            mask: if t.when.mask == 0xff { String::new() } else { format!("0x{:02X}", t.when.mask) },
            values: t.when.values.iter().map(|v| format!("0x{v:02X}")).collect::<Vec<_>>().join(", "),
        }
    }

    fn edit(&mut self, edit: CardTypeEdit) {
        match edit {
            CardTypeEdit::Name(s) => self.name = s,
            CardTypeEdit::Color(s) => self.color = s,
            CardTypeEdit::Strip(b) => self.strip = b,
            CardTypeEdit::Limit(s) => self.limit = s,
            CardTypeEdit::Copies(b) => self.copies = b,
            CardTypeEdit::DefReg(b) => self.def_reg = b,
            CardTypeEdit::Tag(b) => self.tag = b,
            CardTypeEdit::ColorOrder(o) => self.color_order = o,
            CardTypeEdit::BrotherRoulette(b) => self.brother_roulette = b,
            CardTypeEdit::Byte(s) => self.byte = s,
            CardTypeEdit::Mask(s) => self.mask = s,
            CardTypeEdit::Values(s) => self.values = s,
        }
    }

    /// The color as typed, with or without its `#`, when it's `rrggbb`.
    fn rgb(&self) -> Option<iced::Color> {
        let hex = self.color.trim().trim_start_matches('#');
        let v = (hex.len() == 6).then(|| u32::from_str_radix(hex, 16).ok()).flatten()?;
        Some(iced::Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }

    /// The manifest's card type. A number that doesn't read names its
    /// field; the rest is checked with the manifest.
    fn to_type(&self, n: usize) -> Result<mods::CardType, BadNumber> {
        let bad = |field: NumberField, value: &str| BadNumber {
            card_type: if self.name.trim().is_empty() { (n + 1).to_string() } else { self.name.trim().to_owned() },
            field,
            value: value.trim().to_owned(),
        };
        let color = self.color.trim();
        let color = (!color.is_empty()).then(|| format!("#{}", color.trim_start_matches('#')));
        let limit = match self.limit.trim() {
            "" => None,
            s => Some(s.parse::<u32>().map_err(|_| bad(NumberField::Limit, s))?),
        };
        let byte = number(&self.byte).ok_or_else(|| bad(NumberField::Byte, &self.byte))?;
        let mask = match self.mask.trim() {
            "" => 0xff,
            s => number(s).ok_or_else(|| bad(NumberField::Mask, s))?,
        };
        let values = self
            .values
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|v| !v.is_empty())
            .map(|v| number(v).ok_or_else(|| bad(NumberField::Values, v)))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(mods::CardType {
            name: self.name.trim().to_owned(),
            color,
            strip: self.strip,
            folder_limit: limit,
            copies: self.copies,
            def_reg: self.def_reg,
            tag: self.tag,
            color_order: self.color_order,
            brother_roulette: self.brother_roulette,
            when: mods::CardMatch { byte, mask, values },
        })
    }
}

/// One field of a card rule in the form.
#[derive(Debug, Clone)]
pub enum CardRuleEdit {
    Ids(String),
    BrotherRoulette(bool),
}

/// A card rule (`[[editor.cards]]`) as the form holds it: the IDs as
/// typed.
#[derive(Debug, Clone)]
struct CardRuleForm {
    ids: String,
    brother_roulette: bool,
}

impl CardRuleForm {
    fn new() -> Self {
        CardRuleForm { ids: String::new(), brother_roulette: true }
    }

    fn from_rule(r: &mods::CardRule) -> Self {
        CardRuleForm {
            ids: r.ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", "),
            brother_roulette: r.brother_roulette.unwrap_or(true),
        }
    }

    fn edit(&mut self, edit: CardRuleEdit) {
        match edit {
            CardRuleEdit::Ids(s) => self.ids = s,
            CardRuleEdit::BrotherRoulette(b) => self.brother_roulette = b,
        }
    }

    /// The manifest's rule. An ID that doesn't read is named.
    fn to_rule(&self, n: usize) -> Result<mods::CardRule, BadNumber> {
        let ids = self
            .ids
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|v| !v.is_empty())
            .map(|v| {
                mods::CardId::parse(v).ok_or_else(|| BadNumber {
                    card_type: (n + 1).to_string(),
                    field: NumberField::Ids,
                    value: v.to_owned(),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(mods::CardRule { ids, brother_roulette: Some(self.brother_roulette) })
    }
}

/// A byte as typed: decimal, or hex with `0x`.
fn number(raw: &str) -> Option<u8> {
    let raw = raw.trim();
    match raw.strip_prefix("0x").or_else(|| raw.strip_prefix("0X")) {
        Some(hex) => u8::from_str_radix(hex, 16).ok(),
        None => raw.parse().ok(),
    }
}

pub enum Effect {
    Close,
    PickRoms,
    Make(Request),
    /// Read the packages again: the new one is in.
    Rescan,
    ShowInList(String),
    Reveal(PathBuf),
    /// The form grew or shrank: pin its scroll where it shows now.
    SettleScroll,
}

/// The form's scrollable.
pub const FORM_ID: &str = "make-patch-form";

/// Sets the form's stored scroll to the one it shows. A scrollable
/// keeps the offset it had even after its content shrinks below it,
/// and only clamps it while drawing, so without this the form jumps
/// back to that old depth when the Advanced settings come back.
pub fn settle_scroll<T: Send + 'static>() -> iced::Task<T> {
    use iced::advanced::widget::operation::scrollable::{AbsoluteOffset, Scrollable};
    use iced::advanced::widget::{Id, Operation};
    struct Settle;
    impl<T> Operation<T> for Settle {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
            operate(self);
        }
        fn scrollable(
            &mut self,
            id: Option<&Id>,
            _bounds: iced::Rectangle,
            _content_bounds: iced::Rectangle,
            translation: iced::Vector,
            state: &mut dyn Scrollable,
        ) {
            if id == Some(&Id::new(FORM_ID)) {
                state.scroll_to(AbsoluteOffset { x: None, y: Some(translation.y) });
            }
        }
    }
    iced::advanced::widget::operate(Settle)
}

enum Status {
    Idle,
    Working,
    Done(Made),
    Failed(String),
    /// A card type's number that doesn't read, said in the view's
    /// language.
    BadNumber(BadNumber),
}

/// Which card type field didn't read as a number.
#[derive(Debug, Clone, Copy)]
enum NumberField {
    Limit,
    Byte,
    Mask,
    Values,
    /// A card rule's IDs; `card_type` is then the rule's number.
    Ids,
}

#[derive(Debug, Clone)]
struct BadNumber {
    card_type: String,
    field: NumberField,
    value: String,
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
    card_types: Vec<CardTypeForm>,
    card_rules: Vec<CardRuleForm>,
    readme: text_editor::Content,
    changelog: text_editor::Content,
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
            card_rules: Vec::new(),
            readme: text_editor::Content::new(),
            changelog: text_editor::Content::new(),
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
    /// With no edited ROM picked, the package started from keeps its own
    /// game changes: there's one, and it changes the game.
    fn keeps_base(&self) -> bool {
        self.roms.is_empty()
            && match &self.start_from {
                StartFrom::Package(name, version) => {
                    mods::find(name, version).is_some_and(|p| !p.manifest.changes.is_empty())
                }
                StartFrom::New => false,
            }
    }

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
        self.card_types = m.editor.card_types.iter().map(CardTypeForm::from_type).collect();
        self.card_rules = m.editor.cards.iter().map(CardRuleForm::from_rule).collect();
        self.games = sf3_games()
            .into_iter()
            .filter(|g| m.games.contains(&mods::target(g)))
            .collect();
        self.readme = text_editor::Content::with_text(package.readme.as_deref().unwrap_or_default());
        self.changelog = text_editor::Content::with_text(package.changelog.as_deref().unwrap_or_default());
        // Anything past the basics shows.
        self.advanced = self.advanced
            || !self.source.is_empty()
            || !self.incompatible_with.is_empty()
            || !self.only_with.is_empty()
            || m.display != Default::default()
            || m.editor != Default::default()
            || package.readme.is_some()
            || package.changelog.is_some()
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
            Message::ToggleAdvanced => {
                self.advanced = !self.advanced;
                return Some(Effect::SettleScroll);
            }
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
            Message::AddCardType => self.card_types.push(CardTypeForm::new()),
            Message::RemoveCardType(i) => {
                if i < self.card_types.len() {
                    self.card_types.remove(i);
                }
            }
            Message::CardTypeEdited(i, edit) => {
                if let Some(form) = self.card_types.get_mut(i) {
                    form.edit(edit);
                }
            }
            Message::AddCardRule => self.card_rules.push(CardRuleForm::new()),
            Message::RemoveCardRule(i) => {
                if i < self.card_rules.len() {
                    self.card_rules.remove(i);
                }
            }
            Message::CardRuleEdited(i, edit) => {
                if let Some(form) = self.card_rules.get_mut(i) {
                    form.edit(edit);
                }
            }
            Message::Readme(action) => self.readme.perform(action),
            Message::Changelog(action) => self.changelog.perform(action),
            Message::Save => {
                if self.working() {
                    return None;
                }
                let card_types = match self
                    .card_types
                    .iter()
                    .enumerate()
                    .map(|(n, f)| f.to_type(n))
                    .collect::<Result<Vec<_>, _>>()
                {
                    Ok(types) => types,
                    Err(e) => {
                        self.status = Status::BadNumber(e);
                        return None;
                    }
                };
                let cards = match self
                    .card_rules
                    .iter()
                    .enumerate()
                    .map(|(n, f)| f.to_rule(n))
                    .collect::<Result<Vec<_>, _>>()
                {
                    Ok(rules) => rules,
                    Err(e) => {
                        self.status = Status::BadNumber(e);
                        return None;
                    }
                };
                self.status = Status::Working;
                let readme = self.readme.text();
                let changelog = self.changelog.text();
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
                        card_types,
                        cards,
                    },
                    readme: Some(readme).filter(|r| !r.trim().is_empty()),
                    changelog: Some(changelog).filter(|c| !c.trim().is_empty()),
                    base: match &self.start_from {
                        StartFrom::Package(name, version) => mods::find(name, version),
                        StartFrom::New => None,
                    },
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
                    STANDARD_PADDING,
                    widgets::neutral,
                ),
                row![
                    Icon::Package.widget().size(TEXT_HEADING),
                    text(t!(lang, "make-patch-heading")).size(TEXT_HEADING),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                // The rest of a sango.toml, kept out of the way until asked for.
                iced::widget::checkbox(self.advanced)
                    .label(t!(lang, "make-patch-advanced-settings"))
                    .on_toggle(|_| Message::ToggleAdvanced)
                    .size(TEXT_BODY)
                    .text_size(TEXT_BODY)
                    .style(widgets::chunky_checkbox),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .padding(style::PANE_PADDING)
        .width(Fill)
        .style(widgets::pane);

        // A group's muted caption, in line with its rows' labels.
        let note = |s: String| -> Element<'a, Message> {
            container(text(s).size(TEXT_CAPTION).style(widgets::muted_text_style))
                .padding([0, 10])
                .width(Fill)
                .into()
        };
        let group = crate::tabs::settings::settings_group::<'a, Message>;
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
        let mut roms: Vec<Element<'a, Message>> = vec![note(t!(lang, "make-patch-roms-hint"))];
        for (i, (path, game)) in self.roms.iter().enumerate() {
            let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let which: Element<'_, Message> = match game {
                Some(g) => text(game::display_name(lang, g)).size(TEXT_BODY).into(),
                None => text(t!(lang, "make-patch-unknown-rom"))
                    .size(TEXT_BODY)
                    .style(widgets::danger_text_style)
                    .into(),
            };
            roms.push(
                container(
                    row![
                        container(which).width(Length::Fixed(200.0)),
                        text(file).size(TEXT_CAPTION).style(widgets::muted_text_style).width(Fill),
                        widgets::icon_button(Icon::X, t!(lang, "make-patch-remove-rom"), Message::RemoveRom(i), [4.0, 6.0]),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center),
                )
                .padding([4, 10])
                .into(),
            );
        }
        roms.push(
            container(widgets::labeled_icon_button(
                Icon::Plus,
                t!(lang, "make-patch-add-rom"),
                Message::AddRoms,
                STANDARD_PADDING,
                widgets::neutral,
            ))
            .padding([4, 10])
            .into(),
        );
        if self.keeps_base() {
            roms.push(note(t!(lang, "make-patch-keeps-changes")));
        }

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

        let mut details: Vec<Element<'a, Message>> = vec![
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
        ];
        if self.netplay == NetplayChoice::Group {
            details.push(widgets::option_row_noted(
                t!(lang, "make-patch-group"),
                t!(lang, "make-patch-group-hint"),
                true,
                field(&self.group, String::new(), Message::Group),
            ));
        }

        // Advanced: the rest of a sango.toml.
        let mut advanced: Vec<Element<'a, Message>> = vec![];
        let mut rules: Vec<Element<'a, Message>> = vec![note(t!(lang, "make-patch-editor-rules-hint"))];
        let mut card_types: Vec<Element<'a, Message>> = vec![note(t!(lang, "make-patch-card-types-hint"))];
        let mut card_rules: Vec<Element<'a, Message>> = vec![note(t!(lang, "make-patch-card-rules-hint"))];
        let mut readme: Vec<Element<'a, Message>> = vec![note(t!(lang, "make-patch-readme-hint"))];
        let mut changelog: Vec<Element<'a, Message>> = vec![note(t!(lang, "make-patch-changelog-hint"))];
        if self.advanced {
            if self.roms.is_empty() && !self.keeps_base() {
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
                advanced.push(widgets::option_row_noted(
                    t!(lang, "make-patch-versions"),
                    t!(lang, "make-patch-versions-hint"),
                    true,
                    boxes,
                ));
            }
            advanced.push(widgets::option_row(
                t!(lang, "make-patch-source"),
                field(&self.source, t!(lang, "make-patch-source-placeholder"), Message::Source),
            ));
            advanced.push(widgets::option_row_noted(
                t!(lang, "make-patch-incompatible"),
                t!(lang, "make-patch-incompatible-hint"),
                true,
                field(&self.incompatible_with, t!(lang, "make-patch-names-placeholder"), Message::IncompatibleWith),
            ));
            advanced.push(widgets::option_row_noted(
                t!(lang, "make-patch-only-with"),
                t!(lang, "make-patch-only-with-hint"),
                true,
                field(&self.only_with, t!(lang, "make-patch-names-placeholder"), Message::OnlyWith),
            ));
            rules.push(widgets::option_row(
                t!(lang, "make-patch-any-version-cards"),
                toggle(self.any_version_cards, Message::AnyVersionCards),
            ));
            rules.push(widgets::option_row(
                t!(lang, "make-patch-unobtainable-cards"),
                toggle(self.unobtainable_cards, Message::UnobtainableCards),
            ));
            for (i, form) in self.card_types.iter().enumerate() {
                let input = move |value: &'a str, placeholder: String, make: fn(String) -> CardTypeEdit| {
                    text_input(&placeholder, value)
                        .on_input(move |s| Message::CardTypeEdited(i, make(s)))
                        .padding(STANDARD_PADDING)
                        .width(Length::Fixed(FIELD))
                        .style(widgets::chunky_text_input)
                };
                let tick = move |checked: bool, make: fn(bool) -> CardTypeEdit| {
                    toggle(checked, move |b| Message::CardTypeEdited(i, make(b)))
                };
                let title = if form.name.trim().is_empty() {
                    t!(lang, "make-patch-card-type-n", n = (i + 1) as i64)
                } else {
                    form.name.trim().to_owned()
                };
                // Always there, empty while the color doesn't read: a
                // swatch that came and went would shift the field in the
                // widget tree and drop its focus mid-edit.
                let fill = form.rgb();
                let swatch = container(iced::widget::space::horizontal())
                    .width(Length::Fixed(24.0))
                    .height(Length::Fixed(24.0))
                    .style(move |_: &iced::Theme| container::Style {
                        background: fill.map(iced::Background::Color),
                        border: iced::Border { radius: 4.0.into(), width: 1.0, color: iced::Color::from_rgba8(255, 255, 255, 0.3) },
                        ..Default::default()
                    });
                let color = row![]
                    .push(swatch)
                    .push(input(&form.color, t!(lang, "make-patch-card-type-color-placeholder"), CardTypeEdit::Color))
                    .spacing(8)
                    .align_y(Alignment::Center);
                // Each type under its own name, a little apart.
                if i > 0 {
                    card_types.push(iced::widget::Space::new().height(Length::Fixed(10.0)).into());
                }
                let rows = column![]
                    .push(
                        row![
                            text(title).size(TEXT_BODY).style(widgets::primary_text_style).width(Fill),
                            widgets::icon_button(
                                Icon::X,
                                t!(lang, "make-patch-card-type-remove"),
                                Message::RemoveCardType(i),
                                [4.0, 6.0]
                            ),
                        ]
                        .spacing(12)
                        .padding([4, 10])
                        .align_y(Alignment::Center),
                    )
                    .push(widgets::option_row(
                        t!(lang, "make-patch-card-type-name"),
                        input(&form.name, String::new(), CardTypeEdit::Name),
                    ))
                    .push(widgets::option_row(t!(lang, "make-patch-card-type-color"), color))
                    .push(widgets::option_row(
                        t!(lang, "make-patch-card-type-strip"),
                        tick(form.strip, CardTypeEdit::Strip),
                    ))
                    .push(widgets::option_row(
                        t!(lang, "make-patch-card-type-limit"),
                        input(&form.limit, t!(lang, "make-patch-card-type-limit-placeholder"), CardTypeEdit::Limit),
                    ))
                    .push(widgets::option_row(
                        t!(lang, "make-patch-card-type-copies"),
                        tick(form.copies, CardTypeEdit::Copies),
                    ))
                    .push(widgets::option_row(
                        t!(lang, "make-patch-card-type-def-reg"),
                        tick(form.def_reg, CardTypeEdit::DefReg),
                    ))
                    .push(widgets::option_row(t!(lang, "make-patch-card-type-tag"), tick(form.tag, CardTypeEdit::Tag)))
                    .push(widgets::option_row(
                        t!(lang, "make-patch-brother-roulette"),
                        tick(form.brother_roulette, CardTypeEdit::BrotherRoulette),
                    ))
                    .push(widgets::option_row_noted(
                        t!(lang, "make-patch-card-type-color-order"),
                        t!(lang, "make-patch-card-type-color-order-hint"),
                        true,
                        {
                            let label = |o: Option<mods::ColorOrder>| color_order_label(lang, o);
                            let choices: Vec<_> = std::iter::once(None)
                                .chain(mods::ColorOrder::ALL.into_iter().map(Some))
                                .map(|o| widgets::Choice::new(o, label(o)))
                                .collect();
                            widgets::picker(
                                choices,
                                Some(widgets::Choice::new(form.color_order, label(form.color_order))),
                                move |c: widgets::Choice<Option<mods::ColorOrder>>| {
                                    Message::CardTypeEdited(i, CardTypeEdit::ColorOrder(c.value))
                                },
                            )
                            .width(Length::Fixed(FIELD))
                        },
                    ))
                    .push(widgets::option_row_noted(
                        t!(lang, "make-patch-card-type-byte"),
                        t!(lang, "make-patch-card-type-byte-hint"),
                        true,
                        input(&form.byte, "0".into(), CardTypeEdit::Byte),
                    ))
                    .push(widgets::option_row(
                        t!(lang, "make-patch-card-type-mask"),
                        input(&form.mask, t!(lang, "make-patch-card-type-mask-placeholder"), CardTypeEdit::Mask),
                    ))
                    .push(widgets::option_row(
                        t!(lang, "make-patch-card-type-values"),
                        input(&form.values, t!(lang, "make-patch-card-type-values-placeholder"), CardTypeEdit::Values),
                    ))
                    .spacing(2);
                card_types.push(rows.into());
            }
            card_types.push(
                container(widgets::labeled_icon_button(
                    Icon::Plus,
                    t!(lang, "make-patch-card-type-add"),
                    Message::AddCardType,
                    STANDARD_PADDING,
                    widgets::neutral,
                ))
                .padding([4, 10])
                .into(),
            );
            for (i, form) in self.card_rules.iter().enumerate() {
                if i > 0 {
                    card_rules.push(iced::widget::Space::new().height(Length::Fixed(10.0)).into());
                }
                let rows = column![]
                    .push(
                        row![
                            text(t!(lang, "make-patch-card-rule-n", n = (i + 1) as i64))
                                .size(TEXT_BODY)
                                .style(widgets::primary_text_style)
                                .width(Fill),
                            widgets::icon_button(
                                Icon::X,
                                t!(lang, "make-patch-card-rule-remove"),
                                Message::RemoveCardRule(i),
                                [4.0, 6.0]
                            ),
                        ]
                        .spacing(12)
                        .padding([4, 10])
                        .align_y(Alignment::Center),
                    )
                    .push(widgets::option_row_noted(
                        t!(lang, "make-patch-card-rule-ids"),
                        t!(lang, "make-patch-card-rule-ids-hint"),
                        true,
                        text_input(&t!(lang, "make-patch-card-rule-ids-placeholder"), &form.ids)
                            .on_input(move |s| Message::CardRuleEdited(i, CardRuleEdit::Ids(s)))
                            .padding(STANDARD_PADDING)
                            .width(Length::Fixed(FIELD))
                            .style(widgets::chunky_text_input),
                    ))
                    .push(widgets::option_row(
                        t!(lang, "make-patch-brother-roulette"),
                        toggle(form.brother_roulette, move |b| {
                            Message::CardRuleEdited(i, CardRuleEdit::BrotherRoulette(b))
                        }),
                    ))
                    .spacing(2);
                card_rules.push(rows.into());
            }
            card_rules.push(
                container(widgets::labeled_icon_button(
                    Icon::Plus,
                    t!(lang, "make-patch-card-rule-add"),
                    Message::AddCardRule,
                    STANDARD_PADDING,
                    widgets::neutral,
                ))
                .padding([4, 10])
                .into(),
            );
            rules.push(widgets::option_row_noted(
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
            rules.push(widgets::option_row(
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
            rules.push(widgets::option_row(
                    t!(lang, "make-patch-hidden-label"),
                    widgets::picker(
                        labels.map(|h| widgets::Choice::new(h, hidden_label(h))).to_vec(),
                        Some(widgets::Choice::new(self.hidden_label, hidden_label(self.hidden_label))),
                        |c: widgets::Choice<Option<HiddenLabel>>| Message::HiddenLabelPicked(c.value),
                    )
                    .width(Length::Fixed(FIELD)),
            ));
            readme.push(
                container(
                    text_editor(&self.readme)
                        .on_action(Message::Readme)
                        .height(Length::Fixed(180.0))
                        .padding(STANDARD_PADDING)
                        .size(TEXT_BODY)
                        .style(chunky_text_editor),
                )
                .padding([4, 10])
                .into(),
            );
            changelog.push(
                container(
                    text_editor(&self.changelog)
                        .on_action(Message::Changelog)
                        .height(Length::Fixed(120.0))
                        .padding(STANDARD_PADDING)
                        .size(TEXT_BODY)
                        .style(chunky_text_editor),
                )
                .padding([4, 10])
                .into(),
            );
        }

        // Save, and what came of it.
        let has_input = if self.roms.is_empty() { self.keeps_base() || !self.games.is_empty() } else { self.roms.iter().all(|(_, g)| g.is_some()) };
        let can_save = !self.working() && has_input;
        let mut result = column![].spacing(4);
        match &self.status {
            Status::Idle => {}
            Status::Working => {
                result = result.push(text(t!(lang, "make-patch-working")).size(TEXT_CAPTION).style(widgets::muted_text_style))
            }
            Status::Failed(_) | Status::BadNumber(_) => {
                let e = match &self.status {
                    Status::BadNumber(b) => {
                        let field = match b.field {
                            NumberField::Limit => t!(lang, "make-patch-card-type-limit"),
                            NumberField::Byte => t!(lang, "make-patch-card-type-byte"),
                            NumberField::Mask => t!(lang, "make-patch-card-type-mask"),
                            NumberField::Values => t!(lang, "make-patch-card-type-values"),
                            NumberField::Ids => t!(lang, "make-patch-card-rule-ids"),
                        };
                        let name = match b.field {
                            NumberField::Ids => t!(
                                lang,
                                "make-patch-card-rule-n",
                                n = b.card_type.parse::<i64>().unwrap_or_default()
                            ),
                            _ => b.card_type.clone(),
                        };
                        t!(
                            lang,
                            "make-patch-card-type-bad-number",
                            name = name,
                            field = field,
                            value = b.value.clone()
                        )
                    }
                    Status::Failed(e) => e.clone(),
                    _ => unreachable!(),
                };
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
                            STANDARD_PADDING,
                            widgets::neutral,
                        ),
                        widgets::labeled_icon_button(
                            Icon::FolderOpen,
                            t!(lang, "make-patch-reveal"),
                            Message::Reveal,
                            STANDARD_PADDING,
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
                STANDARD_PADDING,
                widgets::primary_button,
            ),
            // A one-line result sits level with the button.
            container(result).width(Fill).padding(iced::Padding { top: 7.0, ..iced::Padding::ZERO }),
        ]
        .spacing(12)
        .align_y(Alignment::Start);
        // Saving stays in reach below the form, as a bar of its own.
        let footer = container(save).padding(style::PANE_PADDING).width(Fill).style(widgets::pane);

        // As Spectator Settings: a tip, the top choice, then the groups.
        let tip = container(
            row![
                Icon::Info.widget().size(TEXT_BODY),
                text(t!(lang, "make-patch-details-hint")).size(TEXT_BODY),
            ]
            .spacing(8),
        )
        .padding(iced::Padding { top: 8.0, right: 10.0, bottom: 0.0, left: 10.0 })
        .width(Fill);
        let mut page = column![
            column![tip, start_from].spacing(16),
            group(t!(lang, "make-patch-roms"), roms),
            group(t!(lang, "make-patch-details"), details),
        ]
        .spacing(24);
        if self.advanced {
            page = page
                .push(group(t!(lang, "make-patch-advanced"), advanced))
                .push(group(t!(lang, "make-patch-editor-rules"), rules))
                .push(group(t!(lang, "make-patch-card-types"), card_types))
                .push(group(t!(lang, "make-patch-card-rules"), card_rules))
                .push(group(t!(lang, "make-patch-readme"), readme))
                .push(group(t!(lang, "make-patch-changelog"), changelog));
        }
        let form = container(
            scrollable(container(page).padding(style::PANE_PADDING).width(Fill))
                .id(iced::widget::Id::new(FORM_ID))
                .style(widgets::chunky_scrollable)
                .width(Fill)
                .height(Fill),
        )
        .width(Fill)
        .height(Fill)
        .clip(true)
        .style(widgets::pane);
        column![header, form, footer]
            .spacing(style::PANE_GAP)
            .padding(style::PANE_GAP)
            .width(Fill)
            .height(Fill)
            .into()
    }
}

/// The README box in the same chrome as the text fields.
fn chunky_text_editor(theme: &iced::Theme, status: text_editor::Status) -> text_editor::Style {
    use sweeten::widget::text_input::Status as S;
    let s = widgets::chunky_text_input(
        theme,
        match status {
            text_editor::Status::Active => S::Active,
            text_editor::Status::Hovered => S::Hovered,
            text_editor::Status::Focused { is_hovered } => S::Focused { is_hovered },
            text_editor::Status::Disabled => S::Disabled,
        },
    );
    text_editor::Style {
        background: s.background,
        border: s.border,
        placeholder: s.placeholder,
        value: s.value,
        selection: s.selection,
    }
}

/// A card type's place in the Color sort, as the picker names it.
fn color_order_label(lang: &LanguageIdentifier, order: Option<mods::ColorOrder>) -> String {
    use mods::ColorOrder as O;
    match order {
        None => t!(lang, "make-patch-color-order-default"),
        Some(O::BeforeWhite) => t!(lang, "make-patch-color-order-before-white"),
        Some(O::AfterWhite) => t!(lang, "make-patch-color-order-after-white"),
        Some(O::BeforeStandard) => t!(lang, "make-patch-color-order-before-standard"),
        Some(O::AfterStandard) => t!(lang, "make-patch-color-order-after-standard"),
        Some(O::BeforeMega) => t!(lang, "make-patch-color-order-before-mega"),
        Some(O::AfterMega) => t!(lang, "make-patch-color-order-after-mega"),
        Some(O::BeforeGiga) => t!(lang, "make-patch-color-order-before-giga"),
        Some(O::AfterGiga) => t!(lang, "make-patch-color-order-after-giga"),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_rule_reads_back_from_the_form() {
        let rule = mods::CardRule { ids: vec![mods::CardId(0x1a2), mods::CardId(0x01f)], brother_roulette: Some(false) };
        let mut form = CardRuleForm::from_rule(&rule);
        assert_eq!(form.ids, "0x1A2, 0x01F");
        assert_eq!(form.to_rule(0).unwrap(), rule);
        form.edit(CardRuleEdit::Ids("0x1A2 31".into()));
        assert_eq!(form.to_rule(0).unwrap(), rule);
        form.edit(CardRuleEdit::Ids("0x1A2, zz".into()));
        let bad = form.to_rule(1).unwrap_err();
        assert!(matches!(bad.field, NumberField::Ids));
        assert_eq!((bad.card_type.as_str(), bad.value.as_str()), ("2", "zz"));
    }

    #[test]
    fn a_card_type_reads_back_from_the_form() {
        let example_type = mods::CardType {
            name: "Example Type".into(),
            color: Some("#5a7ab0".into()),
            strip: true,
            folder_limit: Some(3),
            copies: true,
            def_reg: true,
            tag: true,
            color_order: Some(mods::ColorOrder::BeforeGiga),
            brother_roulette: false,
            when: mods::CardMatch { byte: 0, mask: 0xff, values: vec![0x01, 0x05, 0x09, 0x0d, 0x11, 0x15] },
        };
        let mut form = CardTypeForm::from_type(&example_type);
        assert_eq!((form.mask.as_str(), form.values.as_str()), ("", "0x01, 0x05, 0x09, 0x0D, 0x11, 0x15"));
        assert_eq!(form.to_type(0).unwrap(), example_type);

        // Typed loosely: no #, decimal and hex mixed, spaces for commas.
        for edit in [
            CardTypeEdit::Color("5A7AB0".into()),
            CardTypeEdit::Values("1 5 0x09,13, 0x11 21".into()),
            CardTypeEdit::Mask("0xFF".into()),
        ] {
            form.edit(edit);
        }
        let read = form.to_type(0).unwrap();
        assert_eq!((read.color.as_deref(), &read.when.values[..]), (Some("#5A7AB0"), &example_type.when.values[..]));
        assert!(form.rgb().is_some());

        // A number that doesn't read names the type and the field.
        form.edit(CardTypeEdit::Limit("three".into()));
        let bad = form.to_type(0).unwrap_err();
        assert_eq!((bad.card_type.as_str(), bad.value.as_str()), ("Example Type", "three"));
        assert!(matches!(bad.field, NumberField::Limit));
        form.edit(CardTypeEdit::Limit(String::new()));
        form.edit(CardTypeEdit::Name(String::new()));
        form.edit(CardTypeEdit::Byte("0x100".into()));
        let bad = form.to_type(1).unwrap_err();
        assert_eq!(bad.card_type, "2");
        assert!(matches!(bad.field, NumberField::Byte));
    }
}
