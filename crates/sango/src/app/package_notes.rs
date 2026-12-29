//! The popup a Mod (not a Patch) shows when it's picked on the Play tab: its
//! README, or what changed (its CHANGELOG.md) when a newer version than
//! the one last seen is picked. "Don't show again" silences both for
//! that package, by name.

use super::{App, Message};
use crate::config::PackageNotes;
use crate::i18n::t;
use crate::library::mods::ModKey;
use crate::ui::style::{self, STANDARD_PADDING, TEXT_BODY, TEXT_HEADING};
use crate::ui::{anim, widgets};
use iced::widget::{container, markdown, scrollable, text};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use sweeten::widget::{column, row};
use unic_langid::LanguageIdentifier;

/// The popup on screen.
pub struct Note {
    name: String,
    title: String,
    version: semver::Version,
    /// The CHANGELOG (else the README).
    changes: bool,
    items: Vec<markdown::Item>,
    shown: anim::Overlay,
}

#[derive(Debug, Clone)]
pub enum NoteMessage {
    DontShowAgain(bool),
    Close,
    Link(markdown::Uri),
}

/// What picking `version` of a package shows, given what's remembered of
/// it: the CHANGELOG for a newer version than the one last seen (when it
/// has one), else the README; nothing once silenced. `true` with the
/// CHANGELOG.
pub fn note_for(
    notes: Option<&PackageNotes>,
    version: &semver::Version,
    readme: Option<&str>,
    changelog: Option<&str>,
) -> Option<(bool, String)> {
    let filled = |s: Option<&str>| s.filter(|s| !s.trim().is_empty()).map(str::to_owned);
    if notes.is_some_and(|n| n.silenced) {
        return None;
    }
    let newer = notes.and_then(|n| n.seen.as_ref()).is_some_and(|seen| version > seen);
    newer
        .then(|| filled(changelog).map(|c| (true, c)))
        .flatten()
        .or_else(|| filled(readme).map(|r| (false, r)))
}

impl App {
    /// After a Mods & Patches pick: the first Mod new to the stack shows
    /// its note, if it has one to show (Patches show none). Every new
    /// Mod is marked seen at its version.
    pub(super) fn offer_package_notes(&mut self, before: &[ModKey]) {
        let added: Vec<ModKey> = self.loadout.mods().iter().filter(|k| !before.contains(k)).cloned().collect();
        let mut changed = false;
        for (name, version) in added {
            let Some(package) = crate::library::mods::find(&name, &version) else {
                continue;
            };
            if !matches!(package.manifest.kind, crate::library::mods::Kind::Mod) {
                continue;
            }
            let remembered = self.config.package_notes.get(&name);
            // A closed one may still be fading out: it gives way.
            if self.package_note.as_ref().is_none_or(|n| !n.shown.shown()) {
                if let Some((changes, body)) =
                    note_for(remembered, &version, package.readme.as_deref(), package.changelog.as_deref())
                {
                    let mut shown = anim::Overlay::linear(false);
                    shown.open();
                    shown.sync(iced::time::Instant::now());
                    self.package_note = Some(Note {
                        name: name.clone(),
                        title: package.manifest.title.clone(),
                        version: version.clone(),
                        changes,
                        items: markdown::parse(&crate::ui::markdown_with_line_breaks(&body)).collect(),
                        shown,
                    });
                }
            }
            let entry = self.config.package_notes.entry(name).or_default();
            if entry.seen.as_ref().is_none_or(|seen| &version > seen) {
                entry.seen = Some(version);
                changed = true;
            }
        }
        if changed {
            self.persist_config();
        }
    }

    /// The Debug tab's preview: the picked Mod's popup, as an update
    /// (its CHANGELOG, else its README) or as a first pick (its README),
    /// whatever was seen or silenced, without marking anything seen.
    pub(super) fn debug_package_note(&mut self, changes: bool) {
        let Some(((name, version), package)) = self.picked_mod() else {
            return;
        };
        let filled = |s: Option<&str>| s.filter(|s| !s.trim().is_empty()).map(str::to_owned);
        let changelog = if changes { filled(package.changelog.as_deref()) } else { None };
        let Some((changes, body)) = changelog
            .map(|c| (true, c))
            .or_else(|| filled(package.readme.as_deref()).map(|r| (false, r)))
        else {
            return;
        };
        let mut shown = anim::Overlay::linear(false);
        shown.open();
        shown.sync(iced::time::Instant::now());
        self.package_note = Some(Note {
            name,
            title: package.manifest.title.clone(),
            version,
            changes,
            items: markdown::parse(&crate::ui::markdown_with_line_breaks(&body)).collect(),
            shown,
        });
    }

    /// The Mod in the Play tab's stack, if one is picked.
    pub(super) fn picked_mod(&self) -> Option<(ModKey, std::sync::Arc<crate::library::mods::Package>)> {
        self.loadout.mods().iter().find_map(|(name, version)| {
            let package = crate::library::mods::find(name, version)?;
            matches!(package.manifest.kind, crate::library::mods::Kind::Mod)
                .then(|| ((name.clone(), version.clone()), package))
        })
    }

    pub(super) fn update_package_note(&mut self, msg: NoteMessage) -> iced::Task<Message> {
        match msg {
            NoteMessage::DontShowAgain(on) => {
                if let Some(note) = &self.package_note {
                    self.config.package_notes.entry(note.name.clone()).or_default().silenced = on;
                    self.persist_config();
                }
                iced::Task::none()
            }
            NoteMessage::Close => {
                if let Some(note) = &mut self.package_note {
                    note.shown.close();
                    note.shown.sync(iced::time::Instant::now());
                }
                iced::Task::none()
            }
            NoteMessage::Link(uri) => super::desktop::open_path(uri.to_string()),
        }
    }

    /// The popup over the Play tab, while it's up (or fading out).
    pub(super) fn package_note_layer<'a>(&'a self, lang: &'a LanguageIdentifier) -> Option<Element<'a, Message>> {
        let note = self.package_note.as_ref()?;
        let now = iced::time::Instant::now();
        if !note.shown.visible(now) {
            return None;
        }
        // A linear timeline shaped here: the opening eases out (fast,
        // then settles); the close drops at an even speed in the first
        // 100 ms of the 160 and is gone after it, with no slow-down.
        let linear = note.shown.progress(now);
        let progress = if note.shown.shown() {
            1.0 - (1.0 - linear).powi(3)
        } else {
            1.0 - (1.0 - linear) * 1.6
        };
        if !note.shown.shown() && progress <= 0.0 {
            return None;
        }
        let msg = |m: NoteMessage| Message::PackageNote(m);
        let heading = if note.changes {
            t!(lang, "package-note-changes", title = note.title.clone(), version = note.version.to_string())
        } else {
            note.title.clone()
        };
        let icon = if note.changes { Icon::RefreshCw } else { Icon::BookOpen };
        let header = row![
            icon.widget().size(TEXT_HEADING),
            text(heading).size(TEXT_HEADING).width(Fill),
            widgets::icon_button_styled(
                Icon::X,
                t!(lang, "playback-close"),
                Some(msg(NoteMessage::Close)),
                [4.0, 8.0],
                widgets::window_close,
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .padding(iced::Padding { top: 8.0, right: 8.0, bottom: 0.0, left: 14.0 });
        let theme = crate::ui::theme::theme_for(&self.config);
        let style = crate::ui::theme::markdown_style(&theme);
        let body = markdown::view(&note.items, markdown::Settings::with_text_size(TEXT_BODY, style))
            .map(move |uri| msg(NoteMessage::Link(uri)));
        let pane = container(
            scrollable(sango_ui::widgets::scroll_snap(container(body).padding(style::PANE_PADDING).width(Fill)))
                .style(widgets::chunky_scrollable)
                .width(Fill)
                .height(Fill),
        )
        .width(Fill)
        .height(Fill)
        .clip(true)
        .style(widgets::pane);
        let silenced = self.config.package_notes.get(&note.name).is_some_and(|n| n.silenced);
        let footer = row![
            iced::widget::checkbox(silenced)
                .label(t!(lang, "package-note-dont-show"))
                .on_toggle(move |on| msg(NoteMessage::DontShowAgain(on)))
                .size(TEXT_BODY)
                .text_size(TEXT_BODY)
                .style(widgets::chunky_checkbox),
            iced::widget::space::horizontal(),
            widgets::labeled_icon_button(
                Icon::Check,
                t!(lang, "package-note-ok"),
                msg(NoteMessage::Close),
                STANDARD_PADDING,
                widgets::primary_button,
            ),
        ]
        .align_y(Alignment::Center);
        let panel = container(
            column![
                header,
                container(column![pane, footer].spacing(style::PANE_GAP))
                    .padding(style::PANE_GAP)
                    .width(Fill)
                    .height(Fill),
            ]
            .width(Fill)
            .height(Fill),
        )
        .width(Length::Fixed(760.0))
        .height(Length::Fixed(560.0))
        .style(widgets::panel);
        Some(widgets::modal_layer(
            // The save editor's reload entrance (rises 20 px, no zoom).
            anim::slide_in(panel, progress, iced::Vector::new(0.0, 20.0)),
            0.45 * progress,
            Message::NoOp,
            note.shown.shown().then_some(msg(NoteMessage::Close)),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_readme_on_every_pick_changes_for_a_newer_version_until_silenced() {
        let v = |s: &str| semver::Version::parse(s).unwrap();
        let (readme, changes) = (Some("# Hi"), Some("- New"));
        assert_eq!(note_for(None, &v("1.0.0"), readme, changes), Some((false, "# Hi".into())));
        assert_eq!(note_for(None, &v("1.0.0"), None, changes), None, "no README, nothing");
        let seen = PackageNotes { seen: Some(v("1.0.0")), silenced: false };
        assert_eq!(note_for(Some(&seen), &v("1.0.0"), readme, changes), Some((false, "# Hi".into())), "seen, still shown");
        assert_eq!(note_for(Some(&seen), &v("1.1.0"), readme, changes), Some((true, "- New".into())));
        assert_eq!(note_for(Some(&seen), &v("0.9.0"), readme, changes), Some((false, "# Hi".into())), "an older one");
        assert_eq!(note_for(Some(&seen), &v("1.1.0"), readme, Some("  ")), Some((false, "# Hi".into())), "an empty CHANGELOG");
        let silenced = PackageNotes { silenced: true, ..seen };
        assert_eq!(note_for(Some(&silenced), &v("2.0.0"), readme, changes), None);
    }
}
