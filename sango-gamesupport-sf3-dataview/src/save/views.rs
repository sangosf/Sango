//! The shared editor's views of a save: the [`save::Save`] trait (dumps,
//! files, conversion), Mega Man's [`save::NaviView`] (max HP and the
//! folder rules), and the folders and Card Box ([`save::ChipsView`],
//! [`save::ChipsViewMut`]).

use super::*;

impl save::Save for Save {
    fn to_sram_dump(&self) -> Vec<u8> {
        // The flags say what a setter touched; a setter that forgets its
        // flag would have its edit dropped without a trace (Folder DEF and
        // tag cards did), so what differs from the file as read counts too.
        let read = read_file(&self.flash, self.file);
        let edited = self.edited || read.as_ref().is_some_and(|(data, _)| *data != self.data);
        let small_edited = self.small_edited || read.as_ref().is_some_and(|(_, small)| *small != self.small);
        if !edited && !small_edited {
            return self.flash.clone();
        }
        let mut flash = self.flash.clone();
        if edited {
            if let Some(region) = Region::read(&flash, FILE_REGIONS[self.file]) {
                write_bank(&mut flash, &region, &self.data, true);
            }
        }
        if let (true, Some(small)) = (small_edited, self.small.as_ref()) {
            // Raw, as the game stores it.
            if let Some(region) = Region::read(&flash, SMALL_REGIONS[self.file]) {
                write_bank(&mut flash, &region, small, false);
            }
        }
        flash
    }

    /// A match always boots DATA01 (the walk picks its row on the file
    /// select), so a picked DATA02 is written into DATA01's place, its
    /// small region too. The file on disk keeps both as they are.
    fn session_sram_dump(&self) -> Vec<u8> {
        let mut flash = self.to_sram_dump();
        if self.file == 0 {
            return flash;
        }
        // An erased DATA01 gets its region headers back first.
        if let Some(region) = region_or_copy(&mut flash, FILE_REGIONS[0], FILE_REGIONS[self.file]) {
            write_bank(&mut flash, &region, &self.data, true);
        }
        if let Some(small) = self.small.as_ref() {
            if let Some(region) = region_or_copy(&mut flash, SMALL_REGIONS[0], SMALL_REGIONS[self.file]) {
                write_bank(&mut flash, &region, small, false);
            }
        }
        flash
    }

    /// The dump as loaded with `file` erased, the last one too: the
    /// headers keep the version tag, so the dump still opens.
    fn erase_file(&self, file: usize) -> Option<Vec<u8>> {
        self.files().get(file).copied()?.then(|| erase_file(&self.flash, file))
    }

    /// Another SF3 dump of the same version: the build tag is the
    /// version, and either region's cart writes the same one.
    fn can_copy_into(&self, dst: &(dyn save::Save + Send + Sync)) -> bool {
        dst.as_any().downcast_ref::<Save>().is_some_and(|dst| dst.version == self.version)
    }

    fn copy_file_into(&self, file: usize, dst: &(dyn save::Save + Send + Sync), dst_file: usize) -> Option<Vec<u8>> {
        if !self.can_copy_into(dst) || dst_file >= FILE_REGIONS.len() {
            return None;
        }
        let dst = dst.as_any().downcast_ref::<Save>()?;
        copy_file(&self.flash, file, &dst.flash, dst_file)
    }

    fn can_convert(&self) -> bool {
        true
    }

    /// The card `file` leads with in the save picker
    /// ([`Save::lead_card`]), as `cards` (the picked Mod's
    /// [`rom::PickerCards`], whose pictures the picker draws) have it, or
    /// the clean cart's ([`crate::picker_cards::cards`]) without them.
    fn picker_icon_id(&self, file: usize, cards: Option<&(dyn std::any::Any + Send + Sync)>) -> Option<u32> {
        let clean;
        let cards = match cards.and_then(|c| c.downcast_ref::<rom::PickerCards>()) {
            Some(cards) => cards,
            None => {
                clean = crate::picker_cards::cards()?;
                &*clean
            }
        };
        let card = if file == self.file {
            Save::lead_card(&self.data, cards)
        } else {
            Save::lead_card(&read_file(&self.flash, file)?.0, cards)
        };
        card.map(u32::from)
    }

    /// The dump as loaded, made the other version's ([`convert_version`]).
    fn converted(&self, keep_version_cards: bool) -> Option<Vec<u8>> {
        let to = match self.version {
            Version::RedJoker => Version::BlackAce,
            Version::BlackAce => Version::RedJoker,
        };
        convert_version(&self.flash, to, keep_version_cards)
    }

    fn files(&self) -> Vec<bool> {
        (0..FILE_REGIONS.len()).map(|f| read_file(&self.flash, f).is_some()).collect()
    }

    fn selected_file(&self) -> usize {
        self.file
    }

    fn select_file(&mut self, file: usize) -> bool {
        if file == self.file {
            return true;
        }
        let Some((data, small)) = (file < FILE_REGIONS.len()).then(|| read_file(&self.flash, file)).flatten() else {
            return false;
        };
        self.file = file;
        self.data = data;
        self.small = small;
        self.edited = false;
        self.small_edited = false;
        self.card_list_before_fix = None;
        true
    }

    fn as_raw_wram(&self) -> std::borrow::Cow<'_, [u8]> {
        std::borrow::Cow::Borrowed(&self.data)
    }

    /// The checks are written with the file, on the way out.
    fn rebuild_checksum(&mut self) {}

    /// A folder holding a Transformation Archive shows that cart's
    /// archive (`assets`'), none without an SF3 cart.
    fn view_chips<'a>(
        &'a self,
        assets: &'a dyn sango_gamesupport_common_dataview::rom::Assets,
    ) -> Option<Box<dyn save::ChipsView + 'a>> {
        Some(Box::new(ChipsView { save: self, archives: cart_archives(assets) }))
    }

    fn view_chips_mut<'a>(
        &'a mut self,
        assets: &'a dyn sango_gamesupport_common_dataview::rom::Assets,
    ) -> Option<Box<dyn save::ChipsViewMut + 'a>> {
        Some(Box::new(ChipsView { save: self, archives: cart_archives(assets) }))
    }

    /// Mega Man, for his max HP and the folder rules the shared editor
    /// checks folders against.
    fn view_navi(&self) -> Option<Box<dyn save::NaviView + '_>> {
        Some(Box::new(NaviView { save: self }))
    }
}

struct NaviView<'a> {
    save: &'a Save,
}

impl save::NaviView for NaviView<'_> {
    fn navi(&self) -> usize {
        0
    }

    fn max_hp(&self, _assets: &dyn sango_gamesupport_common_dataview::rom::Assets) -> u16 {
        self.save.max_hp()
    }

    /// The game's folder rules (RE notes `docs/save.md`, `Folder_CheckSlot`):
    /// five copies of a Standard card, one of each Mega and Giga card, five
    /// Megas and one Giga, plus the bonuses from the equipped abilities,
    /// Noise Cards and Noise Hand ([`Save::class_bonuses`]). An uneditable
    /// folder isn't checked ([`save::ChipsView::folder_checked`]).
    fn folder_limits(&self, assets: &dyn sango_gamesupport_common_dataview::rom::Assets) -> save::FolderLimits {
        let cards: Vec<&rom::NoiseCard> = match assets.underlying_any().downcast_ref::<rom::Assets>() {
            Some(cart) => equipped_noise_cards(&self.save.data, cart),
            None => vec![],
        };
        let (mega, giga) = self.save.class_bonuses(&cards);
        save::FolderLimits {
            mega_limit: Some(5 + mega),
            giga_limit: Some(1 + giga),
            // A mod's card type allows copies like a Standard card (its
            // own folder limit still applies) or one, like a Mega.
            max_copies: |card| match card.class() {
                sango_gamesupport_common_dataview::rom::ChipClass::Mega
                | sango_gamesupport_common_dataview::rom::ChipClass::Giga => 1,
                sango_gamesupport_common_dataview::rom::ChipClass::Custom => {
                    // Never past the type's folder limit: one card that
                    // fills it is at its own limit too.
                    match card.card_type() {
                        Some(t) if t.copies => t.copy_limit.unwrap_or(5).min(t.folder_limit.unwrap_or(usize::MAX)),
                        _ => 1,
                    }
                }
                sango_gamesupport_common_dataview::rom::ChipClass::Standard => 5,
            },
            reg_tag_standard_only: true,
            card_type_limits: true,
            ..Default::default()
        }
    }

    /// A Brother's folder is held to what a legit player can reach, not
    /// to this save's bonuses.
    fn limits_of_folder(
        &self,
        assets: &dyn sango_gamesupport_common_dataview::rom::Assets,
        folder_idx: usize,
    ) -> save::FolderLimits {
        let mut limits = self.folder_limits(assets);
        if (FIRST_BROTHER_FOLDER..ALL_FOLDERS).contains(&folder_idx) {
            let usage = sango_gamesupport_common_dataview::legality::FolderUsage::scan(self.save, assets, folder_idx);
            let (mega, giga) = legit_class_limits(usage.mega, usage.giga);
            limits.mega_limit = Some(mega);
            limits.giga_limit = Some(giga);
            limits.class_limit_choices = open_class_limits(usage.mega, usage.giga);
            // The Brother's Gigas are their own version's.
            if let Some(cart) = assets.underlying_any().downcast_ref::<rom::Assets>() {
                let version = self.save.profile_version(folder_idx - FIRST_BROTHER_FOLDER + 1).byte();
                limits.legal_ids = Some((0..assets.num_chips()).map(|id| cart.card_is_legal_for(id, version)).collect());
            }
        }
        limits
    }

    /// A folder marked as a Transformation Archive folder isn't checked:
    /// either version's cards, and the ones the game never gives out
    /// (owner, 2026-12-16).
    fn unchecked_legal_ids(&self, assets: &dyn sango_gamesupport_common_dataview::rom::Assets) -> Option<Vec<bool>> {
        let cart = assets.underlying_any().downcast_ref::<rom::Assets>()?;
        Some((0..assets.num_chips()).map(|id| cart.card_exists(id)).collect())
    }
}

/// The Transformation Archives of the SF3 cart behind `assets`, none
/// for other assets.
fn cart_archives(assets: &dyn sango_gamesupport_common_dataview::rom::Assets) -> &[rom::Archive] {
    assets.underlying_any().downcast_ref::<rom::Assets>().map_or(&[], rom::Assets::archives)
}

pub(super) struct ChipsView<'a, S> {
    pub(super) save: S,
    /// The cart's archives, for a folder that holds one.
    pub(super) archives: &'a [rom::Archive],
}

impl<'a, S: std::ops::Deref<Target = Save>> ChipsView<'a, S> {
    /// The archive whose cards `folder_index` shows: a folder's own index
    /// while it holds one, not its own-cards index.
    fn archive_shown(&self, folder_index: usize) -> Option<&'a rom::Archive> {
        match view_folder(folder_index) {
            (folder, false) => self.save.folder_archive_loaded(folder, self.archives),
            (_, true) => None,
        }
    }

    /// The save folder `folder_index` writes to, unless it shows an
    /// archive's cards or names none.
    fn writable(&self, folder_index: usize) -> Option<usize> {
        let (folder, own) = view_folder(folder_index);
        let in_range = if own { folder < NUM_ARCHIVE_FOLDERS } else { folder < ALL_FOLDERS };
        (in_range && self.archive_shown(folder_index).is_none()).then_some(folder)
    }
}

impl<S: std::ops::Deref<Target = Save>> save::ChipsView for ChipsView<'_, S> {
    /// Mega Man's 4, the 6 Brothers', then Folders 1-3's own cards
    /// ([`FIRST_OWN_CARDS_FOLDER`]).
    fn num_folders(&self) -> usize {
        ALL_FOLDERS + NUM_ARCHIVE_FOLDERS
    }

    fn folder_size(&self) -> usize {
        FOLDER_SIZE
    }

    fn equipped_folder_index(&self) -> usize {
        self.save.equipped_folder()
    }

    /// Not while the folder's uneditable flag is set.
    fn folder_checked(&self, folder_index: usize) -> bool {
        let (folder, _) = view_folder(folder_index);
        folder >= NUM_FOLDERS || self.save.folder_checked(folder)
    }

    /// The default card.
    /// An archive has none (the game sets its working copy's to 0xff).
    fn regular_chip_index(&self, folder_index: usize) -> Option<Option<usize>> {
        let (folder, _) = view_folder(folder_index);
        (folder < NUM_FOLDERS)
            .then(|| self.archive_shown(folder_index).map_or(self.save.folder_default(folder), |_| None))
    }

    /// The tag cards, shown only while the game uses them (Gemini Noise).
    fn tag_chip_indexes(&self, folder_index: usize) -> Option<Option<[usize; 2]>> {
        let (folder, _) = view_folder(folder_index);
        (folder < NUM_FOLDERS && self.save.tags_in_use())
            .then(|| self.archive_shown(folder_index).map_or(self.save.folder_tags(folder), |_| None))
    }

    /// A folder holding an archive shows the archive's cards, as the game
    /// uses them; its own-cards index shows the save's.
    fn chip(&self, folder_index: usize, chip_index: usize) -> Option<save::Chip> {
        let (folder, _) = view_folder(folder_index);
        if folder_index >= ALL_FOLDERS + NUM_ARCHIVE_FOLDERS || chip_index >= FOLDER_SIZE {
            return None;
        }
        let id = match self.archive_shown(folder_index) {
            Some(archive) => archive.cards[chip_index],
            None => self.save.folder_card(folder, chip_index),
        };
        match id {
            0 | 0xffff => None,
            id => Some(save::Chip { id: id as usize }),
        }
    }

    /// The card list counts the copies in the save's four folders too;
    /// the Card Box shows what's left (`func_ov112_02166e10`).
    fn box_counts(&self) -> Vec<usize> {
        let mut counts: Vec<usize> = (0..NUM_LISTED_CARDS).map(|card| self.save.card_count(card)).collect();
        // The save's own cards, under an archive too.
        for folder in 0..NUM_FOLDERS {
            for slot in 0..FOLDER_SIZE {
                let id = self.save.folder_card(folder, slot) as usize;
                if let (false, Some(count)) = (id == 0 || id == 0xffff, counts.get_mut(id)) {
                    *count = count.saturating_sub(1);
                }
            }
        }
        counts
    }

    /// The folder screen's "+n" ([`Save::card_attack_bonus`]), in Mega
    /// Man's own folders only: the Brothers' cards go by their abilities.
    fn attack_bonus(
        &self,
        assets: &dyn sango_gamesupport_common_dataview::rom::Assets,
        folder_index: usize,
        id: usize,
    ) -> u32 {
        match assets.underlying_any().downcast_ref::<rom::Assets>() {
            Some(cart) if view_folder(folder_index).0 < NUM_FOLDERS => self.save.card_attack_bonus(cart, id),
            _ => 0,
        }
    }
}

impl<S: std::ops::DerefMut<Target = Save>> save::ChipsViewMut for ChipsView<'_, S> {
    fn set_equipped_folder(&mut self, folder_index: usize) -> bool {
        if folder_index >= NUM_FOLDERS {
            return false;
        }
        self.save.set_equipped_folder(folder_index);
        true
    }

    /// Not while an archive's cards are shown: they're the ROM's.
    fn set_chip(&mut self, folder_index: usize, chip_index: usize, chip: save::Chip) -> bool {
        let Some(folder) = self.writable(folder_index) else {
            return false;
        };
        if chip_index >= FOLDER_SIZE || chip.id > u16::MAX as usize {
            return false;
        }
        self.save.set_folder_card(folder, chip_index, chip.id as u16);
        true
    }

    /// An empty slot holds 0. The editor only saves a short folder when
    /// it's marked uneditable; how the game reads the gaps there is
    /// untested. A tag pair on the slot goes with it,
    /// even while the tags are hidden (not Gemini), so it can't pass to
    /// the card put there next.
    fn clear_chip(&mut self, folder_index: usize, chip_index: usize) -> bool {
        let Some(folder) = self.writable(folder_index) else {
            return false;
        };
        if chip_index >= FOLDER_SIZE {
            return false;
        }
        self.save.set_folder_card(folder, chip_index, 0);
        if folder < NUM_FOLDERS && self.save.folder_tags(folder).is_some_and(|t| t.contains(&chip_index)) {
            self.save.set_folder_tags(folder, None);
        }
        true
    }

    fn set_regular_chip_index(&mut self, folder_index: usize, chip_index: Option<usize>) -> bool {
        let Some(folder) = self.writable(folder_index).filter(|&f| f < NUM_FOLDERS) else {
            return false;
        };
        if chip_index.is_some_and(|s| s >= FOLDER_SIZE) {
            return false;
        }
        self.save.set_folder_default(folder, chip_index);
        true
    }

    /// `None` clears the pair. A folder rewrite clears it while the tags
    /// are hidden too: they'd no longer follow their cards.
    fn set_tag_chip_indexes(&mut self, folder_index: usize, chip_indexes: Option<[usize; 2]>) -> bool {
        let Some(folder) = self.writable(folder_index).filter(|&f| f < NUM_FOLDERS) else {
            return false;
        };
        if chip_indexes.is_some_and(|t| t.iter().any(|&s| s >= FOLDER_SIZE)) {
            return false;
        }
        self.save.set_folder_tags(folder, chip_indexes);
        true
    }

    /// Only the cards with copies left outside the folders are in the box.
    fn arrange_box(&mut self, chips: &[usize]) {
        let counts = save::ChipsView::box_counts(self);
        let box_cards: Vec<usize> = chips
            .iter()
            .copied()
            .filter(|&card| counts.get(card).is_some_and(|&count| count > 0))
            .collect();
        self.save.arrange_card_box(&box_cards);
    }

    /// Nothing to do: a count changed through [`Save::set_card_count`]
    /// gets its check byte with it. Cleaning up a list an earlier cheat
    /// left tampered is its own edit ([`Save::set_card_list_fixed`]), not
    /// a side effect of editing a folder.
    fn rebuild_anticheat(&mut self) {}
}
