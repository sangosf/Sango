//! The seven profiles (Mega Man's and the six Brother slots'): their
//! text and number fields in the game's text chars, game version, White
//! Card set, boss times, team byte, team emblem and logo.

use super::*;

/// The seven profiles, 0x640 bytes each: 0 Mega Man's own, 1-6 the
/// Brother slots' (a copy of the other player's own profile).
pub(super) const PROFILES: usize = 0xc98;
pub(super) const PROFILE_SIZE: usize = 0x640;
/// The u16 that breaks a profile's message into its two lines.
const LINE_BREAK: u16 = 0x000a;

/// A profile's text fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileText {
    Name,
    Team,
    /// The purpose text, shown only; the Purpose Card's effect is a byte
    /// of its own.
    Purpose,
    /// Two lines of up to 16 chars.
    Message,
    /// The flavor text: Favorite Battle Card, Favorite Boss and Weakness
    /// (empty, the game shows a text by Noise form) on the profile page,
    /// then five fields the game keeps but doesn't show.
    FavCard,
    FavBoss,
    Weakness,
    Hometown,
    FavSport,
    OneLiner,
    DislikedFood,
    FavGame,
}

impl ProfileText {
    const fn offset(self) -> usize {
        match self {
            ProfileText::Name => 0x00,
            ProfileText::Team => 0x1a,
            ProfileText::Purpose => 0x34,
            ProfileText::Message => 0x4a8,
            // 0x22 bytes apiece from +0x4ee.
            ProfileText::FavCard => 0x4ee,
            ProfileText::FavBoss => 0x510,
            ProfileText::Weakness => 0x532,
            ProfileText::Hometown => 0x554,
            ProfileText::FavSport => 0x576,
            ProfileText::OneLiner => 0x598,
            ProfileText::DislikedFood => 0x5ba,
            ProfileText::FavGame => 0x5dc,
        }
    }

    /// The most chars a line takes: the game's keyboard's limit where
    /// known, else what the field has room for.
    pub const fn line_len(self) -> usize {
        match self {
            ProfileText::Name | ProfileText::FavCard => 10,
            ProfileText::FavBoss | ProfileText::Weakness => 11,
            ProfileText::Team => 12,
            _ => 16,
        }
    }

    /// The field's size in u16s, its ending 0 included.
    const fn capacity(self) -> usize {
        match self {
            ProfileText::Name | ProfileText::Team | ProfileText::Purpose => self.line_len() + 1,
            ProfileText::Message => 2 * 16 + 2,
            _ => 0x22 / 2,
        }
    }
}

/// A profile's number fields (u16s).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileNumber {
    DsWirelessBattles,
    DsWirelessWins,
    OnlineBattles,
    OnlineWins,
    /// Online null matches ("NulMtch" under the Online results on the
    /// profile page): the Brother screen reads it with the Online battles
    /// and wins (RJ US `func_ov114_02169e60`, message 0x40). A Brother's
    /// is theirs; Mega Man's is the small region's count of online
    /// matches the console was turned off in ([`NULL_MATCHES`]), which
    /// [`Save::profile_number`] reads and writes in its place.
    OnlineNullMatches,
    /// This player's own Link Power; on a Brother's page it is shown only.
    LinkPowerShown,
    /// The Link Power this player gives as a Brother.
    LinkPowerGiven,
}

impl ProfileNumber {
    pub(super) const fn offset(self) -> usize {
        match self {
            ProfileNumber::DsWirelessBattles => 0x56,
            ProfileNumber::DsWirelessWins => 0x58,
            ProfileNumber::OnlineBattles => 0x5a,
            ProfileNumber::OnlineWins => 0x5c,
            ProfileNumber::OnlineNullMatches => 0x5e,
            ProfileNumber::LinkPowerShown => 0x60,
            ProfileNumber::LinkPowerGiven => 0x62,
        }
    }

    /// The most a field takes: all a u16 holds for Link Power shown (the
    /// game itself computes at most [`MAX_LINK_POWER`]), else the most
    /// the game counts (given, and the battle counts).
    pub const fn max(self) -> u16 {
        match self {
            ProfileNumber::LinkPowerShown => u16::MAX,
            ProfileNumber::LinkPowerGiven => 130,
            _ => 9999,
        }
    }
}

/// A profile's team bonus byte: set when it was sent with the team flag on.
pub(super) const PROFILE_TEAM_BONUS: usize = 0x6d;

/// A profile's team emblem: 16 BGR555 colors (color 0 transparent) at
/// +0x70, then 30 4bpp tiles at +0x90, drawn 40x48 the way the Noise
/// portraits are: a 32x32 object, an 8x32 one right of it, then a 32x16
/// and an 8x16 one under those, each object's tiles row by row (RE notes
/// docs/save.md profile table; checked against the game's profile page).
const PROFILE_EMBLEM: usize = 0x70;
const EMBLEM_PALETTE_LEN: usize = 0x20;
pub(super) const EMBLEM_TILES_LEN: usize = 0x3c0;
/// The team emblem's size in pixels.
pub const EMBLEM_SIZE: (u32, u32) = (40, 48);
/// Profile +0x16 bit 0: the emblem number (+0x18) was set by hand, so
/// the game doesn't refill it from the team's default.
pub(super) const PROFILE_CUSTOM: usize = 0x16;
pub(super) const CUSTOM_EMBLEM: u8 = 1;
/// Profile +0x18: the team logo number. 0 draws the save's own picture
/// (+0x70); 1-10 draw that team's logo from the cart instead
/// (`func_0202c0e0`; RE notes docs/save.md profile table).
const PROFILE_LOGO: usize = 0x18;
/// The most colors a team emblem holds besides transparent.
pub const MAX_EMBLEM_COLORS: usize = 15;

/// Why a picture can't be a team emblem ([`Save::set_profile_emblem_rgba`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmblemError {
    /// Not [`EMBLEM_SIZE`]: its width and height.
    Size(u32, u32),
    /// More than [`MAX_EMBLEM_COLORS`] colors once cut to the DS's 5 bits
    /// a channel: how many.
    Colors(usize),
}

/// A team emblem's palette and tiles as the save keeps them, from
/// `rgba` ([`EMBLEM_SIZE`] RGBA pixels row by row): pixels under half
/// opaque are transparent (color 0), the rest keep their color cut to 5
/// bits a channel, at most [`MAX_EMBLEM_COLORS`] of them, numbered in the
/// order they first show.
pub fn encode_emblem(rgba: &[u8]) -> Result<Vec<u8>, EmblemError> {
    let (w, h) = EMBLEM_SIZE;
    if rgba.len() != (w * h * 4) as usize {
        return Err(EmblemError::Size(w, rgba.len() as u32 / 4 / w));
    }
    let mut colors: Vec<u16> = vec![];
    let mut indexes = Vec::with_capacity((w * h) as usize);
    for px in rgba.chunks_exact(4) {
        if px[3] < 128 {
            indexes.push(0u8);
            continue;
        }
        let five = |v: u8| (v as u16 * 31 + 127) / 255;
        let c = five(px[0]) | five(px[1]) << 5 | five(px[2]) << 10;
        let i = colors.iter().position(|&k| k == c).unwrap_or_else(|| {
            colors.push(c);
            colors.len() - 1
        });
        indexes.push(i as u8 + 1);
    }
    if colors.len() > MAX_EMBLEM_COLORS {
        return Err(EmblemError::Colors(colors.len()));
    }
    let mut out = vec![0; EMBLEM_PALETTE_LEN + EMBLEM_TILES_LEN];
    for (i, &c) in colors.iter().enumerate() {
        put_u16(&mut out, 2 * (i + 1), c);
    }
    for y in 0..h {
        for x in 0..w {
            let (tile, i) = emblem_tile_at(x, y);
            let v = indexes[(y * w + x) as usize];
            out[EMBLEM_PALETTE_LEN + tile * 32 + (i / 2) as usize] |= if i % 2 == 0 { v } else { v << 4 };
        }
    }
    Ok(out)
}

/// The emblem's objects: (x, y, width, height) in tiles.
const EMBLEM_OBJECTS: [(u32, u32, u32, u32); 4] = [(0, 0, 4, 4), (4, 0, 1, 4), (0, 4, 4, 2), (4, 4, 1, 2)];

/// Where emblem pixel (`x`, `y`) is in the tile data: its tile and its
/// place in that tile.
pub(super) fn emblem_tile_at(x: u32, y: u32) -> (usize, u32) {
    let (tx, ty) = (x / 8, y / 8);
    let mut first = 0;
    for (ox, oy, w, h) in EMBLEM_OBJECTS {
        if (ox..ox + w).contains(&tx) && (oy..oy + h).contains(&ty) {
            let tile = first + (ty - oy) * w + (tx - ox);
            return (tile as usize, (y % 8) * 8 + x % 8);
        }
        first += w * h;
    }
    unreachable!("the objects cover 40x48")
}

/// A profile's game version byte (+0x67): 0 Black Ace, 1 Red Joker. New
/// game sets Mega Man's own from the cart (a constant in each version), a
/// Brother's is the other player's, and NPC Brothers copy Mega Man's. The
/// game reads anything but 0 as Red Joker (RE notes `docs/save.md`).
pub(super) const PROFILE_VERSION: usize = 0x67;

/// A profile's White Card set (+0x69): one of the cart's sets (0 the
/// empty one); numbers past the table give set 0 (RE notes
/// `docs/save.md`, `WhiteCard_GetCards`).
pub(super) const PROFILE_WHITE_CARD: usize = 0x69;

/// A save text char: 0xff in the high byte and the char's code - 0x20
/// in the low byte. The codes are ASCII's from 0x21 to 0x7e, except 0x5c
/// is ¥ and 0x5f the space, and Latin-1's from 0xa1, except 0xa5 is a
/// symbol, 0xc6 Œ and 0xe6 œ (TextPet's US table). That is Unicode's
/// full-width forms for ASCII, and the JP carts write the rest of their
/// text as Unicode too: kana, kanji and punctuation are their own code
/// points.
pub(super) fn decode_char(c: u16) -> char {
    let code = (c & 0xff) as u32 + 0x20;
    if c >> 8 != 0xff {
        return Some(c as u32)
            .filter(|c| (0x20..0xd800).contains(c))
            .and_then(char::from_u32)
            .unwrap_or('?');
    }
    match code {
        0x5c => '¥',
        0x5f => ' ',
        0xc6 => 'Œ',
        0xe6 => 'œ',
        0x21..=0x7e | 0xa1..=0xa4 | 0xa6..=0xff => char::from_u32(code).unwrap_or('?'),
        _ => '?',
    }
}

/// The JP text the editor writes as itself: dashes and ellipses, the
/// ideographic space and punctuation, kana, and the kanji.
fn is_japanese(c: u32) -> bool {
    matches!(c, 0x2010..=0x2026 | 0x3000..=0x30ff | 0x4e00..=0x9fff)
}

/// The save char for `ch` ([`decode_char`]), if the game has one.
pub(super) fn encode_char(ch: char) -> Option<u16> {
    if is_japanese(ch as u32) {
        return Some(ch as u16);
    }
    let code = match ch {
        '¥' => 0x5c,
        ' ' => 0x5f,
        'Œ' => 0xc6,
        'œ' => 0xe6,
        '\\' | '_' | '\u{c6}' | '\u{e6}' => return None,
        c => match c as u32 {
            code @ (0x21..=0x7e | 0xa1..=0xff) => code,
            _ => return None,
        },
    };
    Some(0xff00 | (code - 0x20) as u16)
}

/// The first `max` of `text`'s chars the game has codes for
/// ([`encode_char`]); the others are dropped.
pub(super) fn encode_text(text: &str, max: usize) -> Vec<u16> {
    text.chars().filter_map(encode_char).take(max).collect()
}

/// Each profile's boss times (profile +0x460): a u32 per boss record
/// from 0x81, `hours << 24 | minutes << 16 | seconds << 8 | hundredths`,
/// [`NO_BOSS_TIME`] none. The game only ever writes Mega Man's
/// (RE notes `docs/galaxy_advance.md`).
pub(super) const PROFILE_BOSS_TIMES: usize = 0x460;
pub(super) const NUM_BOSS_TIMES: usize = 18;
pub const NO_BOSS_TIME: u32 = 0xffff_ffff;

impl Save {
    /// The save chars at `at`: up to `len`, stopping at the first 0 or
    /// 0xffff.
    fn chars_at(&self, at: usize, len: usize) -> impl Iterator<Item = u16> + '_ {
        (0..len).map(move |i| u16_at(&self.data, at + i * 2)).take_while(|c| *c != 0 && *c != 0xffff)
    }

    /// Up to `len` chars of save text at `at`, as [`Save::folder_name`]
    /// decodes them.
    pub(super) fn text_at(&self, at: usize, len: usize) -> String {
        self.chars_at(at, len).map(decode_char).collect()
    }

    pub(super) fn profile(profile: usize) -> usize {
        PROFILES + profile * PROFILE_SIZE
    }

    /// A profile's text field: 0 Mega Man's, 1-6 the Brother slots'. The
    /// message's two lines come joined by a newline.
    pub fn profile_text(&self, profile: usize, field: ProfileText) -> String {
        let at = Self::profile(profile) + field.offset();
        self.chars_at(at, field.capacity())
            .map(|c| if c == LINE_BREAK { '\n' } else { decode_char(c) })
            .collect()
    }

    /// Write a profile's text field the way the game does: the chars, a
    /// 0, then zeros to the field's end. Chars the game has no code for
    /// are dropped and each line is cut to the field's length; the
    /// message keeps two lines, the rest one.
    pub fn set_profile_text(&mut self, profile: usize, field: ProfileText, value: &str) {
        let lines: Vec<Vec<u16>> = value
            .split('\n')
            .take(if field == ProfileText::Message { 2 } else { 1 })
            .map(|line| encode_text(line, field.line_len()))
            .collect();
        let mut out = lines[0].clone();
        if let Some(second) = lines.get(1).filter(|l| !l.is_empty()) {
            out.push(LINE_BREAK);
            out.extend(second);
        }
        let at = Self::profile(profile) + field.offset();
        self.put_u16s(at, &out, field.capacity());
        self.edited = true;
    }

    /// A profile's game version ([`PROFILE_VERSION`]).
    pub fn profile_version(&self, profile: usize) -> Version {
        if self.data[Self::profile(profile) + PROFILE_VERSION] == 0 {
            Version::BlackAce
        } else {
            Version::RedJoker
        }
    }

    /// Set a profile's game version: 0 for Black Ace, 1 for Red Joker.
    pub fn set_profile_version(&mut self, profile: usize, version: Version) {
        self.data[Self::profile(profile) + PROFILE_VERSION] = version.byte();
        self.edited = true;
    }

    /// A profile's White Card set number, as the save holds it.
    pub fn profile_white_card(&self, profile: usize) -> u8 {
        self.data[Self::profile(profile) + PROFILE_WHITE_CARD]
    }

    /// Set a profile's White Card set number (0 the empty set).
    pub fn set_profile_white_card(&mut self, profile: usize, set: u8) {
        self.data[Self::profile(profile) + PROFILE_WHITE_CARD] = set;
        self.edited = true;
    }

    /// A profile's number field, as the save holds it. Mega Man's online
    /// null matches are the small region's count the game shows
    /// ([`NULL_MATCHES`]), 0 when the small region doesn't read.
    pub fn profile_number(&self, profile: usize, field: ProfileNumber) -> u16 {
        if Self::is_small_null_matches(profile, field) {
            return self.small.as_ref().map_or(0, |small| small[NULL_MATCHES] as u16);
        }
        u16_at(&self.data, Self::profile(profile) + field.offset())
    }

    /// The most a profile's number field takes: [`MAX_NULL_MATCHES`] for
    /// Mega Man's online null matches, else [`ProfileNumber::max`].
    pub fn profile_number_max(profile: usize, field: ProfileNumber) -> u16 {
        if Self::is_small_null_matches(profile, field) {
            MAX_NULL_MATCHES
        } else {
            field.max()
        }
    }

    /// Set a profile's number field, capped at [`Save::profile_number_max`].
    /// Mega Man's online null matches go to the small region's count and
    /// its +0x5e copy (nothing when the small region doesn't read).
    pub fn set_profile_number(&mut self, profile: usize, field: ProfileNumber, value: u16) {
        let value = value.min(Self::profile_number_max(profile, field));
        if Self::is_small_null_matches(profile, field) {
            let Some(small) = self.small.as_mut() else {
                return;
            };
            small[NULL_MATCHES] = value as u8;
            self.small_edited = true;
        }
        put_u16(&mut self.data, Self::profile(profile) + field.offset(), value);
        self.edited = true;
    }

    /// Whether `field` of `profile` is Mega Man's online null matches, the
    /// count the small region keeps ([`NULL_MATCHES`]).
    fn is_small_null_matches(profile: usize, field: ProfileNumber) -> bool {
        profile == 0 && field == ProfileNumber::OnlineNullMatches
    }

    /// Boss record `record`'s place (0x81 up) in a profile's boss times,
    /// if it has one.
    fn boss_time_index(record: u16) -> Option<usize> {
        (record as usize).checked_sub(rom::FIRST_BOSS_RECORD as usize).filter(|&i| i < NUM_BOSS_TIMES)
    }

    /// Where profile `profile`'s boss time `i` is.
    fn boss_time_at(profile: usize, i: usize) -> usize {
        Self::profile(profile) + PROFILE_BOSS_TIMES + 4 * i
    }

    /// Profile `profile`'s (0 Mega Man, 1-6 the Brother slots) time
    /// for boss `record` (0x81 up), [`NO_BOSS_TIME`] none.
    pub fn boss_time(&self, profile: usize, record: u16) -> u32 {
        match Self::boss_time_index(record) {
            Some(i) => u32_at(&self.data, Self::boss_time_at(profile, i)),
            None => NO_BOSS_TIME,
        }
    }

    pub fn set_boss_time(&mut self, profile: usize, record: u16, time: u32) {
        if let Some(i) = Self::boss_time_index(record) {
            put_u32(&mut self.data, Self::boss_time_at(profile, i), time);
            self.edited = true;
        }
    }

    /// The profiles whose times count (`func_02029a30`): Mega Man's, and
    /// the Brother slots holding a real Brother.
    pub fn boss_time_profiles(&self) -> Vec<usize> {
        std::iter::once(0).chain(self.slots_of_kind(SLOT_REAL_BROTHER)).collect()
    }

    /// The best time for boss `record` among [`Save::boss_time_profiles`]
    /// (`func_02029a10`), the one the Galaxy Advance's damage uses.
    pub fn best_boss_time(&self, record: u16) -> u32 {
        self.boss_time_profiles().into_iter().map(|p| self.boss_time(p, record)).min().unwrap_or(NO_BOSS_TIME)
    }

    /// Whether the Record screen lists a row: its game flag
    /// ([`rom::BossRecord::flag`]).
    pub fn boss_record_shown(&self, flag: u16) -> bool {
        self.flag(flag as usize)
    }

    pub fn set_boss_record_shown(&mut self, flag: u16, on: bool) {
        self.set_flag(flag as usize, on);
        self.edited = true;
    }

    /// A Brother's team byte (+0x6d): set when the other player sent the
    /// profile with team bonuses on; one of the tests of
    /// [`Save::on_players_team`].
    pub fn profile_team_bonus(&self, profile: usize) -> bool {
        self.data[Self::profile(profile) + PROFILE_TEAM_BONUS] != 0
    }

    /// Set a Brother's team byte to 1, or 0.
    pub fn set_profile_team_bonus(&mut self, profile: usize, on: bool) {
        self.data[Self::profile(profile) + PROFILE_TEAM_BONUS] = on as u8;
        self.edited = true;
    }

    /// A profile's team emblem as stored: its palette then its tiles
    /// (0x3e0 bytes).
    pub fn profile_emblem_bytes(&self, profile: usize) -> &[u8] {
        let at = Self::profile(profile) + PROFILE_EMBLEM;
        &self.data[at..at + EMBLEM_PALETTE_LEN + EMBLEM_TILES_LEN]
    }

    /// A profile's team emblem, [`EMBLEM_SIZE`] RGBA pixels row by row,
    /// color 0 transparent.
    pub fn profile_emblem_rgba(&self, profile: usize) -> Vec<u8> {
        let bytes = self.profile_emblem_bytes(profile);
        let (palette, tiles) = bytes.split_at(EMBLEM_PALETTE_LEN);
        let (w, h) = EMBLEM_SIZE;
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let (tile, i) = emblem_tile_at(x, y);
                let byte = tiles[tile * 32 + (i / 2) as usize];
                let index = if i % 2 == 0 { byte & 0xf } else { byte >> 4 } as usize;
                let c = u16::from_le_bytes([palette[2 * index], palette[2 * index + 1]]);
                let five = |v: u16| ((v & 0x1f) as u32 * 255 / 31) as u8;
                out.extend([five(c), five(c >> 5), five(c >> 10), if index == 0 { 0 } else { 255 }]);
            }
        }
        out
    }

    /// Write `rgba` ([`EMBLEM_SIZE`] RGBA pixels row by row) as a
    /// profile's team emblem ([`encode_emblem`]) and mark it as set by
    /// hand so the game keeps it. Nothing is written when the picture
    /// doesn't fit.
    pub fn set_profile_emblem_rgba(&mut self, profile: usize, rgba: &[u8]) -> Result<(), EmblemError> {
        let bytes = encode_emblem(rgba)?;
        let at = Self::profile(profile) + PROFILE_EMBLEM;
        self.data[at..at + bytes.len()].copy_from_slice(&bytes);
        self.set_profile_logo(profile, 0);
        self.edited = true;
        Ok(())
    }

    /// A profile's team logo number (+0x18): 0 for its own picture,
    /// 1-10 for a team's logo from the cart.
    pub fn profile_logo(&self, profile: usize) -> u8 {
        self.data[Self::profile(profile) + PROFILE_LOGO]
    }

    /// Set a profile's team logo number and mark it as set by hand, as
    /// the game's logo pick does (`func_020284e4`), so it isn't refilled
    /// from the team's default. The save's own picture is kept.
    pub fn set_profile_logo(&mut self, profile: usize, logo: u8) {
        self.data[Self::profile(profile) + PROFILE_LOGO] = logo;
        self.data[Self::profile(profile) + PROFILE_CUSTOM] |= CUSTOM_EMBLEM;
        self.edited = true;
    }
}
