//! What the editor's views ask of the [`Assets`].

use super::*;

impl Assets {
    /// Team logo `n` (1-10, the profile's logo number) on the
    /// [`TEAM_LOGO_CANVAS`]; `None` for 0 (hand-drawn), unknown numbers
    /// or a cart it can't be read from.
    pub fn team_logo(&self, n: u8) -> Option<&Picture> {
        self.team_logos.get(n as usize)?.as_ref()
    }

    /// The Purpose text of the team whose logo is `n` (1-10), as the cart
    /// writes it ("Luna for SBPrez").
    pub fn team_purpose(&self, n: u8) -> Option<&str> {
        self.team_purposes.get(n as usize).map(|t| t.trim()).filter(|t| !t.is_empty() && n != 0)
    }

    /// Character `id`'s name, as the cart writes it (3 "Luna Platz").
    pub fn character_name(&self, id: u32) -> Option<&str> {
        self.character_names.get(id as usize).map(|t| t.trim()).filter(|t| !t.is_empty())
    }

    /// Black Ace's or Red Joker's mugshot (the field's still face, 40x48).
    pub fn version_mugshot(&self, version: crate::save::Version) -> Option<&Picture> {
        self.version_mugshots[(version == crate::save::Version::RedJoker) as usize].as_ref()
    }

    /// Black Ace's or Red Joker's METEOR SERVER ACCESS banner (128x64).
    pub fn version_banner(&self, version: crate::save::Version) -> Option<&Picture> {
        self.version_banners[(version == crate::save::Version::RedJoker) as usize].as_ref()
    }

    /// The Record screen's 12 rows, in its order.
    pub fn boss_records(&self) -> &[BossRecord] {
        &self.boss_records
    }

    /// The best-time steps of the Galaxy Advance damage (12.00 s, 14.00 s
    /// ... 32.00 s, packed like the save's times).
    pub fn ga_time_limits(&self) -> &[u32; NUM_GA_TIME_LIMITS] {
        &self.ga_time_limits
    }

    /// Galaxy Advance card `card`'s row: the boss record it reads (0 none)
    /// and its 12 values, slowest first. `None` for any other card.
    pub fn galaxy_advance(&self, card: usize) -> Option<(u16, [u16; NUM_GA_DAMAGES])> {
        let damage = u16::from_le_bytes(self.raw(card)?[8..10].try_into().unwrap()) as u32;
        if damage & GA_DAMAGE_ROW == 0 {
            return None;
        }
        let row = (damage & !GA_DAMAGE_ROW) as usize;
        // The game falls back to row 0 past the table.
        self.galaxy_advances.get(row).or(self.galaxy_advances.first()).copied()
    }

    /// The cart's version and its DS menu icon, 32x32.
    /// A title screen mark as the game draws it, if the cart's files
    /// decode.
    pub fn title_mark(&self, star: MainMenuStar) -> Option<&Picture> {
        let at = MAIN_MENU_STARS.iter().position(|&s| s == star)?;
        self.title_marks.get(at)?.as_ref()
    }

    pub fn version_icon(&self) -> Option<(Version, &image::RgbaImage)> {
        self.version_icon.as_ref().map(|(v, icon)| (*v, icon))
    }

    /// Whether this is a JP cart (its text is Japanese).
    pub fn japanese(&self) -> bool {
        self.offsets.japanese
    }

    /// What Red Joker calls Ace Program (JokrPrgm, ジョーカーＰＧＭ).
    pub fn joker_program(&self) -> &str {
        &self.joker_program
    }

    /// A Noise form's pictures (0 none ... 11 Rogue).
    pub fn noise_art(&self, form: usize) -> Option<&NoiseArt> {
        self.noise_art.get(form)
    }

    /// Server `server`'s name (1-56): "Taurus" for Satellite Server LV1,
    /// "Alpha" for Meteor Server LV1.
    pub fn server_name(&self, server: u8) -> Option<&str> {
        self.server_names.get(server as usize).map(|n| n.trim()).filter(|n| !n.is_empty() && server != 0)
    }

    /// HP Memory kind `n`'s name (0 HPMem10, 1 HPMem20).
    pub fn hp_memory_name(&self, n: usize) -> Option<&str> {
        self.hp_memory_names.get(n).map(String::as_str).filter(|s| !s.is_empty())
    }

    /// Item list 2's item `n`'s name (item 0x1000 + n; 8 Mr. Hertz, 13
    /// Noise Frag).
    pub fn key_item_name(&self, n: usize) -> Option<&str> {
        self.key_item_names.get(n).map(String::as_str).filter(|s| !s.is_empty())
    }

    /// Sub Card `n`'s name (0 SmEnrgy ... 5 SrchEye).
    pub fn sub_card_name(&self, n: usize) -> Option<&str> {
        self.sub_card_names.get(n).map(String::as_str)
    }

    /// The Brother screen's card for an Opponent Noise slot of `form`
    /// (1-10), 80x48.
    pub fn opponent_card(&self, form: u8) -> Option<&Picture> {
        self.brother_cards.get(OPPONENT_CARDS.get(form as usize).copied().flatten()?)
    }

    /// The background of a Brother's card on the folder screen, 72x54
    /// (a Standard card's picture): dark gray with green lines for a
    /// Black Ace Brother, red with orange lines for a Red Joker one.
    pub fn brother_card_background(&self, red_joker: bool) -> Option<&Picture> {
        self.brother_card_backgrounds[red_joker as usize].as_ref()
    }

    /// [`brother_card_background`](Self::brother_card_background) uncut:
    /// the folder screen's whole 77x59 picture window, with the 72x54 one
    /// at [`brother_card_picture_at`](Self::brother_card_picture_at) in it.
    pub fn brother_card_window(&self, red_joker: bool) -> Option<&Picture> {
        self.brother_card_windows[red_joker as usize].as_ref()
    }

    /// The folder screen's EQUIPD label, without its empty edges: green and yellow while
    /// `on`, blue while off, as the game shows a Brother card switched on
    /// or off (the language's `subscreen_local.bin` entry 4, cell 0,
    /// frames 0 and 1).
    pub fn equipped_label(&self, on: bool) -> Option<&Picture> {
        self.equipped_labels[!on as usize].as_ref()
    }

    /// The "E" the folder list puts before the equipped folder's name,
    /// 11x11 without its empty edges (the language's `subscreen_local.bin` entry 2, cell 0).
    pub fn equipped_folder_mark(&self) -> Option<&Picture> {
        self.equipped_folder_mark.as_ref()
    }

    /// Where a card's 72x54 picture sits in the folder screen's window.
    pub fn brother_card_picture_at(&self) -> (u32, u32) {
        (CARD_PANEL_PICTURE.0 as u32, CARD_PANEL_PICTURE.1 as u32)
    }

    /// The description the game gives a Brother card (0x500-0x505), by
    /// where its Brother's data came from (`BattleCard_GetDescriptionIndex`,
    /// RE notes `docs/card_text.md`): `mess_sub` block 2 entry 0 for a real
    /// Brother ("DL data from BroAccsPoint"), 1 for a Satellite Server, 3
    /// for a Meteor Server, 2 for an Opponent Noise.
    pub fn brother_card_description(&self, source: BrotherCardSource) -> Option<&str> {
        let entry = match source {
            BrotherCardSource::Brother => 0,
            BrotherCardSource::SatelliteServer => 1,
            BrotherCardSource::OpponentNoise => 2,
            BrotherCardSource::MeteorServer => 3,
        };
        self.descriptions_500.get(entry).map(String::as_str).filter(|d| !d.is_empty())
    }

    /// The Custom Screen's card for a Satellite Server slot, or a Meteor
    /// Server one, 72x54 like a Standard card's picture.
    pub fn battle_server_card(&self, meteor: bool) -> Option<&Picture> {
        self.battle_server_cards[meteor as usize].as_ref()
    }

    /// The Brother screen's card for an empty Brother slot while Mega Man
    /// has Rogue Noise (purple, the Rogue mark), 80x48.
    pub fn rogue_empty_card(&self) -> Option<&Picture> {
        self.rogue_empty_card.as_ref()
    }

    /// The Brother screen's ACCESS card for a Satellite Server slot, or a
    /// Meteor Server one, 80x48.
    pub fn access_card(&self, meteor: bool) -> Option<&Picture> {
        self.brother_cards.get(if meteor { METEOR_ACCESS_CARD } else { SATELLITE_ACCESS_CARD })
    }

    /// The 30 Transformation Archives, in ID order; empty if the cart's
    /// files don't decode.
    pub fn archives(&self) -> &[Archive] {
        &self.archives
    }

    /// The archive with ID `id`, if it is one of the 30.
    pub fn archive(&self, id: u16) -> Option<&Archive> {
        self.archives.iter().find(|a| a.id == id)
    }

    /// Server `server`'s 35 cards (1-56), row by row.
    pub fn server_cards(&self, server: u8) -> Option<&[u16; SERVER_CARDS]> {
        self.servers.get(server as usize).filter(|_| server != 0)
    }

    /// A card's picture at a Standard card's size: a Mega's or Giga's
    /// bigger picture scaled down to it.
    pub fn standard_size_picture(&self, id: usize) -> Option<Picture> {
        let picture = match id.checked_sub(FIRST_SPECIAL_ID) {
            Some(i) => &self.pictures_500.get(i)?.as_ref()?.0,
            None => &self.pictures(id)?.0,
        };
        let (w, h) = CARD_PICTURE_SIZE;
        if picture.dimensions() == (w, h) {
            return Some(picture.clone());
        }
        Some(image::imageops::resize(picture, w, h, image::imageops::FilterType::Lanczos3))
    }

    /// White Card set `n`'s four cards, or `None` past the table (the
    /// game reads those as the empty set 0).
    pub fn white_card_set(&self, n: usize) -> Option<[u16; 4]> {
        self.white_cards.get(n).copied()
    }

    pub fn num_white_card_sets(&self) -> usize {
        self.white_cards.len()
    }

    pub fn ability(&self, id: u16) -> Option<&Ability> {
        self.abilities.get(id.checked_sub(FIRST_ABILITY)? as usize)
    }

    pub fn abilities(&self) -> &[Ability] {
        &self.abilities
    }

    pub fn noise_card(&self, number: usize) -> Option<&NoiseCard> {
        self.noise_cards.get(number)
    }

    pub fn noise_cards(&self) -> &[NoiseCard] {
        &self.noise_cards
    }

    /// A Purpose (0-9).
    pub fn purpose(&self, purpose: usize) -> Option<&Purpose> {
        self.purposes.get(purpose)
    }

    /// How the Purpose bonuses add up on this cart ([`purpose_limits`]).
    pub fn purpose_limits(&self) -> &PurposeLimits {
        &self.purpose_limits
    }

    /// One of the Purpose Card screen's labels ([`PURPOSE_LABEL_TURN`],
    /// [`PURPOSE_LABEL_ACCESS`]).
    pub fn purpose_card_label(&self, label: usize) -> Option<&str> {
        self.purpose_card_labels.get(label).map(String::as_str).filter(|l| !l.is_empty())
    }

    pub fn mega_weapon(&self, id: u16) -> Option<&MegaWeapon> {
        self.mega_weapons.get(id.checked_sub(FIRST_MEGA_WEAPON)? as usize)
    }

    /// The green Zenny coins the battle Results screen shows for a Zenny
    /// reward, 72x54 like a Standard card's picture.
    pub fn zenny_picture(&self) -> Option<&Picture> {
        self.zenny_picture.as_ref()
    }

    /// The "NO DATA" card the battle Results screen shows when Card Finder
    /// finds no card, 72x54 like a Standard card's picture.
    pub fn no_data_picture(&self) -> Option<&Picture> {
        self.no_data_picture.as_ref()
    }

    /// The "ABILITY" card the battle Results screen shows for an ability
    /// reward, 72x54 like a Standard card's picture.
    pub fn ability_picture(&self) -> Option<&Picture> {
        self.ability_picture.as_ref()
    }

    pub fn mega_weapons(&self) -> &[MegaWeapon] {
        &self.mega_weapons
    }

    /// A mark frame (see [`Offsets::marks`]).
    pub fn mark(&self, frame: usize) -> Option<&image::RgbaImage> {
        self.marks.get(frame)
    }

    /// A mark drawn as a row icon: the element and property frames draw
    /// a 12x12 box in the top-left corner of their 16x16 cell, so the
    /// empty rest is cut away.
    pub(super) fn mark_icon(&self, frame: usize) -> Option<image::RgbaImage> {
        let mark = self.marks.get(frame)?;
        Some(image::imageops::crop_imm(mark, 0, 0, MARK_ICON_SIZE, MARK_ICON_SIZE).to_image())
    }

    /// A card's property marks, in the game's order: sword (flag 0x80),
    /// break (0x100), wind (0x400).
    pub fn card_marks(&self, id: usize) -> Vec<usize> {
        let Some(card) = self.raw(id) else {
            return vec![];
        };
        let flags = u16::from_le_bytes([card[2], card[3]]);
        [(0x0080, MARK_SWORD), (0x0100, MARK_BREAK), (0x0400, MARK_WIND)]
            .into_iter()
            .filter(|(bit, _)| flags & bit != 0)
            .map(|(_, mark)| mark)
            .collect()
    }

    /// A card's flags (0x0001 an attack, 0x0080 sword, 0x0100 break, 0x4000
    /// attack not shown; RE notes `docs/battle_card_fields.md`).
    pub fn card_flags(&self, id: usize) -> Option<u16> {
        let card = self.raw(id)?;
        Some(u16::from_le_bytes([card[2], card[3]]))
    }

    /// A card's 16-byte entry: `gBattleCards`, or for 0x506 up (the
    /// server and Galaxy Advance cards, and the White Card sets'
    /// MteorLight 0x53a and AtomBlazer 0x53b) `gBattleCards500`.
    pub(super) fn raw(&self, id: usize) -> Option<&[u8; 16]> {
        match id.checked_sub(FIRST_SPECIAL_ID) {
            Some(i) if id >= FIRST_NAMED_500 => self.cards_500.get(i),
            Some(_) => None,
            None => self.cards.get(id.checked_sub(1)?),
        }
    }

    /// Whether a folder of a player of `version` (the version byte: 0
    /// Black Ace, 1 Red Joker) can hold card `id`: as `chip_is_legal`,
    /// but a Giga goes by `version` rather than the cart's. Every cart
    /// holds both versions' Gigas, names, art and stats included.
    pub fn card_is_legal_for(&self, id: usize, version: u8) -> bool {
        use sango_gamesupport_common_dataview::rom::Assets as _;
        match self.raw(id) {
            Some(card) if card[0] & 0x3 == 3 && card[1] != 0xff => {
                (card[1] == version || self.display.any_version_cards)
                    && (1..=LAST_CARD).contains(&id)
                    && self.names.get(id).is_some_and(|n| !n.is_empty())
            }
            _ => self.chip_is_legal(id),
        }
    }

    /// Whether card `id` is a card at all: of either version, obtainable
    /// or not.
    pub fn card_exists(&self, id: usize) -> bool {
        (1..=LAST_CARD).contains(&id) && self.raw(id).is_some() && self.names.get(id).is_some_and(|n| !n.is_empty())
    }

    /// Whether card `id` is one the game never gives out
    /// ([`NEVER_OBTAINABLE_CARDS`]) and no package the ROM runs offers it
    /// (`[editor] unobtainable_cards`).
    pub fn never_obtainable(&self, id: usize) -> bool {
        NEVER_OBTAINABLE_CARDS.contains(&id) && !self.display.unobtainable_cards
    }

    /// The edition required by a version-exclusive Giga that can go in a folder.
    pub fn exclusive_giga_version(&self, id: usize) -> Option<Version> {
        match (
            self.card_is_legal_for(id, Version::BlackAce.byte()),
            self.card_is_legal_for(id, Version::RedJoker.byte()),
        ) {
            (true, false) => Some(Version::BlackAce),
            (false, true) => Some(Version::RedJoker),
            _ => None,
        }
    }

    /// A card's version byte (0 Black Ace, 1 Red Joker, 0xff both).
    pub fn card_version(&self, id: usize) -> Option<u8> {
        Some(self.raw(id)?[1])
    }

    pub(super) fn pictures(&self, id: usize) -> Option<&(image::RgbaImage, image::RgbaImage)> {
        match id.checked_sub(FIRST_SPECIAL_ID) {
            Some(i) => self.pictures_500.get(i)?.as_ref(),
            None => self.pictures.get(id.checked_sub(1)?)?.as_ref(),
        }
    }
}
