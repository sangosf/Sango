//! Headless save preparation, staged edits, and session snapshots.

pub mod edit;
pub mod rules;

pub use edit::*;
pub use sango_gamesupport::GameRef;

/// Which sections of a loaded save can be edited in place. Each flag is a
/// capability probe — `view_*_mut(assets).is_some()`, against the ROM
/// assets the save is shown with — which needs `&mut save`,
/// so it's computed once and cached on the immutable [`SaveModel`] (a
/// frontend's per-frame render only holds `&SaveModel`). Sections a game
/// models itself answer through its editor crate (`SaveEditor::tab_editable`).
#[derive(Clone, Copy, Default)]
pub struct Editability {
    /// `view_chips_mut(assets).is_some()` — drives the Folder tab's Edit
    /// button.
    pub folder: bool,
}

impl Editability {
    /// Whether *any* section is editable — drives the single save-level Edit
    /// button (once open, the user navigates tabs to edit each section).
    pub fn any(&self) -> bool {
        self.folder
    }
}

pub struct SaveModel {
    pub game: GameRef,
    pub save_path: std::path::PathBuf,
    pub save: Box<dyn crate::save::Save + Send + Sync>,
    /// Which sections of this save can be edited in place. See [`Editability`].
    pub editability: Editability,
    pub assets: crate::SharedAssets,
}

impl SaveModel {
    /// Whether the effective ROM dataview accepts this chip id. The patched
    /// assets wrapper has already replaced the base answer when the manifest
    /// supplies explicit ranges.
    pub fn chip_is_legal(&self, chip_id: usize) -> bool {
        self.assets.chip_is_legal(chip_id)
    }
}

/// Probe every section's writable view once, against the ROM assets the
/// save is shown with. Constructing a mutable view has no side effects,
/// so this is a pure capability check.
pub fn probe_editability(
    save: &mut (dyn crate::save::Save + Send + Sync),
    assets: &dyn crate::rom::Assets,
) -> Editability {
    Editability {
        folder: save.view_chips_mut(assets).is_some(),
    }
}

pub fn prepare(
    game: GameRef,
    rom: Vec<u8>,
    save_path: std::path::PathBuf,
    save: sango_gamesupport::BoxedSave,
    display: sango_gamesupport::AssetDisplay,
) -> sango_gamesupport::PreparedSave {
    let wram = crate::save_ref(save.as_ref()).as_raw_wram().into_owned();
    // A netplay-only game has no ROM assets behind its save — bake from
    // empty ones, and the editor shell renders its empty state.
    let assets: crate::SharedAssets = match game.load_rom_assets(rom, &wram, None, display) {
        Some(assets) => crate::unwrap_assets(assets),
        None => std::sync::Arc::new(crate::rom::EmptyAssets),
    };
    prepare_with_assets(game, save_path, save, assets)
}

/// [`prepare`] with ROM assets already parsed: the same game's and
/// packages' assets from an earlier pick, which don't depend on the save.
pub fn prepare_with_assets(
    game: GameRef,
    save_path: std::path::PathBuf,
    save: sango_gamesupport::BoxedSave,
    assets: crate::SharedAssets,
) -> sango_gamesupport::PreparedSave {
    sango_gamesupport::PreparedSave {
        game,
        save_path,
        save,
        assets: crate::wrap_shared_assets(assets),
    }
}

/// Convert the concrete prepared envelope into the editor's mutable model.
pub fn from_prepared(prepared: sango_gamesupport::PreparedSave) -> SaveModel {
    let mut save = crate::unwrap_save(prepared.save);
    let assets = crate::unwrap_assets(prepared.assets);
    let editability = probe_editability(&mut *save, &*assets);
    SaveModel {
        game: prepared.game,
        save_path: prepared.save_path,
        save,
        editability,
        assets,
    }
}

/// Serialize a save for a session without mutating the editor's staged copy.
///
/// Edits are applied to that copy as they happen, while its checksum is only
/// rebuilt when the user saves. A match can start before then, so session
/// snapshots must repair a clone rather than serializing the checksum-stale
/// editor value (or implicitly committing it to disk).
pub fn session_sram(save: &(dyn crate::save::Save + Send + Sync)) -> Vec<u8> {
    let mut snapshot = save.clone_box();
    snapshot.rebuild_checksum();
    snapshot.session_sram_dump()
}

#[cfg(test)]
mod tests {
    use super::session_sram;
    use crate::save::Save as _;
    use std::borrow::Cow;

    #[derive(Clone)]
    struct TestSave {
        value: u8,
        checksum: u8,
    }

    impl crate::save::Save for TestSave {
        fn to_sram_dump(&self) -> Vec<u8> {
            vec![self.value, self.checksum]
        }

        fn as_raw_wram(&self) -> Cow<'_, [u8]> {
            Cow::Owned(self.to_sram_dump())
        }

        fn rebuild_checksum(&mut self) {
            self.checksum = self.value;
        }
    }

    #[test]
    fn session_sram_repairs_a_clone_without_committing_the_editor_copy() {
        let staged = TestSave {
            value: 0x42,
            checksum: 0x11,
        };

        assert_eq!(session_sram(&staged), vec![0x42, 0x42]);
        assert_eq!(staged.to_sram_dump(), vec![0x42, 0x11]);
    }
}
