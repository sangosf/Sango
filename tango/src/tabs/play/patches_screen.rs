//! The Patches Selection screen: opened from the Play tab's patch slot,
//! it takes the save view's place. On the left, every Sango Patch for
//! the picked version, each with Add; on the right, the picked Patches
//! in priority order (the top one wins where two change the same thing),
//! each with its version picker and a remove button, dragged to reorder.
//!
//! Every change goes out as the whole new stack
//! ([`Message::SangoPatchPicked`]), which the App builds before taking,
//! so a clash shows here and leaves the stack as it was.

use super::loadout_strip::{Message, STRIP_PADDING};
use crate::i18n::t;
use crate::library::mods::{self, Kind, ModKey, Netplay, Package};
use crate::ui::style::{self, TEXT_BODY, TEXT_CAPTION, TEXT_TITLE};
use crate::ui::widgets;
use iced::widget::{button, container, scrollable, text};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use std::sync::Arc;
use sweeten::widget::{column, row};
use tango_library::loadout::Selection;
use unic_langid::LanguageIdentifier;

fn is_patch(key: &ModKey) -> bool {
    mods::find(&key.0, &key.1).is_some_and(|p| p.manifest.kind == Kind::Patch)
}

/// The Mod (if any) and the picked Patches, in order.
fn split(loadout: &Selection) -> (Vec<ModKey>, Vec<ModKey>) {
    loadout.mods().iter().cloned().partition(|k| !is_patch(k))
}

fn stack(the_mod: &[ModKey], patches: Vec<ModKey>) -> Vec<ModKey> {
    the_mod.iter().cloned().chain(patches).collect()
}

/// Every version of `name` this version can use, newest first.
fn versions(loadout: &Selection, name: &str) -> Vec<semver::Version> {
    let Some(game) = loadout.game() else { return Vec::new() };
    let mut vs: Vec<semver::Version> = mods::available_for(game)
        .iter()
        .filter(|p| p.manifest.name == name)
        .map(|p| p.manifest.version.clone())
        .collect();
    vs.sort_by(|a, b| b.cmp(a));
    vs
}

fn netplay_label(lang: &LanguageIdentifier, p: &Package) -> String {
    match &p.manifest.netplay {
        Netplay::Isolated => t!(lang, "patches-netplay-isolated"),
        Netplay::Vanilla => t!(lang, "patches-netplay-vanilla"),
        Netplay::Group(group) => t!(lang, "patches-netplay-group", group = group.clone()),
    }
}

/// The patch slot's button on the Play tab.
pub fn button_in_strip<'a>(loadout: &Selection, lang: &LanguageIdentifier, open: bool) -> Element<'a, Message> {
    let count = loadout.mods().iter().filter(|k| is_patch(k)).count() + loadout.patch_name().iter().count();
    let mut label = t!(lang, "play-patches-selection");
    if count > 0 {
        label = format!("{label} ({count})");
    }
    button(
        row![
            Icon::ListOrdered.widget().size(TEXT_BODY),
            text(label).width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(STRIP_PADDING)
    .width(Length::Fill)
    .style(if open { widgets::primary_button } else { widgets::neutral })
    .on_press_maybe(loadout.game().is_some().then_some(Message::PatchesScreenToggled))
    .into()
}

pub fn view<'a>(loadout: &'a Selection, lang: &'a LanguageIdentifier, error: Option<String>) -> Element<'a, Message> {
    let (the_mod, picked) = split(loadout);
    let Some(game) = loadout.game() else {
        return column![].into();
    };

    // Header: title, what the order means, Done.
    let header = row![
        column![
            text(t!(lang, "patches-selection-title")).size(TEXT_TITLE),
            text(t!(lang, "patches-selection-order-hint"))
                .size(TEXT_CAPTION)
                .style(widgets::muted_text_style),
        ]
        .spacing(2)
        .width(Fill),
        widgets::icon_button(
            Icon::Check,
            t!(lang, "patches-selection-done"),
            Message::PatchesScreenToggled,
            style::STANDARD_PADDING,
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    // Left: everything that can be added, one row per patch.
    let mut seen = std::collections::HashSet::new();
    let mut available: Vec<Arc<Package>> = mods::available_for(game)
        .into_iter()
        .filter(|p| p.manifest.kind == Kind::Patch)
        .filter(|p| seen.insert(p.manifest.name.clone()))
        .collect();
    available.sort_by(|a, b| a.manifest.title.cmp(&b.manifest.title));
    let mut left = column![text(t!(lang, "patches-selection-available")).size(TEXT_BODY)].spacing(6);
    if available.is_empty() {
        left = left.push(
            text(t!(lang, "patches-selection-none-available"))
                .size(TEXT_CAPTION)
                .style(widgets::muted_text_style),
        );
    }
    for p in available {
        let name = p.manifest.name.clone();
        let added = picked.iter().any(|k| k.0 == name);
        let add = versions(loadout, &name).into_iter().next().filter(|_| !added).map(|newest| {
            // Added at the bottom: the lowest priority, until dragged up.
            let mut next = picked.clone();
            next.push((name.clone(), newest));
            Message::SangoPatchPicked(stack(&the_mod, next))
        });
        let mut info = column![text(p.manifest.title.clone()).size(TEXT_BODY)].spacing(2);
        if !p.manifest.description.is_empty() {
            info = info.push(
                text(p.manifest.description.clone())
                    .size(TEXT_CAPTION)
                    .style(widgets::muted_text_style),
            );
        }
        left = left.push(
            container(
                row![
                    info.width(Fill),
                    widgets::icon_button_maybe(
                        if added { Icon::Check } else { Icon::Plus },
                        if added {
                            t!(lang, "patches-selection-added")
                        } else {
                            t!(lang, "patches-selection-add")
                        },
                        add,
                        style::STANDARD_PADDING,
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding(style::ROW_PADDING)
            .width(Fill)
            .style(widgets::panel),
        );
    }

    // Right: the picked Patches, top first, dragged to reorder.
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    for (index, (name, version)) in picked.iter().enumerate() {
        let package = mods::find(name, version);
        let title = package.as_ref().map_or_else(|| name.clone(), |p| p.manifest.title.clone());
        let note = package.as_ref().map(|p| netplay_label(lang, p)).unwrap_or_default();
        let choices = versions(loadout, name);
        let version_picker = {
            let picked = picked.clone();
            let the_mod = the_mod.clone();
            let name = name.clone();
            widgets::picker(choices, Some(version.clone()), move |v: semver::Version| {
                let mut next = picked.clone();
                next[index] = (name.clone(), v);
                Message::SangoPatchPicked(stack(&the_mod, next))
            })
            .width(Length::Fixed(110.0))
        };
        let remove = {
            let mut next = picked.clone();
            next.remove(index);
            Message::SangoPatchPicked(stack(&the_mod, next))
        };
        rows.push(
            container(
                row![
                    Icon::GripVertical
                        .widget()
                        .size(TEXT_BODY)
                        .style(widgets::muted_text_style),
                    text(format!("{}", index + 1))
                        .size(TEXT_CAPTION)
                        .style(widgets::muted_text_style),
                    column![
                        text(title).size(TEXT_BODY),
                        text(note).size(TEXT_CAPTION).style(widgets::muted_text_style),
                    ]
                    .spacing(2)
                    .width(Fill),
                    version_picker,
                    widgets::icon_button(
                        Icon::X,
                        t!(lang, "patches-selection-remove"),
                        remove,
                        style::STANDARD_PADDING,
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding(style::ROW_PADDING)
            .width(Fill)
            .style(widgets::panel)
            .into(),
        );
    }
    let mut right = column![text(t!(lang, "patches-selection-selected")).size(TEXT_BODY)].spacing(6);
    if let Some(name) = loadout.patch_name() {
        // A Tango patch from an old config: shown so it can be removed.
        right = right.push(
            row![
                text(name.to_owned()).size(TEXT_BODY).width(Fill),
                widgets::icon_button(
                    Icon::X,
                    t!(lang, "patches-selection-remove"),
                    Message::PatchSelected(String::new()),
                    style::STANDARD_PADDING,
                ),
            ]
            .align_y(Alignment::Center),
        );
    }
    if rows.is_empty() && loadout.patch_name().is_none() {
        right = right.push(
            text(t!(lang, "patches-selection-none-selected"))
                .size(TEXT_CAPTION)
                .style(widgets::muted_text_style),
        );
    } else {
        let order = picked.clone();
        let the_mod = the_mod.clone();
        let list = sweeten::widget::Column::from_vec(rows)
            .width(Fill)
            .spacing(6)
            .on_drag(move |ev| match ev {
                sweeten::widget::drag::DragEvent::Dropped { index, target_index } if index != target_index => {
                    let mut next = order.clone();
                    let moved = next.remove(index);
                    next.insert(target_index.min(next.len()), moved);
                    Message::SangoPatchPicked(stack(&the_mod, next))
                }
                _ => Message::Nothing,
            });
        right = right.push(list);
    }

    let mut body = column![header].spacing(12);
    if let Some(error) = error.or_else(|| mods::problem(game, loadout.mods())) {
        body = body.push(
            row![
                Icon::AlertTriangle
                    .widget()
                    .size(TEXT_CAPTION)
                    .style(widgets::danger_text_style),
                text(error).size(TEXT_CAPTION).style(widgets::danger_text_style),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    let panes = row![
        container(scrollable(left.padding(iced::Padding::ZERO.right(12.0))).style(widgets::chunky_scrollable))
            .width(Length::FillPortion(1))
            .height(Fill),
        container(scrollable(right.padding(iced::Padding::ZERO.right(12.0))).style(widgets::chunky_scrollable))
            .width(Length::FillPortion(1))
            .height(Fill),
    ]
    .spacing(style::PANE_GAP);
    container(body.push(panes))
        .padding(style::PANE_PADDING)
        .width(Fill)
        .height(Fill)
        .style(widgets::pane)
        .into()
}
