//! A Brother slot's card as the game's folder screen draws it.

use sango_gamesupport_common_ui::editor::loaded::ArtIcons;
use sango_gamesupport_common_ui::editor::view::folder;
use sango_gamesupport_sf3_dataview::rom;
use sango_gamesupport_sf3_dataview::save::{BrotherSlot, Save, Version, FIRST_METEOR_SERVER};

use super::pictures::{cart_handle, cart_icons};

/// A Brother slot's card in the folder (`None` for a slot that holds
/// nothing), at `times` screen pixels per picture pixel, the scale the
/// folder's card pictures are drawn at. As the game's folder screen
/// (RJ US `func_ov137_021759e8`) draws it, in a Standard card's 72x54
/// picture: a Brother's Noise face (fieldobj, 40x48) over the card
/// frame's background for the Brother's version; an Opponent Noise's
/// 80x48 Brother screen card, cut to 72 pixels wide (the flyout shows
/// its 75 drawn columns); a server's Custom Screen card, already a
/// Standard card's size (the flyout shows the Brother screen's ACCESS
/// card).
pub(crate) fn folder_card(cart: &rom::Assets, save: &Save, slot: usize, times: f32) -> Option<folder::StripItem> {
    folder_card_and_icons(cart, save, slot, times, false).map(|(item, _)| item)
}

/// [`folder_card`] and, with `icons`, the list icons a folder list row
/// draws its picture with (as a card's art is drawn in the list).
pub(crate) fn folder_card_and_icons(
    cart: &rom::Assets,
    save: &Save,
    slot: usize,
    times: f32,
    icons: bool,
) -> Option<(folder::StripItem, Option<ArtIcons>)> {
    // The picture, with the battle cards' flyout: the `whole` picture
    // bigger (uncut but for its transparent columns) and the description the game gives the card.
    type Make = Box<dyn Fn(&rom::Assets) -> Option<rom::Picture>>;
    let draw = |key: (u8, usize), source, shown: Make, whole: Make| {
        let list_icons = icons.then(|| cart_icons(cart, key, |c| shown(c))).flatten();
        let shown = cart_handle(cart, key, |c| shown(c));
        let whole = cart_handle(cart, (key.0 + 10, key.1), |c| whole(c));
        (
            folder::StripItem::Picture {
                dimmed: save.has_brother_card(slot) && !save.brother_card_on(slot),
                picture: shown,
                times,
                flyout: whole,
                description: cart.brother_card_description(source).map(str::to_owned),
            },
            list_icons,
        )
    };
    // The 75 columns of an 80x48 OPPONENT card that are drawn, made a
    // Standard card's 72 wide without cutting into what shows (the
    // owner's cut): it keeps its edge columns and loses the one inside
    // the left edge and the two inside the right.
    fn opponent_cut(p: &rom::Picture) -> rom::Picture {
        let columns: Vec<u32> = std::iter::once(0).chain(2..=71).chain(std::iter::once(74)).collect();
        pick_columns(p, &columns)
    }
    // The flyout's card: the 75 columns that are drawn, uncut.
    fn drawn_part(p: &rom::Picture) -> rom::Picture {
        pick_columns(p, &(0..75).collect::<Vec<_>>())
    }
    fn pick_columns(p: &rom::Picture, columns: &[u32]) -> rom::Picture {
        let columns: Vec<u32> = columns.iter().copied().filter(|&x| x < p.width()).collect();
        rom::Picture::from_fn(columns.len() as u32, p.height(), |x, y| *p.get_pixel(columns[x as usize], y))
    }
    match save.brother_slot(slot) {
        // The face in the middle of its version's background.
        BrotherSlot::Brother => {
            let form = save.profile_noise(slot) as usize;
            let red_joker = save.profile_version(slot) == Version::RedJoker;
            // The face in the middle of the 72x54 picture; with `window`,
            // in the whole 77x59 window around it.
            let card = move |c: &rom::Assets, window: bool| {
                let face = &c.noise_art(form)?.portrait;
                let (w, h) = rom::CARD_PICTURE_SIZE;
                let x = (w as i64 - face.width() as i64) / 2;
                let y = (h as i64 - face.height() as i64) / 2;
                let (background, (x, y)) = if window {
                    let (dx, dy) = c.brother_card_picture_at();
                    (c.brother_card_window(red_joker), (x + dx as i64, y + dy as i64))
                } else {
                    (c.brother_card_background(red_joker), (x, y))
                };
                let Some(background) = background else {
                    return Some(face.clone());
                };
                let mut card = background.clone();
                ::image::imageops::overlay(&mut card, face, x, y);
                Some(card)
            };
            Some(draw(
                (3, 2 * form + red_joker as usize),
                rom::BrotherCardSource::Brother,
                Box::new(move |c: &rom::Assets| card(c, false)),
                Box::new(move |c: &rom::Assets| card(c, true)),
            ))
        }
        BrotherSlot::OpponentNoise(_) => {
            let form = save.profile_noise(slot);
            Some(draw(
                (4, form as usize),
                rom::BrotherCardSource::OpponentNoise,
                Box::new(move |c: &rom::Assets| c.opponent_card(form).map(opponent_cut)),
                Box::new(move |c: &rom::Assets| c.opponent_card(form).map(drawn_part)),
            ))
        }
        BrotherSlot::Server(server) => {
            let meteor = server >= FIRST_METEOR_SERVER;
            let source = if meteor {
                rom::BrotherCardSource::MeteorServer
            } else {
                rom::BrotherCardSource::SatelliteServer
            };
            Some(draw(
                (5, meteor as usize),
                source,
                // The Custom Screen's own server card, a battle card's size;
                // the flyout, the Brother screen's ACCESS card.
                Box::new(move |c: &rom::Assets| c.battle_server_card(meteor).cloned()),
                Box::new(move |c: &rom::Assets| c.access_card(meteor).map(drawn_part)),
            ))
        }
        _ => None,
    }
}
