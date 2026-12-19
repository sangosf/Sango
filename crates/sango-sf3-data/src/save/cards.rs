//! The card list and the folders: card counts and their check bytes, the
//! order the Card Box opens in, the distribution cards' owner keys, and
//! each folder's name, cards, default and tag cards, uneditable flag and
//! Transformation Archive (Brothers' folders included).

use super::*;

/// The card list (item list 0): an order counter, a clean flag, then one
/// 4-byte entry per card ID: the count, a check byte, the order the card
/// was first got in.
pub(super) const CARD_LIST: usize = 0x090;
pub(super) const CARD_LIST_CLEAN: usize = 0x092;
pub(super) const CARD_LIST_ENTRIES: usize = 0x094;
/// What the clean flag holds while no entry has been caught tampered.
pub(super) const CARD_LIST_CLEAN_VALUE: u16 = 0x00a1;

/// The in-store distribution cards, Crimson Meteor and Acid Arrest, and
/// what the game stores when it gives one (RE notes
/// `docs/card_text.md`, `CardOwnerKey_Compute`, RJ US `0x0202af10`): an
/// owner key from Mega Man's player ID, a u32 per card, and game flag
/// 0x339. Without a matching key the game shows the card as "????",
/// with no art, and battle turns it into card 0.
pub(super) const OWNED_CARDS: [(usize, u16); 2] = [(0x0ce, 0xcc2c), (0x0cf, 0xb801)];
pub(super) const OWNER_KEYS: usize = 0x3d1c;
/// Mega Man's own player ID: profile +0x454, 12 bytes.
pub(super) const PLAYER_ID: usize = PROFILES + 0x454;
pub(super) const PLAYER_ID_SIZE: usize = 12;

/// A card's Library "seen" flag is this + its ID; any card got sets
/// [`FLAG_CARD_OBTAINED`] too.
const FLAG_CARD_SEEN: usize = 0xa80;
const FLAG_CARD_OBTAINED: usize = 0x323;

const FLAG_DISTRIBUTION_CARD: usize = 0x339;
pub const NUM_LISTED_CARDS: usize = 0x18f;
/// The most of one card the game keeps.
pub const MAX_CARD_COUNT: usize = 99;

/// Each entry's check byte is its count XORed with its card's key
/// ([`rom::CheckKeys`], read from a cart).
pub(super) fn card_key(card: usize) -> Option<u8> {
    rom::check_keys().map(|k| k.cards[card])
}

/// Where a card's 4-byte card list entry starts: the count, then (+1) the
/// check byte, then (+2) the u16 order it was first got in.
pub(super) const fn card_entry(card: usize) -> usize {
    CARD_LIST_ENTRIES + card * 4
}

/// The folders: four entries (u16 0x3000 + folder number, u16
/// uneditable flag), then the four folders, 0x52 bytes each: a 9-char
/// name, then 30 card IDs.
pub(super) const FOLDERS: usize = 0xb34;
pub(super) const FOLDER_STRIDE: usize = 0x52;
/// A folder name's 9 chars: up to 8, then a 0. The game leaves what a
/// longer name had after the 0.
const FOLDER_NAME_CHARS: usize = 9;
const FOLDER_NAME_LEN: usize = 8;
const FOLDER_CARDS: usize = 0x12;
/// A folder's two tag cards (+0x4e) and its default card (+0x50): slot
/// numbers 0-29, 0xff none (RE notes `docs/save.md`).
pub(super) const FOLDER_TAGS: usize = 0x4e;
pub(super) const FOLDER_DEFAULT: usize = 0x50;
pub(super) const NO_SLOT: u8 = 0xff;
pub const NUM_FOLDERS: usize = 4;
/// The folders that can hold a Transformation Archive: all four. The
/// game's Folder screen only adds one to Folders 1-3
/// (`func_0202c958`), but the load (`func_0202a2d0`) reloads an archive on
/// any folder, Folder 4 (XtraFldr) too, and battle uses it there.
pub const NUM_ARCHIVE_FOLDERS: usize = 4;
/// The Brothers' folders follow the save's own in the folder numbering:
/// profile +0x604, 30 card IDs copied from the sender's equipped folder,
/// with no name, default card or tag cards.
pub const FIRST_BROTHER_FOLDER: usize = NUM_FOLDERS;
pub const NUM_BROTHER_FOLDERS: usize = 6;
pub(super) const ALL_FOLDERS: usize = FIRST_BROTHER_FOLDER + NUM_BROTHER_FOLDERS;
/// The folder view's indexes for Folders 1-3's own cards, the ones the
/// save keeps under a Transformation Archive: the plain index shows the
/// archive's cards while the folder holds one.
pub const FIRST_OWN_CARDS_FOLDER: usize = ALL_FOLDERS;

/// The save folder a folder view index stands for, and whether it is
/// that folder's own-cards view ([`FIRST_OWN_CARDS_FOLDER`]).
pub fn view_folder(index: usize) -> (usize, bool) {
    match index.checked_sub(FIRST_OWN_CARDS_FOLDER) {
        Some(folder) => (folder, true),
        None => (index, false),
    }
}
pub(super) const PROFILE_FOLDER: usize = 0x604;
pub const FOLDER_SIZE: usize = 30;

/// The folder entries (4 bytes each, before the folders): the folder's
/// ID, then its Transformation Archive ID (0 none). A folder whose +2 isn't
/// 0 can't be edited and isn't held to the folder rules; an ID from
/// 0x3000-0x303f also swaps in that ROM folder (`Folder_SetArchive`), the
/// save's cards staying under it.
pub(super) const FOLDER_ENTRIES: usize = 0xb24;

/// Where a folder entry's +2 u16 sits: 0 for a checked folder, else the
/// uneditable 1 or a Transformation Archive ID.
const fn folder_flag_at(folder: usize) -> usize {
    FOLDER_ENTRIES + folder * 4 + 2
}

/// The equipped folder byte as the game reads it: 0-3, anything else
/// Folder 1 (0).
fn equipped_folder_of(byte: u8) -> usize {
    match byte as usize {
        folder if folder < NUM_FOLDERS => folder,
        _ => 0,
    }
}

impl Save {
    /// Mark a card got, as the game does on every gain
    /// (`CardList_MarkObtained`): its Library "seen" flag 0xa80 + ID and
    /// flag 0x323.
    pub fn mark_card_obtained(&mut self, card: usize) {
        if card < NUM_LISTED_CARDS {
            self.set_flag(FLAG_CARD_SEEN + card, true);
            self.set_flag(FLAG_CARD_OBTAINED, true);
            self.edited = true;
        }
    }

    pub fn equipped_folder(&self) -> usize {
        equipped_folder_of(self.data[EQUIPPED_FOLDER])
    }

    pub fn set_equipped_folder(&mut self, folder: usize) {
        self.data[EQUIPPED_FOLDER] = folder as u8;
        self.edited = true;
    }

    /// Whether the game holds the folder to its rules (copies, Mega and
    /// Giga counts): not when its entry's uneditable flag is set.
    pub fn folder_checked(&self, folder: usize) -> bool {
        u16_at(&self.data, folder_flag_at(folder)) == 0
    }

    /// Set or clear the folder entry's uneditable flag: an unchecked
    /// folder is written as 1.
    pub fn set_folder_checked(&mut self, folder: usize, checked: bool) {
        put_u16(&mut self.data, folder_flag_at(folder), if checked { 0 } else { 1 });
        self.edited = true;
    }

    /// The folder entry's +2 as stored: 0, a Transformation Archive ID
    /// (0x3004-0x3021), or the 1 the "Mark as Transformation Archive
    /// folder" tick writes.
    pub fn folder_archive(&self, folder: usize) -> u16 {
        u16_at(&self.data, folder_flag_at(folder))
    }

    /// The Transformation Archive the folder holds, if its entry names one
    /// of `archives` (the cart's in use, [`rom::Assets::archives`]).
    pub fn folder_archive_loaded<'a>(&self, folder: usize, archives: &'a [rom::Archive]) -> Option<&'a rom::Archive> {
        Self::archive_on(&self.data, folder, archives)
    }

    /// The Transformation Archive folder `folder` holds in the file `data`,
    /// if its entry names one of `archives`.
    fn archive_on<'a>(data: &[u8], folder: usize, archives: &'a [rom::Archive]) -> Option<&'a rom::Archive> {
        if folder >= NUM_ARCHIVE_FOLDERS {
            return None;
        }
        let id = u16_at(data, folder_flag_at(folder));
        archives.iter().find(|a| a.id == id)
    }

    /// The Noise form the equipped folder's Transformation Archive (one of
    /// `archives`, the cart's in use) gives Mega Man in battle, over his
    /// own (`func_0202cd54`); `None` without one.
    pub fn archive_noise(&self, archives: &[rom::Archive]) -> Option<u8> {
        self.folder_archive_loaded(self.equipped_folder(), archives).map(|a| a.noise).filter(|&n| n != 0)
    }

    /// Put archive `id` on the folder, or take it off with 0. Any of the
    /// four folders can hold one ([`NUM_ARCHIVE_FOLDERS`]).
    pub fn set_folder_archive(&mut self, folder: usize, id: u16) {
        if folder < NUM_ARCHIVE_FOLDERS {
            put_u16(&mut self.data, folder_flag_at(folder), id);
            self.edited = true;
        }
    }

    /// The folder's name, decoded the way the RE notes give: a char
    /// is 0xff in the high byte and its code - 0x20 in the low byte, and
    /// the codes below 0x80 are ASCII.
    pub fn folder_name(&self, folder: usize) -> String {
        self.text_at(Self::folder_at(folder), FOLDER_NAME_CHARS)
    }

    /// Write the folder's name as [`Save::set_profile_text`] writes a
    /// line: the chars the game has codes for, up to 8, then zeros.
    pub fn set_folder_name(&mut self, folder: usize, name: &str) {
        let chars = encode_text(name, FOLDER_NAME_LEN);
        let at = Self::folder_at(folder);
        self.put_u16s(at, &chars, FOLDER_NAME_CHARS);
        self.edited = true;
    }

    /// The card a file (`data`, its `gSaveData`) leads with in the save
    /// picker: the one with the most copies in the equipped folder (a
    /// Transformation Archive's cards, as `cards`' cart has them, when it
    /// holds one), Mega Man's own
    /// White Cards counted in while they're switched on. A tie goes to
    /// the first such card whose element is one Mega Man's Noise form
    /// powers up (Libra Fire and Aqua, Corvus, Taurus Fire, Cancer,
    /// Virgo Aqua, Gemini, Crown Elec, Ophiuca, Wolf Wood; the others
    /// none), else to the first of them in the folder. None for an empty
    /// folder.
    pub fn lead_card(data: &[u8], cards: &rom::PickerCards) -> Option<u16> {
        let folder = equipped_folder_of(*data.get(EQUIPPED_FOLDER)?);
        let archive = Self::archive_on(data, folder, &cards.archives);
        let mut ids: Vec<u16> = match archive {
            Some(archive) => archive.cards.to_vec(),
            None => (0..FOLDER_SIZE)
                .map(|slot| u16_at(data, Self::folder_card_at(folder, slot)))
                .collect(),
        };
        if *data.get(WHITE_CARD_ON)? != 0 {
            let set = *data.get(Self::profile(0) + PROFILE_WHITE_CARD)? as usize;
            ids.extend(cards.white_cards.get(set).into_iter().flatten());
        }
        // Copies by card, in the order each card first shows up.
        let mut counts: Vec<(u16, usize)> = Vec::new();
        for id in ids.into_iter().filter(|&id| id != 0 && id != 0xffff) {
            match counts.iter_mut().find(|(c, _)| *c == id) {
                Some((_, n)) => *n += 1,
                None => counts.push((id, 1)),
            }
        }
        let most = counts.iter().map(|&(_, n)| n).max()?;
        let tied: Vec<u16> = counts.iter().filter(|&&(_, n)| n == most).map(|&(id, _)| id).collect();
        let elements: &[u8] = match data.get(Self::profile(0) + PROFILE_NOISE)? {
            1 => &[1, 2],
            2 | 7 => &[1],
            3 | 8 => &[2],
            4 | 9 => &[3],
            5 | 10 => &[4],
            _ => &[],
        };
        let element = |id: u16| cards.cards.get(id as usize).and_then(|c| c.as_ref()).map(|(e, _)| *e);
        tied.iter()
            .copied()
            .find(|&id| element(id).is_some_and(|e| elements.contains(&e)))
            .or_else(|| tied.first().copied())
    }

    /// The folder's default card slot, `None` if unset (or not a slot).
    pub fn folder_default(&self, folder: usize) -> Option<usize> {
        let slot = self.data[Self::folder_at(folder) + FOLDER_DEFAULT] as usize;
        (slot < FOLDER_SIZE).then_some(slot)
    }

    pub fn set_folder_default(&mut self, folder: usize, slot: Option<usize>) {
        self.data[Self::folder_at(folder) + FOLDER_DEFAULT] = slot.map_or(NO_SLOT, |s| s as u8);
        self.edited = true;
    }

    /// The folder's tag card pair, `None` unless both are slots.
    pub fn folder_tags(&self, folder: usize) -> Option<[usize; 2]> {
        let at = Self::folder_at(folder) + FOLDER_TAGS;
        let [a, b] = [self.data[at] as usize, self.data[at + 1] as usize];
        (a < FOLDER_SIZE && b < FOLDER_SIZE).then_some([a, b])
    }

    pub fn set_folder_tags(&mut self, folder: usize, slots: Option<[usize; 2]>) {
        let at = Self::folder_at(folder) + FOLDER_TAGS;
        let [a, b] = slots.map_or([NO_SLOT; 2], |t| t.map(|s| s as u8));
        self.data[at] = a;
        self.data[at + 1] = b;
        self.edited = true;
    }

    /// Whether the game uses the tag cards: only with Gemini Noise, Mega
    /// Man's own profile's form.
    pub fn tags_in_use(&self) -> bool {
        self.profile_noise(0) == GEMINI_NOISE
    }

    /// Where folder `folder` (0-3) starts: its name, then its cards, tags
    /// and default card.
    fn folder_at(folder: usize) -> usize {
        FOLDERS + folder * FOLDER_STRIDE
    }

    /// A card's place in the save, in one of the folders or a Brother's.
    pub(super) fn folder_card_at(folder: usize, slot: usize) -> usize {
        match folder.checked_sub(FIRST_BROTHER_FOLDER) {
            Some(brother) => Self::profile(brother + 1) + PROFILE_FOLDER + slot * 2,
            None => Self::folder_at(folder) + FOLDER_CARDS + slot * 2,
        }
    }

    pub fn folder_card(&self, folder: usize, slot: usize) -> u16 {
        u16_at(&self.data, Self::folder_card_at(folder, slot))
    }

    pub fn set_folder_card(&mut self, folder: usize, slot: usize, card: u16) {
        put_u16(&mut self.data, Self::folder_card_at(folder, slot), card);
        self.edited = true;
    }

    /// How many of a card the card list holds (0 for a card past it).
    pub fn card_count(&self, card: usize) -> usize {
        if card >= NUM_LISTED_CARDS {
            return 0;
        }
        self.data[card_entry(card)] as usize
    }

    /// Whether an entry's check byte matches its count. The game clears
    /// the list's clean flag when it finds one that doesn't. True while
    /// no cart has given the keys: there's no telling.
    pub fn card_count_valid(&self, card: usize) -> bool {
        card >= NUM_LISTED_CARDS
            || card_key(card).is_none_or(|key| {
                self.data[card_entry(card) + 1] == key ^ self.data[card_entry(card)]
            })
    }

    /// Whether the game still counts the card list as untampered.
    pub fn card_list_clean(&self) -> bool {
        u16_at(&self.data, CARD_LIST_CLEAN) == CARD_LIST_CLEAN_VALUE
    }

    /// Set a card's count, capped at what the game keeps, with its check
    /// byte. A card got for the first time takes the next place in the
    /// order the game files new cards in.
    pub fn set_card_count(&mut self, card: usize, count: usize) {
        if card >= NUM_LISTED_CARDS {
            return;
        }
        let count = count.min(MAX_CARD_COUNT) as u8;
        let entry = card_entry(card);
        let old = (self.data[entry], self.data[entry + 1]);
        if count > 0 && self.data[entry] == 0 && u16_at(&self.data, entry + 2) == 0 {
            let order = u16_at(&self.data, CARD_LIST);
            put_u16(&mut self.data, entry + 2, order);
            put_u16(&mut self.data, CARD_LIST, order.wrapping_sub(1));
        }
        self.data[entry] = count;
        self.data[entry + 1] = check_byte(card_key(card), old, count);
        if count > 0 {
            self.give_owner_key(card);
        }
        self.edited = true;
    }

    /// Give a card the order counter's value (`CardList_SetOrder`).
    fn stamp_card_order(&mut self, card: usize) {
        if card == 0 || card >= NUM_LISTED_CARDS {
            return;
        }
        let order = u16_at(&self.data, CARD_LIST);
        put_u16(&mut self.data, card_entry(card) + 2, order);
        put_u16(&mut self.data, CARD_LIST, order.saturating_sub(1));
    }

    /// Arrange the Card Box, which opens in ascending order values, as
    /// the game does when it leaves the folder screen
    /// (`func_ov112_0216a0b8`): the order counter starts over, the four
    /// folders' cards take the highest values, then `box_cards` from
    /// last to first.
    pub fn arrange_card_box(&mut self, box_cards: &[usize]) {
        put_u16(&mut self.data, CARD_LIST, 0xffff);
        for folder in 0..NUM_FOLDERS {
            for slot in 0..FOLDER_SIZE {
                self.stamp_card_order(self.folder_card(folder, slot) as usize);
            }
        }
        for &card in box_cards.iter().rev() {
            self.stamp_card_order(card);
        }
        self.edited = true;
    }

    /// What the game stores when it gives a distribution card ([`OWNED_CARDS`]):
    /// the owner key for this save's player ID, and the flag. Nothing for
    /// other cards.
    fn give_owner_key(&mut self, card: usize) {
        if let Some(key) = self.owner_key(card) {
            put_u32(&mut self.data, Self::owner_key_at(card), key as u32);
            self.set_flag(FLAG_DISTRIBUTION_CARD, true);
        }
    }

    /// The owner key a distribution card needs in this save: the player
    /// ID's bytes summed and inverted, plus the card's constant.
    pub(super) fn owner_key(&self, card: usize) -> Option<u16> {
        let (_, constant) = OWNED_CARDS.iter().find(|(c, _)| *c == card)?;
        let sum = self.data[PLAYER_ID..PLAYER_ID + PLAYER_ID_SIZE]
            .iter()
            .fold(0u16, |s, &b| s.wrapping_add(b as u16));
        Some((!sum).wrapping_add(*constant))
    }

    /// Where distribution card `card`'s owner key (u32) is ([`OWNED_CARDS`]).
    pub(super) fn owner_key_at(card: usize) -> usize {
        OWNER_KEYS + 4 * (card - OWNED_CARDS[0].0)
    }

    /// Whether a distribution card's owner key matches this save (the
    /// game's `CardOwnerKey_Check`); `None` for other cards.
    pub fn owner_key_valid(&self, card: usize) -> Option<bool> {
        let key = self.owner_key(card)?;
        Some(u32_at(&self.data, Self::owner_key_at(card)) == key as u32)
    }
}
