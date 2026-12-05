//! "Make a Patch": a package from the player's own ROM edits, without
//! leaving Sango. Pick the edited ROMs (Sango compares each with the
//! clean one already imported), fill in what the package is, and it's
//! diffed, checked, packed and added to the mod list
//! ([`crate::library::mod_maker`]). Saving again with the same name and
//! version replaces it, so edit, save, test, repeat.

use crate::i18n::t;
use crate::library::game;
use crate::library::mod_maker::{self, Made, Request};
use crate::library::mods::{Kind, Netplay};
use crate::library::rom::GameRef;
use crate::ui::style::{self, STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION, TEXT_TITLE};
use crate::ui::widgets;
use iced::widget::{container, scrollable, text};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use std::path::PathBuf;
use sweeten::widget::{column, row, text_input};
use unic_langid::LanguageIdentifier;

/// Width of the text fields.
const FIELD: f32 = 420.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetplayChoice {
    Isolated,
    Vanilla,
}

#[derive(Debug, Clone)]
pub enum Message {
    Close,
    AddRoms,
    /// The picked files, each with the game its header names (none when
    /// it isn't a supported version).
    RomsPicked(Vec<(PathBuf, Option<GameRef>)>),
    RemoveRom(usize),
    Title(String),
    Name(String),
    Version(String),
    Description(String),
    Authors(String),
    KindChanged(Kind),
    NetplayChanged(NetplayChoice),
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
    title: String,
    name: String,
    /// The player typed a name: the title no longer suggests one.
    name_edited: bool,
    version: String,
    description: String,
    authors: String,
    kind: Kind,
    netplay: NetplayChoice,
    status: Status,
}

impl Default for State {
    fn default() -> Self {
        State {
            roms: Vec::new(),
            title: String::new(),
            name: mod_maker::suggest_name("", &[]),
            name_edited: false,
            version: "1.0.0".into(),
            description: String::new(),
            authors: String::new(),
            kind: Kind::Patch,
            netplay: NetplayChoice::Isolated,
            status: Status::Idle,
        }
    }
}

impl State {
    fn games(&self) -> Vec<GameRef> {
        self.roms.iter().filter_map(|(_, g)| *g).collect()
    }

    fn suggest(&mut self) {
        if !self.name_edited {
            self.name = mod_maker::suggest_name(&self.title, &self.games());
        }
    }

    fn working(&self) -> bool {
        matches!(self.status, Status::Working)
    }

    pub fn update(&mut self, msg: Message) -> Option<Effect> {
        // Any edit after a result makes it old news.
        let editing = !matches!(
            msg,
            Message::Saved(_) | Message::ShowInList | Message::Reveal | Message::Close | Message::Save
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
            Message::Save => {
                if self.working() {
                    return None;
                }
                self.status = Status::Working;
                return Some(Effect::Make(Request {
                    roms: self.roms.iter().map(|(p, _)| p.clone()).collect(),
                    name: self.name.trim().to_owned(),
                    version: self.version.clone(),
                    kind: self.kind,
                    title: self.title.clone(),
                    description: self.description.clone(),
                    authors: self
                        .authors
                        .split(',')
                        .map(|a| a.trim().to_owned())
                        .filter(|a| !a.is_empty())
                        .collect(),
                    netplay: match self.netplay {
                        NetplayChoice::Isolated => Netplay::Isolated,
                        NetplayChoice::Vanilla => Netplay::Vanilla,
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

        let field = |value: &'a str, placeholder: String, on: fn(String) -> Message| {
            text_input(&placeholder, value)
                .on_input(on)
                .padding(STANDARD_PADDING)
                .width(Length::Fixed(FIELD))
                .style(widgets::chunky_text_input)
        };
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
        };
        let netplay = widgets::picker(
            [NetplayChoice::Isolated, NetplayChoice::Vanilla]
                .map(|n| widgets::Choice::new(n, netplay_label(n)))
                .to_vec(),
            Some(widgets::Choice::new(self.netplay, netplay_label(self.netplay))),
            |c: widgets::Choice<NetplayChoice>| Message::NetplayChanged(c.value),
        )
        .width(Length::Fixed(FIELD));

        let details = column![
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

        // Save, and what came of it.
        let can_save = !self.working() && !self.roms.is_empty() && self.roms.iter().all(|(_, g)| g.is_some());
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
                Icon::Hammer,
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
            section(t!(lang, "make-patch-roms"), t!(lang, "make-patch-roms-hint")),
            roms,
            section(t!(lang, "make-patch-details"), t!(lang, "make-patch-details-hint")),
            details,
            save,
        ]
        .spacing(10)
        .padding([12, 0]);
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
