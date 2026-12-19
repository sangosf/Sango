//! The cart pictures the Brother tab draws: Noise faces and symbols,
//! version icons, the Brother screen's cards and a server's cards, each
//! handle made once and kept.

use iced::widget::{column, image, row, Space};
use iced::{Element, Length};
use sango_gamesupport_common_ui::editor::loaded::{art_icons, ArtIcons};
use sango_gamesupport_common_ui::editor::view::Action;
use sango_gamesupport_common_ui::widgets;
use sango_gamesupport_sf3_dataview::rom::{self, SERVER_COLUMNS};
use sango_gamesupport_sf3_dataview::save::{Version, FIRST_METEOR_SERVER};
use sango_gamesupport_sf3_dataview::version_icons;

/// The `times` [`art`] draws a large Noise face at (the Brother tab's,
/// Mega Man's on the Overview): the smallest whole multiple of its pixels
/// at least as big as at 100%, but 2 from 100% and 3 from 175% (the
/// owner's picks).
pub(crate) fn portrait_times() -> f32 {
    let scale = widgets::pixel_scale();
    let times = if scale >= 1.75 - 1e-3 {
        3.0
    } else if scale >= 1.0 - 1e-3 {
        2.0
    } else {
        (scale - 1e-3).ceil().max(1.0)
    };
    times / scale
}

/// A Noise form's pictures (RE notes `docs/noise_art.md`).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Art {
    /// The face, 40x48.
    Portrait,
    /// Profile page 2's symbol, 48x40.
    Symbol,
}

/// The part of a symbol that isn't transparent, (x, y, width, height):
/// the symbols sit in the middle of a wide empty frame, which would set
/// them far from the face beside them.
fn symbol_bounds(symbol: &rom::Picture) -> (u32, u32, u32, u32) {
    let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in symbol.enumerate_pixels() {
        if p.0[3] != 0 {
            (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1));
        }
    }
    if left >= right {
        return (0, 0, symbol.width(), symbol.height());
    }
    (left, top, right - left, bottom - top)
}

/// A Noise form's picture at `times` its size, rounded to a whole number
/// of screen pixels per picture pixel so it stays sharp at any display
/// and UI scale. A symbol is cut to [`symbol_bounds`]. iced uploads an
/// image once per handle, so each picture's handle is made once and kept
/// (by cart, picture and form; [`crate::memo`]). Without the picture, an
/// empty space.
pub(crate) fn art<'a>(cart: Option<&rom::Assets>, kind: Art, form: u8, times: f32) -> Element<'a, Action> {
    static HANDLES: crate::memo::Memo<(Art, u8), (u32, u32, image::Handle)> = crate::memo::Memo::new();
    let sized = |w: u32, h: u32| {
        let width = widgets::whole_pixel_size(w, w as f32 * times);
        (width, width * h as f32 / w as f32)
    };
    let Some((cart, noise)) = cart.and_then(|c| Some((c, c.noise_art(form as usize)?))) else {
        let (width, height) = if kind == Art::Symbol { sized(48, 40) } else { sized(40, 48) };
        return Space::new().width(Length::Fixed(width)).height(Length::Fixed(height)).into();
    };
    let (w, h, handle) = HANDLES.get(cart.load_id(), (kind, form), || {
        let (picture, (x0, y0, w, h)) = match kind {
            Art::Portrait => (&noise.portrait, (0, 0, noise.portrait.width(), noise.portrait.height())),
            Art::Symbol => (&noise.symbol, symbol_bounds(&noise.symbol)),
        };
        let pixels = (y0..y0 + h)
            .flat_map(|y| (x0..x0 + w).flat_map(move |x| picture.get_pixel(x, y).0))
            .collect::<Vec<u8>>();
        (w, h, image::Handle::from_rgba(w, h, pixels))
    });
    let (width, height) = sized(w, h);
    widgets::pixel_snap(
        image(handle)
            .width(Length::Fixed(width))
            .height(Length::Fixed(height))
            .filter_method(image::FilterMethod::Nearest),
    )
}

/// The DS menu icon of a game version, 32x32, at `times` screen pixels
/// per icon pixel (1 as the DS menu shows it), whatever the display and
/// UI scale. Read from the carts, nothing built in: the loaded `cart`'s
/// for its own version, else that of a cart of `version` the ROM scan
/// found (a Brother can play the version that isn't loaded). With
/// neither, the icon's space stays empty. Kept per cart, or by the
/// scan's icon's pixels ([`crate::memo`]).
pub(crate) fn version_icon<'a>(cart: Option<&rom::Assets>, version: Version, times: f32) -> Element<'a, Action> {
    static OWN: crate::memo::Memo<(), image::Handle> = crate::memo::Memo::new();
    static SCANNED: crate::memo::Memo<Vec<u8>, image::Handle> = crate::memo::Memo::new();
    let size = 32.0 * times / widgets::pixel_scale();
    let made = |icon: &::image::RgbaImage| image::Handle::from_rgba(icon.width(), icon.height(), icon.as_raw().clone());
    let handle = match cart.and_then(|c| Some((c, c.version_icon().filter(|(v, _)| *v == version)?.1))) {
        Some((cart, icon)) => Some(OWN.get(cart.load_id(), (), || made(icon))),
        None => version_icons::icon(version)
            .map(|icon| SCANNED.get(crate::memo::NO_OWNER, icon.as_raw().clone(), || made(&icon))),
    };
    let Some(handle) = handle else {
        return Space::new().width(Length::Fixed(size)).height(Length::Fixed(size)).into();
    };
    // Pixel-snapped like the folder's card art: at fractional display
    // scales the GPU can sample the quad from exactly half a pixel off,
    // which loses the picture's last row of pixels.
    widgets::pixel_snap(
        image(handle)
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .filter_method(image::FilterMethod::Nearest),
    )
    .into()
}

/// A cart picture at `times` screen pixels per picture pixel (below 1,
/// smoothed), whatever the display and UI scale. iced uploads an image
/// once per handle, so each is made once and kept by `key` (with the
/// cart). Without the picture, an empty space of `size`.
fn cart_picture_times<'a>(
    cart: Option<&rom::Assets>,
    key: (u8, usize),
    size: (u32, u32),
    times: f32,
    picture: impl FnOnce(&rom::Assets) -> Option<rom::Picture>,
) -> Element<'a, Action> {
    let made = cart.and_then(|cart| cart_handle(cart, key, picture));
    draw_cart_handle(made, size, times)
}

/// A cart picture's list icons (see [`art_icons`]), made once per `key`
/// and cart and kept, as [`cart_handle`] keeps its handle.
pub(super) fn cart_icons(
    cart: &rom::Assets,
    key: (u8, usize),
    picture: impl FnOnce(&rom::Assets) -> Option<rom::Picture>,
) -> Option<ArtIcons> {
    static ICONS: crate::memo::Memo<(u8, usize), Option<ArtIcons>> = crate::memo::Memo::new();
    ICONS.get(cart.load_id(), key, || picture(cart).map(|p| art_icons(&p)))
}

/// A cart picture's image handle with its size, made once per `key` and
/// cart and kept (iced uploads an image once per handle; [`crate::memo`]).
pub(crate) fn cart_handle(
    cart: &rom::Assets,
    key: (u8, usize),
    picture: impl FnOnce(&rom::Assets) -> Option<rom::Picture>,
) -> Option<(u32, u32, image::Handle)> {
    static HANDLES: crate::memo::Memo<(u8, usize), Option<(u32, u32, image::Handle)>> = crate::memo::Memo::new();
    HANDLES.get(cart.load_id(), key, || {
        let p = picture(cart)?;
        let (w, h) = p.dimensions();
        Some((w, h, image::Handle::from_rgba(w, h, p.into_raw())))
    })
}

/// [`cart_handle`]'s picture at `times` screen pixels per picture pixel;
/// without one, an empty space of `size`.
fn draw_cart_handle<'a>(made: Option<(u32, u32, image::Handle)>, size: (u32, u32), times: f32) -> Element<'a, Action> {
    let scale = widgets::pixel_scale() / times;
    let Some((w, h, handle)) = made else {
        return Space::new()
            .width(Length::Fixed(size.0 as f32 / scale))
            .height(Length::Fixed(size.1 as f32 / scale))
            .into();
    };
    // Whole screen pixels, so a picture drawn at a fractional `times`
    // doesn't leave the next one at a fractional position.
    let whole = |n: u32| (n as f32 * times).round() / widgets::pixel_scale();
    widgets::pixel_snap(
        image(handle)
            .width(Length::Fixed(whole(w)))
            .height(Length::Fixed(whole(h)))
            .filter_method(if times < 1.0 {
                image::FilterMethod::Linear
            } else {
                image::FilterMethod::Nearest
            }),
    )
}

/// The Brother screen's cards for slots that hold no Brother.
const BROTHER_CARD_SIZE: (u32, u32) = (80, 48);

/// Screen pixels per picture pixel for the Brother screen's cards on the
/// Brother tab: 1 up to 150%, 2 from 175% (the owner's pick).
fn brother_card_times() -> f32 {
    if widgets::pixel_scale() >= 1.75 - 1e-3 { 2.0 } else { 1.0 }
}

/// An Opponent Noise slot's card for Noise `form`.
pub(crate) fn opponent_card<'a>(cart: Option<&rom::Assets>, form: u8) -> Element<'a, Action> {
    opponent_card_times(cart, form, brother_card_times())
}

/// [`opponent_card`] at `times` screen pixels per picture pixel.
pub(crate) fn opponent_card_times<'a>(cart: Option<&rom::Assets>, form: u8, times: f32) -> Element<'a, Action> {
    cart_picture_times(cart, (0, form as usize), BROTHER_CARD_SIZE, times, |c| c.opponent_card(form).cloned())
}

/// The purple Rogue card of an empty slot while Mega Man has Rogue Noise.
pub(crate) fn rogue_empty_card<'a>(cart: Option<&rom::Assets>) -> Element<'a, Action> {
    cart_picture_times(cart, (30, 0), BROTHER_CARD_SIZE, brother_card_times(), |c| c.rogue_empty_card().cloned())
}

/// A server slot's ACCESS card.
pub(crate) fn access_card<'a>(cart: Option<&rom::Assets>, server: u8) -> Element<'a, Action> {
    access_card_times(cart, server, brother_card_times())
}

/// [`access_card`] at `times` screen pixels per picture pixel.
pub(crate) fn access_card_times<'a>(cart: Option<&rom::Assets>, server: u8, times: f32) -> Element<'a, Action> {
    let meteor = server >= FIRST_METEOR_SERVER;
    cart_picture_times(cart, (1, meteor as usize), BROTHER_CARD_SIZE, times, |c| c.access_card(meteor).cloned())
}

/// A server's 35 cards as the game lists them, 7 rows of 5, each at a
/// Standard card's size (Megas and Gigas scaled down to it), with no
/// space between them: one screen pixel per picture pixel up to 150%
/// display scale, 2 from 175%; `zoom` times that.
pub(super) fn server_preview<'a>(cart: Option<&rom::Assets>, server: u8, zoom: u32) -> Element<'a, Action> {
    let Some(cards) = cart.and_then(|c| c.server_cards(server)).copied() else {
        return Space::new().into();
    };
    let times = zoom * if widgets::pixel_scale() >= 1.625 { 2 } else { 1 };
    column(cards.chunks(SERVER_COLUMNS).map(|r| {
        row(r.iter().map(|&id| {
            cart_picture_times(cart, (2, id as usize), rom::CARD_PICTURE_SIZE, times as f32, |c| {
                c.standard_size_picture(id as usize)
            })
        }))
        .into()
    }))
    .into()
}

/// [`server_preview`]'s size in logical pixels: 5 by 7 Standard card
/// pictures at its scale.
pub(super) fn server_preview_size(zoom: u32) -> (f32, f32) {
    let times = zoom * if widgets::pixel_scale() >= 1.625 { 2 } else { 1 };
    let scale = times as f32 / widgets::pixel_scale();
    let (w, h) = rom::CARD_PICTURE_SIZE;
    (
        (w as usize * SERVER_COLUMNS) as f32 * scale,
        (h as usize * rom::SERVER_ROWS) as f32 * scale,
    )
}
