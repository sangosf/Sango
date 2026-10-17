//! Star Force 3's save editor: the shared folder editor, with a picker
//! for which of the four folders to look at, its default and tag cards,
//! and the White Card under it; the Mega Weapon in the strip above the
//! tabs; tabs of the game's own for the abilities and the Noise Cards;
//! and the anti-cheat cleanup in the edit bar.

use std::sync::Arc;

use iced::widget::{column, container, row, text, Space};
use iced::{Alignment, Element, Length};
use tango_gamesupport_common_ui::editor::loaded::OpenSave;
use tango_gamesupport_common_ui::editor::view as sv;
use tango_gamesupport_common_ui::editor::view::{RenderOpts, State, Tab};
use tango_gamesupport_common_ui::editor::{Action, GameSaveEditor, SaveEditorShell};
use tango_gamesupport_common_ui::style::{TEXT_BODY, TEXT_CAPTION, TEXT_TITLE};
use tango_gamesupport_common_ui::t;
use tango_gamesupport_sf3_dataview::edit::{
    EquipFolder, FixCardList, SetAbilities, SetMegaWeapon, SetNoiseCard, SetWhiteCard, ViewFolder,
};
use tango_gamesupport_sf3_dataview::rom;
use tango_gamesupport_sf3_dataview::save::{self, Save};
use unic_langid::LanguageIdentifier;

pub struct Ui;

/// The instance tango's per-family registry hands out.
pub static SAVE_EDITOR: SaveEditorShell<Ui> = SaveEditorShell(Ui);

/// This save, when the loaded one is ours.
fn save_of(loaded: &OpenSave) -> Option<&Save> {
    loaded.save.as_ref().as_any().downcast_ref::<Save>()
}

/// The cart's own tables, through any override layering.
fn cart_of(loaded: &OpenSave) -> Option<&rom::Assets> {
    loaded.assets.underlying_any().downcast_ref::<rom::Assets>()
}

fn pick_list<'a, T, M>(options: Vec<T>, selected: Option<T>, on_select: impl Fn(T) -> M + 'a) -> Element<'a, M>
where
    T: ToString + PartialEq + Clone + 'a,
    M: Clone + 'a,
{
    sweeten::widget::pick_list(options, selected, on_select)
        .padding(tango_gamesupport_common_ui::style::CONTROL_PADDING)
        .text_size(TEXT_BODY)
        .style(tango_gamesupport_common_ui::widgets::chunky_pick_list)
        .into()
}

/// A dropdown that is an action rather than a state: it shows a prompt,
/// never a selection.
fn action_pick_list<'a, T, M>(options: Vec<T>, prompt: String, on_select: impl Fn(T) -> M + 'a) -> Element<'a, M>
where
    T: ToString + PartialEq + Clone + 'a,
    M: Clone + 'a,
{
    sweeten::widget::pick_list(options, Option::<T>::None, on_select)
        .placeholder(prompt)
        .padding(tango_gamesupport_common_ui::style::CONTROL_PADDING)
        .text_size(TEXT_BODY)
        .style(tango_gamesupport_common_ui::widgets::chunky_pick_list)
        .into()
}

fn muted(s: String) -> Element<'static, Action> {
    text(s)
        .size(TEXT_CAPTION)
        .style(tango_gamesupport_common_ui::widgets::muted_text_style)
        .into()
}

fn danger(s: String) -> Element<'static, Action> {
    text(s)
        .size(TEXT_BODY)
        .style(tango_gamesupport_common_ui::widgets::danger_text_style)
        .into()
}

/// An option in a dropdown, with its label resolved up front (the picker
/// renders through `Display`, which can't reach the language).
#[derive(Clone, PartialEq)]
struct Choice<T> {
    value: T,
    label: String,
}

impl<T> std::fmt::Display for Choice<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

// ----- Folder -----

fn folder_label(lang: &LanguageIdentifier, save: &Save, folder: usize) -> String {
    let mut label = t!(lang, "sf3-folder", num = folder as i64 + 1);
    let name = save.folder_name(folder);
    if !name.is_empty() {
        label = format!("{label}: {name}");
    }
    if folder == save.equipped_folder() {
        label = format!("{label} ({})", t!(lang, "sf3-folder-equipped"));
    }
    label
}

/// The folder line above the folder: which folder is shown. While reading
/// it is a picker (looking isn't an edit); while editing it names the
/// folder being edited and offers to equip it, and the White Card set.
fn folder_bar<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, save: &'a Save, editing: bool) -> Element<'a, Action> {
    let viewed = save.viewed_folder();
    if !editing {
        let options: Vec<Choice<usize>> = (0..save::NUM_FOLDERS)
            .map(|f| Choice {
                value: f,
                label: folder_label(lang, save, f),
            })
            .collect();
        let selected = options.iter().find(|c| c.value == viewed).cloned();
        return pick_list(options, selected, |c: Choice<usize>| {
            Action::Game(Arc::new(ViewFolder(c.value)))
        });
    }
    let equipped = viewed == save.equipped_folder();
    let equip = iced::widget::checkbox(equipped)
        .label(t!(lang, "sf3-folder-equip"))
        .on_toggle_maybe((!equipped).then_some(move |_| Action::Game(Arc::new(EquipFolder(viewed)))))
        .size(TEXT_BODY)
        .text_size(12)
        .style(tango_gamesupport_common_ui::widgets::chunky_checkbox);
    let mut bar = row![
        text(folder_label(lang, save, viewed)).size(TEXT_BODY),
        equip,
        Space::new().width(Length::Fill),
    ]
    .spacing(16)
    .align_y(Alignment::Center);
    if let Some(picker) = white_card_picker(lang, loaded, save) {
        bar = bar.push(text(t!(lang, "sf3-white-card")).size(TEXT_BODY)).push(picker);
    }
    bar.into()
}

/// A White Card set's label: its number and four cards.
fn white_card_label(lang: &LanguageIdentifier, loaded: &OpenSave, cart: &rom::Assets, set: usize) -> String {
    let cards = cart
        .white_card_set(set)
        .unwrap_or_default()
        .iter()
        .map(|&id| {
            loaded
                .assets
                .chip(id as usize)
                .and_then(|c| c.name())
                .unwrap_or_else(|| "-".into())
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!("{} — {cards}", t!(lang, "sf3-white-card-set", num = set as i64))
}

fn white_card_picker<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, save: &'a Save) -> Option<Element<'a, Action>> {
    let cart = cart_of(loaded)?;
    let options: Vec<Choice<u8>> = (0..cart.num_white_card_sets())
        .map(|set| Choice {
            value: set as u8,
            label: white_card_label(lang, loaded, cart, set),
        })
        .collect();
    let selected = options.iter().find(|c| c.value == save.white_card_set()).cloned();
    Some(pick_list(options, selected, |c: Choice<u8>| {
        Action::Game(Arc::new(SetWhiteCard(c.value)))
    }))
}

/// The White Card under the folder: its four cards, one row each, the
/// way the folder's own rows read.
fn white_card_section<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, save: &'a Save) -> Option<Element<'a, Action>> {
    let cart = cart_of(loaded)?;
    let set = save.white_card_set() as usize;
    let cards = cart.white_card_set(set).unwrap_or_default();
    let mut rows = column![row![
        text(t!(lang, "sf3-white-card")).size(TEXT_TITLE),
        muted(t!(lang, "sf3-white-card-set", num = set as i64)),
    ]
    .spacing(10)
    .align_y(Alignment::End)]
    .spacing(1);
    for (i, &id) in cards.iter().enumerate().filter(|(_, id)| **id != 0) {
        let g = sv::folder::GroupedChip {
            count: 1,
            slots: vec![],
            ..Default::default()
        };
        rows = rows.push(sv::folder::chip_row(
            lang,
            loaded,
            Some(id as usize),
            None,
            &g,
            false,
            false,
            i,
            vec![],
        ));
    }
    Some(rows.into())
}

// ----- The strip: Mega Weapon and HP -----

fn weapon_label(lang: &LanguageIdentifier, save: &Save, weapon: &rom::MegaWeapon) -> String {
    if save.mega_weapon_owned(weapon.id) {
        weapon.name.clone()
    } else {
        format!("{} ({})", weapon.name, t!(lang, "sf3-mega-weapon-not-owned"))
    }
}

fn identity_card<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, save: &'a Save, editing: bool) -> Element<'a, Action> {
    let Some(cart) = cart_of(loaded) else {
        return Space::new().into();
    };
    let weapon = cart.mega_weapon(save.mega_weapon());
    let naming: Element<'a, Action> = if editing {
        let options: Vec<Choice<u16>> = cart
            .mega_weapons()
            .iter()
            .map(|w| Choice {
                value: w.id,
                label: weapon_label(lang, save, w),
            })
            .collect();
        let selected = options.iter().find(|c| c.value == save.mega_weapon()).cloned();
        pick_list(options, selected, |c: Choice<u16>| {
            Action::Game(Arc::new(SetMegaWeapon(c.value)))
        })
    } else {
        text(weapon.map(|w| w.name.clone()).unwrap_or_else(|| format!("{:#06x}", save.mega_weapon())))
            .size(TEXT_TITLE)
            .wrapping(text::Wrapping::None)
            .into()
    };
    let mut stats = row![sv::stat(t!(lang, "sf3-mega-weapon"), String::new())]
        .spacing(16)
        .align_y(Alignment::End);
    if let Some(w) = weapon {
        stats = stats.push(muted(t!(
            lang,
            "sf3-mega-weapon-stats",
            attack = w.attack as i64,
            rapid = w.rapid as i64,
            charge = w.charge as i64
        )));
    }
    stats = stats.push(sv::stat(t!(lang, "navi-base-hp"), save.max_hp().to_string()));
    container(column![container(naming).height(Length::Fixed(32.0)).align_y(Alignment::Center), stats].spacing(4))
        .padding([4.0, 6.0])
        .into()
}

// ----- Abilities -----

/// The equipped abilities after adding `id` the way the game equips one:
/// an ability of a group other than 0 replaces the equipped one of its
/// group; group 0 (HP+, Mega/Giga Class, the element bonuses) stacks.
fn with_ability(cart: &rom::Assets, equipped: &[u16], id: u16) -> Vec<u16> {
    let group = cart.ability(id).map_or(0, |a| a.group);
    let mut out: Vec<u16> = equipped
        .iter()
        .copied()
        .filter(|&e| e != 0 && (group == 0 || cart.ability(e).map_or(0, |a| a.group) != group))
        .collect();
    if out.len() < save::NUM_ABILITY_SLOTS {
        out.push(id);
    }
    out
}

fn ability_used(cart: &rom::Assets, equipped: &[u16]) -> u32 {
    equipped
        .iter()
        .filter_map(|&id| cart.ability(id))
        .map(|a| a.capacity as u32)
        .sum()
}

fn render_abilities<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, editing: bool) -> Element<'a, Action> {
    let (Some(save), Some(cart)) = (save_of(loaded), cart_of(loaded)) else {
        return sv::placeholder(t!(lang, "save-empty"));
    };
    let equipped: Vec<u16> = save.equipped_abilities().into_iter().filter(|&a| a != 0).collect();
    let used = ability_used(cart, &equipped);
    let capacity = save.ability_capacity() as u32;
    let wave = t!(lang, "sf3-ability-wave", used = used as i64, capacity = capacity as i64);
    let mut body = column![if used > capacity {
        danger(wave)
    } else {
        text(wave).size(TEXT_BODY).into()
    }]
    .spacing(4);
    if equipped.is_empty() {
        body = body.push(muted(t!(lang, "sf3-ability-empty")));
    }
    for (i, &id) in equipped.iter().enumerate() {
        let a = cart.ability(id);
        let name = a.map(|a| a.name.clone()).unwrap_or_else(|| format!("{id:#06x}"));
        let cost = a.map(|a| a.capacity).unwrap_or(0);
        let mut line = row![
            text(name).size(TEXT_BODY).width(Length::Fill),
            text(cost.to_string()).size(TEXT_BODY),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        if editing {
            let rest: Vec<u16> = equipped
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .map(|(_, &e)| e)
                .collect();
            line = line.push(sv::remove_button(Action::Game(Arc::new(SetAbilities(rest)))));
        }
        let line = sv::card_wrap(line.into(), None, i);
        body = body.push(match a.filter(|a| !a.description.is_empty()) {
            Some(a) => sv::folder::detail_popover_with_issue(line, None, Some(a.description.clone()), None, None),
            None => line,
        });
    }
    if editing && equipped.len() < save::NUM_ABILITY_SLOTS {
        let mut options: Vec<Choice<u16>> = cart
            .abilities()
            .iter()
            .filter(|a| !a.name.is_empty() && a.name != "-")
            .map(|a| Choice {
                value: a.id,
                label: format!("{} ({})", a.name, a.capacity),
            })
            .collect();
        options.sort_by(|a, b| a.label.cmp(&b.label));
        let equipped_now = equipped.clone();
        body = body.push(action_pick_list(options, t!(lang, "sf3-ability-add"), move |c: Choice<u16>| {
            let cart = c.value;
            Action::Game(Arc::new(AddAbility {
                equipped: equipped_now.clone(),
                id: cart,
            }))
        }));
    }
    container(body).padding([8.0, 12.0]).width(Length::Fill).into()
}

/// Adding an ability resolves its group against the cart, which the edit
/// reaches through the model.
#[derive(Debug)]
struct AddAbility {
    equipped: Vec<u16>,
    id: u16,
}

impl tango_gamesupport_common_ui::dataview::model::edit::GameEdit for AddAbility {
    fn apply(
        &self,
        model: &mut tango_gamesupport_common_ui::dataview::model::SaveModel,
    ) -> tango_gamesupport_common_ui::dataview::model::edit::Invalidation {
        let Some(cart) = model.assets.underlying_any().downcast_ref::<rom::Assets>() else {
            return Default::default();
        };
        let next = with_ability(cart, &self.equipped, self.id);
        SetAbilities(next).apply(model)
    }
}

fn abilities_as_text(loaded: &OpenSave) -> Option<String> {
    let (save, cart) = (save_of(loaded)?, cart_of(loaded)?);
    Some(
        save.equipped_abilities()
            .into_iter()
            .filter(|&a| a != 0)
            .map(|id| {
                cart.ability(id)
                    .map(|a| format!("{}\t{}", a.name, a.capacity))
                    .unwrap_or_else(|| format!("{id:#06x}"))
            })
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

// ----- Noise Cards -----

const SUITS: [&str; 5] = ["♥", "♦", "♠", "♣", "Joker"];

fn noise_card_label(card: &rom::NoiseCard) -> String {
    let suit = SUITS.get(card.suit as usize).copied().unwrap_or("?");
    let rank = match card.rank {
        0 => String::new(),
        1 => "A".into(),
        11 => "J".into(),
        12 => "Q".into(),
        13 => "K".into(),
        n => n.to_string(),
    };
    format!("{suit}{rank} {}", card.name)
}

fn render_noise_cards<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, editing: bool) -> Element<'a, Action> {
    let (Some(save), Some(cart)) = (save_of(loaded), cart_of(loaded)) else {
        return sv::placeholder(t!(lang, "save-empty"));
    };
    let mut body = column![].spacing(4);
    for (slot, number) in save.noise_cards().into_iter().enumerate() {
        let card = cart.noise_card(number as usize);
        let gives = card
            .and_then(|c| cart.ability(c.ability))
            .map(|a| t!(lang, "sf3-noise-card-gives", ability = a.name.clone()));
        let naming: Element<'static, Action> = if editing {
            let mut options: Vec<Choice<u16>> = vec![Choice {
                value: save::NO_NOISE_CARD,
                label: t!(lang, "sf3-noise-card-empty"),
            }];
            options.extend(cart.noise_cards().iter().map(|c| Choice {
                value: c.number as u16,
                label: noise_card_label(c),
            }));
            let selected = options.iter().find(|c| c.value == number).cloned();
            pick_list(options, selected, move |c: Choice<u16>| {
                Action::Game(Arc::new(SetNoiseCard { slot, number: c.value }))
            })
        } else {
            text(card.map(noise_card_label).unwrap_or_else(|| t!(lang, "sf3-noise-card-empty")))
                .size(TEXT_BODY)
                .into()
        };
        let mut line = row![
            container(muted(t!(lang, "sf3-noise-card-slot", num = slot as i64 + 1))).width(Length::Fixed(56.0)),
            container(naming).width(Length::Fill),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        if let Some(gives) = gives {
            line = line.push(muted(gives));
        }
        body = body.push(sv::card_wrap(line.into(), None, slot));
    }
    container(body).padding([8.0, 12.0]).width(Length::Fill).into()
}

fn noise_cards_as_text(loaded: &OpenSave) -> Option<String> {
    let (save, cart) = (save_of(loaded)?, cart_of(loaded)?);
    Some(
        save.noise_cards()
            .into_iter()
            .map(|n| cart.noise_card(n as usize).map(noise_card_label).unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

impl GameSaveEditor for Ui {
    fn tabs(&self, loaded: &OpenSave) -> Vec<Tab> {
        let mut tabs = vec![];
        if loaded.save.view_chips().is_some() {
            tabs.push(Tab::Folder);
        }
        if save_of(loaded).is_some() && cart_of(loaded).is_some() {
            tabs.push(Tab::Abilities);
            tabs.push(Tab::NoiseCards);
        }
        tabs
    }

    fn tab_editable(&self, tab: Tab, loaded: &OpenSave) -> bool {
        match tab {
            Tab::Abilities | Tab::NoiseCards => save_of(loaded).is_some(),
            tab => tab.editable_on(&loaded.editability),
        }
    }

    fn extra_editable(&self, loaded: &OpenSave) -> bool {
        save_of(loaded).is_some()
    }

    /// The Mega Weapon this save brings and Mega Man's HP, in the slot
    /// the BN games name their navi in; a picker while editing.
    fn identity_strip<'a>(
        &self,
        lang: &'a LanguageIdentifier,
        loaded: &'a OpenSave,
        _edit: Option<Action>,
        editing: bool,
        actions: Element<'a, Action>,
    ) -> Element<'a, Action> {
        let card = match save_of(loaded) {
            Some(save) => identity_card(lang, loaded, save, editing),
            None => Space::new().into(),
        };
        sv::navi::render_identity_strip(card, actions)
    }

    /// The anti-cheat state of the card list and the owned abilities, as
    /// a tick: ticked when the game would take them as clean. Ticking it
    /// cleans lists an earlier cheat left tampered; unticking puts back
    /// what that overwrote. Lists that were clean all along have nothing
    /// to untick to.
    fn top_bar_control<'a>(&self, lang: &'a LanguageIdentifier, loaded: &'a OpenSave) -> Option<Element<'a, Action>> {
        let save = save_of(loaded)?;
        let clean = !save.card_list_tampered();
        let toggle = (!clean || save.card_list_fix_undoable())
            .then_some(|fixed: bool| Action::Game(Arc::new(FixCardList(fixed))));
        Some(
            iced::widget::checkbox(clean)
                .label(t!(lang, "sf3-card-list-clean"))
                .on_toggle_maybe(toggle)
                .size(TEXT_BODY)
                .text_size(12)
                .style(tango_gamesupport_common_ui::widgets::chunky_checkbox)
                .into(),
        )
    }

    fn render<'a>(&self, lang: &'a LanguageIdentifier, tab: Tab, loaded: &'a OpenSave, opts: RenderOpts) -> Element<'a, Action> {
        match (tab, save_of(loaded)) {
            (Tab::Folder, Some(save)) => {
                let mut col = column![
                    folder_bar(lang, loaded, save, false),
                    sv::render_standard(lang, tab, loaded, opts)
                ]
                .spacing(8);
                if let Some(white) = white_card_section(lang, loaded, save) {
                    col = col.push(white);
                }
                col.into()
            }
            (Tab::Abilities, _) => render_abilities(lang, loaded, false),
            (Tab::NoiseCards, _) => render_noise_cards(lang, loaded, false),
            _ => sv::render_standard(lang, tab, loaded, opts),
        }
    }

    fn render_edit<'a>(&self, lang: &'a LanguageIdentifier, tab: Tab, loaded: &'a OpenSave, state: &'a State) -> Element<'a, Action> {
        match (tab, save_of(loaded)) {
            (Tab::Folder, Some(save)) => column![
                folder_bar(lang, loaded, save, true),
                sv::render_standard_edit(lang, tab, loaded, state)
            ]
            .spacing(8)
            .into(),
            (Tab::Abilities, _) => render_abilities(lang, loaded, true),
            (Tab::NoiseCards, _) => render_noise_cards(lang, loaded, true),
            _ => sv::render_standard_edit(lang, tab, loaded, state),
        }
    }

    fn tab_as_text(&self, lang: &LanguageIdentifier, tab: Tab, loaded: &OpenSave, opts: RenderOpts) -> Option<String> {
        match tab {
            Tab::Abilities => abilities_as_text(loaded),
            Tab::NoiseCards => noise_cards_as_text(loaded),
            _ => sv::standard_as_text(lang, tab, loaded, opts),
        }
    }
}
