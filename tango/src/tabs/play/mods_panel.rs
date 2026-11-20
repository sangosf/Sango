//! The Mods & Patches control on the Play tab: a button in the game row
//! that names the current stack, and the panel it opens under the row,
//! where the player picks one Mod and ticks Patches.
//!
//! Whether a stack can be built (clashes, a missing source ROM) is
//! checked by the App when a pick comes in ([`crate::library::mods::check`]);
//! a refused pick leaves the stack as it was and its reason shows here.

use super::loadout_strip::{Message, STRIP_PADDING};
use crate::i18n::t;
use crate::library::mods::{self, Kind, ModKey, Netplay, Package};
use crate::ui::style::{TEXT_BODY, TEXT_CAPTION};
use crate::ui::widgets;
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Length};
use lucide_icons::Icon;
use tango_library::loadout::Selection;
use unic_langid::LanguageIdentifier;

fn key_of(p: &Package) -> ModKey {
    (p.manifest.name.clone(), p.manifest.version.clone())
}

fn title_of(key: &ModKey) -> String {
    mods::find(&key.0, &key.1)
        .map(|p| p.manifest.title.clone())
        .unwrap_or_else(|| key.0.clone())
}

/// What the button says: the stack's titles, Mod first.
pub fn summary(loadout: &Selection, lang: &LanguageIdentifier) -> String {
    let mut titles: Vec<(Kind, String)> = loadout
        .mods()
        .iter()
        .map(|k| {
            let kind = mods::find(&k.0, &k.1).map_or(Kind::Patch, |p| p.manifest.kind);
            (kind, title_of(k))
        })
        .collect();
    titles.sort();
    match titles.as_slice() {
        [] => t!(lang, "play-mods-none"),
        [(_, one)] => one.clone(),
        [(_, first), rest @ ..] => t!(
            lang,
            "play-mods-summary-many",
            first = first.clone(),
            more = rest.len() as i64
        ),
    }
}

/// The game-row button that opens and closes the panel.
pub fn toggle<'a>(loadout: &Selection, lang: &LanguageIdentifier, open: bool) -> Element<'a, Message> {
    let chevron = if open { Icon::ChevronUp } else { Icon::ChevronDown };
    let enabled = loadout.game().is_some();
    let label = row![
        Icon::Puzzle.widget().size(TEXT_BODY),
        text(summary(loadout, lang)).size(TEXT_BODY).width(Length::Fill),
        chevron.widget().size(TEXT_BODY),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    button(label)
        .padding(STRIP_PADDING)
        .width(Length::Fill)
        .style(widgets::neutral)
        .on_press_maybe(enabled.then_some(Message::ModsPanelToggled))
        .into()
}

/// The stack with `key` switched on or off. Picking a Mod replaces the
/// one already picked: there's only ever one.
fn toggled(current: &[ModKey], package: &Package, on: bool) -> Vec<ModKey> {
    let key = key_of(package);
    let mut next: Vec<ModKey> = current
        .iter()
        .filter(|k| **k != key)
        .filter(|k| {
            // A new Mod pushes out the old one.
            !(on && package.manifest.kind == Kind::Mod
                && mods::find(&k.0, &k.1).is_some_and(|p| p.manifest.kind == Kind::Mod))
        })
        .cloned()
        .collect();
    if on {
        next.push(key);
    }
    next
}

fn netplay_note<'a>(lang: &LanguageIdentifier, package: &Package) -> Element<'a, Message> {
    let note = match package.manifest.netplay {
        Netplay::Shared => t!(lang, "play-mods-shared"),
        Netplay::Local => t!(lang, "play-mods-local"),
    };
    text(note).size(TEXT_CAPTION).style(widgets::muted_text_style).into()
}

fn entry<'a>(
    lang: &LanguageIdentifier,
    package: &'static Package,
    picked: bool,
    current: &[ModKey],
) -> Element<'a, Message> {
    let current = current.to_vec();
    let check = iced::widget::checkbox(picked)
        .label(package.manifest.title.clone())
        .text_size(TEXT_BODY)
        .style(widgets::chunky_checkbox)
        .on_toggle(move |on| Message::ModsChanged(toggled(&current, package, on)));
    let mut col = column![check].spacing(2);
    let indent = |e: Element<'a, Message>| container(e).padding(iced::Padding::ZERO.left(28.0));
    if !package.manifest.description.is_empty() {
        col = col.push(indent(
            text(package.manifest.description.clone())
                .size(TEXT_CAPTION)
                .style(widgets::muted_text_style)
                .into(),
        ));
    }
    col = col.push(indent(netplay_note(lang, package)));
    col.into()
}

/// The panel under the game row, while it's open.
pub fn panel<'a>(loadout: &Selection, lang: &LanguageIdentifier, error: Option<&str>) -> Element<'a, Message> {
    let Some(game) = loadout.game() else {
        return column![].into();
    };
    let available = mods::available_for(game);
    let picked = |p: &Package| loadout.mods().contains(&key_of(p));
    let heading = |s: String| text(s).size(TEXT_BODY).style(widgets::primary_text_style);
    let mut col = column![].spacing(10);

    if available.is_empty() {
        col = col.push(text(t!(lang, "play-mods-nothing")).size(TEXT_CAPTION).style(widgets::muted_text_style));
    } else {
        let mod_list: Vec<_> = available.iter().filter(|p| p.manifest.kind == Kind::Mod).collect();
        let patch_list: Vec<_> = available.iter().filter(|p| p.manifest.kind == Kind::Patch).collect();

        let mut mods_col = column![heading(t!(lang, "play-mods-heading-mod"))].spacing(6);
        if mod_list.is_empty() {
            mods_col = mods_col.push(
                text(t!(lang, "play-mods-no-mods-yet"))
                    .size(TEXT_CAPTION)
                    .style(widgets::muted_text_style),
            );
        } else {
            for p in mod_list {
                mods_col = mods_col.push(entry(lang, p, picked(p), loadout.mods()));
            }
        }
        col = col.push(mods_col);

        if !patch_list.is_empty() {
            let mut patches_col = column![heading(t!(lang, "play-mods-heading-patches"))].spacing(6);
            for p in patch_list {
                patches_col = patches_col.push(entry(lang, p, picked(p), loadout.mods()));
            }
            col = col.push(patches_col);
        }
    }

    // A refused pick, or a stack that no longer builds (say, the ROM a
    // Patch reads from was removed).
    let problem = error
        .map(str::to_owned)
        .or_else(|| mods::problem(game, loadout.mods()));
    if let Some(problem) = problem {
        col = col.push(
            row![
                Icon::AlertTriangle
                    .widget()
                    .size(TEXT_CAPTION)
                    .style(widgets::danger_text_style),
                text(problem).size(TEXT_CAPTION).style(widgets::danger_text_style),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }

    container(col)
        .padding([10.0, 14.0])
        .width(Length::Fill)
        .style(widgets::panel)
        .into()
}
