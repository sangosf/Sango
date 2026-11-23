//! Baking a [`OpenSave`]: every image handle the save view draws from,
//! derived once per game+save so the per-frame `view()` only clones
//! handles. The `OpenSave` shape itself is public API on
//! `tango_gamesupport::loaded` (re-exported here); the baking is view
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
}

/// Reopen the private model/art bundle carried by the public loaded-save
/// envelope. Only the editor consumes it; save validation happens against the
/// prepared save before this bundle exists.
pub(crate) fn open(data: &tango_gamesupport::LoadedSave) -> &OpenSave {
    (&*data.payload as &dyn std::any::Any)
        .downcast_ref::<OpenSave>()
        .expect("LoadedSave payload must be this crate's OpenSave")
}

pub(crate) fn open_mut(payload: &mut dyn tango_gamesupport::LoadedSavePayload) -> &mut OpenSave {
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

/// The public chip table for [`tango_gamesupport::LoadedSave::chips`] —
/// what the embedder's own chip-labelled views (the match-analysis
/// chart's chip lanes) read, since they have chip ids and a loaded save
/// but no way into this crate's [`OpenSave`]. Icons come straight from
/// the bake above, so this is a name lookup plus refcount bumps — except
/// card art (an icon wider than the 28 px sprite box, Star Force): that
/// is drawn the size the Custom Screen bar shows a card, 20x15, scaled
/// down from the art.
pub fn chip_display_table(open: &OpenSave) -> Vec<tango_gamesupport::ChipDisplay> {
    (0..open.assets.num_chips())
        .map(|id| {
            let chip = open.assets.chip(id);
            let name = chip.as_ref().and_then(|c| c.name());
            match chip.filter(|c| c.icon().width() > 28) {
                Some(c) => {
                    let (w, h) = CUSTOM_BAR_CARD;
                    let small = image::imageops::resize(&c.image(), w, h, image::imageops::FilterType::Lanczos3);
                    tango_gamesupport::ChipDisplay {
                        name,
                        icon: Some(iced_image::Handle::from_rgba(w, h, small.into_raw())),
                        icon_size: (w, h),
                    }
                }
                None => tango_gamesupport::ChipDisplay {
                    name,
                    icon: open.chip_icons.get(id).cloned().flatten(),
                    icon_size: (0, 0),
                },
            }
        })
        .collect()
}

/// A card picture's size in the Custom Screen bar (Star Force 3): the
/// 72x54 art at 5/18.
const CUSTOM_BAR_CARD: (u32, u32) = (20, 15);

/// Bake every image handle the save view draws from, once per
/// game+save, so the per-frame `view()` only clones handles.
pub fn from_model(model: crate::model::SaveModel, save_editor: &'static dyn crate::editor::GameSaveEditor) -> OpenSave {
    let assets = model.assets.as_ref();

    // Chip icons (14x14 cropped from 16x16; an icon of any other size,
    // like Star Force's scaled-down card pictures, is used whole) + full
    // chip images for hover previews. Both lazy per id; pre-pass once at
    // load time.
    let mut chip_icons: Vec<Option<iced_image::Handle>> = Vec::with_capacity(assets.num_chips());
    let mut chip_images: Vec<Option<(u32, u32, iced_image::Handle)>> = Vec::with_capacity(assets.num_chips());
    let mut chip_art_icons: Vec<Option<ArtIcons>> = Vec::with_capacity(assets.num_chips());
    for id in 0..assets.num_chips() {
        let chip = assets.chip(id);
        // An icon wider than the 28 px sprite box is made from the art.
        chip_art_icons.push(
            chip.as_ref()
                .filter(|c| c.icon().width() > 28)
                .map(|c| art_icons(&c.image())),
        );
        chip_icons.push(chip.as_ref().map(|c| {
            let icon = c.icon();
            if icon.dimensions() == (16, 16) {
                cropped_handle(&icon, 1, 1, 14, 14)
            } else {
                let (w, h) = icon.dimensions();
                iced_image::Handle::from_rgba(w, h, icon.into_raw())
            }
        }));
        chip_images.push(chip.as_ref().map(|c| {
            let img = c.image();
            let (w, h) = (img.width(), img.height());
            (w, h, iced_image::Handle::from_rgba(w, h, img.into_raw()))
        }));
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

    OpenSave {
        model,
        save_editor,
        chip_icons,
        chip_art_icons,
        chip_images,
        element_icons,
        chip_marks,
        max_chip_marks,
        logos,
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
/// (`tango_ui::widgets::CARD_ART_FACTORS`).
pub const ART_ICON_FACTORS: [f32; NUM_ART_ICONS] = tango_ui::widgets::CARD_ART_FACTORS;
pub const NUM_ART_ICONS: usize = tango_ui::widgets::CARD_ART_FACTORS.len();

/// Card art's list icons, one per [`ART_ICON_FACTORS`].
pub type ArtIcons = [iced_image::Handle; NUM_ART_ICONS];

/// `art` scaled down (Lanczos) to each of [`ART_ICON_FACTORS`].
pub fn art_icons(art: &image::RgbaImage) -> ArtIcons {
    ART_ICON_FACTORS.map(|f| {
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

fn cropped_handle(src: &image::RgbaImage, x: u32, y: u32, w: u32, h: u32) -> iced_image::Handle {
    let sub = image::imageops::crop_imm(src, x, y, w, h).to_image();
    iced_image::Handle::from_rgba(w, h, sub.into_raw())
}
