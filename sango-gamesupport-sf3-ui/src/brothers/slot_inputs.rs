//! A Brother slot's pickers: its type, its server (on the page and on
//! the card) and its Opponent Noise record.

use std::sync::Arc;

use iced::{Element, Length};
use sango_gamesupport_common_ui::editor::view::{edit_choice, Action};
use sango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use sango_gamesupport_common_ui::t;
use sango_gamesupport_common_ui::widgets;
use sango_gamesupport_sf3_dataview::edit::{SetBrotherKind, SetBrotherOpponentNoise, SetBrotherServer};
use sango_gamesupport_sf3_dataview::rom;
use sango_gamesupport_sf3_dataview::save::{
    BrotherSlot, Save, FIRST_METEOR_SERVER, NUM_OPPONENT_NOISE, NUM_SERVERS, SLOT_EMPTY, SLOT_OPPONENT_NOISE,
    SLOT_PENDING, SLOT_REAL_BROTHER, SLOT_SERVER,
};
use sweeten::widget::pick_list;
use unic_langid::LanguageIdentifier;

use super::inputs::TEXT_FIELD_WIDTH;
use super::labels::{kind_label, server_label};
use super::noise::{noise_label, pick_by_label, CARD_NOISE_PADDING};
use super::signs::rogue_player;

/// What a Brother slot can be made to hold, in the picker's order. A
/// pending or unknown kind only the game makes is listed while the slot
/// holds it.
const SLOT_KINDS: [u8; 4] = [SLOT_EMPTY, SLOT_REAL_BROTHER, SLOT_SERVER, SLOT_OPPONENT_NOISE];

fn slot_kind_label(lang: &LanguageIdentifier, kind: u8) -> String {
    match kind {
        SLOT_EMPTY | SLOT_PENDING | SLOT_REAL_BROTHER | SLOT_SERVER | SLOT_OPPONENT_NOISE => kind_label(lang, kind),
        _ => t!(lang, "brother-slot-other", kind = kind as i64),
    }
}

/// The servers Brother slot `slot` can take: those no other slot holds
/// (the game's Brother screen refuses a second).
fn free_servers(save: &Save, slot: usize) -> Vec<u8> {
    let taken = save.servers_in_slots(slot);
    (1..=NUM_SERVERS).filter(|s| !taken.contains(s)).collect()
}

/// The owned Opponent Noise records no other slot holds.
pub(super) fn free_opponent_noise(save: &Save, slot: usize) -> Vec<usize> {
    let taken = save.opponent_noise_in_slots(slot);
    (0..NUM_OPPONENT_NOISE).filter(|n| !taken.contains(n) && save.opponent_noise(*n).is_some()).collect()
}

/// The slot's type picker. The profile stays: a server slot takes the
/// first free server, an Opponent Noise slot waits for a record. BCD
/// Access Port is offered only while fewer than 3 other slots hold one.
pub(super) fn slot_kind_input<'a>(lang: &LanguageIdentifier, save: &Save, slot: usize) -> Element<'a, Action> {
    let current = save.brother_kind(slot);
    let mut kinds = SLOT_KINDS.to_vec();
    if !save.server_slot_free(slot) {
        kinds.retain(|&k| k != SLOT_SERVER);
    }
    // A Rogue Mega Man can't have Brothers or Opponent Noise: neither is
    // offered, but a slot that already is one keeps its own, in its place.
    if rogue_player(save) {
        kinds.retain(|&k| k == current || (k != SLOT_REAL_BROTHER && k != SLOT_OPPONENT_NOISE));
    }
    if !kinds.contains(&current) {
        kinds.push(current);
    }
    let labels = kinds.iter().map(|&k| slot_kind_label(lang, k)).collect();
    let selected = kinds.iter().position(|&k| k == current).unwrap_or(0);
    edit_choice(labels, selected, Length::Fixed(TEXT_FIELD_WIDTH), move |i| {
        let to = Save::settable_kind(kinds[i]).unwrap_or(BrotherSlot::Other(kinds[i]));
        Action::Game(Arc::new(SetBrotherKind(slot, to)))
    })
}

/// A server slot's server picker: the servers no other slot holds.
pub(super) fn server_input<'a>(
    lang: &LanguageIdentifier,
    cart: Option<&rom::Assets>,
    save: &Save,
    slot: usize,
    server: u8,
) -> Element<'a, Action> {
    let mut servers = free_servers(save, slot);
    if !servers.contains(&server) {
        servers.insert(0, server);
    }
    let labels = servers.iter().map(|&s| server_label(lang, cart, s)).collect();
    let selected = servers.iter().position(|&s| s == server).unwrap_or(0);
    edit_choice(labels, selected, Length::Fixed(TEXT_FIELD_WIDTH), move |i| {
        Action::Game(Arc::new(SetBrotherServer(slot, servers[i])))
    })
}

/// A server's level and name without its kind ("LV1 Taurus"), as its
/// card shows them beside "Satellite Server" or "Meteor Server".
pub(crate) fn server_level_label(lang: &LanguageIdentifier, cart: Option<&rom::Assets>, server: u8) -> String {
    let level = if server < FIRST_METEOR_SERVER {
        server
    } else {
        server - FIRST_METEOR_SERVER + 1
    };
    let level = t!(lang, "brother-server-level", level = level as i64);
    match cart.and_then(|c| c.server_name(server)) {
        Some(name) => t!(lang, "brother-server-named", server = level, name = name.to_string()),
        None => level,
    }
}

/// "Satellite Server" or "Meteor Server".
pub(crate) fn server_kind_label(lang: &LanguageIdentifier, meteor: bool) -> String {
    if meteor {
        t!(lang, "brother-server-meteor-kind")
    } else {
        t!(lang, "brother-server-satellite-kind")
    }
}

/// The server a slot holding `server` takes when it switches to the
/// Meteor (`meteor`) or Satellite Servers: the same level if no other
/// slot holds it, else the first free level of that kind; `None` when
/// none is free.
fn switched_server(save: &Save, slot: usize, server: u8, meteor: bool) -> Option<u8> {
    let level = if server < FIRST_METEOR_SERVER { server } else { server - FIRST_METEOR_SERVER + 1 };
    let range = if meteor { FIRST_METEOR_SERVER..=NUM_SERVERS } else { 1..=FIRST_METEOR_SERVER - 1 };
    let free = free_servers(save, slot);
    let same = if meteor { FIRST_METEOR_SERVER + level - 1 } else { level };
    if range.contains(&same) && free.contains(&same) {
        return Some(same);
    }
    free.into_iter().find(|s| range.contains(s))
}

/// A server card's Satellite / Meteor Server picker, at the card line's
/// size; switching keeps the level where it can ([`switched_server`]).
pub(super) fn card_server_kind_input<'a>(lang: &LanguageIdentifier, save: &Save, slot: usize, server: u8) -> Element<'a, Action> {
    let meteor = server >= FIRST_METEOR_SERVER;
    let labels = vec![server_kind_label(lang, false), server_kind_label(lang, true)];
    let targets = [
        switched_server(save, slot, server, false),
        switched_server(save, slot, server, true),
    ];
    pick_by_label(labels, Some(server_kind_label(lang, meteor)), move |i| match targets[i] {
        Some(to) if to != server => Action::Game(Arc::new(SetBrotherServer(slot, to))),
        _ => Action::Game(Arc::new(crate::noise_cards::Unchanged)),
    })
    .padding(CARD_NOISE_PADDING)
    .text_size(TEXT_BODY)
    .into()
}

/// One server in a card's level picker, compared by server.
#[derive(Clone)]
struct ServerChoice {
    server: u8,
    label: String,
}

impl PartialEq for ServerChoice {
    fn eq(&self, other: &Self) -> bool {
        self.server == other.server
    }
}

impl std::fmt::Display for ServerChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// A server card's compact level picker, in the Noise picker's place and
/// size: the levels of its kind (Satellite or Meteor) no other slot holds.
pub(super) fn card_server_input<'a>(
    lang: &LanguageIdentifier,
    cart: Option<&rom::Assets>,
    save: &Save,
    slot: usize,
    server: u8,
) -> Element<'a, Action> {
    let meteor = server >= FIRST_METEOR_SERVER;
    let mut servers: Vec<u8> = free_servers(save, slot)
        .into_iter()
        .filter(|&s| (s >= FIRST_METEOR_SERVER) == meteor)
        .collect();
    if !servers.contains(&server) {
        servers.push(server);
        servers.sort_unstable();
    }
    let choice = |s: u8| ServerChoice { server: s, label: server_level_label(lang, cart, s) };
    let choices: Vec<ServerChoice> = servers.into_iter().map(choice).collect();
    // Without the room a pick list adds before its arrow (its left padding
    // counted twice), so it clears the card's title at 175%.
    crate::flow::trim(
        pick_list(choices, Some(choice(server)), move |c: ServerChoice| {
            Action::Game(Arc::new(SetBrotherServer(slot, c.server)))
        })
        .style(widgets::chunky_pick_list)
        .padding(CARD_NOISE_PADDING)
        .text_size(TEXT_CAPTION + 1.0),
        CARD_NOISE_PADDING[1],
    )
}

/// An Opponent Noise record's line in the picker: its name and Noise.
fn opponent_noise_label(lang: &LanguageIdentifier, save: &Save, n: usize) -> String {
    match save.opponent_noise(n) {
        Some(o) => format!("{} ({})", o.name, noise_label(lang, o.noise)),
        None => format!("#{}", n + 1),
    }
}

/// An Opponent Noise slot's record picker: the owned records no other
/// slot holds, none picked while the slot holds none of them.
pub(super) fn opponent_noise_input<'a>(lang: &LanguageIdentifier, save: &Save, slot: usize, n: usize) -> Element<'a, Action> {
    let records = free_opponent_noise(save, slot);
    let labels: Vec<String> = records.iter().map(|&r| opponent_noise_label(lang, save, r)).collect();
    let current = records.iter().position(|&r| r == n).map(|i| labels[i].clone());
    pick_by_label(labels, current, move |i| Action::Game(Arc::new(SetBrotherOpponentNoise(slot, records[i]))))
        .placeholder(t!(lang, "brother-opponent-noise-pick"))
        .padding(style::CONTROL_PADDING)
        .text_size(TEXT_BODY)
        .width(Length::Fixed(TEXT_FIELD_WIDTH))
        .into()
}
