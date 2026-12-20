//! Baking a [`OpenSave`]: every image handle the save view draws from,
//! derived once per game+save so the per-frame `view()` only clones
//! handles. The `OpenSave` shape itself is public API on
//! `sango_gamesupport::loaded` (re-exported here); the baking is view
//! code and stays private.

use iced::widget::image as iced_image;
use std::collections::HashMap;

/// A loaded save's model plus this frontend's baked art for it.
pub struct OpenSave {
    /// Game, parsed save, assets, editability, applied patch. Reachable
    /// directly through `Deref`, so `loaded.save` still works.
    pub model: crate::model::SaveModel,
    /// The game's own save-editor UI — every game-shaped rendering
    /// question routes through this instead of tango probing the
    /// dataview generically. Resolved by the app's per-family registry
    /// at construction (the registry owns the feature gates).
    pub save_editor: &'static dyn crate::editor::GameSaveEditor,
    pub chip_icons: Vec<Option<iced_image::Handle>>,
    /// For chips whose icon is made from their card art (Star Force),
    /// that art scaled down from the original to each of
    /// [`ART_ICON_FACTORS`], so the list never enlarges a small copy.
    pub chip_art_icons: Vec<Option<ArtIcons>>,
    /// Full-size chip images (variable dimensions) for hover previews.
    pub chip_images: Vec<Option<(u32, u32, iced_image::Handle)>>,
    pub element_icons: HashMap<usize, iced_image::Handle>,
    /// Each chip's marks beside its element (see `Assets::chip_marks`),
    /// trimmed like the element icons, by chip id.
    pub chip_marks: Vec<Vec<iced_image::Handle>>,
    /// The most marks any chip carries: the width every row keeps for
    /// them, so the columns after stay lined up.
    pub max_chip_marks: usize,
    /// Logos for the streamer-mode Cover, as `(width, height, handle)` — one per
    /// variant in the loaded game's family, in the family's own order
    /// (so a family with two logos fans both out, the same way round
    /// whichever one is loaded). Built once here so
    /// the per-frame view() just clones the handles.
    pub logos: Vec<(u32, u32, iced_image::Handle)>,
    /// Which bake this art is, unique for the run: the same while saves
    /// of one game and Mod share it, so caches built from the art can
    /// key on it (an address can come back for different art).
    pub art_id: usize,
}

/// Everything [`from_model`] bakes from the ROM assets alone.
#[derive(Clone)]
struct Baked {
    chip_icons: Vec<Option<iced_image::Handle>>,
    chip_art_icons: Vec<Option<ArtIcons>>,
    chip_images: Vec<Option<(u32, u32, iced_image::Handle)>>,
    element_icons: HashMap<usize, iced_image::Handle>,
    chip_marks: Vec<Vec<iced_image::Handle>>,
    max_chip_marks: usize,
    logos: Vec<(u32, u32, iced_image::Handle)>,
    art_id: usize,
}

/// How many bakes are kept: as many as the versions whose assets the
/// ROM side keeps (one per SF3 version), so a pick of any of them takes
/// its handles instead of scaling every card again (about 8 ms).
const BAKES_KEPT: usize = 4;

/// The kept bakes, the one used last first, with the assets and game
/// each came from.
static BAKES: std::sync::Mutex<Vec<(crate::dataview::SharedAssets, crate::model::GameRef, Baked)>> =
    std::sync::Mutex::new(Vec::new());

/// The bake for `model`'s assets and game: a kept one, or a new one
/// (made without the lock held, so a bake made ahead on another thread
/// doesn't hold up a pick's).
fn baked_for(model: &crate::model::SaveModel) -> Baked {
    let same = |(assets, game, _): &(crate::dataview::SharedAssets, crate::model::GameRef, Baked)| {
        std::ptr::addr_eq(std::sync::Arc::as_ptr(assets), std::sync::Arc::as_ptr(&model.assets)) && *game == model.game
    };
    {
        let mut kept = BAKES.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(at) = kept.iter().position(same) {
            let hit = kept.remove(at);
            let baked = hit.2.clone();
            kept.insert(0, hit);
            return baked;
        }
    }
    let baked = bake(model);
    let mut kept = BAKES.lock().unwrap_or_else(|e| e.into_inner());
    kept.retain(|entry| !same(entry));
    kept.insert(0, (model.assets.clone(), model.game, baked.clone()));
    kept.truncate(BAKES_KEPT);
    baked
}

/// Reopen the private model/art bundle carried by the public loaded-save
/// envelope. Only the editor consumes it; save validation happens against the
/// prepared save before this bundle exists.
pub(crate) fn open(data: &sango_gamesupport::LoadedSave) -> &OpenSave {
    (&*data.payload as &dyn std::any::Any)
        .downcast_ref::<OpenSave>()
        .expect("LoadedSave payload must be this crate's OpenSave")
}

pub(crate) fn open_mut(payload: &mut dyn sango_gamesupport::LoadedSavePayload) -> &mut OpenSave {
    (payload as &mut dyn std::any::Any)
        .downcast_mut::<OpenSave>()
        .expect("LoadedSave payload must be this crate's OpenSave")
}

impl std::ops::Deref for OpenSave {
    type Target = crate::model::SaveModel;
    fn deref(&self) -> &Self::Target {
        &self.model
    }
}

impl std::ops::DerefMut for OpenSave {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.model
    }
}

/// The public chip table for [`sango_gamesupport::LoadedSave::chips`] —
/// what the embedder's own chip-labelled views (the match-analysis
/// chart's chip lanes) read, since they have chip ids and a loaded save
/// but no way into this crate's [`OpenSave`]. Icons come straight from
/// the bake above, so this is a name lookup plus refcount bumps. Card art
/// (Star Force: the cards with list art) also hands over the whole
/// picture, which the graph scales down itself at the display's scale.
pub fn chip_display_table(open: &OpenSave) -> Vec<sango_gamesupport::ChipDisplay> {
    (0..open.assets.num_chips())
        .map(|id| sango_gamesupport::ChipDisplay {
            name: open.assets.chip(id).and_then(|c| c.name()),
            icon: open.chip_icons.get(id).cloned().flatten(),
            art: open
                .chip_art_icons
                .get(id)
                .is_some_and(|a| a.is_some())
                .then(|| open.chip_images.get(id).cloned().flatten().map(|(_, _, h)| h))
                .flatten(),
        })
        .collect()
}

/// Make, ahead of a pick of it, the bake [`from_model`] takes for
/// `model`'s assets and game (off the window thread).
pub fn bake_ahead(model: &crate::model::SaveModel) {
    let _ = baked_for(model);
}

/// Bake every image handle the save view draws from, once per
/// game+save, so the per-frame `view()` only clones handles.
pub fn from_model(model: crate::model::SaveModel, save_editor: &'static dyn crate::editor::GameSaveEditor) -> OpenSave {
    let baked = baked_for(&model);
    OpenSave {
        model,
        save_editor,
        chip_icons: baked.chip_icons,
        chip_art_icons: baked.chip_art_icons,
        chip_images: baked.chip_images,
        element_icons: baked.element_icons,
        chip_marks: baked.chip_marks,
        max_chip_marks: baked.max_chip_marks,
        logos: baked.logos,
        art_id: baked.art_id,
    }
}

fn bake(model: &crate::model::SaveModel) -> Baked {
    let assets = model.assets.as_ref();

    // Chip icons (14x14 cropped from 16x16; an icon of any other size,
    // like Star Force's scaled-down card pictures, is used whole) + full
    // chip images for hover previews. Both lazy per id; pre-pass once at
    // load time. Star Force 3's art icons are Lanczos scalings, one per
    // card for the list size the display scale draws (the other sizes
    // are made when asked for); each card's work is its own, so it runs
    // on all cores, with the same handles in the same order.
    let level = sango_ui::widgets::card_art_level().0;
    let per_chip = crate::dataview::par_map(assets.num_chips(), |id| {
        let chip = assets.chip(id);
        (
            // An icon wider than the 28 px sprite box is made from the art.
            chip.as_ref().filter(|c| c.icon().width() > 28).map(|c| {
                let icons = art_icons(&c.image());
                let _ = &icons[level];
                icons
            }),
            chip.as_ref().map(|c| {
                let icon = c.icon();
                if icon.dimensions() == (16, 16) {
                    cropped_handle(&icon, 1, 1, 14, 14)
                } else {
                    let (w, h) = icon.dimensions();
                    iced_image::Handle::from_rgba(w, h, icon.into_raw())
                }
            }),
            chip.as_ref().map(|c| {
                let img = c.image();
                let (w, h) = (img.width(), img.height());
                (w, h, iced_image::Handle::from_rgba(w, h, img.into_raw()))
            }),
        )
    });
    let mut chip_icons: Vec<Option<iced_image::Handle>> = Vec::with_capacity(per_chip.len());
    let mut chip_images: Vec<Option<(u32, u32, iced_image::Handle)>> = Vec::with_capacity(per_chip.len());
    let mut chip_art_icons: Vec<Option<ArtIcons>> = Vec::with_capacity(per_chip.len());
    for (art, icon, image) in per_chip {
        chip_art_icons.push(art);
        chip_icons.push(icon);
        chip_images.push(image);
    }

    let chip_marks: Vec<Vec<iced_image::Handle>> = (0..assets.num_chips())
        .map(|id| {
            assets
                .chip_marks(id)
                .iter()
                .map(sprite_handle)
                .collect()
        })
        .collect();
    let max_chip_marks = chip_marks.iter().map(Vec::len).max().unwrap_or(0);

    // Element icons: element ids are sparse; try the small id space.
    let mut element_icons = HashMap::new();
    for id in 0..32 {
        if let Some(img) = assets.element_icon(id) {
            element_icons.insert(id, sprite_handle(&img));
        }
    }

    // Logos for the streamer-mode Cover: every variant in this game's family, in
    // the family's own order. The per-game `LazyImage` caches the PNG
    // decode; `to_rgba8` + `from_rgba` run once here so the per-frame
    // view() just clones handles.
    let logos: Vec<(u32, u32, iced_image::Handle)> = model
        .game
        .family
        .games
        .iter()
        // A game with no logo (netplay-only) simply contributes none.
        .filter_map(|gi| {
            let img = gi.logo_image?.to_rgba8();
            let (w, h) = img.dimensions();
            Some((w, h, iced_image::Handle::from_rgba(w, h, img.into_raw())))
        })
        .collect();

    static NEXT_ART_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);
    Baked {
        chip_icons,
        chip_art_icons,
        chip_images,
        element_icons,
        chip_marks,
        max_chip_marks,
        logos,
        art_id: NEXT_ART_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
    }
}

/// A small sprite's handle: a 16x16 one (the GBA games' element icons)
/// loses its 1px transparent border, any other size is used whole.
fn sprite_handle(img: &image::RgbaImage) -> iced_image::Handle {
    if img.dimensions() == (16, 16) {
        cropped_handle(img, 1, 1, 14, 14)
    } else {
        iced_image::Handle::from_rgba(img.width(), img.height(), img.clone().into_raw())
    }
}

/// How much of the original card art each list icon size keeps
/// (`sango_ui::widgets::CARD_ART_FACTORS`).
pub const ART_ICON_FACTORS: [f32; NUM_ART_ICONS] = sango_ui::widgets::CARD_ART_FACTORS;
pub const NUM_ART_ICONS: usize = sango_ui::widgets::CARD_ART_FACTORS.len();

/// Card art's list icons, one per [`ART_ICON_FACTORS`], each scaled
/// (Lanczos) from the art the first time it is asked for: a list draws
/// one size, the one for the display scale, so the others are only made
/// if the scale changes or a view asks for one. `icons[level]` gives a
/// size. Clones share the sizes made.
#[derive(Clone)]
pub struct ArtIcons(std::sync::Arc<ArtIconsInner>);

struct ArtIconsInner {
    art: image::RgbaImage,
    sizes: [std::sync::OnceLock<iced_image::Handle>; NUM_ART_ICONS],
}

impl ArtIcons {
    /// Whether the size at `level` has been made yet.
    pub fn has(&self, level: usize) -> bool {
        self.0.sizes[level].get().is_some()
    }
}

impl std::ops::Index<usize> for ArtIcons {
    type Output = iced_image::Handle;

    fn index(&self, level: usize) -> &iced_image::Handle {
        self.0.sizes[level].get_or_init(|| {
            let art = &self.0.art;
            let f = ART_ICON_FACTORS[level];
            let (w, h) = (
                ((art.width() as f32 * f).round() as u32).max(1),
                ((art.height() as f32 * f).round() as u32).max(1),
            );
            let scaled = if (w, h) == art.dimensions() {
                art.clone()
            } else {
                image::imageops::resize(art, w, h, image::imageops::FilterType::Lanczos3)
            };
            iced_image::Handle::from_rgba(w, h, scaled.into_raw())
        })
    }
}

/// `art`'s list icons (see [`ArtIcons`]): none made yet.
pub fn art_icons(art: &image::RgbaImage) -> ArtIcons {
    ArtIcons(std::sync::Arc::new(ArtIconsInner {
        art: art.clone(),
        sizes: Default::default(),
    }))
}

/// Make the size at `level` for every card in `icons` that lacks it,
/// on all cores: what a list about to draw them all at a new display
/// scale needs, instead of making them one by one as it draws.
pub fn make_art_level(icons: &[Option<ArtIcons>], level: usize) {
    if icons.iter().flatten().all(|icons| icons.has(level)) {
        return;
    }
    crate::dataview::par_map(icons.len(), |i| {
        if let Some(icons) = &icons[i] {
            let _ = &icons[level];
        }
    });
}

fn cropped_handle(src: &image::RgbaImage, x: u32, y: u32, w: u32, h: u32) -> iced_image::Handle {
    let sub = image::imageops::crop_imm(src, x, y, w, h).to_image();
    iced_image::Handle::from_rgba(w, h, sub.into_raw())
}
