//! The Patches Selection screen: opened from the Play tab's patch slot,
//! it takes the save view's place, laid out like the save editor's
//! Folder editor. On the left, the picked Patches in priority order (the
//! top one wins where two change the same thing), one zebra row each
//! with a grip, its version picker and a ✕, dragged to reorder; on the
//! right, the version's Patches as a library, a click adding one.
//!
//! Every change goes out as the whole new stack
//! ([`Message::SangoPatchPicked`]), which the App builds before taking,
//! so a clash shows here and leaves the stack as it was.

use super::loadout_strip::{Message, STRIP_PADDING};
use crate::i18n::t;
use crate::library::mods::{self, Kind, ModKey, Netplay, Package};
use crate::ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use crate::ui::widgets;
use iced::widget::{button, container, scrollable, stack, text, Space};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use std::sync::Arc;
use sweeten::widget::{column, row};
use sango_library::loadout::Selection;
use unic_langid::LanguageIdentifier;

/// The save editor's pane header padding.
const HEADER_PADDING: [f32; 2] = [8.0, 12.0];
/// The save editor's row content padding.
const ROW_INNER_PADDING: [f32; 2] = [3.0, 12.0];

fn is_patch(key: &ModKey) -> bool {
    mods::find(&key.0, &key.1).is_some_and(|p| p.manifest.kind == Kind::Patch)
}

/// The Mod (if any) and the picked Patches, in order.
fn split(loadout: &Selection) -> (Vec<ModKey>, Vec<ModKey>) {
    loadout.mods().iter().cloned().partition(|k| !is_patch(k))
}

fn stack_of(the_mod: &[ModKey], patches: Vec<ModKey>) -> Vec<ModKey> {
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

/// The save editor's zebra rows: every other row a faint text-tinted
/// wash, flat and flush with the pane.
fn zebra_row(idx: usize) -> impl Fn(&iced::Theme) -> container::Style {
    move |theme: &iced::Theme| {
        let dark = theme.extended_palette().is_dark;
        let text = theme.palette().text;
        container::Style {
            background: (idx % 2 == 1).then_some(iced::Background::Color(iced::Color {
                a: if dark { 0.05 } else { 0.04 },
                ..text
            })),
            text_color: Some(text),
            ..Default::default()
        }
    }
}

/// The folder's reorder look: no tint on the rows that move aside, the
/// dragged row at its own size over a plain panel.
fn reorder_drag_style(theme: &iced::Theme) -> sweeten::widget::column::Style {
    let ep = theme.extended_palette();
    let mut ghost = ep.background.weak.color;
    ghost.a = 0.92;
    sweeten::widget::column::Style {
        scale: 1.0,
        moved_item_overlay: iced::Color::TRANSPARENT,
        ghost_border: iced::Border {
            width: 1.0,
            color: ep.background.strong.color,
            radius: 4.0.into(),
        },
        ghost_background: iced::Background::Color(ghost),
    }
}

/// A pane: header strip over a scrollable body, on the pane plate. The
/// body follows a row being dragged, as the save editor's panes do: it
/// scrolls near the edges, and a cursor that leaves the pane keeps the
/// drag going instead of dropping the row back.
fn pane<'a>(header: Element<'a, Message>, body: Element<'a, Message>) -> Element<'a, Message> {
    container(column![
        container(header).width(Fill).padding(HEADER_PADDING),
        sango_ui::drag_scroll::drag_scrolling(
            scrollable(sango_ui::widgets::scroll_snap(body))
                .style(widgets::chunky_scrollable)
                .width(Fill)
                .height(Fill)
        ),
    ])
    .width(Fill)
    .height(Fill)
    .style(widgets::pane)
    .round_clip()
    .into()
}

/// The strip button's open style: the pickers' opened look — their
/// plate gradient and the 2 px primary border a strip picker shows
/// while its menu is out — so the open screen reads as one of the
/// strip's own controls in its open state.
fn selected_picker_open(
    theme: &iced::Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    if matches!(status, iced::widget::button::Status::Disabled) {
        return widgets::neutral(theme, status);
    }
    let p = theme.extended_palette();
    let bg = theme.palette().background;
    let (top, bottom) = if p.is_dark {
        (
            widgets::mix(bg, widgets::plate_lift(theme), 0.11),
            widgets::mix(bg, widgets::plate_lift(theme), 0.18),
        )
    } else {
        (
            iced::Color::WHITE,
            widgets::mix(bg, iced::Color::WHITE, 0.55),
        )
    };
    iced::widget::button::Style {
        background: Some(iced::Background::Gradient(iced::Gradient::Linear(
            iced::gradient::Linear::new(0.0)
                .add_stop(0.0, top)
                .add_stop(1.0, bottom),
        ))),
        text_color: theme.palette().text,
        border: iced::Border {
            radius: widgets::tech_radius(10.0),
            width: 2.0,
            color: theme.palette().primary,
        },
        shadow: iced::Shadow::default(),
        snap: false,
    }
}

/// The Patches Selection button on the Play tab.
pub fn button_in_strip<'a>(loadout: &Selection, lang: &LanguageIdentifier, open: bool) -> Element<'a, Message> {
    let count = loadout.mods().iter().filter(|k| is_patch(k)).count();
    let mut label = t!(lang, "play-patches-selection");
    if count > 0 {
        label = format!("{label} ({count})");
    }
    let mut btn = button(
        row![
            Icon::ListOrdered.widget().size(TEXT_BODY),
            text(label).width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(STRIP_PADDING)
    .width(Length::Fill)
    .on_press_maybe(loadout.game().is_some().then_some(Message::PatchesScreenToggled));
    // Open: the pickers' opened look (plate + 2 px primary border),
    // so the open screen reads as the strip's own controls do when
    // their menu is out.
    if open {
        btn = btn.style(selected_picker_open);
    } else {
        btn = btn.style(widgets::neutral);
    }
    btn.into()
}

pub fn view<'a>(loadout: &'a Selection, lang: &'a LanguageIdentifier, error: Option<&mods::Error>, downloads: &crate::library::download::Downloads) -> Element<'a, Message> {
    let (the_mod, picked) = split(loadout);
    let Some(game) = loadout.game() else {
        return column![].into();
    };

    // ---- Left: the picked Patches, top first ----
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    for (index, (name, version)) in picked.iter().enumerate() {
        let package = mods::find(name, version);
        let title = package.as_ref().map_or_else(|| name.clone(), |p| crate::tabs::patches::package_title(lang, p));
        let version_picker = {
            let picked = picked.clone();
            let the_mod = the_mod.clone();
            let name = name.clone();
            widgets::picker(versions(loadout, &name), Some(version.clone()), move |v: semver::Version| {
                let mut next = picked.clone();
                next[index] = (name.clone(), v);
                Message::SangoPatchPicked(stack_of(&the_mod, next))
            })
            .padding([3.0, 8.0])
            .width(Length::Fixed(100.0))
        };
        let remove = {
            let mut next = picked.clone();
            next.remove(index);
            Message::SangoPatchPicked(stack_of(&the_mod, next))
        };
        let mut info = row![
            text(format!("{}.", index + 1))
                .size(TEXT_BODY)
                .style(widgets::muted_text_style),
            text(title).size(TEXT_BODY).width(Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if let Some(p) = &package {
            info = info.push(
                text(netplay_label(lang, p))
                    .size(TEXT_CAPTION)
                    .style(widgets::muted_text_style),
            );
        }
        let inner = info.push(version_picker).push(
            button(Icon::X.widget().size(TEXT_BODY))
                .padding([3, 8])
                .style(widgets::neutral)
                .on_press(remove),
        );
        // The grip in the left gutter, as the folder's rows have it.
        let grip = iced::widget::mouse_area(
            container(Icon::GripVertical.widget().size(TEXT_BODY).style(widgets::muted_text_style))
                .width(Length::Fixed(16.0))
                .align_x(iced::alignment::Horizontal::Center),
        )
        .interaction(iced::mouse::Interaction::Grab);
        rows.push(
            container(
                row![
                    container(grip).padding([0, 6]),
                    container(inner).width(Fill).padding(ROW_INNER_PADDING),
                ]
                .align_y(Alignment::Center),
            )
            .width(Fill)
            .style(zebra_row(index))
            .into(),
        );
    }
    let selected_body: Element<'a, Message> = if rows.is_empty() {
        container(
            text(t!(lang, "patches-selection-none-selected"))
                .size(TEXT_CAPTION)
                .style(widgets::muted_text_style),
        )
        .padding(ROW_INNER_PADDING)
        .into()
    } else {
        let order = picked.clone();
        let the_mod_for_drag = the_mod.clone();
        sweeten::widget::Column::from_vec(rows.into_iter().map(sango_ui::drag_scroll::dragged_row).collect())
            .width(Fill)
            .spacing(widgets::row_gap())
            .style(reorder_drag_style)
            .on_drag(move |ev| match ev {
                sweeten::widget::drag::DragEvent::Dropped { index, target_index }
                    if index != target_index && index < order.len() =>
                {
                    let mut next = order.clone();
                    let moved = next.remove(index);
                    next.insert(target_index.min(next.len()), moved);
                    Message::SangoPatchPicked(stack_of(&the_mod_for_drag, next))
                }
                _ => Message::Nothing,
            })
            .into()
    };

    let problem = error.map(|issue| super::mods_problem_text(lang, issue)).or_else(|| {
        mods::problem(game, loadout.mods()).map(|issue| super::mods_problem_text(lang, &issue))
    });
    let mut selected_header = column![row![
        text(t!(lang, "patches-selection-selected")).size(TEXT_BODY),
        text(t!(lang, "patches-selection-order-hint"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style)
            .width(Fill),
        widgets::labeled_icon_button_maybe(
            Icon::Trash2,
            t!(lang, "patches-selection-clear"),
            (!picked.is_empty()).then(|| Message::SangoPatchPicked(the_mod.clone())),
            [4.0, 10.0],
            widgets::danger_button,
        ),
        widgets::labeled_icon_button(
            Icon::Check,
            t!(lang, "patches-selection-done"),
            Message::PatchesScreenToggled,
            [4.0, 10.0],
            widgets::neutral,
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center)]
    .spacing(4);
    if let Some(problem) = problem {
        selected_header = selected_header.push(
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

    // ---- Right: the library of Patches ----
    let mut seen = std::collections::HashSet::new();
    let mut available: Vec<Arc<Package>> = mods::available_for(game)
        .into_iter()
        .filter(|p| p.manifest.kind == Kind::Patch)
        .filter(|p| seen.insert(p.manifest.name.clone()))
        .collect();
    available.sort_by(|a, b| a.manifest.title.cmp(&b.manifest.title));
    // Listed on the web and not here: a click downloads them. An update of
    // a downloaded one comes by itself, so it shows only when that failed.
    let offers: Vec<mods::Offer> = mods::new_offers()
        .into_iter()
        .filter(|o| o.entry.kind == Kind::Patch && o.entry.games.contains(&mods::target(game)))
        .filter(|o| mods::update_of(o).is_none() || downloads.get(&o.key()).is_some_and(|d| !d.is_running()))
        .collect();
    let here_count = available.len();
    let available_count = here_count + offers.len();
    let mut library = column![].spacing(widgets::row_gap()).width(Fill);
    for (idx, p) in available.into_iter().enumerate() {
        let name = p.manifest.name.clone();
        let added = picked.iter().any(|k| k.0 == name);
        let newest = versions(loadout, &name).into_iter().next();
        // Added at the bottom: the lowest priority, until dragged up.
        let add = newest.clone().filter(|_| !added).map(|newest| {
            let mut next = picked.clone();
            next.push((name.clone(), newest));
            Message::SangoPatchPicked(stack_of(&the_mod, next))
        });
        let mut inner = column![text(crate::tabs::patches::package_title(lang, &p)).size(TEXT_BODY)].spacing(2).width(Fill);
        let description = crate::tabs::patches::package_description(lang, &p);
        if !description.is_empty() {
            inner = inner.push(
                text(description)
                    .size(TEXT_CAPTION)
                    .style(widgets::muted_text_style),
            );
        }
        let body = button(container(inner).width(Fill).padding(ROW_INNER_PADDING))
            .width(Fill)
            .padding(0)
            .style(widgets::list_item(false, idx))
            .on_press_maybe(add);
        let tip = netplay_label(lang, &p);
        // Added ones wash out, as a card the folder can't take does.
        let row_el: Element<'a, Message> = if added {
            stack![
                body,
                container(Space::new())
                    .width(Fill)
                    .height(Fill)
                    .style(|theme: &iced::Theme| container::Style {
                        background: Some(iced::Background::Color(iced::Color {
                            a: 0.6,
                            ..theme.palette().background
                        })),
                        ..Default::default()
                    }),
            ]
            .into()
        } else {
            body.into()
        };
        library = library.push(
            iced::widget::tooltip(row_el, widgets::tooltip_bubble(tip), iced::widget::tooltip::Position::Left).gap(4),
        );
    }
    for (idx, o) in offers.into_iter().enumerate() {
        let key = o.key();
        let download = downloads.get(&key);
        let running = download.is_some_and(|d| d.is_running());
        let failed = download.is_some() && !running;
        let state = match download {
            Some(d) if d.is_running() => match d.percent() {
                Some(percent) => t!(lang, "patches-downloading-progress", percent = percent as i64),
                None => t!(lang, "patches-downloading"),
            },
            Some(_) => t!(lang, "patches-download-failed"),
            None => crate::tabs::patches::download_label(lang, &o),
        };
        let state_style = if failed { widgets::danger_text_style } else { widgets::muted_text_style };
        let mut inner = column![text(o.entry.title.clone()).size(TEXT_BODY)]
            .spacing(2)
            .width(Fill);
        if !o.entry.description.is_empty() {
            inner = inner.push(
                text(o.entry.description.clone())
                    .size(TEXT_CAPTION)
                    .style(widgets::muted_text_style),
            );
        }
        inner = inner.push(
            row![
                Icon::Download.widget().size(TEXT_CAPTION).style(state_style),
                text(state).size(TEXT_CAPTION).style(state_style),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        library = library.push(
            button(container(inner).width(Fill).padding(ROW_INNER_PADDING))
                .width(Fill)
                .padding(0)
                .style(widgets::list_item(false, here_count + idx))
                .on_press_maybe((!running).then_some(Message::RetryDownload(key))),
        );
    }
    let library_body: Element<'a, Message> = if available_count == 0 {
        container(
            text(t!(lang, "patches-selection-none-available"))
                .size(TEXT_CAPTION)
                .style(widgets::muted_text_style),
        )
        .padding(ROW_INNER_PADDING)
        .into()
    } else {
        library.into()
    };
    let library_header = row![
        text(t!(lang, "patches-selection-available")).size(TEXT_BODY),
        text(format!("{available_count}"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let panes = row![
        pane(selected_header.into(), selected_body),
        pane(library_header.into(), library_body),
    ]
    .spacing(style::PANE_GAP)
    .width(Fill)
    .height(Fill);
    // Another game or version lists other packages: a page of its own.
    sango_ui::scroll_memory::remember_scroll(("patches-selection", game.family_and_variant()), panes)
}
