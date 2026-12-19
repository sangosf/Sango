//! The save/ROM dataview substrate — formerly the public
//! `tango-dataview` crate. The traits every game crate's `dataview`
//! module implements (`save::Save`, `rom::Assets`) plus the shared
//! helpers (NDS images, LZ77). No UI dependencies anywhere below this crate, so headless
//! game builds (pvp probes, engine hosts) get save parsing with no UI
//! toolkit linked.
//!
//! The public boundary crosses here through the opaque handles below:
//! `Game::parse_save` / `Game::load_rom_assets` hand the app
//! `sango_gamesupport::BoxedSave` / `BoxedAssets` envelopes minted by
//! [`wrap_save`] / [`wrap_assets`]; this crate is the only place that
//! looks back inside them.

pub mod legality;
pub mod model;
pub mod nds;
pub mod rom;
pub mod save;

#[cfg(target_endian = "big")]
compile_error!("Big endian architectures are not currently supported");

/// The concrete type behind every `sango_gamesupport::BoxedSave`.
pub struct SaveHandle(pub Box<dyn save::Save + Send + Sync>);

impl sango_gamesupport::SaveData for SaveHandle {
    fn validate(&self, assets: &dyn sango_gamesupport::AssetsData) -> Box<dyn sango_gamesupport::Validation> {
        Box::new(legality::validate(self.0.as_ref(), assets_ref(assets)))
    }

    fn to_sram_dump(&self) -> Vec<u8> {
        self.0.to_sram_dump()
    }

    fn rebuild_checksum(&mut self) {
        self.0.rebuild_checksum();
    }

    fn clone_box(&self) -> sango_gamesupport::BoxedSave {
        Box::new(SaveHandle(self.0.clone_box()))
    }

    fn snapshot_sram(&self) -> Vec<u8> {
        model::session_sram(self.0.as_ref())
    }

    fn files(&self) -> Vec<bool> {
        self.0.files()
    }

    fn selected_file(&self) -> usize {
        self.0.selected_file()
    }

    fn select_file(&mut self, file: usize) -> bool {
        self.0.select_file(file)
    }

    fn erase_file(&self, file: usize) -> Option<Vec<u8>> {
        self.0.erase_file(file)
    }

    fn can_copy_into(&self, dst: &dyn sango_gamesupport::SaveData) -> bool {
        self.0.can_copy_into(save_ref(dst))
    }

    fn copy_file_into(&self, file: usize, dst: &dyn sango_gamesupport::SaveData, dst_file: usize) -> Option<Vec<u8>> {
        self.0.copy_file_into(file, save_ref(dst), dst_file)
    }

    fn can_convert(&self) -> bool {
        self.0.can_convert()
    }

    fn picker_icon_id(&self, file: usize, cards: Option<&(dyn std::any::Any + Send + Sync)>) -> Option<u32> {
        self.0.picker_icon_id(file, cards)
    }

    fn converted(&self, keep_version_cards: bool) -> Option<Vec<u8>> {
        self.0.converted(keep_version_cards)
    }
}

/// Seal a parsed save into the public opaque envelope — for the game
/// crates' `parse_save_fn` and template registrations.
pub fn wrap_save(save: Box<dyn save::Save + Send + Sync>) -> sango_gamesupport::BoxedSave {
    Box::new(SaveHandle(save))
}

/// Recover the parsed save from the public envelope. Every `BoxedSave`
/// is minted by [`wrap_save`], so a mismatch is a wiring bug worth a
/// loud panic.
pub fn unwrap_save(save: sango_gamesupport::BoxedSave) -> Box<dyn save::Save + Send + Sync> {
    (save as Box<dyn std::any::Any>)
        .downcast::<SaveHandle>()
        .expect("BoxedSave must hold this crate's SaveHandle")
        .0
}

/// Borrow the parsed save inside the public envelope without consuming it.
pub fn save_ref(save: &dyn sango_gamesupport::SaveData) -> &(dyn save::Save + Send + Sync + 'static) {
    (save as &dyn std::any::Any)
        .downcast_ref::<SaveHandle>()
        .expect("BoxedSave must hold this crate's SaveHandle")
        .0
        .as_ref()
}

/// Parsed ROM assets, shared: a save editor and the cache that lets the
/// next save pick of the same game and Mod reuse them hold one copy.
pub type SharedAssets = std::sync::Arc<dyn rom::Assets + Send + Sync>;

/// The concrete type behind every `sango_gamesupport::BoxedAssets`.
pub struct AssetsHandle(pub SharedAssets);

impl sango_gamesupport::AssetsData for AssetsHandle {}

pub fn wrap_assets(assets: Box<dyn rom::Assets + Send + Sync>) -> sango_gamesupport::BoxedAssets {
    wrap_shared_assets(assets.into())
}

/// [`wrap_assets`] for assets that are already shared.
pub fn wrap_shared_assets(assets: SharedAssets) -> sango_gamesupport::BoxedAssets {
    Box::new(AssetsHandle(assets))
}

pub fn unwrap_assets(assets: sango_gamesupport::BoxedAssets) -> SharedAssets {
    (assets as Box<dyn std::any::Any>)
        .downcast::<AssetsHandle>()
        .expect("BoxedAssets must hold this crate's AssetsHandle")
        .0
}

/// Another hold on the assets inside the public envelope.
pub fn shared_assets(assets: &dyn sango_gamesupport::AssetsData) -> SharedAssets {
    (assets as &dyn std::any::Any)
        .downcast_ref::<AssetsHandle>()
        .expect("BoxedAssets must hold this crate's AssetsHandle")
        .0
        .clone()
}

/// Borrow the parsed assets inside the public envelope without consuming it.
pub fn assets_ref(assets: &dyn sango_gamesupport::AssetsData) -> &(dyn rom::Assets + Send + Sync + 'static) {
    (assets as &dyn std::any::Any)
        .downcast_ref::<AssetsHandle>()
        .expect("BoxedAssets must hold this crate's AssetsHandle")
        .0
        .as_ref()
}

// `?` in the game crates' parse fns lands dataview parse errors in the
// public error type. Boxed rather than a public variant of its own:
// the shape is private, the app only displays it.
impl From<save::Error> for sango_gamesupport::Error {
    fn from(e: save::Error) -> Self {
        sango_gamesupport::Error::Save(Box::new(e))
    }
}

/// `(0..n).map(f).collect()`, with the items spread over up to 8 threads.
/// For pure per-item work that would otherwise hold the window's thread,
/// like decoding and scaling every card's picture when a save opens:
/// the result is the same, in the same order.
///
/// Thread `k` takes items `k`, `k + threads`, `k + 2 * threads` and so
/// on, not a block of neighbours: the costly items sit together (SF3's
/// cards with pictures are its low IDs, 468 of 1,347 falling in 4 of 8
/// blocks), so blocks would leave half the threads idle.
pub fn par_map<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(1, |p| p.get()).min(8).min(n);
    if threads <= 1 {
        return (0..n).map(f).collect();
    }
    let f = &f;
    let mut lanes: Vec<std::vec::IntoIter<T>> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|k| s.spawn(move || (k..n).step_by(threads).map(f).collect::<Vec<T>>()))
            .collect();
        workers
            .into_iter()
            .map(|w| w.join().unwrap_or_else(|e| std::panic::resume_unwind(e)).into_iter())
            .collect()
    });
    (0..n)
        .map(|i| lanes[i % threads].next().expect("lane i % threads holds item i"))
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn par_map_keeps_order() {
        for n in [0, 1, 2, 7, 8, 9, 15, 16, 17, 474, 1000, 1347] {
            assert_eq!(super::par_map(n, |i| i * 3 + 1), (0..n).map(|i| i * 3 + 1).collect::<Vec<_>>());
        }
    }
}
