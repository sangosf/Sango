//! The Transformation Archives: the folder table's premade folders.

use super::*;

/// A Transformation Archive: a premade folder that replaces one of the
/// four folders while its ID is in the folder's entry.
#[derive(Clone, Debug)]
pub struct Archive {
    /// The ID a folder entry holds ([`FIRST_ARCHIVE_ID`] up).
    pub id: u16,
    pub name: String,
    pub cards: [u16; 30],
    /// The Noise form Mega Man fights in (1 Libra ... 10 Wolf).
    pub noise: u8,
}

impl Archive {
    /// 0 F1, 1 F2, 2 F3 (`TransformationArchive_GetLevel`).
    pub fn level(&self) -> u8 {
        ((self.id - FIRST_ARCHIVE_ID) % 3) as u8
    }

    /// The base max HP the game wants before it lets you put the archive
    /// on (`FolderScreen_EquipArchive`): 200 for F2, 350 for F3.
    pub fn min_base_hp(&self) -> u32 {
        [0, 200, 350][self.level() as usize]
    }
}

/// The Transformation Archives in the folder table's entry 1 (`folders`,
/// [`FOLDERS_ENTRY`]), named from the folder names (`names`,
/// [`FOLDER_NAMES_BLOCK`]).
pub(super) fn archives_of(folders: &[u8], names: &[String]) -> Vec<Archive> {
    folders
        .chunks_exact(FOLDER_RECORD)
        .enumerate()
        .skip(FIRST_ARCHIVE_ENTRY)
        .take(NUM_ARCHIVES)
        .map(|(entry, r)| Archive {
            id: 0x3000 + entry as u16,
            name: names.get(entry).map(|n| n.trim().to_string()).unwrap_or_default(),
            cards: std::array::from_fn(|i| u16::from_le_bytes([r[2 * i], r[2 * i + 1]])),
            noise: r[0x3c],
        })
        .collect()
}

/// The Transformation Archives of an SF3 cart (the one a match runs, its
/// Mod and Patches in), read without building its [`Assets`]: the same
/// table [`Assets::archives`] gives for it, names as the cart spells them.
/// None for a cart that isn't a supported SF3 one.
pub fn archives_from_rom(rom: &[u8]) -> Option<Vec<Archive>> {
    let offsets: &'static Offsets = match rom.get(0x0c..0x10)? {
        b"CRRE" => &CRRE_00,
        b"CRBE" => &CRBE_00,
        b"CRRJ" => &CRRJ_01,
        b"CRBJ" => &CRBJ_01,
        _ => return None,
    };
    let cart = nds::Cart::new(rom.to_vec());
    let folders = archive_entry(cart.file(offsets.infotbl), FOLDERS_ENTRY).unwrap_or_default();
    let names: Vec<String> = message_table(cart.file(offsets.names.0), FOLDER_NAMES_BLOCK)
        .unwrap_or_default()
        .iter()
        .map(|m| if offsets.japanese { decode_japanese(m) } else { decode(m) })
        .collect();
    Some(archives_of(&folders, &names))
}
