//! The Overview tab: the whole save at a glance, laid out like the
//! game's Mega Man screen and a card viewer's panels. Mega Man's
//! profile (name, Noise, game version, max HP) and his Param box (the
//! Mega and Giga limits, the Support, the ability effects, the Noise
//! Cards' ones gray while Noise Cards are off), the Mega Weapon (picked
//! here while editing), the equipped abilities, the Noise Cards and
//! their Noise Hand, the Purpose Card, and the six Brothers with their
//! Noise, White Cards, Mega and Giga. Everything but the Mega Weapon is
//! edited on its own tab; the Miscellaneous tab's settings aren't shown.

use std::sync::Arc;

use iced::widget::{column, container, row, text, Space};
use iced::{Alignment, Element, Fill, Length};
use tango_gamesupport_common_ui::dataview::rom::ChipClass;
use tango_gamesupport_common_ui::editor::loaded::OpenSave;
use tango_gamesupport_common_ui::editor::view::{edit_choice, folder, placeholder, Action};
use tango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use tango_gamesupport_common_ui::t;
use tango_gamesupport_common_ui::widgets::{self, muted_text_style};
use tango_gamesupport_sf3_dataview::edit::SetMegaWeapon;
use tango_gamesupport_sf3_dataview::noise;
use tango_gamesupport_sf3_dataview::rom::{self, FIRST_MEGA_WEAPON, NUM_MEGA_WEAPONS};
use tango_gamesupport_sf3_dataview::save::{
    BrotherSlot, Param, ProfileText, Save, FIRST_BROTHER_FOLDER, FIRST_METEOR_SERVER, FOLDER_SIZE, NO_PURPOSE,
};
use unic_langid::LanguageIdentifier;

use crate::abilities::{self, cart_of, save_of};
use crate::brothers::{self, Art, REAL_BROTHER};
use crate::noise_cards::Art as NoiseArt;
use crate::{noise_cards, purpose, white_cards};

/// The width a label column takes in the Param box and the Mega Weapon.
const LABEL_WIDTH: f32 = 90.0;
/// The Megas and Gigas cell of a Brother row: room for two and an
/// extra one (a legal folder can't hold more Gigas than that).
const CLASS_CELL_WIDTH: f32 = 3.0 * 28.0 + 2.0 * 4.0;
/// A Param box ability column: the longest names (8 letters) and a gap.
const PARAM_COLUMN_WIDTH: f32 = 110.0;
/// An equipped ability column: name and P value.
const ABILITY_COLUMN_WIDTH: f32 = 150.0;
/// The Battle Card whose art stands for each Mega Weapon (the user's
/// picks, 2026-11-06); the SF1/SF2 ones come from those ROMs when the ROM
/// scan found one. Zenny Finder's is the Results screen's Zenny picture.
const MEGA_WEAPON_ART: [Option<NoiseArt>; NUM_MEGA_WEAPONS] = [
    Some(NoiseArt::Sf3(0x00c)), // Pointed Fangs: Beast Slap 1
    Some(NoiseArt::Sf1(0x061)), // Star Hoop: SyncHook1 (SF1)
    Some(NoiseArt::Sf3(0x115)), // Shadow Claw: Beast Slap X
    Some(NoiseArt::Sf2(0x02e)), // Quick Ring: FireRing1 (SF2)
    Some(NoiseArt::Sf1(0x03a)), // Aqua Fang: ChainBubl1 (SF1)
    Some(NoiseArt::Sf3(0x0e4)), // Storm Hoop: Puff Blast 3
    Some(NoiseArt::Sf3(0x04b)), // Paralyze Wing: Thunder Head 1
    Some(NoiseArt::Sf1(0x0ca)), // Rapid-Fire Claw: WolfWoods (SF1)
    None,                       // Zenny Finder: the Results screen's Zenny ([`zenny_art`])
    Some(NoiseArt::Sf3(0x0f9)), // Titan Glove: Destroy Upper
    Some(NoiseArt::Sf2(0x049)), // Flash Band: FlckrKck1 (SF2)
    Some(NoiseArt::Sf3(0x017)), // Kaiser Knuckle: Sync Hook 1
    Some(NoiseArt::Sf2(0x0b5)), // Virus Claw: DrkPhntm (SF2)
    Some(NoiseArt::Sf1(0x028)), // Hypno Eye: GhstPulse1 (SF1)
    Some(NoiseArt::Sf3(0x184)), // Impact Roar: Leo Kingdom GX
    Some(NoiseArt::Sf3(0x10f)), // Card Finder: Mega Boost
    Some(NoiseArt::Sf3(0x08b)), // Cosmic Rave: Spirit Fury
    Some(NoiseArt::Sf2(0x01d)), // Chivalry: Guardian (SF2)
    Some(NoiseArt::Sf3(0x0ee)), // White Fang: Freeze Knuckle
    Some(NoiseArt::Sf3(0x00f)), // Gale Claw: Windy Attack 1
    Some(NoiseArt::Sf3(0x072)), // Danger Ring: Black Hole 1
    Some(NoiseArt::Sf2(0x0f0)), // BN Blaster EX: BusterMax (SF2)
];
const ZENNY_FINDER: u16 = 0x1808;

/// The cart's Zenny picture as the popover and list icon draw it, made
/// once per cart.
fn zenny_art(
    cart: &rom::Assets,
) -> Option<(
    (u32, u32, iced::widget::image::Handle),
    [iced::widget::image::Handle; 4],
)> {
    type Art = Option<(
        (u32, u32, iced::widget::image::Handle),
        [iced::widget::image::Handle; 4],
    )>;
    static HANDLES: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<usize, Art>>> =
        std::sync::LazyLock::new(Default::default);
    HANDLES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(cart as *const rom::Assets as usize)
        .or_insert_with(|| {
            let picture = cart.zenny_picture()?.clone();
            let icons = tango_gamesupport_common_ui::editor::loaded::art_icons(&picture);
            let (w, h) = picture.dimensions();
            Some((
                (w, h, iced::widget::image::Handle::from_rgba(w, h, picture.into_raw())),
                icons,
            ))
        })
        .clone()
}

/// Rows keep a card row's height, which its 28 px picture sets.
const ROW_HEIGHT: f32 = 28.0;

/// A panel: its title over its body, in a pane.
fn panel<'a>(title: String, extra: Option<Element<'a, Action>>, body: Element<'a, Action>) -> Element<'a, Action> {
    let mut head = row![text(title).size(TEXT_BODY)].spacing(8).align_y(Alignment::Center);
    if let Some(extra) = extra {
        head = head.push(extra);
    }
    container(column![
        container(head).width(Fill).padding(style::HEADER_PADDING),
        container(body).width(Fill).padding(iced::Padding {
            top: 0.0,
            right: 12.0,
            bottom: 10.0,
            left: 12.0,
        }),
    ])
    .width(Fill)
    .style(widgets::pane)
    .into()
}

fn caption<'a>(label: String) -> Element<'a, Action> {
    text(label).size(TEXT_CAPTION).style(muted_text_style).into()
}

/// A Battle Card's name off the cart.
fn card_name(loaded: &OpenSave, card: u16) -> String {
    loaded
        .assets
        .chip(card as usize)
        .and_then(|c| c.name())
        .unwrap_or_else(|| format!("{card:#05x}"))
}

/// A label and its value on one line.
fn field<'a>(label: String, value: Element<'a, Action>) -> Element<'a, Action> {
    row![
        text(label)
            .size(TEXT_BODY)
            .style(muted_text_style)
            .width(Length::Fixed(LABEL_WIDTH)),
        value
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// The "Turned off" mark beside a panel title.
fn off_mark<'a>(lang: &LanguageIdentifier, on: bool) -> Option<Element<'a, Action>> {
    (!on).then(|| caption(t!(lang, "sf3-overview-off")))
}

/// Mega Man: face, name, Noise, game version, max HP and Link Power,
/// then his White Card and his Mega Weapon.
fn profile_panel<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    cart: &rom::Assets,
    param: &Param,
    editing: bool,
) -> Element<'a, Action> {
    let version = save.profile_version(0);
    let name = save.profile_text(0, ProfileText::Name);
    let lines = column![
        text(if name.is_empty() {
            t!(lang, "brother-no-name")
        } else {
            name
        })
        .size(TEXT_BODY + 4.0),
        text(brothers::noise_label(lang, save.profile_noise(0))).size(TEXT_BODY),
        row![
            brothers::version_icon(Some(cart), version, 1.0),
            text(brothers::version_label(lang, version)).size(TEXT_BODY),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    ]
    .spacing(4);
    let hp = column![
        caption(t!(lang, "sf3-overview-max-hp")),
        text(param.max_hp.to_string()).size(TEXT_BODY + 8.0),
        caption(t!(
            lang,
            "brother-link-power",
            power = save.computed_link_power() as i64
        )),
    ]
    .spacing(2)
    .align_x(Alignment::End);
    // One line: face, name, Noise and version; the Mega and Giga limits
    // and the Support card; the Mega Weapon; max HP and Link Power at the
    // end.
    let number = |label: String, value: String| -> Element<'a, Action> {
        row![
            text(label).size(TEXT_BODY).style(muted_text_style),
            text(value).size(TEXT_BODY)
        ]
        .spacing(8)
        .into()
    };
    let mut limits = column![row![
        number(t!(lang, "sf3-overview-mega"), param.mega.to_string()),
        number(t!(lang, "sf3-overview-giga"), param.giga.to_string()),
    ]
    .spacing(16)]
    .spacing(6);
    // Like the game's Param box, no Supt line without a Support.
    if let Some(card) = param.support {
        limits = limits.push(number(t!(lang, "sf3-overview-support"), card_name(loaded, card)));
    }
    container(
        row![
            brothers::art(Some(cart), Art::Portrait, save.profile_noise(0), 1.0),
            lines,
            limits,
            container(weapon_body(lang, loaded, save, cart, editing)).width(Fill),
            hp,
        ]
        .spacing(16)
        .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding([10, 12])
    .style(widgets::pane)
    .into()
}

/// One of the Param box's ability lines: its name, gray when it is the
/// Noise Cards' and they are off; its description on hover, and where
/// it comes from.
fn param_ability<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    cart: &rom::Assets,
    a: &tango_gamesupport_sf3_dataview::save::ParamAbility,
    noise_on: bool,
) -> Element<'a, Action> {
    let label = text(abilities::name(cart, abilities::joker(save), a.id)).size(TEXT_BODY);
    let label: Element<'a, Action> = if a.noise && !noise_on {
        label.style(muted_text_style).into()
    } else {
        label.into()
    };
    let description = cart
        .ability(a.id)
        .map(|x| x.description.clone())
        .filter(|d| !d.is_empty());
    let note = a.noise.then(|| {
        if noise_on {
            t!(lang, "sf3-overview-from-noise-cards")
        } else {
            t!(lang, "sf3-overview-from-noise-cards-off")
        }
    });
    let inner = container(label)
        .padding([2, 0])
        .width(Length::Fixed(PARAM_COLUMN_WIDTH));
    folder::detail_popover_with_issue(inner.into(), None, description, None, note)
}

/// The abilities frame: the equipped abilities against the Link Power,
/// a button that shows the game's Param box list of every ability effect
/// (the Noise Cards' gray while off) under them, and the Noise Cards to
/// the right.
fn abilities_frame<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    cart: &rom::Assets,
    param: &Param,
    shown: bool,
) -> Element<'a, Action> {
    let mut left = column![abilities_section(lang, save, cart)].spacing(8);
    let label = if shown {
        t!(lang, "sf3-overview-hide-effects")
    } else {
        t!(lang, "sf3-overview-show-effects")
    };
    left = left.push(
        iced::widget::button(text(label).size(TEXT_CAPTION))
            .padding([3, 10])
            .style(widgets::neutral)
            .on_press(Action::SetOverviewAbilitiesShown(!shown)),
    );
    if shown {
        let lines: Vec<Element<'a, Action>> = param
            .abilities
            .iter()
            .map(|a| param_ability(lang, save, cart, a, param.noise_on))
            .collect();
        if lines.is_empty() {
            left = left.push(caption(t!(lang, "sf3-overview-none")));
        } else {
            let mut grid = column![].spacing(2);
            let mut lines = lines.into_iter();
            while let Some(first) = lines.next() {
                let second: Element<'a, Action> = lines.next().unwrap_or_else(|| Space::new().into());
                grid = grid.push(row![first, second].spacing(12));
            }
            left = left.push(grid);
        }
    }
    let both = row![left, container(noise_section(lang, loaded, save, cart)).width(Fill)]
        .spacing(24)
        .align_y(Alignment::Start);
    container(both)
        .width(Fill)
        .padding([10, 12])
        .style(widgets::pane)
        .into()
}

/// The Mega Weapon: its name (a picker while editing), its Buster levels
/// and what it does.
fn weapon_body<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    cart: &rom::Assets,
    editing: bool,
) -> Element<'a, Action> {
    let equipped = save.mega_weapon();
    let weapons = cart.mega_weapons();
    let name: Element<'a, Action> = if editing {
        let labels: Vec<String> = weapons.iter().map(|w| w.name.clone()).collect();
        let ids: Vec<u16> = weapons.iter().map(|w| w.id).collect();
        let selected = ids.iter().position(|&id| id == equipped).unwrap_or(0);
        edit_choice(labels, selected, Length::Fixed(200.0), move |i| {
            Action::Game(Arc::new(SetMegaWeapon(ids[i])))
        })
    } else {
        let label = cart
            .mega_weapon(equipped)
            .map(|w| w.name.clone())
            .unwrap_or_else(|| format!("{equipped:#06x}"));
        text(label).size(TEXT_BODY).into()
    };
    let mut body = column![field(t!(lang, "sf3-overview-mega-weapon"), name)].spacing(6);
    if !save.mega_weapon_owned(equipped) {
        body = body.push(
            text(t!(lang, "sf3-overview-weapon-not-owned"))
                .size(TEXT_CAPTION)
                .style(|theme: &iced::Theme| text::Style {
                    color: Some(theme.palette().danger),
                }),
        );
    }
    if let Some(w) = cart.mega_weapon(save.mega_weapon_in_battle()) {
        let level = |label: String, n: u8| -> Element<'a, Action> {
            row![
                text(label).size(TEXT_BODY).style(muted_text_style),
                text(n.to_string()).size(TEXT_BODY)
            ]
            .spacing(6)
            .into()
        };
        body = body.push(
            row![
                level(t!(lang, "sf3-overview-weapon-attack"), w.attack),
                level(t!(lang, "sf3-overview-weapon-rapid"), w.rapid),
                level(t!(lang, "sf3-overview-weapon-charge"), w.charge),
            ]
            .spacing(16),
        );
        if !w.description.is_empty() {
            body = body.push(
                text(w.description.replace('\n', " "))
                    .size(TEXT_CAPTION)
                    .style(muted_text_style),
            );
        }
    }
    // The weapon's stand-in Battle Card art (the user's picks) beside it,
    // as the Purposes show theirs; hovered, the bigger picture.
    let art = MEGA_WEAPON_ART
        .get(equipped.wrapping_sub(FIRST_MEGA_WEAPON) as usize)
        .copied()
        .flatten();
    // Zenny Finder: the Results screen's Zenny coins.
    let zenny = (equipped == ZENNY_FINDER).then(|| zenny_art(cart)).flatten();
    let icon = match &zenny {
        Some((_, icons)) => Some(folder::art_icon_handle(icons)),
        None => art.and_then(|a| noise_cards::art_icon(loaded, a)),
    };
    let image = match zenny {
        Some((image, _)) => Some(image),
        None => art.and_then(|a| noise_cards::art_image(loaded, a)),
    };
    let cell = folder::icon_cell(loaded, icon);
    let cell = match image {
        Some(image) => folder::detail_popover_with_issue(cell, Some(image), None, None, None),
        None => cell,
    };
    row![cell, body].spacing(8).align_y(Alignment::Center).into()
}

/// The equipped abilities and their P values, two to a line, against the
/// Link Power.
fn abilities_section<'a>(lang: &LanguageIdentifier, save: &Save, cart: &rom::Assets) -> Element<'a, Action> {
    let joker = abilities::joker(save);
    let equipped: Vec<u16> = save.equipped_abilities().into_iter().filter(|&a| a != 0).collect();
    let p = |id: u16| cart.ability(id).map_or(0, |a| a.capacity as u32);
    let used: u32 = equipped.iter().map(|&id| p(id)).sum();
    let capacity = save.computed_link_power() as u32;
    let total = text(t!(lang, "ability-wave", used = used as i64, capacity = capacity as i64)).size(TEXT_CAPTION);
    let total: Element<'a, Action> = if used > capacity {
        total
            .style(|theme: &iced::Theme| text::Style {
                color: Some(theme.palette().danger),
            })
            .into()
    } else {
        total.style(muted_text_style).into()
    };
    let cell = |id: u16| -> Element<'a, Action> {
        let inner = row![
            text(abilities::name(cart, joker, id)).size(TEXT_BODY),
            text(format!("{}p", p(id))).size(TEXT_CAPTION).style(muted_text_style),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let description = cart
            .ability(id)
            .map(|a| a.description.clone())
            .filter(|d| !d.is_empty());
        folder::detail_popover_with_issue(
            container(inner)
                .padding([2, 0])
                .width(Length::Fixed(ABILITY_COLUMN_WIDTH))
                .into(),
            None,
            description,
            abilities::accent(cart, id),
            None,
        )
    };
    let body: Element<'a, Action> = if equipped.is_empty() {
        caption(t!(lang, "sf3-overview-none"))
    } else {
        let mut grid = column![].spacing(2);
        for pair in equipped.chunks(2) {
            let second: Element<'a, Action> = match pair.get(1) {
                Some(&id) => cell(id),
                None => Space::new().into(),
            };
            grid = grid.push(row![cell(pair[0]), second].spacing(12));
        }
        grid.into()
    };
    column![
        row![text(t!(lang, "save-tab-abilities")).size(TEXT_BODY), total]
            .spacing(8)
            .align_y(Alignment::Center),
        body
    ]
    .spacing(4)
    .into()
}

/// The Noise Cards, a row each as on their tab, then their Noise Hand;
/// gray while Noise Cards are off.
fn noise_section<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    cart: &rom::Assets,
) -> Element<'a, Action> {
    let on = save.noise_cards_on();
    let equipped = noise_cards::packed(save, cart);
    let mut list = column![].spacing(widgets::row_gap());
    for number in &equipped {
        let Some(card) = cart.noise_card(*number as usize) else {
            continue;
        };
        let [suit, icon, rest] = noise_cards::cells(loaded, cart, card);
        let stripe = noise_cards::accent(card);
        let inner = row![
            container(Space::new())
                .width(Length::Fixed(4.0))
                .height(Length::Fixed(ROW_HEIGHT))
                .style(move |_: &iced::Theme| container::Style {
                    background: stripe.filter(|_| on).map(iced::Background::Color),
                    ..Default::default()
                }),
            suit,
            icon,
            rest,
        ]
        .spacing(8)
        .height(Length::Fixed(ROW_HEIGHT))
        .align_y(Alignment::Center);
        let inner: Element<'a, Action> = if on {
            inner.into()
        } else {
            container(inner)
                .style(|theme: &iced::Theme| container::Style {
                    text_color: Some(theme.extended_palette().background.strong.text.scale_alpha(0.55)),
                    ..Default::default()
                })
                .into()
        };
        list = list.push(noise_cards::with_description(loaded, cart, card, None, None, inner));
    }
    if equipped.is_empty() {
        list = list.push(caption(t!(lang, "sf3-overview-none")));
    }
    // Under the cards, the Noise Hand's mark and what it adds.
    let cards: Vec<&rom::NoiseCard> = equipped.iter().filter_map(|&n| cart.noise_card(n as usize)).collect();
    if !cards.is_empty() {
        let hand = noise::noise_hand(&cards);
        let bonus = if hand.bonus.is_empty() {
            t!(lang, "noise-card-hand-no-bonus-row")
        } else {
            hand.bonus
                .iter()
                .map(|&a| abilities::name(cart, abilities::joker(save), a))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let t = text(bonus).size(TEXT_CAPTION);
        list = list.push(
            container(
                row![
                    noise_cards::hand_mark(noise_cards::hand_name(lang, cart, &hand), hand.hand),
                    if on {
                        Element::from(t)
                    } else {
                        Element::from(t.style(muted_text_style))
                    },
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([4, 0]),
        );
    }
    let mut head = row![text(t!(lang, "save-tab-noise-cards")).size(TEXT_BODY)]
        .spacing(8)
        .align_y(Alignment::Center);
    if let Some(off) = off_mark(lang, on) {
        head = head.push(off);
    }
    column![
        container(head).padding(iced::Padding {
            top: 0.0,
            bottom: 4.0,
            ..Default::default()
        }),
        list
    ]
    .into()
}

/// The Purpose Card: each place's owner, art and Purpose, then the
/// bonuses; gray while the card is off.
fn purpose_panel<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    cart: &rom::Assets,
) -> Element<'a, Action> {
    let on = save.purposes_on();
    // Places next to each other with the same Purpose (and the same say
    // in the bonuses) make one row with their count; empty places none.
    let mut groups: Vec<(u8, bool, usize)> = vec![];
    for profile in save.purpose_order() {
        let p = save.profile_purpose(profile);
        if p >= NO_PURPOSE {
            continue;
        }
        let counts = save.on_players_team(profile);
        match groups.last_mut() {
            Some((q, c, n)) if *q == p && *c == counts => *n += 1,
            _ => groups.push((p, counts, 1)),
        }
    }
    let mut list = column![].spacing(widgets::row_gap());
    for (p, counts, n) in groups {
        let name = text(purpose::purpose_name(lang, Some(cart), p))
            .size(TEXT_BODY)
            .width(Fill);
        let name: Element<'a, Action> = if !on || !counts {
            name.style(muted_text_style).into()
        } else {
            name.into()
        };
        let inner = row![
            // As far from the art as from the pane's edge (12 px).
            container(text(format!("{n}×")).size(TEXT_BODY)).padding(iced::Padding {
                right: 4.0,
                ..Default::default()
            }),
            purpose::art_cell(loaded, p),
            name,
        ]
        .spacing(8)
        .height(Length::Fixed(ROW_HEIGHT))
        .align_y(Alignment::Center);
        let issue = (!counts).then(|| t!(lang, "purpose-off-team"));
        list = list.push(folder::detail_popover_with_issue(
            inner.into(),
            purpose::purpose_art_image(loaded, p),
            purpose::purpose_effect(lang, Some(cart), p),
            None,
            issue,
        ));
    }
    let bonuses = purpose::bonus_lines(lang, Some(cart), save);
    if !bonuses.is_empty() {
        let t = text(bonuses.join(", ")).size(TEXT_CAPTION);
        list = list.push(
            container(if on {
                t.into()
            } else {
                Element::from(t.style(muted_text_style))
            })
            .padding([4, 0]),
        );
    }
    panel(t!(lang, "save-tab-purpose"), off_mark(lang, on), list.into())
}

/// A Mega or Giga card's list icon, its name and description on hover;
/// an empty cell without one.
fn class_icon<'a>(loaded: &'a OpenSave, card: Option<u16>) -> Element<'a, Action> {
    let Some(card) = card else {
        return folder::icon_cell(loaded, None);
    };
    let chip = loaded.assets.chip(card as usize);
    let mut description = chip.as_ref().and_then(|c| c.name()).unwrap_or_default();
    if let Some(d) = chip.as_ref().and_then(|c| c.description()) {
        description = format!("{description}\n{d}");
    }
    folder::chip_popover(
        folder::icon_cell(loaded, folder::chip_icon_handle(loaded, card as usize)),
        loaded.chip_images.get(card as usize).cloned().flatten(),
        Some(description),
        None,
    )
}

/// What a Brother row shows besides the name: Brothers alike in all of
/// it share one row, their names joined.
#[derive(PartialEq)]
struct BrotherLook {
    slot: BrotherSlot,
    noise: u8,
    white_card: Option<[u16; 4]>,
    /// Every Mega, then every Giga, in their folder.
    class_cards: Vec<u16>,
    off_in_folder: bool,
}

/// The Megas, then the Gigas, in Brother `slot`'s (1-6) folder, in
/// folder order.
fn class_cards(loaded: &OpenSave, save: &Save, slot: usize) -> Vec<u16> {
    let cards: Vec<u16> = (0..FOLDER_SIZE)
        .map(|i| save.folder_card(FIRST_BROTHER_FOLDER + slot - 1, i))
        .collect();
    let of = |class: ChipClass| {
        cards.iter().copied().filter(move |&c| {
            c != 0 && c != 0xffff && loaded.assets.chip(c as usize).is_some_and(|x| x.class() == class)
        })
    };
    of(ChipClass::Mega).chain(of(ChipClass::Giga)).collect()
}

fn brother_look(loaded: &OpenSave, save: &Save, cart: &rom::Assets, slot: usize) -> BrotherLook {
    let real = save.brother_kind(slot) == REAL_BROTHER;
    let with_profile = matches!(
        save.brother_slot(slot),
        BrotherSlot::Brother | BrotherSlot::OpponentNoise(_)
    );
    BrotherLook {
        slot: save.brother_slot(slot),
        noise: if with_profile { save.profile_noise(slot) } else { 0 },
        white_card: white_cards::holds_profile(save, slot)
            .then(|| white_cards::set_cards(cart, save.profile_white_card(slot))),
        class_cards: if real { class_cards(loaded, save, slot) } else { vec![] },
        off_in_folder: save.has_brother_card(slot) && !save.brother_card_on(slot),
    }
}

/// One row for the Brother slots `slots`, all alike ([`BrotherLook`]):
/// face or card, their names (or what the slots hold, with a count),
/// their White Card and, for real Brothers, the Mega and Giga of their
/// folders.
fn brother_row<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    cart: &rom::Assets,
    slots: &[usize],
    look: &BrotherLook,
) -> Element<'a, Action> {
    let first = slots[0];
    let names = || {
        let names: Vec<String> = slots
            .iter()
            .map(|&s| {
                let name = save.profile_text(s, ProfileText::Name);
                if name.is_empty() {
                    t!(lang, "brother-no-name")
                } else {
                    name
                }
            })
            .collect();
        text(names.join(", ")).size(TEXT_BODY)
    };
    let mut lines = column![].spacing(2);
    // Each slot type drawn as the Brother tab draws it: a Brother's Noise
    // face (one screen pixel per picture pixel), an Opponent Noise's or a
    // server's card from the Brother screen.
    let face: Element<'a, Action> = match look.slot {
        BrotherSlot::Brother => {
            lines = lines
                .push(names())
                .push(caption(brothers::noise_label(lang, look.noise)));
            brothers::art(Some(cart), Art::Portrait, look.noise, 1.0 / widgets::pixel_scale())
        }
        BrotherSlot::OpponentNoise(_) => {
            lines = lines.push(names()).push(caption(format!(
                "{} · {}",
                t!(lang, "brother-slot-opponent-noise"),
                brothers::noise_label(lang, look.noise)
            )));
            brothers::opponent_card(Some(cart), look.noise)
        }
        BrotherSlot::Server(server) => {
            lines = lines
                .push(text(brothers::server_kind_label(lang, server >= FIRST_METEOR_SERVER)).size(TEXT_BODY))
                .push(caption(brothers::server_level_label(lang, Some(cart), server)));
            brothers::access_card(Some(cart), server)
        }
        _ => {
            lines = lines.push(
                text(brothers::kind_label(lang, save.brother_kind(first)))
                    .size(TEXT_BODY)
                    .style(muted_text_style),
            );
            Space::new().into()
        }
    };
    if look.off_in_folder {
        lines = lines.push(caption(t!(lang, "sf3-overview-off-in-folder")));
    }
    // One column as wide as a Brother screen card (80 px) for the
    // Opponent Noise and server cards; Brothers and empty slots put the
    // count of slots the row stands for there, a Brother's face pushed to
    // its right edge, lined up with the cards' edge.
    // The cards are drawn whole (80 px), but their last columns are
    // transparent: a Brother's face ends where they visibly end.
    let (card_width, visible_width) = cart.access_card(false).map_or((80, 80), |p| {
        let visible = p
            .enumerate_pixels()
            .filter(|(_, _, px)| px.0[3] != 0)
            .map(|(x, _, _)| x + 1)
            .max()
            .unwrap_or(p.width());
        (p.width(), visible)
    });
    let scale = widgets::pixel_scale();
    let column_width = Length::Fixed(card_width as f32 / scale);
    let face: Element<'a, Action> = match look.slot {
        BrotherSlot::OpponentNoise(_) | BrotherSlot::Server(_) => container(face).width(column_width).into(),
        _ => row![
            // The count halfway between the pane's edge (12 px of padding
            // before this column) and the face.
            Space::new().width(Fill),
            text(format!("{}×", slots.len())).size(TEXT_BODY),
            Space::new().width(Fill),
            Space::new().width(Length::Fixed(12.0)),
            face,
            Space::new().width(Length::Fixed((card_width - visible_width) as f32 / scale)),
        ]
        .width(column_width)
        .align_y(Alignment::Center)
        .into(),
    };
    let mut r = row![face, container(lines).width(Fill)]
        .spacing(10)
        .align_y(Alignment::Center);
    // The White Cards in one column whatever comes after them: the Megas
    // and Gigas in a fixed-width cell after, empty for an Opponent Noise.
    if let Some(cards) = look.white_card {
        r = r.push(white_cards::art_grid(loaded, cards));
    }
    let icons = row(look.class_cards.iter().map(|&c| class_icon(loaded, Some(c)))).spacing(4);
    r = r.push(container(icons).width(Length::Fixed(CLASS_CELL_WIDTH)));
    container(r).padding([4, 0]).width(Fill).into()
}

fn brothers_panel<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    cart: &rom::Assets,
) -> Element<'a, Action> {
    let mut groups: Vec<(Vec<usize>, BrotherLook)> = vec![];
    for slot in 1..=6 {
        let look = brother_look(loaded, save, cart, slot);
        match groups.iter_mut().find(|(_, l)| *l == look) {
            Some((slots, _)) => slots.push(slot),
            None => groups.push((vec![slot], look)),
        }
    }
    let mut list = column![].spacing(4);
    for (slots, look) in &groups {
        list = list.push(brother_row(lang, loaded, save, cart, slots, look));
    }
    panel(t!(lang, "save-tab-brothers"), None, list.into())
}

fn body<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, editing: bool, shown: bool) -> Element<'a, Action> {
    let (Some(save), Some(cart)) = (save_of(loaded), cart_of(loaded)) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let param = save.param(cart);
    let left = column![
        profile_panel(lang, loaded, save, cart, &param, editing),
        abilities_frame(lang, loaded, save, cart, &param, shown),
    ]
    .spacing(style::PANE_GAP)
    .width(Length::FillPortion(1));
    let right = column![
        brothers_panel(lang, loaded, save, cart),
        purpose_panel(lang, loaded, save, cart),
    ]
    .spacing(style::PANE_GAP)
    .width(Length::FillPortion(1));
    row![left, right]
        .spacing(style::PANE_GAP)
        .width(Fill)
        .align_y(Alignment::Start)
        .into()
}

pub fn render<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, shown: bool) -> Element<'a, Action> {
    body(lang, loaded, false, shown)
}

/// While editing, the Mega Weapon is picked here; the rest is edited on
/// its own tab.
pub fn render_edit<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, shown: bool) -> Element<'a, Action> {
    body(lang, loaded, true, shown)
}

/// The tab as text: the profile, the Param box, the Mega Weapon, the
/// abilities, Noise Cards, Purposes and Brothers.
pub fn as_text(lang: &LanguageIdentifier, loaded: &OpenSave) -> Option<String> {
    let (save, cart) = (save_of(loaded)?, cart_of(loaded)?);
    let param = save.param(cart);
    let joker = abilities::joker(save);
    let mut out = String::new();
    out.push_str(&format!(
        "{}\t{}\t{}\n",
        save.profile_text(0, ProfileText::Name),
        brothers::noise_label(lang, save.profile_noise(0)),
        brothers::version_label(lang, save.profile_version(0)),
    ));
    out.push_str(&format!("{}\t{}\n", t!(lang, "sf3-overview-max-hp"), param.max_hp));
    out.push_str(&format!(
        "{} {}\t{} {}\n",
        t!(lang, "sf3-overview-mega"),
        param.mega,
        t!(lang, "sf3-overview-giga"),
        param.giga
    ));
    if let Some(id) = param.support {
        out.push_str(&format!(
            "{}\t{}\n",
            t!(lang, "sf3-overview-support"),
            abilities::name(cart, joker, id)
        ));
    }
    let lines: Vec<String> = param
        .abilities
        .iter()
        .filter(|a| !a.noise || param.noise_on)
        .map(|a| abilities::name(cart, joker, a.id))
        .collect();
    out.push_str(&format!("{}\n", lines.join(", ")));
    if let Some(w) = cart.mega_weapon(save.mega_weapon()) {
        out.push_str(&format!(
            "{}\t{}\t{}/{}/{}\n",
            t!(lang, "sf3-overview-mega-weapon"),
            w.name,
            w.attack,
            w.rapid,
            w.charge
        ));
    }
    out.push('\n');
    out.push_str(&abilities::as_text(loaded).unwrap_or_default());
    if let Some(noise) = noise_cards::as_text(lang, loaded) {
        out.push('\n');
        out.push_str(&noise);
    }
    if let Some(p) = purpose::as_text(lang, loaded) {
        out.push('\n');
        out.push_str(&p);
    }
    out.push('\n');
    for slot in 1..=6 {
        let name = save.profile_text(slot, ProfileText::Name);
        out.push_str(&format!(
            "{}\t{}\t{}\n",
            t!(lang, "brother-slot", slot = slot as i64),
            if save.brother_kind(slot) == REAL_BROTHER {
                name
            } else {
                brothers::kind_label(lang, save.brother_kind(slot))
            },
            brothers::noise_label(lang, save.profile_noise(slot)),
        ));
    }
    Some(out)
}
