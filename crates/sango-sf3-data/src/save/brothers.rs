//! The six Brother slots: what kind each is, the BCD Access Port servers
//! and Opponent Noise records they hold, their Brother cards and the
//! folder screen's White Card switch, and copying and pasting a Brother.

use super::*;

/// A profile's player ID, the same place in every profile.
pub(super) const PROFILE_PLAYER_ID: usize = 0x454;
/// The profile fields a Brother paste leaves as the target has them,
/// (offset, length): the Brothers tab edits each in a section of its own
/// (owner, 2026-12-04): Purpose effect, boss times, White Card set and
/// the Brother folder.
const PASTE_KEEPS: [(usize, usize); 4] = [
    (PROFILE_PURPOSE, 1),
    (PROFILE_BOSS_TIMES, 4 * NUM_BOSS_TIMES),
    (PROFILE_WHITE_CARD, 1),
    (PROFILE_FOLDER, 2 * FOLDER_SIZE),
];
/// What [`Save::copy_brother`] puts before the profile: the slot's kind,
/// what it holds (u16) and whether it was Mega Man's.
const COPY_HEADER: usize = 4;
/// The most Brother slots that can hold a BCD Access Port server at once.
pub const MAX_SERVER_SLOTS: usize = 3;

/// The six Brother slots, 0x1c bytes each; byte +0 is the slot's kind
/// ([`BrotherSlot`]), +6 what a server or Opponent Noise slot holds
/// (RE notes `docs/save.md`, "Brother slots").
pub(super) const BROTHER_SLOTS: usize = 0x3948;
pub(super) const BROTHER_SLOT_SIZE: usize = 0x1c;
pub(super) const SLOT_HOLDS: usize = 6;
/// Per Brother slot, 4 bytes: the Brother card's ID base (u16 0x500) and
/// whether the slot is used (u8), set for every kind (`func_02028ccc`).
pub(super) const BROTHER_CARDS: usize = 0xc7c;
const BROTHER_CARD_BASE: u16 = 0x500;
/// After the 6 Brother card entries: the folder screen's White Card
/// switch ([`Save::player_white_card_on`]).
pub(super) const WHITE_CARD_ON: usize = BROTHER_CARDS + 0x18;
/// A real Brother's +0x64 (u16): 1 once it is a Brother (if it was 0).
/// On Mega Man's own profile it does nothing but take Rogue Noise away
/// ([`Save::player_brother_mark`]).
pub(super) const PROFILE_BROTHER_MARK: usize = 0x64;
/// The BCD Access Port servers: 1-32 Satellite Server LV1-32, 33-56
/// Meteor Server LV1-24.
pub const NUM_SERVERS: u8 = 56;
pub const FIRST_METEOR_SERVER: u8 = 33;
/// Server s's game flags: unlocked (0x196f + s), and in a Brother slot
/// (0x17c0 + s - 1; the game's Brother screen won't take a server whose
/// flag is set).
const SERVER_UNLOCKED_FLAG: usize = 0x196f;
const SERVER_IN_SLOT_FLAG: usize = 0x17c0 - 1;

/// What a Brother slot holds (its kind byte, RE notes `docs/save.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrotherSlot {
    /// Kind 0.
    Empty,
    /// Kind 1: a Wi-Fi Brother Band waiting for the other player's data.
    Pending,
    /// Kind 2: a real Brother, the only kind that gives Link Power, a
    /// Mega and Giga card, a Purpose and boss times.
    Brother,
    /// Kind 3: a BCD Access Port server (1-56). Its Brother card offers
    /// cards from the server's list.
    Server(u8),
    /// Kind 4: an Opponent Noise record (0-7, item 0x100e + n; anything
    /// else when none was picked yet). The profile lends its Noise form
    /// and White Card.
    OpponentNoise(usize),
    /// A kind byte the game doesn't make.
    Other(u8),
}

// The Brother slot kind bytes: byte +0 of each Brother slot, the byte
// [`BrotherSlot`] decodes (RE notes `docs/save.md`, "Brother slots").
/// Kind 0: an empty slot.
pub const SLOT_EMPTY: u8 = 0;
/// Kind 1: a Wi-Fi Brother Band waiting for the other player's data.
/// Only the game makes it.
pub const SLOT_PENDING: u8 = 1;
/// Kind 2: a real Brother, the only kind that gives Link Power, a Mega
/// and Giga card, a Purpose and boss times.
pub const SLOT_REAL_BROTHER: u8 = 2;
/// Kind 3: a BCD Access Port server (1-56, the byte at +6).
pub const SLOT_SERVER: u8 = 3;
/// Kind 4: an Opponent Noise record (item 0x100e + n, the u16 at +6),
/// which lends its Noise form and White Card.
pub const SLOT_OPPONENT_NOISE: u8 = 4;

impl Save {
    /// The folder screen's White Card switch (save +0xc94, 1 on, 0 off;
    /// RJ US ov112 `func_0202c62c` writes it, `func_0202c734` reads it):
    /// off, Mega Man's own White Card cards stay out of his folder
    /// (`func_0202c684`) while his set is kept. One switch for all folders.
    pub fn player_white_card_on(&self) -> bool {
        self.data[WHITE_CARD_ON] != 0
    }

    pub fn set_player_white_card_on(&mut self, on: bool) {
        self.data[WHITE_CARD_ON] = on as u8;
        self.edited = true;
    }

    /// Brother slot `slot`'s kind byte (1-6), see [`BrotherSlot`].
    pub fn brother_kind(&self, slot: usize) -> u8 {
        self.data[Self::brother_slot_at(slot)]
    }

    /// The Brother slots (1-6) whose kind byte is `kind` ([`SLOT_REAL_BROTHER`]
    /// ...), in slot order.
    pub fn slots_of_kind(&self, kind: u8) -> impl Iterator<Item = usize> + Clone + '_ {
        (1..=6).filter(move |&slot| self.brother_kind(slot) == kind)
    }

    fn brother_slot_at(slot: usize) -> usize {
        BROTHER_SLOTS + (slot - 1) * BROTHER_SLOT_SIZE
    }

    /// Where Brother slot `slot` (1-6) keeps what it holds: a server's
    /// number (u8) or an Opponent Noise item (u16).
    fn slot_holds_at(slot: usize) -> usize {
        Self::brother_slot_at(slot) + SLOT_HOLDS
    }

    /// What Brother slot `slot` (1-6) holds.
    pub fn brother_slot(&self, slot: usize) -> BrotherSlot {
        let at = Self::brother_slot_at(slot);
        match self.data[at] {
            SLOT_EMPTY => BrotherSlot::Empty,
            SLOT_PENDING => BrotherSlot::Pending,
            SLOT_REAL_BROTHER => BrotherSlot::Brother,
            SLOT_SERVER => BrotherSlot::Server(self.data[at + SLOT_HOLDS]),
            SLOT_OPPONENT_NOISE => BrotherSlot::OpponentNoise(
                u16_at(&self.data, at + SLOT_HOLDS).wrapping_sub(FIRST_OPPONENT_NOISE_ITEM) as usize,
            ),
            kind => BrotherSlot::Other(kind),
        }
    }

    /// Whether server `server` (1-56) is unlocked; the game's Brother
    /// screen only takes unlocked ones.
    pub fn server_unlocked(&self, server: u8) -> bool {
        (1..=NUM_SERVERS).contains(&server) && self.flag(SERVER_UNLOCKED_FLAG + server as usize)
    }

    /// The kind of slot to make, in [`Save::set_brother_kind`].
    fn kind_byte(kind: BrotherSlot) -> Option<u8> {
        match kind {
            BrotherSlot::Empty => Some(SLOT_EMPTY),
            BrotherSlot::Brother => Some(SLOT_REAL_BROTHER),
            BrotherSlot::Server(_) => Some(SLOT_SERVER),
            BrotherSlot::OpponentNoise(_) => Some(SLOT_OPPONENT_NOISE),
            BrotherSlot::Pending | BrotherSlot::Other(_) => None,
        }
    }

    /// The kind [`Save::set_brother_kind`] makes for kind byte `kind`, holding
    /// nothing yet (the setter picks the server or record): the inverse of
    /// [`Save::kind_byte`]. `None` for a kind only the game makes.
    pub fn settable_kind(kind: u8) -> Option<BrotherSlot> {
        match kind {
            SLOT_EMPTY => Some(BrotherSlot::Empty),
            SLOT_REAL_BROTHER => Some(BrotherSlot::Brother),
            SLOT_SERVER => Some(BrotherSlot::Server(0)),
            SLOT_OPPONENT_NOISE => Some(BrotherSlot::OpponentNoise(0)),
            _ => None,
        }
    }

    /// Change what kind of thing Brother slot `slot` (1-6) holds, and only
    /// that: the profile (shared by every kind: name, Noise, White Card,
    /// folder ...) stays as it is.
    /// - The slot's Brother card entry is marked used, or unused for an
    ///   empty slot.
    /// - An emptied slot's team byte goes to 0, so the Purpose its
    ///   profile keeps no longer counts.
    /// - A server slot leaving gives up its server's in-a-slot flag.
    /// - A new server slot takes the first server no other slot holds,
    ///   and its team byte goes to 0 (a server is in no team).
    /// - A new Opponent Noise slot holds no record until one is picked
    ///   ([`Save::set_brother_opponent_noise`]), which is when its
    ///   profile takes the record's values. Its team byte goes to 0: an
    ///   Opponent Noise is in no team, so its Purpose never counts. A
    ///   Noise form it can't have (none, Rogue) becomes Libra.
    /// - A new Brother is marked as one (+0x64, if 0), its team byte goes
    ///   to 1, and it joins the end of the Purpose Card's order if it
    ///   isn't in it.
    ///
    /// Only the kind of `kind` counts, not what it holds. Nothing changes
    /// when the slot is of that kind already, or for
    /// [`BrotherSlot::Pending`] and [`BrotherSlot::Other`], which only the
    /// game makes.
    pub fn set_brother_kind(&mut self, slot: usize, kind: BrotherSlot) {
        let Some(byte) = Self::kind_byte(kind) else {
            return;
        };
        if !(1..=6).contains(&slot) || self.brother_kind(slot) == byte {
            return;
        }
        let at = Self::brother_slot_at(slot);
        if let BrotherSlot::Server(server) = self.brother_slot(slot) {
            self.release_server(server);
        }
        self.data[at] = byte;
        match kind {
            BrotherSlot::Brother => {
                self.mark_brother(slot);
                self.set_profile_team_bonus(slot, true);
                let mut order = self.purpose_order();
                if !order.contains(&slot) {
                    order.push(slot);
                    self.set_purpose_order(&order);
                }
            }
            BrotherSlot::Server(_) => {
                let taken = self.servers_in_slots(slot);
                let server = (1..=NUM_SERVERS).find(|s| !taken.contains(s)).unwrap_or(1);
                self.data[at + SLOT_HOLDS] = server;
                self.set_flag(SERVER_IN_SLOT_FLAG + server as usize, true);
                self.set_profile_team_bonus(slot, false);
            }
            BrotherSlot::OpponentNoise(_) => {
                put_u16(&mut self.data, at + SLOT_HOLDS, NO_OPPONENT_NOISE);
                let profile = Self::profile(slot);
                self.set_profile_team_bonus(slot, false);
                if !OPPONENT_NOISE_FORMS.contains(&self.data[profile + PROFILE_NOISE]) {
                    self.data[profile + PROFILE_NOISE] = *OPPONENT_NOISE_FORMS.start();
                }
            }
            // An emptied slot keeps its profile, Purpose and place in the
            // card's order, and the game goes on counting that Purpose
            // while the team byte is set (it doesn't look at the slot):
            // out of the team, as a server or an Opponent Noise.
            BrotherSlot::Empty => self.set_profile_team_bonus(slot, false),
            _ => {}
        }
        let card = Self::brother_card_at(slot);
        if byte == SLOT_EMPTY {
            self.data[card..card + 4].fill(0);
        } else {
            put_u16(&mut self.data, card, BROTHER_CARD_BASE);
            self.data[card + 2] = 1;
        }
        self.edited = true;
    }

    /// Whether Mega Man's own profile carries the Brother mark (+0x64 is
    /// 1). With it the game sets a saved Rogue Noise to No Noise each time
    /// it works out his Link Power, whatever the Brother slots hold (RJ US
    /// `0x02027fe4`).
    pub fn player_brother_mark(&self) -> bool {
        u16_at(&self.data, Self::profile(0) + PROFILE_BROTHER_MARK) == 1
    }

    pub fn set_player_brother_mark(&mut self, on: bool) {
        put_u16(&mut self.data, Self::profile(0) + PROFILE_BROTHER_MARK, on as u16);
        self.edited = true;
    }

    /// Clear Mega Man's own Brother mark if he has Rogue Noise, which the
    /// game would take away with it. With any other form it stays as is.
    pub(super) fn keep_rogue_noise(&mut self) {
        if self.profile_noise(0) == NOISE_ROGUE && self.player_brother_mark() {
            self.set_player_brother_mark(false);
        }
    }

    /// Mark profile `profile` (1-6) as a Brother's (+0x64 = 1), unless it
    /// is marked already.
    fn mark_brother(&mut self, profile: usize) {
        let at = Self::profile(profile) + PROFILE_BROTHER_MARK;
        if self.data[at] == 0 {
            self.data[at] = 1;
        }
    }

    /// Where Brother slot `slot`'s (1-6) Brother card entry is
    /// ([`BROTHER_CARDS`]: ID base u16, then the on byte).
    fn brother_card_at(slot: usize) -> usize {
        BROTHER_CARDS + 4 * (slot - 1)
    }

    /// Whether Brother slot `slot` (1-6) has a Brother card entry
    /// ([`BROTHER_CARDS`], set for every kind but empty), so the folder
    /// screen can turn its card on or off.
    pub fn has_brother_card(&self, slot: usize) -> bool {
        (1..=6).contains(&slot) && u16_at(&self.data, Self::brother_card_at(slot)) != 0
    }

    /// The folder screen's switch for Brother slot `slot`'s card (entry
    /// +2, 1 on): off, the Brother card stays out of every folder (RJ US
    /// `func_0202c6fc`; ov112 writes it with `func_0202c618`).
    pub fn brother_card_on(&self, slot: usize) -> bool {
        self.has_brother_card(slot) && self.data[Self::brother_card_at(slot) + 2] != 0
    }

    pub fn set_brother_card_on(&mut self, slot: usize, on: bool) {
        if self.has_brother_card(slot) {
            self.data[Self::brother_card_at(slot) + 2] = on as u8;
            self.edited = true;
        }
    }

    /// Whether Brother slot `slot` (1-6) can be a server slot: it is one,
    /// or fewer than [`MAX_SERVER_SLOTS`] other slots are.
    pub fn server_slot_free(&self, slot: usize) -> bool {
        self.brother_kind(slot) == SLOT_SERVER
            || self.slots_of_kind(SLOT_SERVER).filter(|&s| s != slot).count() < MAX_SERVER_SLOTS
    }

    /// Whether Brother slot `slot` can be made a real Brother (kind 2) or
    /// an Opponent Noise (kind 4): it is one already, or Mega Man doesn't
    /// have Rogue Noise, which the game allows neither with.
    pub fn brother_slot_allowed(&self, slot: usize) -> bool {
        self.brother_or_opponent(slot) || self.profile_noise(0) != NOISE_ROGUE
    }

    /// Whether Brother slot `slot` holds a real Brother or an Opponent
    /// Noise: the two kinds whose profile the game reads, and the two a
    /// Rogue Mega Man can't have.
    pub fn brother_or_opponent(&self, slot: usize) -> bool {
        matches!(self.brother_kind(slot), SLOT_REAL_BROTHER | SLOT_OPPONENT_NOISE)
    }

    /// A copy of profile `profile` (0 Mega Man's, 1-6 a Brother slot's)
    /// for [`Save::paste_brother`]: the slot's kind and what it holds
    /// (Mega Man's as a real Brother's), then the whole profile.
    pub fn copy_brother(&self, profile: usize) -> Vec<u8> {
        let (kind, holds) = if profile == 0 {
            (SLOT_REAL_BROTHER, 0)
        } else {
            let at = Self::brother_slot_at(profile);
            (self.data[at], u16_at(&self.data, at + SLOT_HOLDS))
        };
        let mut copy = vec![kind, holds as u8, (holds >> 8) as u8, (profile == 0) as u8];
        let at = Self::profile(profile);
        copy.extend_from_slice(&self.data[at..at + PROFILE_SIZE]);
        copy
    }

    /// Whether [`Save::paste_brother`] can put `copy` in slot `slot`:
    /// Mega Man's profile (0), or a Brother slot, a server only while the
    /// slot can be one, a real Brother or Opponent Noise only while Mega
    /// Man isn't Rogue.
    pub fn can_paste_brother(&self, slot: usize, copy: &[u8]) -> bool {
        copy.len() == COPY_HEADER + PROFILE_SIZE
            && (slot == 0
                || (1..=6).contains(&slot)
                    && (copy[0] != SLOT_SERVER || self.server_slot_free(slot))
                    && (!matches!(copy[0], SLOT_REAL_BROTHER | SLOT_OPPONENT_NOISE) || self.brother_slot_allowed(slot)))
    }

    /// Write a copy's profile over profile `profile`, keeping the
    /// target's own fields at `kept` (offset, length) and the ones every
    /// paste keeps ([`PASTE_KEEPS`]).
    fn paste_profile(&mut self, profile: usize, copy: &[u8], kept: &[(usize, usize)]) {
        let at = Self::profile(profile);
        let kept: Vec<(usize, Vec<u8>)> = kept
            .iter()
            .chain(PASTE_KEEPS.iter())
            .map(|&(off, len)| (off, self.data[at + off..at + off + len].to_vec()))
            .collect();
        self.data[at..at + PROFILE_SIZE].copy_from_slice(&copy[COPY_HEADER..]);
        for (off, bytes) in kept {
            self.data[at + off..at + off + bytes.len()].copy_from_slice(&bytes);
        }
    }

    /// Paste a copy over Mega Man's own profile: everything but what is
    /// his alone, his player ID, game version, the Link Power fields the
    /// game recomputes (+0x60-0x63), the Brother mark and the team byte,
    /// and what every paste keeps ([`PASTE_KEEPS`]).
    fn paste_over_player(&mut self, copy: &[u8]) {
        self.paste_profile(
            0,
            copy,
            &[
                (PROFILE_PLAYER_ID, PLAYER_ID_SIZE),
                (PROFILE_VERSION, 1),
                (ProfileNumber::LinkPowerShown.offset(), 4),
                (PROFILE_BROTHER_MARK, 1),
                (PROFILE_TEAM_BONUS, 1),
            ],
        );
        self.edited = true;
    }

    /// Paste a [`Save::copy_brother`] copy into Brother slot `slot` (over
    /// Mega Man's profile with 0, see [`Save::paste_over_player`]): its
    /// kind ([`Save::set_brother_kind`]), then the whole profile, team byte
    /// included, but the slot keeps its own player ID (+0x454) and what
    /// every paste keeps ([`PASTE_KEEPS`]). A server
    /// or Opponent Noise record another slot holds isn't taken twice: the
    /// slot gets the first free server, or no record. A copy of Mega Man
    /// becomes a real Brother on his team. False, changing nothing, when
    /// [`Save::can_paste_brother`] says no.
    pub fn paste_brother(&mut self, slot: usize, copy: &[u8]) -> bool {
        if !self.can_paste_brother(slot, copy) {
            return false;
        }
        if slot == 0 {
            self.paste_over_player(copy);
            return true;
        }
        let holds = u16::from_le_bytes([copy[1], copy[2]]);
        let kind = Self::settable_kind(copy[0]);
        if let Some(kind) = kind {
            self.set_brother_kind(slot, kind);
        }
        self.paste_profile(slot, copy, &[(PROFILE_PLAYER_ID, PLAYER_ID_SIZE)]);
        if copy[3] != 0 {
            self.set_profile_team_bonus(slot, true);
            self.mark_brother(slot);
        }
        match self.brother_slot(slot) {
            BrotherSlot::Server(_) => {
                let server = holds as u8;
                if !self.servers_in_slots(slot).contains(&server) {
                    self.set_brother_server(slot, server);
                }
            }
            BrotherSlot::OpponentNoise(_) => {
                let n = holds.wrapping_sub(FIRST_OPPONENT_NOISE_ITEM) as usize;
                let free = self.opponent_noise(n).is_some() && !self.opponent_noise_in_slots(slot).contains(&n);
                let value = if free { holds } else { NO_OPPONENT_NOISE };
                put_u16(&mut self.data, Self::slot_holds_at(slot), value);
            }
            _ => {}
        }
        self.edited = true;
        true
    }

    /// The servers the Brother slots other than `slot` hold.
    pub fn servers_in_slots(&self, slot: usize) -> Vec<u8> {
        self.held_by_other_slots(slot, |held| match held {
            BrotherSlot::Server(server) => Some(server),
            _ => None,
        })
    }

    /// The Opponent Noise records the Brother slots other than `slot` hold.
    pub fn opponent_noise_in_slots(&self, slot: usize) -> Vec<usize> {
        self.held_by_other_slots(slot, |held| match held {
            BrotherSlot::OpponentNoise(n) => Some(n),
            _ => None,
        })
    }

    /// What `holds` finds in each Brother slot other than `slot`, in slot
    /// order.
    fn held_by_other_slots<T>(&self, slot: usize, holds: impl Fn(BrotherSlot) -> Option<T>) -> Vec<T> {
        (1..=6).filter(|&s| s != slot).filter_map(|s| holds(self.brother_slot(s))).collect()
    }

    /// Put server `server` (1-56) in server slot `slot`, moving the
    /// in-a-slot flag from its old server to it. Nothing changes unless
    /// the slot is a server slot and the server in range.
    pub fn set_brother_server(&mut self, slot: usize, server: u8) {
        let BrotherSlot::Server(old) = self.brother_slot(slot) else {
            return;
        };
        if !(1..=NUM_SERVERS).contains(&server) || old == server {
            return;
        }
        self.release_server(old);
        self.data[Self::slot_holds_at(slot)] = server;
        self.set_flag(SERVER_IN_SLOT_FLAG + server as usize, true);
        self.edited = true;
    }

    /// Clear server `server`'s in-a-slot flag, if it is a server (1-56).
    fn release_server(&mut self, server: u8) {
        if (1..=NUM_SERVERS).contains(&server) {
            self.set_flag(SERVER_IN_SLOT_FLAG + server as usize, false);
        }
    }

    /// Put Opponent Noise record `n` in Opponent Noise slot `slot` the
    /// way the game does (`func_02028ed8`): the profile takes the record's
    /// name, Noise form and White Card, and Mega Man's game version; the
    /// rest of it stays. Nothing changes unless the slot is an Opponent
    /// Noise slot and the record owned.
    pub fn set_brother_opponent_noise(&mut self, slot: usize, n: usize) {
        if !matches!(self.brother_slot(slot), BrotherSlot::OpponentNoise(_)) || self.opponent_noise(n).is_none() {
            return;
        }
        let profile = Self::profile(slot);
        let from = Self::opponent_noise_at(n);
        self.data.copy_within(from..from + OPPONENT_NOISE_NAME, profile);
        self.data[profile + PROFILE_NOISE] = self.data[from + OPPONENT_NOISE_NAME];
        self.data[profile + PROFILE_WHITE_CARD] = self.data[from + OPPONENT_NOISE_NAME + 1];
        self.data[profile + PROFILE_VERSION] = self.data[PROFILES + PROFILE_VERSION];
        put_u16(&mut self.data, Self::slot_holds_at(slot), FIRST_OPPONENT_NOISE_ITEM + n as u16);
        self.edited = true;
    }
}
