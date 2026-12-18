//! The Brother tab: Mega Man's profile in the middle and the six Brother
//! slots around it, the way the game's Brother screen lays them out
//! (slots 1-3 down the left, 4-6 down the right). In edit mode each
//! card picks its Noise form at the top right, and its pen button opens
//! the profile's page, where the rest of its fields are edited. Left of
//! the pen (or in its place outside edit mode) is the DS menu icon of the
//! profile's game version.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use iced::widget::{button, column, container, image, mouse_area, row, stack, text, tooltip, Space};
use iced::{Alignment, Element, Fill, Length};
use sweeten::widget::pick_list;
use lucide_icons::Icon;
use sango_gamesupport_common_ui::editor::loaded::{art_icons, ArtIcons, OpenSave};
use sango_gamesupport_common_ui::editor::view::{
    brother_clipboard, folder, edit_choice, edit_field, edit_number_field, editor_pane, placeholder, tooltip_style, Action,
    EditState, State,
};
use sango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use sango_gamesupport_common_ui::t;
use sango_gamesupport_common_ui::widgets::{self, muted_text_style};
use sango_gamesupport_sf3_dataview::edit::{
    PasteBrother, SetBrotherCardOn, SetBrotherKind, SetBrotherOpponentNoise, SetBrotherServer, SetProfileNoise, SetProfileNumber,
    SetProfileEmblem, SetProfileLogo, SetProfileTeamBonus, SetProfileText, SetProfileVersion,
};
use sango_gamesupport_sf3_dataview::rom::{self, SERVER_COLUMNS};
use sango_gamesupport_sf3_dataview::save::{
    encode_emblem, BrotherSlot, EmblemError, ProfileNumber, ProfileText, Save, Version, EMBLEM_SIZE, FIRST_METEOR_SERVER, MAX_SERVER_SLOTS, NUM_NOISE_FORMS, NUM_OPPONENT_NOISE,
    NUM_SERVERS, OPPONENT_NOISE_FORMS,
};
use sango_gamesupport_sf3_dataview::version_icons;
use unic_langid::LanguageIdentifier;

use crate::abilities::{cart_of, save_of};
use crate::window_overlay::window_overlay;

/// Rogue's Noise form number.
const ROGUE: u8 = 11;

/// Whether a Brother slot's profile has Rogue Noise, which a Brother
/// can't normally have.
pub(crate) fn rogue_brother(save: &Save, profile: usize) -> bool {
    profile != 0 && save.brother_kind(profile) == REAL_BROTHER && save.profile_noise(profile) == ROGUE
}

/// The small warning sign beside a Rogue Brother, its reason on hover.
fn rogue_warning<'a>(lang: &LanguageIdentifier) -> Element<'a, Action> {
    warning_sign(t!(lang, "brother-hint-noise-rogue"))
}

/// Whether Mega Man has no Noise form, which the game only allows early
/// in the story.
fn no_noise_player(save: &Save, profile: usize) -> bool {
    profile == 0 && save.profile_noise(0) == 0
}

/// The small warning sign beside Mega Man with no Noise form.
fn no_noise_warning<'a>(lang: &LanguageIdentifier) -> Element<'a, Action> {
    warning_sign(t!(lang, "brother-hint-noise-none"))
}

/// Whether a slot holds a real Brother or an Opponent Noise, which Mega
/// Man can't have with Rogue Noise.
fn brother_or_opponent(save: &Save, slot: usize) -> bool {
    matches!(save.brother_kind(slot), REAL_BROTHER | OPPONENT_NOISE)
}

/// Whether Mega Man has Rogue Noise and still a real Brother or an
/// Opponent Noise. The game doesn't allow it (a real Brother even makes
/// it drop Rogue, RE notes docs/save.md `func_0202cb08`), so Sango only
/// warns.
fn rogue_player_with_brothers(save: &Save) -> bool {
    save.profile_noise(0) == ROGUE && (1..=6).any(|s| brother_or_opponent(save, s))
}

/// The small warning sign for a Rogue Mega Man with Brothers.
fn rogue_player_warning<'a>(lang: &LanguageIdentifier) -> Element<'a, Action> {
    warning_sign(t!(lang, "brother-hint-rogue-player"))
}

/// Mega Man's Noise warning signs, as his Brothers page shows them: no
/// Noise form, or Rogue Noise with Brothers. The Overview shows them too.
pub(crate) fn player_noise_signs<'a>(lang: &LanguageIdentifier, save: &Save) -> Vec<Element<'a, Action>> {
    let mut signs = Vec::new();
    if no_noise_player(save, 0) {
        signs.push(no_noise_warning(lang));
    }
    if rogue_player_with_brothers(save) {
        signs.push(rogue_player_warning(lang));
    }
    signs
}

/// Brother slot `slot`'s warning signs, as its card's title shows them:
/// a Rogue Brother, a Brother or Opponent Noise beside a Rogue Mega Man,
/// a BCD Access Port past the game's limit. The Overview shows them too.
pub(crate) fn slot_signs<'a>(lang: &LanguageIdentifier, save: &Save, slot: usize) -> Vec<Element<'a, Action>> {
    let mut signs = vec![];
    if rogue_brother(save, slot) {
        signs.push(rogue_warning(lang));
    }
    if rogue_player_with_brothers(save) && brother_or_opponent(save, slot) {
        signs.push(rogue_player_warning(lang));
    }
    if matches!(save.brother_slot(slot), BrotherSlot::Server(_)) && too_many_servers(save) {
        signs.push(warning_sign(t!(lang, "brother-hint-too-many-servers", max = MAX_SERVER_SLOTS as i64)));
    }
    signs
}

/// `caption` followed by `signs` (warning signs), if any.
fn caption_with_signs<'a>(caption_text: String, signs: Vec<Element<'a, Action>>) -> Element<'a, Action> {
    if signs.is_empty() {
        return caption(caption_text);
    }
    row![caption(caption_text)].extend(signs).spacing(4).align_y(Alignment::Center).into()
}

/// Whether the save holds more BCD Access Port slots than the game's
/// [`MAX_SERVER_SLOTS`] (Sango won't add one past it, but a save can be
/// edited by hand).
fn too_many_servers(save: &Save) -> bool {
    (1..=6).filter(|&s| matches!(save.brother_slot(s), BrotherSlot::Server(_))).count() > MAX_SERVER_SLOTS
}

/// A small red warning sign, `reason` on hover.
fn warning_sign<'a>(reason: String) -> Element<'a, Action> {
    tooltip(
        Icon::TriangleAlert
            .widget()
            .size(TEXT_CAPTION + 1.0)
            .style(|theme: &iced::Theme| text::Style { color: Some(theme.palette().danger) }),
        container(text(reason).size(TEXT_CAPTION)).padding(6).style(tooltip_style),
        tooltip::Position::Bottom,
    )
    .into()
}

/// The Noise forms a profile's picker offers: all of them, but an
/// Opponent Noise's only Libra to Wolf.
fn noise_forms(save: &Save, profile: usize) -> Vec<u8> {
    if matches!(save.brother_slot(profile), BrotherSlot::OpponentNoise(_)) {
        OPPONENT_NOISE_FORMS.collect()
    } else {
        (0..NUM_NOISE_FORMS).collect()
    }
}

/// The slot kind of a real Brother; only these give Link Power.
pub(crate) const REAL_BROTHER: u8 = 2;
/// The slot kind of a BCD Access Port server.
pub(crate) const SERVER: u8 = 3;
/// The slot kind of an Opponent Noise, which lends its White Card too.
pub(crate) const OPPONENT_NOISE: u8 = 4;

const CARD_WIDTH: f32 = 300.0;
/// A card's least height, and its padding top and bottom.
const CARD_HEIGHT: f32 = 88.0;
const CARD_PADDING: f32 = 8.0;
/// A card's corner radius ([`widgets::pane`]'s).
const CARD_RADIUS: f32 = 4.0;

/// A card's height: [`CARD_HEIGHT`], or as tall as a face needs at a
/// display scale where its whole pixel size outgrows that.
fn card_height() -> f32 {
    let face = 48.0 * portrait_times();
    CARD_HEIGHT.max(face + 2.0 * CARD_PADDING)
}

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
/// The width of a page's field labels, and of its text fields.
const LABEL_WIDTH: f32 = 200.0;
const TEXT_FIELD_WIDTH: f32 = 240.0;
/// The padding of a card's Noise form picker: smaller than a page's, so
/// it fits on the card's title line.
const CARD_NOISE_PADDING: [f32; 2] = [2.0, 7.0];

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
/// (by cart, picture and form). Without the picture, an empty space.
pub(crate) fn art<'a>(cart: Option<&rom::Assets>, kind: Art, form: u8, times: f32) -> Element<'a, Action> {
    static HANDLES: LazyLock<Mutex<HashMap<(usize, Art, u8), (u32, u32, image::Handle)>>> =
        LazyLock::new(Default::default);
    let sized = |w: u32, h: u32| {
        let width = widgets::whole_pixel_size(w, w as f32 * times);
        (width, width * h as f32 / w as f32)
    };
    let Some((cart, noise)) = cart.and_then(|c| Some((c, c.noise_art(form as usize)?))) else {
        let (width, height) = if kind == Art::Symbol { sized(48, 40) } else { sized(40, 48) };
        return Space::new().width(Length::Fixed(width)).height(Length::Fixed(height)).into();
    };
    let (w, h, handle) = HANDLES
        .lock()
        .unwrap()
        .entry((cart.load_id(), kind, form))
        .or_insert_with(|| {
            let (picture, (x0, y0, w, h)) = match kind {
                Art::Portrait => (&noise.portrait, (0, 0, noise.portrait.width(), noise.portrait.height())),
                Art::Symbol => (&noise.symbol, symbol_bounds(&noise.symbol)),
            };
            let pixels = (y0..y0 + h)
                .flat_map(|y| (x0..x0 + w).flat_map(move |x| picture.get_pixel(x, y).0))
                .collect::<Vec<u8>>();
            (w, h, image::Handle::from_rgba(w, h, pixels))
        })
        .clone();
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
/// neither, the icon's space stays empty.
pub(crate) fn version_icon<'a>(cart: Option<&rom::Assets>, version: Version, times: f32) -> Element<'a, Action> {
    static HANDLES: LazyLock<Mutex<HashMap<Vec<u8>, image::Handle>>> = LazyLock::new(Default::default);
    let size = 32.0 * times / widgets::pixel_scale();
    let icon = cart
        .and_then(|c| c.version_icon())
        .filter(|(v, _)| *v == version)
        .map(|(_, icon)| icon.clone())
        .or_else(|| version_icons::icon(version));
    let Some(icon) = icon else {
        return Space::new().width(Length::Fixed(size)).height(Length::Fixed(size)).into();
    };
    let (w, h) = icon.dimensions();
    let handle = HANDLES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(icon.into_raw())
        .or_insert_with_key(|raw| image::Handle::from_rgba(w, h, raw.clone()))
        .clone();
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

/// A profile's team logo at `times` screen pixels per logo pixel,
/// whatever the display and UI scale, on the [`rom::TEAM_LOGO_CANVAS`] so
/// its own picture (the save's, 40x48) and a team's logo from the cart
/// (logo number 1-10) take the same space and sit where the game draws
/// them. A team's logo without its cart, or a number the game doesn't
/// know, leaves the space empty. Made once per logo and kept (iced
/// uploads an image once per handle).
pub(crate) fn team_logo<'a>(save: &Save, cart: Option<&rom::Assets>, profile: usize, times: f32) -> Element<'a, Action> {
    static HANDLES: LazyLock<Mutex<HashMap<(usize, u8, Vec<u8>), image::Handle>>> = LazyLock::new(Default::default);
    let (w, h) = rom::TEAM_LOGO_CANVAS;
    let scale = times / widgets::pixel_scale();
    let (width, height) = (Length::Fixed(w as f32 * scale), Length::Fixed(h as f32 * scale));
    let logo = save.profile_logo(profile);
    let picture = if logo == 0 {
        let (ew, eh) = EMBLEM_SIZE;
        ::image::RgbaImage::from_raw(ew, eh, save.profile_emblem_rgba(profile)).map(|p| rom::hand_drawn_logo_canvas(&p))
    } else {
        cart.and_then(|c| c.team_logo(logo)).cloned()
    };
    let Some(picture) = picture else {
        return Space::new().width(width).height(height).into();
    };
    // Keyed by the cart for its logos, by the saved bytes for its own.
    let key = if logo == 0 {
        (0, 0, save.profile_emblem_bytes(profile).to_vec())
    } else {
        (cart.map_or(0, |c| c.load_id()), logo, Vec::new())
    };
    let handle = HANDLES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(key)
        .or_insert_with(|| image::Handle::from_rgba(w, h, picture.into_raw()))
        .clone();
    widgets::pixel_snap(image(handle).width(width).height(height).filter_method(image::FilterMethod::Nearest))
}

/// The team logo picker: the profile's own picture, then the ten teams'
/// logos by their Purpose text from the cart. A number the game doesn't
/// know is listed while the profile holds it.
fn team_logo_pick<'a>(lang: &LanguageIdentifier, save: &Save, cart: Option<&rom::Assets>, profile: usize) -> Element<'a, Action> {
    let current = save.profile_logo(profile);
    let mut logos: Vec<u8> = (0..rom::NUM_TEAM_LOGOS as u8).collect();
    if !logos.contains(&current) {
        logos.push(current);
    }
    let labels = logos
        .iter()
        .map(|&n| match n {
            0 => t!(lang, "brother-logo-own"),
            n if (n as usize) < rom::NUM_TEAM_LOGOS => match cart.and_then(|c| c.team_purpose(n)) {
                Some(purpose) => purpose.to_string(),
                None => t!(lang, "brother-logo-team", number = n as i64),
            },
            n => t!(lang, "brother-logo-unknown", number = n as i64),
        })
        .collect();
    let selected = logos.iter().position(|&n| n == current).unwrap_or(0);
    edit_choice(labels, selected, Length::Fixed(TEXT_FIELD_WIDTH), move |i| {
        Action::Game(Arc::new(SetProfileLogo(profile, logos[i])))
    })
}

/// The profile page's Team logo at 2x, its picker, then Import PNG and
/// Export PNG, and under them why the last import or export failed, if it
/// did (until the logo changes or the page is left). Import makes the
/// picture the shown logo; Export saves the profile's own picture, so it
/// is off while a team's logo is picked.
fn team_logo_input<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    cart: Option<&rom::Assets>,
    edit: &EditState,
    profile: usize,
) -> Element<'a, Action> {
    let bytes = save.profile_emblem_bytes(profile).to_vec();
    let import_lang = lang.clone();
    let import_bytes = bytes.clone();
    let import = button(text(t!(lang, "brother-logo-import")).size(TEXT_BODY))
        .on_press_with(move || import_team_logo(&import_lang, profile, &import_bytes))
        .padding(style::CONTROL_PADDING)
        .style(widgets::neutral);
    let export_lang = lang.clone();
    let rgba = save.profile_emblem_rgba(profile);
    let name = save.profile_text(profile, ProfileText::Name);
    let export_bytes = bytes.clone();
    let mut export = button(text(t!(lang, "brother-logo-export")).size(TEXT_BODY))
        .padding(style::CONTROL_PADDING)
        .style(widgets::neutral);
    if save.profile_logo(profile) == 0 {
        export = export.on_press_with(move || export_team_logo(&export_lang, profile, &name, &rgba, &export_bytes));
    }
    let line = row![team_logo(save, cart, profile, 2.0), team_logo_pick(lang, save, cart, profile), import, export]
        .spacing(12)
        .align_y(Alignment::Center);
    let notice = edit
        .brother_logo_notice
        .as_ref()
        .filter(|(p, logo, _)| *p == profile && *logo == bytes)
        .map(|(_, _, message)| message.clone());
    let Some(message) = notice else {
        return line.into();
    };
    let danger = |theme: &iced::Theme| text::Style { color: Some(theme.palette().danger) };
    let warning = row![
        Icon::TriangleAlert.widget().size(TEXT_BODY).style(danger),
        text(message).size(TEXT_BODY).style(danger),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    column![line, warning].spacing(8).into()
}

/// The page's Team logo warning, shown until the logo (`logo`, its bytes
/// now) changes.
fn logo_warning(profile: usize, logo: &[u8], message: String) -> Action {
    Action::BrotherLogoNotice(Some((profile, logo.to_vec(), message)))
}

/// Ask for a PNG and, if it is exactly 40x48 with at most 15 colors
/// besides transparent, make it the profile's Team logo. Anything else
/// is refused with a warning on the page saying why: the picture is the user's to
/// get right, nothing is scaled or cut down. Cancelling changes nothing.
fn import_team_logo(lang: &LanguageIdentifier, profile: usize, logo: &[u8]) -> Action {
    let stay = Action::SelectBrother(Some(profile));
    let title = t!(lang, "brother-logo-import-title");
    let Some(path) = rfd::FileDialog::new().set_title(&title).add_filter("PNG", &["png"]).pick_file() else {
        return stay;
    };
    let file = path.display().to_string();
    let picture = match ::image::open(&path) {
        Ok(p) => p.to_rgba8(),
        Err(e) => return logo_warning(profile, logo, t!(lang, "brother-logo-bad-file", file = file, error = e.to_string())),
    };
    let (w, h) = picture.dimensions();
    if (w, h) != EMBLEM_SIZE {
        return logo_warning(profile, logo, t!(lang, "brother-logo-bad-size", width = w as i64, height = h as i64));
    }
    let rgba = picture.into_raw();
    match encode_emblem(&rgba) {
        Ok(_) => Action::Game(Arc::new(SetProfileEmblem(profile, rgba))),
        Err(EmblemError::Colors(n)) => {
            logo_warning(profile, logo, t!(lang, "brother-logo-too-many-colors", count = n as i64))
        }
        Err(EmblemError::Size(w, h)) => {
            logo_warning(profile, logo, t!(lang, "brother-logo-bad-size", width = w as i64, height = h as i64))
        }
    }
}

/// Ask where to save the profile's Team logo and write it there as a
/// 40x48 PNG, transparent where the game draws nothing.
fn export_team_logo(lang: &LanguageIdentifier, profile: usize, name: &str, rgba: &[u8], logo: &[u8]) -> Action {
    let stay = Action::SelectBrother(Some(profile));
    let title = t!(lang, "brother-logo-export-title");
    let base: String = name.chars().filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_').collect();
    let base = base.trim();
    let logo_name = t!(lang, "brother-logo-default-filename");
    let file_name = if base.is_empty() { format!("{logo_name}.png") } else { format!("{base} {logo_name}.png") };
    let Some(path) = rfd::FileDialog::new()
        .set_title(&title)
        .add_filter("PNG", &["png"])
        .set_file_name(&file_name)
        .save_file()
    else {
        return stay;
    };
    let (w, h) = EMBLEM_SIZE;
    let saved = ::image::RgbaImage::from_raw(w, h, rgba.to_vec())
        .ok_or_else(|| t!(lang, "brother-logo-error-picture-size"))
        .and_then(|p| p.save_with_format(&path, ::image::ImageFormat::Png).map_err(|e| e.to_string()));
    match saved {
        Ok(()) => stay,
        Err(error) => {
            logo_warning(profile, logo, t!(lang, "brother-logo-export-failed", file = path.display().to_string(), error = error))
        }
    }
}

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
fn cart_icons(
    cart: &rom::Assets,
    key: (u8, usize),
    picture: impl FnOnce(&rom::Assets) -> Option<rom::Picture>,
) -> Option<ArtIcons> {
    static ICONS: LazyLock<Mutex<HashMap<(usize, (u8, usize)), Option<ArtIcons>>>> = LazyLock::new(Default::default);
    ICONS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry((cart.load_id(), key))
        .or_insert_with(|| picture(cart).map(|p| art_icons(&p)))
        .clone()
}

/// A cart picture's image handle with its size, made once per `key` and
/// cart and kept (iced uploads an image once per handle).
pub(crate) fn cart_handle(
    cart: &rom::Assets,
    key: (u8, usize),
    picture: impl FnOnce(&rom::Assets) -> Option<rom::Picture>,
) -> Option<(u32, u32, image::Handle)> {
    static HANDLES: LazyLock<Mutex<HashMap<(usize, (u8, usize)), Option<(u32, u32, image::Handle)>>>> =
        LazyLock::new(Default::default);
    HANDLES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry((cart.load_id(), key))
        .or_insert_with(|| {
            let p = picture(cart)?;
            let (w, h) = p.dimensions();
            Some((w, h, image::Handle::from_rgba(w, h, p.into_raw())))
        })
        .clone()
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

/// Whether Mega Man has Rogue Noise: the Brother screen then shows the
/// Rogue card in empty slots.
fn rogue_player(save: &Save) -> bool {
    save.profile_noise(0) == ROGUE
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
fn server_preview<'a>(cart: Option<&rom::Assets>, server: u8, zoom: u32) -> Element<'a, Action> {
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
fn server_preview_size(zoom: u32) -> (f32, f32) {
    let times = zoom * if widgets::pixel_scale() >= 1.625 { 2 } else { 1 };
    let scale = times as f32 / widgets::pixel_scale();
    let (w, h) = rom::CARD_PICTURE_SIZE;
    (
        (w as usize * SERVER_COLUMNS) as f32 * scale,
        (h as usize * rom::SERVER_ROWS) as f32 * scale,
    )
}

/// A card on the Brother screen for `profile`: `pictures` (if any) beside
/// `lines`. Its Noise form sits over the top right corner (a picker while
/// `editing`, else its name) and, while `editing`, a pen button that opens
/// the profile's page over the bottom right one, so neither moves the
/// lines. A `version` icon sits left of the pen, or in its place.
/// All cards are as tall as a face needs: at a display scale where
/// its whole pixel size outgrows [`CARD_HEIGHT`], a shorter card would
/// squeeze it.
fn card<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    cart: Option<&rom::Assets>,
    profile: usize,
    editing: bool,
    version: Option<Version>,
    pictures: Vec<Element<'a, Action>>,
    lines: Vec<Element<'a, Action>>,
    dimmed: bool,
) -> Element<'a, Action> {
    // A card with a picture has it, and its lines, in the middle of its
    // height.
    let centred = !pictures.is_empty();
    let body = row(pictures).push(column(lines).spacing(4)).spacing(8).align_y(Alignment::Center);
    let body: Element<'a, Action> = if centred { container(body).center_y(Fill).into() } else { body.into() };
    let mut layers = stack![body].width(Fill).height(Fill);
    // An empty slot says so across its middle, in big gray letters
    // (with a Rogue Mega Man it shows the game's Rogue card instead).
    let empty = profile >= 1 && matches!(save.brother_slot(profile), BrotherSlot::Empty);
    if empty && !rogue_player(save) {
        layers = layers.push(
            container(text(t!(lang, "brother-no-access")).size(EMPTY_TEXT_SIZE).style(muted_text_style)).center(Fill),
        );
    }
    // A server slot has no Noise form; its server takes that place. An
    // empty slot shows none.
    let top_right: Element<'a, Action> = match (profile, save.brother_slot(profile.max(1))) {
        _ if empty => Space::new().into(),
        (1.., BrotherSlot::Server(server)) if editing => card_server_input(lang, cart, save, profile, server),
        (1.., BrotherSlot::Server(server)) => caption(server_level_label(lang, cart, server)),
        _ if editing => archive_override_tip(lang, save, cart, profile, card_noise_input(lang, save, profile)),
        _ => archive_override_tip(lang, save, cart, profile, shown_noise_text(lang, save, profile, TEXT_CAPTION, true)),
    };
    layers = layers.push(container(top_right).align_right(Fill));
    // The version icon and pen, bottom right. On a switched-off card they
    // go over the wash, only the icon washed out: the pen stays usable.
    let mut corner = row![].spacing(6).align_y(Alignment::Center);
    if let Some(version) = version {
        let icon = version_icon(cart, version, 1.0);
        corner = corner.push(if dimmed { stack![icon, wash()].into() } else { icon });
    }
    if editing {
        corner = corner.push(corner_button(
            Icon::UserPen,
            t!(lang, "brother-edit"),
            Some(Action::SelectBrother(Some(profile))),
        ));
    }
    let corner = container(corner).align_right(Fill).align_bottom(Fill);
    let size = (Length::Fixed(CARD_WIDTH), Length::Fixed(card_height()));
    let padding = [CARD_PADDING, 12.0];
    if !dimmed {
        return container(layers.push(corner))
            .width(size.0)
            .height(size.1)
            .padding(padding)
            .style(widgets::pane)
            .into();
    }
    // One wash over the whole card, its rounded corners too, so nothing
    // shows through at the edges or between the pictures and text.
    stack![
        container(layers).width(size.0).height(size.1).padding(padding).style(widgets::pane),
        wash(),
        container(corner).width(size.0).height(size.1).padding(padding),
    ]
    .into()
}

/// The size of an empty slot's "NO ACCESS".
const EMPTY_TEXT_SIZE: f32 = 24.0;

/// A washed-out layer over what it is stacked on (a switched-off
/// Brother card), corners rounded like a pane's.
pub(crate) fn wash<'a>() -> Element<'a, Action> {
    container(Space::new())
        .width(Fill)
        .height(Fill)
        .style(|theme: &iced::Theme| container::Style {
            background: Some(iced::Background::Color(iced::Color {
                a: 0.6,
                ..theme.palette().background
            })),
            border: iced::Border {
                radius: 4.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

/// The Noise form a profile's pictures show: for Mega Man, the equipped
/// folder's Transformation Archive's when it has one (the form he fights
/// in), else the saved one. The pickers keep the saved one.
pub(crate) fn shown_noise(save: &Save, profile: usize) -> u8 {
    match (profile, save.archive_noise()) {
        (0, Some(noise)) => noise,
        _ => save.profile_noise(profile),
    }
}

/// A profile's Noise form as text in view mode, in the Transformation
/// Archive red while an archive's form stands in for Mega Man's.
pub(crate) fn shown_noise_text<'a>(lang: &LanguageIdentifier, save: &Save, profile: usize, size: f32, muted: bool) -> iced::widget::Text<'a> {
    let label = text(noise_label(lang, shown_noise(save, profile))).size(size);
    if profile == 0 && save.archive_noise().is_some() {
        label.style(|theme: &iced::Theme| iced::widget::text::Style {
            color: Some(crate::folders::transformation_archive_color(theme)),
        })
    } else if muted {
        label.style(muted_text_style)
    } else {
        label
    }
}

/// `content` (Mega Man's Noise text or picker) with an "Overridden by
/// <archive>" tip, the archive's name red, while the equipped folder's
/// Transformation Archive's form stands in for his; else as it is.
pub(crate) fn archive_override_tip<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    cart: Option<&rom::Assets>,
    profile: usize,
    content: impl Into<Element<'a, Action>>,
) -> Element<'a, Action> {
    let archive = (profile == 0 && save.archive_noise().is_some())
        .then(|| crate::folders::archive_name(save, cart, save.equipped_folder()))
        .flatten();
    let Some(archive) = archive else {
        return content.into();
    };
    let tip = row![
        text(format!("{} ", t!(lang, "sf3-noise-overridden-by"))).size(TEXT_CAPTION),
        text(archive).size(TEXT_CAPTION).style(|_: &iced::Theme| iced::widget::text::Style {
            // The dark mode red: the tip is black in both themes.
            color: Some(crate::folders::transformation_archive_color(&iced::Theme::Dark)),
        }),
    ];
    tooltip(content, container(tip).padding(6).style(tooltip_style), tooltip::Position::Top).into()
}

pub(crate) fn caption<'a>(label: String) -> Element<'a, Action> {
    text(label).size(TEXT_CAPTION).style(muted_text_style).into()
}

/// A profile's name; an empty one (a Brother can have none) says so.
fn name<'a>(lang: &LanguageIdentifier, name: String) -> Element<'a, Action> {
    if name.is_empty() {
        text(t!(lang, "brother-no-name")).size(TEXT_BODY).style(muted_text_style).into()
    } else {
        text(name).size(TEXT_BODY).into()
    }
}

/// What a slot that holds no real Brother says instead of a profile.
pub(crate) fn kind_label(lang: &LanguageIdentifier, kind: u8) -> String {
    match kind {
        1 => t!(lang, "brother-slot-pending"),
        2 => t!(lang, "brother-slot-brother"),
        3 => t!(lang, "brother-slot-server"),
        4 => t!(lang, "brother-slot-opponent-noise"),
        _ => t!(lang, "brother-slot-empty"),
    }
}

/// A BCD Access Port server's name: Satellite Server LV1-32, then Meteor
/// Server LV1-24.
pub(crate) fn server_label(lang: &LanguageIdentifier, cart: Option<&rom::Assets>, server: u8) -> String {
    let level = if server < FIRST_METEOR_SERVER {
        t!(lang, "brother-server-satellite", level = server as i64)
    } else {
        t!(lang, "brother-server-meteor", level = (server - FIRST_METEOR_SERVER + 1) as i64)
    };
    // Its name after the level ("Satellite Server LV1 Taurus"), off the
    // cart.
    match cart.and_then(|c| c.server_name(server)) {
        Some(name) => t!(lang, "brother-server-named", server = level, name = name.to_string()),
        None => level,
    }
}

/// The Link Power a Brother gives, as the game counts it.
fn link_power_given(save: &Save, profile: usize) -> u16 {
    save.profile_number(profile, ProfileNumber::LinkPowerGiven).min(ProfileNumber::LinkPowerGiven.max())
}

/// The folder screen's switch for a slot's Brother card (editing only):
/// a tick with its words beside it (`labelled`, a Brother's page) or on
/// hover (under the card's copy and paste buttons).
fn folder_tick<'a>(lang: &LanguageIdentifier, save: &Save, slot: usize, labelled: bool) -> Element<'a, Action> {
    let mut tick = iced::widget::checkbox(save.brother_card_on(slot))
        .size(TEXT_BODY)
        .text_size(TEXT_BODY)
        .style(widgets::chunky_checkbox)
        .on_toggle(move |on| Action::Game(Arc::new(SetBrotherCardOn(slot, on))));
    if labelled {
        return tick.label(t!(lang, "brother-enabled-in-folder")).into();
    }
    tick = tick.size(TEXT_BODY);
    tooltip(
        tick,
        container(text(t!(lang, "brother-enabled-in-folder")).size(TEXT_CAPTION)).padding(6).style(tooltip_style),
        tooltip::Position::Bottom,
    )
    .into()
}

/// Brother slot `slot` (1-6): its Noise face, its name, team and the Link
/// Power it gives. A slot that holds no real Brother still keeps its last
/// profile in the save, so it still has a Noise form and a page.
fn brother_card<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    cart: Option<&rom::Assets>,
    slot: usize,
    editing: bool,
    team_mark: bool,
) -> Element<'a, Action> {
    // A slot whose Brother card is off in folders (the tick under its
    // copy and paste buttons): the whole card washed out.
    let dimmed = save.has_brother_card(slot) && !save.brother_card_on(slot);
    let title = caption_with_signs(t!(lang, "brother-slot", slot = slot as i64), slot_signs(lang, save, slot));
    let face = |save: &Save| vec![art(cart, Art::Portrait, save.profile_noise(slot), portrait_times())];
    let card = |version, pictures: Vec<Element<'a, Action>>, lines: Vec<Element<'a, Action>>| {
        card(lang, save, cart, slot, editing, version, pictures, lines, dimmed)
    };
    match save.brother_slot(slot) {
        BrotherSlot::Brother => {
            let lines = vec![
                title,
                name(lang, save.profile_text(slot, ProfileText::Name)),
                team_line(lang, save.profile_text(slot, ProfileText::Team), team_mark),
                text(t!(lang, "brother-link-power-given", power = link_power_given(save, slot) as i64))
                    .size(TEXT_BODY)
                    .into(),
            ];
            let version = Some(save.profile_version(slot));
            card(version, face(save), lines)
        }
        // An Opponent Noise lends its name, Noise and White Cards; its
        // version is Mega Man's.
        BrotherSlot::OpponentNoise(_) => {
            let lines = vec![
                title,
                name(lang, save.profile_text(slot, ProfileText::Name)),
                caption(t!(lang, "brother-slot-opponent-noise")),
            ];
            let picture = vec![opponent_card(cart, save.profile_noise(slot))];
            card(None, picture, lines)
        }
        BrotherSlot::Server(server) => {
            let kind: Element<'a, Action> = if editing {
                card_server_kind_input(lang, save, slot, server)
            } else {
                text(server_kind_label(lang, server >= FIRST_METEOR_SERVER)).size(TEXT_BODY).into()
            };
            let lines = vec![title, kind, caption(t!(lang, "brother-slot-server"))];
            card(None, vec![access_card(cart, server)], lines)
        }
        _ => {
            let kind = save.brother_kind(slot);
            let lines = vec![
                title,
                text(kind_label(lang, kind)).size(TEXT_BODY).style(muted_text_style).into(),
            ];
            // An empty slot of a Rogue Mega Man: the game's Rogue card.
            let empty = matches!(save.brother_slot(slot), BrotherSlot::Empty);
            let pictures = if empty && rogue_player(save) { vec![rogue_empty_card(cart)] } else { vec![] };
            card(None, pictures, lines)
        }
    }
}

/// A Brother's team name; with `mark` (on Mega Man's team, while the
/// screen is stacked and draws no team bars) a red check after it,
/// "On the player's team" on hover.
fn team_line<'a>(lang: &LanguageIdentifier, team: String, mark: bool) -> Element<'a, Action> {
    if !mark {
        return caption(team);
    }
    let check = tooltip(
        Icon::Check.widget().size(TEXT_BODY).color(TEAM_BAR_RED),
        container(text(t!(lang, "brother-on-players-team")).size(TEXT_CAPTION))
            .padding(6)
            .style(tooltip_style),
        tooltip::Position::Bottom,
    );
    row![caption(team), check].spacing(4).align_y(Alignment::Center).into()
}

/// Mega Man's own profile, captioned "Player" like a Brother slot: face,
/// name, team and the Link Power the Brothers add up to.
fn mega_man_card<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    cart: Option<&rom::Assets>,
    editing: bool,
) -> Element<'a, Action> {
    card(
        lang,
        save,
        cart,
        0,
        editing,
        Some(save.profile_version(0)),
        // Editing, his own form, as the picker has it.
        vec![art(cart, Art::Portrait, if editing { save.profile_noise(0) } else { shown_noise(save, 0) }, portrait_times())],
        vec![
            caption_with_signs(
                t!(lang, "brother-player"),
                if no_noise_player(save, 0) {
                    vec![no_noise_warning(lang)]
                } else if rogue_player_with_brothers(save) {
                    vec![rogue_player_warning(lang)]
                } else {
                    vec![]
                },
            ),
            name(lang, save.profile_text(0, ProfileText::Name)),
            caption(save.profile_text(0, ProfileText::Team)),
            text(t!(lang, "brother-link-power", power = save.computed_link_power() as i64)).size(TEXT_BODY).into(),
        ],
        false,
    )
}

/// One of a card's buttons (copy, paste, pen), with its tooltip, grayed
/// out without `action`.
fn corner_button<'a>(icon: Icon, tip: String, action: Option<Action>) -> Element<'a, Action> {
    tooltip(
        button(icon.widget().size(TEXT_BODY))
            .on_press_maybe(action)
            .padding(style::CONTROL_PADDING)
            .style(widgets::neutral),
        container(text(tip).size(TEXT_CAPTION)).padding(6).style(tooltip_style),
        tooltip::Position::Bottom,
    )
    .into()
}

/// One entry of a card's right-click menu, grayed out without `action`.
#[allow(dead_code)]
fn menu_item<'a>(label: String, action: Option<Action>) -> Element<'a, Action> {
    button(text(label).size(TEXT_CAPTION + 1.0))
        .width(Fill)
        .padding([3, 8])
        .style(widgets::neutral)
        .on_press_maybe(action)
        .into()
}

/// Not used for now (kept for later): a card while editing that,
/// right-clicked, opens its menu (`open`) over
/// its right side: Copy, Paste (Brother slots) and Paste to all empty
/// slots, the paste entries grayed out with nothing copied, or when the
/// copy is a BCD Access Port and no slot can take another.
#[allow(dead_code)]
fn with_menu<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    card: Element<'a, Action>,
    profile: usize,
    open: bool,
) -> Element<'a, Action> {
    let area: Element<'a, Action> = mouse_area(card).on_right_press(Action::BrotherMenu(Some(profile))).into();
    if !open {
        return area;
    }
    let copied = brother_clipboard();
    let paste = |slots: Vec<usize>| {
        let copy = copied.clone()?;
        let slots: Vec<usize> = slots.into_iter().filter(|&s| save.can_paste_brother(s, &copy)).collect();
        (!slots.is_empty()).then(|| Action::Game(Arc::new(PasteBrother(slots, copy))))
    };
    let mut items = column![menu_item(
        t!(lang, "brother-menu-copy"),
        Some(Action::CopyBrother(Arc::new(save.copy_brother(profile))))
    )]
    .spacing(2);
    if profile != 0 {
        items = items.push(menu_item(t!(lang, "brother-menu-paste"), paste(vec![profile])));
    }
    let empty: Vec<usize> = (1..=6).filter(|&s| save.brother_kind(s) == 0).collect();
    items = items.push(menu_item(t!(lang, "brother-menu-paste-empty"), paste(empty)));
    let menu = container(items)
        .width(Length::Fixed(MENU_WIDTH))
        .padding(4)
        .style(widgets::pane);
    stack![area, container(menu).align_right(Fill).padding(4)].into()
}

/// A card menu's width: room for "Paste to all empty slots".
const MENU_WIDTH: f32 = 170.0;

/// Where a card's copy and paste buttons go: on its outer side, or
/// under it (Mega Man's, in the middle).
#[derive(Clone, Copy)]
enum Beside {
    Left,
    Right,
    Below,
}

/// The room Mega Man's copy and paste buttons take under his card: a
/// button's height ([`TEXT_BODY`] icon, [`style::CONTROL_PADDING`]).
const BELOW_HEIGHT: f32 = 30.0;

/// A card while editing with its copy and paste buttons, `beside` it;
/// paste is grayed out with nothing copied, or a copy the slot can't take
/// (a 4th BCD Access Port).
fn with_copy_paste<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    card: Element<'a, Action>,
    profile: usize,
    beside: Beside,
) -> Element<'a, Action> {
    let copied = brother_clipboard().filter(|copy| save.can_paste_brother(profile, copy));
    let copy = corner_button(
        Icon::Copy,
        t!(lang, "brother-copy"),
        Some(Action::CopyBrother(Arc::new(save.copy_brother(profile)))),
    );
    let paste = corner_button(
        Icon::ClipboardPaste,
        t!(lang, "brother-paste"),
        copied.map(|copy| Action::Game(Arc::new(PasteBrother(vec![profile], copy)))),
    );
    // Beside a Brother slot's card: the buttons, and under them the slot's
    // switch for its card in folders.
    // The tick takes a button's slot: as tall as one, centred in it, so
    // the three are evenly spaced from the card's top.
    let buttons = |copy, paste| {
        let mut buttons = column![copy, paste].spacing(4).align_x(Alignment::Center);
        if save.has_brother_card(profile) {
            buttons = buttons.push(
                container(folder_tick(lang, save, profile, false))
                    .height(Length::Fixed(BELOW_HEIGHT))
                    .center_y(Length::Fixed(BELOW_HEIGHT)),
            );
        }
        buttons
    };
    match beside {
        Beside::Left => row![buttons(copy, paste), card].spacing(6).align_y(Alignment::Start).into(),
        Beside::Right => row![card, buttons(copy, paste)].spacing(6).align_y(Alignment::Start).into(),
        // As much room above the card as the buttons take below, so the
        // card stays where it is without them.
        Beside::Below => column![
            Space::new().height(Length::Fixed(BELOW_HEIGHT)),
            card,
            container(row![copy, paste].spacing(4)).height(Length::Fixed(BELOW_HEIGHT)).align_y(Alignment::Start),
        ]
        .spacing(6)
        .align_x(Alignment::Center)
        .into(),
    }
}

/// The room between the Brother screen's columns, which the team bars
/// cross.
const SCREEN_GAP: f32 = 24.0;
/// How thick a team bar is, its dark edges included.
const TEAM_BAR_WIDTH: f32 = 20.0;
/// How far past Mega Man's card's side a higher or lower bar turns.
const TEAM_BAR_KNEE: f32 = 4.0;
/// The team bars' colors, the game's Brother screen's: the red and its
/// dark edge (two screen pixels).
const TEAM_BAR_RED: iced::Color = iced::Color::from_rgb8(0xcb, 0x00, 0x00);
const TEAM_BAR_EDGE: iced::Color = iced::Color::from_rgb8(0x79, 0x18, 0x28);

/// The Brother screen's three columns (`screen`: Brothers 1-3, Mega Man,
/// Brothers 4-6) with a red bar from each card in `linked` (slots 1-6) to
/// Mega Man's, after the game's Brother screen: a card level with his
/// goes straight across; a higher or lower one goes straight out to just
/// past his card's side, then at 45 degrees into its top or bottom edge.
/// Drawn under the cards.
fn team_lines<'a>(columns: impl Into<Element<'a, Action>>, linked: [bool; 6]) -> Element<'a, Action> {
    Element::new(TeamLines { content: columns.into(), linked })
}

/// How [`screen`] lays out the cards for the width there is. Only the
/// game's three columns have team bars; stacked, a Brother on Mega Man's
/// team has a red check after its team name instead.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// The game's three columns: 1-3, Mega Man, 4-6.
    Wide,
    /// Mega Man over the two columns.
    Tiers,
    /// One column: Mega Man, then 1 to 6.
    Column,
}

/// The room a card's copy and paste buttons take beside it while
/// editing: a button's width and the gap.
const BESIDE_WIDTH: f32 = BELOW_HEIGHT + 6.0;

/// The least width [`screen`] takes laid out as `shape`, its padding
/// included.
fn shape_width(shape: Shape, editing: bool) -> f32 {
    let beside = if editing { BESIDE_WIDTH } else { 0.0 };
    32.0 + match shape {
        Shape::Wide => 3.0 * CARD_WIDTH + 2.0 * SCREEN_GAP + 2.0 * beside,
        Shape::Tiers => 2.0 * (CARD_WIDTH + beside) + SCREEN_GAP,
        Shape::Column => CARD_WIDTH + beside,
    }
}

struct TeamLines<'a> {
    content: Element<'a, Action>,
    linked: [bool; 6],
}

/// The bounds of the first card (a node of a card's size) in `layout`,
/// looking from the outside in: a card with its copy and paste buttons
/// (or Mega Man's, with the room above and below it) is bigger, the card
/// itself is next.
fn card_bounds(layout: iced::advanced::Layout<'_>) -> Option<iced::Rectangle> {
    let b = layout.bounds();
    if (b.width - CARD_WIDTH).abs() < 0.5 && (b.height - card_height()).abs() < 0.5 {
        return Some(b);
    }
    layout.children().find_map(card_bounds)
}

impl TeamLines<'_> {
    /// Draw the bars for the cards' layout (`row`, the content's).
    fn draw_lines(&self, renderer: &mut iced::Renderer, row: iced::advanced::Layout<'_>) {
        let area = row.bounds();
        let columns: Vec<_> = row.children().collect();
        let [left, middle, right] = columns[..] else {
            return;
        };
        let Some(mega_man) = card_bounds(middle) else {
            return;
        };
        let scale = widgets::pixel_scale();
        // Card edges on whole screen pixels, so the cut bars meet them
        // without a blended pixel.
        let snap = |v: f32| (v * scale).round() / scale;
        // Each bar's middle line, in the frame's coordinates, and the
        // lines it is cut at (`a x + b y <= c` kept): the cards' edges.
        let mut bars: Vec<(Vec<iced::Point>, Vec<(f32, f32, f32)>)> = vec![];
        for (column, first, left_side) in [(left, 0, true), (right, 3, false)] {
            let toward = if left_side { 1.0 } else { -1.0 };
            let into = if left_side { mega_man.x } else { mega_man.x + mega_man.width };
            for (i, card) in column.children().filter_map(card_bounds).enumerate() {
                if !self.linked.get(first + i).copied().unwrap_or(false) {
                    continue;
                }
                let out = snap(if left_side { card.x + card.width } else { card.x });
                let into = snap(into);
                let (top, bottom) = (snap(mega_man.y), snap(mega_man.y + mega_man.height));
                // A card wholly above Mega Man's sends its bar from its
                // bottom edge, one wholly below from its top edge (the
                // bar where that corner's rounding ends), so the bars stay
                // short; a
                // card level with his, from its middle.
                let half = TEAM_BAR_WIDTH / 2.0;
                let y = if card.center_y() < top {
                    card.y + card.height - CARD_RADIUS - half
                } else if card.center_y() > bottom {
                    card.y + CARD_RADIUS + half
                } else {
                    card.center_y()
                };
                // Both ends run on past the cards' edges and are cut there,
                // so nothing of the bars is under a card (its faint border
                // and rounded corners would show it).
                let tuck = TEAM_BAR_WIDTH;
                let (ox, oy) = (area.x, area.y);
                let mut cuts = vec![(-toward, 0.0, -toward * (out - ox))];
                let points: Vec<(f32, f32)> = if y < top + TEAM_BAR_WIDTH || y > bottom - TEAM_BAR_WIDTH {
                    // A card higher or lower than Mega Man's: straight out
                    // to just past his card's side, then at 45 degrees
                    // over the space above or below his card into its top
                    // or bottom edge.
                    let (edge, down) = if y < top { (top, 1.0) } else { (bottom, -1.0) };
                    let knee = into + toward * TEAM_BAR_KNEE;
                    let enter = knee + toward * (edge - y).abs();
                    cuts.push((0.0, down, down * (edge - oy)));
                    vec![(out - toward * tuck, y), (knee, y), (enter, edge), (enter + toward * tuck, edge + down * tuck)]
                } else {
                    // Level with his card: straight across.
                    cuts.push((toward, 0.0, toward * (into - ox)));
                    vec![(out - toward * tuck, y), (into + toward * tuck, y)]
                };
                let line = points.iter().map(|&(x, y)| iced::Point::new(x - ox, y - oy)).collect();
                bars.push((line, cuts));
            }
        }
        fill_bars(renderer, area, &bars);
    }
}

/// A team bar: its middle line and the lines it is cut at (`a x + b y <=
/// c` kept), in its area's coordinates.
type Bar = (Vec<iced::Point>, Vec<(f32, f32, f32)>);

/// Draw `bars` over `area`: their dark edges, then the red over them.
fn fill_bars(renderer: &mut iced::Renderer, area: iced::Rectangle, bars: &[Bar]) {
    use iced::advanced::graphics::geometry::Renderer as _;
    use iced::advanced::Renderer as _;
    use iced::widget::canvas::{Frame, Path};
    if bars.is_empty() {
        return;
    }
    let mut frame = Frame::new(renderer, area.size());
    let edge = 2.0 / widgets::pixel_scale();
    {
        // A bar `width` wide around its line, cut at the cards' edges.
        let shape = |(line, cuts): &Bar, width: f32| {
            let mut polygon = thick_line(line, width / 2.0);
            for &cut in cuts {
                polygon = cut_polygon(&polygon, cut);
            }
            Path::new(|b| {
                if let Some((&first, rest)) = polygon.split_first() {
                    b.move_to(first);
                    for &p in rest {
                        b.line_to(p);
                    }
                    b.close();
                }
            })
        };
        // The dark edges, then the red over them.
        for bar in bars {
            frame.fill(&shape(bar, TEAM_BAR_WIDTH), TEAM_BAR_EDGE);
        }
        for bar in bars {
            frame.fill(&shape(bar, TEAM_BAR_WIDTH - 2.0 * edge), TEAM_BAR_RED);
        }
        let geometry = frame.into_geometry();
        renderer.with_translation(iced::Vector::new(area.x, area.y), |renderer| {
            renderer.draw_geometry(geometry);
        });
    }
}

/// The outline of a line through `points`, `half` to each side, with
/// square ends and mitred bends: down one side, back up the other.
fn thick_line(points: &[iced::Point], half: f32) -> Vec<iced::Point> {
    let normal = |a: iced::Point, b: iced::Point| {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
        (-dy / len, dx / len)
    };
    let n = points.len();
    let offsets: Vec<(f32, f32)> = (0..n)
        .map(|i| {
            let before = (i > 0).then(|| normal(points[i - 1], points[i]));
            let after = (i + 1 < n).then(|| normal(points[i], points[i + 1]));
            match (before, after) {
                (Some(a), Some(b)) => {
                    // The miter: along the two normals' mean, long enough
                    // to stay `half` from both sides.
                    let (mx, my) = (a.0 + b.0, a.1 + b.1);
                    let len = (mx * mx + my * my).sqrt().max(1e-6);
                    let (mx, my) = (mx / len, my / len);
                    let k = half / (mx * a.0 + my * a.1).max(0.1);
                    (mx * k, my * k)
                }
                (Some(a), None) | (None, Some(a)) => (a.0 * half, a.1 * half),
                (None, None) => (0.0, 0.0),
            }
        })
        .collect();
    let side = |sign: f32| {
        points
            .iter()
            .zip(&offsets)
            .map(move |(p, o)| iced::Point::new(p.x + sign * o.0, p.y + sign * o.1))
    };
    side(1.0).chain(side(-1.0).rev()).collect()
}

/// `polygon` with what lies past a line cut off: kept is where
/// `a x + b y <= c` (Sutherland-Hodgman, one edge).
fn cut_polygon(polygon: &[iced::Point], (a, b, c): (f32, f32, f32)) -> Vec<iced::Point> {
    let inside = |p: iced::Point| a * p.x + b * p.y <= c;
    let cross = |p: iced::Point, q: iced::Point| {
        let (fp, fq) = (a * p.x + b * p.y - c, a * q.x + b * q.y - c);
        let t = fp / (fp - fq);
        iced::Point::new(p.x + t * (q.x - p.x), p.y + t * (q.y - p.y))
    };
    let mut out = vec![];
    for (i, &p) in polygon.iter().enumerate() {
        let q = polygon[(i + 1) % polygon.len()];
        match (inside(p), inside(q)) {
            (true, true) => out.push(q),
            (true, false) => out.push(cross(p, q)),
            (false, true) => {
                out.push(cross(p, q));
                out.push(q);
            }
            (false, false) => {}
        }
    }
    out
}

impl iced::advanced::Widget<Action, iced::Theme, iced::Renderer> for TeamLines<'_> {
    fn children(&self) -> Vec<iced::advanced::widget::Tree> {
        vec![iced::advanced::widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut iced::advanced::widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> iced::Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> iced::Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        let child = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        iced::advanced::layout::Node::with_children(child.size(), vec![child])
    }

    fn draw(
        &self,
        tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        let Some(row) = layout.children().next() else {
            return;
        };
        self.draw_lines(renderer, row);
        // The cards in a layer of their own over the bars: in one layer
        // iced draws meshes (the bars) over quads (the cards' plates).
        use iced::advanced::Renderer as _;
        renderer.with_layer(*viewport, |renderer| {
            self.content
                .as_widget()
                .draw(&tree.children[0], renderer, theme, style, row, cursor, viewport);
        });
    }

    fn operate(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        if let Some(row) = layout.children().next() {
            self.content.as_widget_mut().operate(&mut tree.children[0], row, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        event: &iced::Event,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, Action>,
        viewport: &iced::Rectangle,
    ) {
        if let Some(row) = layout.children().next() {
            self.content
                .as_widget_mut()
                .update(&mut tree.children[0], event, row, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
        renderer: &iced::Renderer,
    ) -> iced::mouse::Interaction {
        layout.children().next().map_or(iced::mouse::Interaction::None, |row| {
            self.content
                .as_widget()
                .mouse_interaction(&tree.children[0], row, cursor, viewport, renderer)
        })
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &iced::Rectangle,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, Action, iced::Theme, iced::Renderer>> {
        let row = layout.children().next()?;
        self.content
            .as_widget_mut()
            .overlay(&mut tree.children[0], row, renderer, viewport, translation)
    }
}

/// The Brother screen. With `editing`, each card has a Noise form picker
/// and a pen button (its page), and copy and paste buttons outside it:
/// left of Brothers 1-3, right of 4-6, under Mega Man.
fn screen<'a>(
    lang: &'a LanguageIdentifier,
    save: &'a Save,
    cart: Option<&'a rom::Assets>,
    editing: bool,
) -> Element<'a, Action> {
    let wrap = move |profile: usize, card: Element<'a, Action>, beside: Beside| {
        if editing {
            with_copy_paste(lang, save, card, profile, beside)
        } else {
            card
        }
    };
    // A real Brother on Mega Man's team (the game's team bonus test) gets
    // a bar to his card.
    let linked: [bool; 6] = std::array::from_fn(|i| {
        let slot = i + 1;
        matches!(save.brother_slot(slot), BrotherSlot::Brother) && save.on_players_team(slot)
    });
    // Stacked, no bars: a red check after the team name instead.
    let brother = move |s: usize, stacked: bool| brother_card(lang, save, cart, s, editing, stacked && linked[s - 1]);
    let side = move |slots: [usize; 3], beside: Beside, stacked: bool| {
        column(slots.map(|s| wrap(s, brother(s, stacked), beside))).spacing(12)
    };
    // The game's three columns while they fit, else Mega Man over the two
    // columns, else one column (the in-battle setup review is narrow).
    iced::widget::responsive(move |size| {
        let shape = [Shape::Wide, Shape::Tiers]
            .into_iter()
            .find(|&s| size.width >= shape_width(s, editing))
            .unwrap_or(Shape::Column);
        let mega_man = || wrap(0, mega_man_card(lang, save, cart, editing), Beside::Below);
        let content: Element<'a, Action> = match shape {
            Shape::Wide => {
                let columns = row![
                    side([1, 2, 3], Beside::Left, false),
                    container(mega_man()).center_y(Length::Shrink),
                    side([4, 5, 6], Beside::Right, false),
                ]
                .spacing(SCREEN_GAP)
                .align_y(Alignment::Center);
                team_lines(columns, linked)
            }
            Shape::Tiers => column![
                mega_man(),
                row![side([1, 2, 3], Beside::Left, true), side([4, 5, 6], Beside::Right, true)].spacing(SCREEN_GAP),
            ]
            .spacing(12)
            .align_x(Alignment::Center)
            .into(),
            Shape::Column => column(
                std::iter::once(mega_man()).chain((1..=6).map(|s| wrap(s, brother(s, true), Beside::Right))),
            )
            .spacing(12)
            .into(),
        };
        container(content).center_x(Fill).padding(16).into()
    })
    .height(Length::Shrink)
    .into()
}

pub fn render<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave) -> Element<'a, Action> {
    let Some(save) = save_of(loaded) else {
        return placeholder(t!(lang, "save-empty"));
    };
    screen(lang, save, cart_of(loaded), false)
}

/// The editor: the Brother screen, or the open profile's page.
pub fn render_edit<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, state: &'a State) -> Element<'a, Action> {
    let Some(save) = save_of(loaded) else {
        return placeholder(t!(lang, "save-empty"));
    };
    match state.editing.as_ref().and_then(|e| Some((e, e.selected_brother?))) {
        // The zoomed cards take the whole window, over the page.
        Some((edit, profile)) if edit.zoomed_server_cards => match save.brother_slot(profile) {
            // Not over the page: its zoom button's tooltip and hand
            // cursor would stay up under the screen until the mouse moved.
            BrotherSlot::Server(server) => stack![
                Space::new().width(Fill).height(Fill),
                window_overlay(server_screen(lang, cart_of(loaded), server)),
            ]
            .into(),
            _ => page(lang, save, cart_of(loaded), edit, profile),
        },
        // The page, with the Link Power screen over it when it is open
        // (opened from Mega Man's page).
        Some((edit, profile)) => crate::link_power::over(
            page(lang, save, cart_of(loaded), edit, profile),
            edit.link_power_page.then(|| crate::link_power::page(lang, loaded, edit)),
        ),
        // The editor gets the whole height with no scrollable around it
        // (unlike the view), so the screen brings its own.
        None => iced::widget::scrollable(widgets::scroll_snap(screen(lang, save, cart_of(loaded), true)))
            .style(widgets::chunky_scrollable)
            .spacing(style::PANE_GAP)
            .width(Fill)
            .height(Fill)
            .into(),
    }
}

/// A server's cards on a screen of their own, twice the page's size,
/// with a button back to the page.
fn server_screen<'a>(lang: &'a LanguageIdentifier, cart: Option<&'a rom::Assets>, server: u8) -> Element<'a, Action> {
    let name = server_label(lang, cart, server);
    let header = row![
        button(text(format!("← {}", t!(lang, "brother-server-back"))).size(TEXT_BODY))
            .on_press(Action::ZoomServerCards(false))
            .padding(style::CONTROL_PADDING)
            .style(widgets::neutral),
        text(name).size(TEXT_BODY),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    // The cards in the middle of the window, under the header; when they
    // don't fit (a big UI scale), they scroll both ways instead.
    const PAD: f32 = 16.0;
    let cards = iced::widget::responsive(move |size| {
        let (w, h) = server_preview_size(2);
        let (w, h) = (w + 2.0 * PAD, h + 2.0 * PAD);
        let scrollbar = iced::widget::scrollable::Scrollbar::new();
        iced::widget::scrollable(widgets::scroll_snap(
            container(server_preview(cart, server, 2))
                .padding(PAD)
                .center_x(Length::Fixed(w.max(size.width)))
                .center_y(Length::Fixed(h.max(size.height))),
        ))
        .direction(iced::widget::scrollable::Direction::Both { vertical: scrollbar, horizontal: scrollbar })
        .style(widgets::chunky_scrollable)
        .width(Fill)
        .height(Fill)
        .into()
    });
    column![container(header).width(Fill).padding(style::HEADER_PADDING), cards]
    .width(Fill)
    .height(Fill)
    .into()
}

pub(crate) fn set_text(profile: usize, field: ProfileText, value: String) -> Action {
    Action::Game(Arc::new(SetProfileText(profile, field, value)))
}

/// A field's row: its label and hint on the left, `input` on the right.
fn field_row<'a>(label: String, hint: String, input: Element<'a, Action>) -> Element<'a, Action> {
    row![column![text(label).size(TEXT_BODY), caption(hint)].spacing(2).width(Length::Fixed(LABEL_WIDTH)), input]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
}

fn text_input<'a>(save: &Save, profile: usize, field: ProfileText) -> Element<'a, Action> {
    edit_field(&save.profile_text(profile, field), Length::Fixed(TEXT_FIELD_WIDTH), move |s| {
        set_text(profile, field, s)
    })
}

/// The team name field, and for a Brother the "On a team" tick beside
/// it (the team byte, +0x6d), with what it takes on hover.
fn team_input<'a>(lang: &LanguageIdentifier, save: &Save, profile: usize) -> Element<'a, Action> {
    let name = text_input(save, profile, ProfileText::Team);
    if profile == 0 {
        return name;
    }
    let tick = iced::widget::checkbox(save.profile_team_bonus(profile))
        .label(t!(lang, "brother-team-bonus"))
        .on_toggle(move |on| Action::Game(Arc::new(SetProfileTeamBonus(profile, on))))
        .size(TEXT_BODY)
        .text_size(TEXT_BODY)
        .style(widgets::chunky_checkbox);
    let tick = tooltip(
        tick,
        container(text(t!(lang, "brother-team-bonus-tip")).size(TEXT_CAPTION)).padding(6).style(tooltip_style),
        tooltip::Position::Bottom,
    );
    row![name, tick].spacing(12).align_y(Alignment::Center).into()
}

/// A number field, capped at the field's most.
fn number_input<'a>(save: &Save, edit: &EditState, profile: usize, field: ProfileNumber) -> Element<'a, Action> {
    edit_number_field(
        (profile * 8) as u32 + field as u32,
        save.profile_number(profile, field) as u32,
        Save::profile_number_max(profile, field) as u32,
        edit,
        Length::Fixed(80.0),
        move |value| Action::Game(Arc::new(SetProfileNumber(profile, field, value as u16))),
    )
}

pub(crate) fn noise_label(lang: &LanguageIdentifier, noise: u8) -> String {
    match noise {
        0 => t!(lang, "noise-form-none"),
        1 => t!(lang, "noise-form-libra"),
        2 => t!(lang, "noise-form-corvus"),
        3 => t!(lang, "noise-form-cancer"),
        4 => t!(lang, "noise-form-gemini"),
        5 => t!(lang, "noise-form-ophiuca"),
        6 => t!(lang, "noise-form-cygnus"),
        7 => t!(lang, "noise-form-taurus"),
        8 => t!(lang, "noise-form-virgo"),
        9 => t!(lang, "noise-form-crown"),
        10 => t!(lang, "noise-form-wolf"),
        _ => t!(lang, "noise-form-rogue"),
    }
}

/// A Noise form picker offering [`noise_forms`]. It shows the form the
/// save holds even when the list lacks it (an Opponent Noise with no
/// Noise), until another is picked.
pub(crate) fn noise_pick_list<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    profile: usize,
) -> sweeten::widget::PickList<'a, String, Vec<String>, String, Action> {
    let forms = noise_forms(save, profile);
    let labels: Vec<String> = forms.iter().map(|&n| noise_label(lang, n)).collect();
    let current = Some(noise_label(lang, save.profile_noise(profile)));
    let picked = labels.clone();
    pick_list(labels, current, move |label: String| {
        let i = picked.iter().position(|l| *l == label).unwrap_or(0);
        Action::Game(Arc::new(SetProfileNoise(profile, forms[i])))
    })
    .style(widgets::chunky_pick_list)
}

/// A page's Noise form picker ([`noise_pick_list`]).
fn noise_input<'a>(lang: &LanguageIdentifier, save: &Save, profile: usize, width: Length) -> Element<'a, Action> {
    noise_pick_list(lang, save, profile)
        .padding(style::CONTROL_PADDING)
        .text_size(TEXT_BODY)
        .width(width)
        .into()
}

/// What a Brother slot can be made to hold, in the picker's order. A
/// pending or unknown kind only the game makes is listed while the slot
/// holds it.
const SLOT_KINDS: [u8; 4] = [0, 2, 3, 4];

fn slot_kind_label(lang: &LanguageIdentifier, kind: u8) -> String {
    match kind {
        0 | 1 | 2 | 3 | 4 => kind_label(lang, kind),
        _ => t!(lang, "brother-slot-other", kind = kind as i64),
    }
}

/// The servers Brother slot `slot` can take: those no other slot holds
/// (the game's Brother screen refuses a second).
fn free_servers(save: &Save, slot: usize) -> Vec<u8> {
    let taken = save.servers_in_slots(slot);
    (1..=NUM_SERVERS).filter(|s| !taken.contains(s)).collect()
}

/// The owned Opponent Noise records no other slot holds.
fn free_opponent_noise(save: &Save, slot: usize) -> Vec<usize> {
    let taken = save.opponent_noise_in_slots(slot);
    (0..NUM_OPPONENT_NOISE).filter(|n| !taken.contains(n) && save.opponent_noise(*n).is_some()).collect()
}

/// The slot's type picker. The profile stays: a server slot takes the
/// first free server, an Opponent Noise slot waits for a record. BCD
/// Access Port is offered only while fewer than 3 other slots hold one.
fn slot_kind_input<'a>(lang: &LanguageIdentifier, save: &Save, slot: usize) -> Element<'a, Action> {
    let current = save.brother_kind(slot);
    let mut kinds = SLOT_KINDS.to_vec();
    if !save.server_slot_free(slot) {
        kinds.retain(|&k| k != SERVER);
    }
    // A Rogue Mega Man can't have Brothers or Opponent Noise: neither is
    // offered, but a slot that already is one keeps its own, in its place.
    if rogue_player(save) {
        kinds.retain(|&k| k == current || (k != REAL_BROTHER && k != OPPONENT_NOISE));
    }
    if !kinds.contains(&current) {
        kinds.push(current);
    }
    let labels = kinds.iter().map(|&k| slot_kind_label(lang, k)).collect();
    let selected = kinds.iter().position(|&k| k == current).unwrap_or(0);
    edit_choice(labels, selected, Length::Fixed(TEXT_FIELD_WIDTH), move |i| {
        let to = match kinds[i] {
            0 => BrotherSlot::Empty,
            2 => BrotherSlot::Brother,
            3 => BrotherSlot::Server(0),
            4 => BrotherSlot::OpponentNoise(0),
            k => BrotherSlot::Other(k),
        };
        Action::Game(Arc::new(SetBrotherKind(slot, to)))
    })
}

/// A server slot's server picker: the servers no other slot holds.
fn server_input<'a>(
    lang: &LanguageIdentifier,
    cart: Option<&rom::Assets>,
    save: &Save,
    slot: usize,
    server: u8,
) -> Element<'a, Action> {
    let mut servers = free_servers(save, slot);
    if !servers.contains(&server) {
        servers.insert(0, server);
    }
    let labels = servers.iter().map(|&s| server_label(lang, cart, s)).collect();
    let selected = servers.iter().position(|&s| s == server).unwrap_or(0);
    edit_choice(labels, selected, Length::Fixed(TEXT_FIELD_WIDTH), move |i| {
        Action::Game(Arc::new(SetBrotherServer(slot, servers[i])))
    })
}

/// A server's level and name without its kind ("LV1 Taurus"), as its
/// card shows them beside "Satellite Server" or "Meteor Server".
pub(crate) fn server_level_label(lang: &LanguageIdentifier, cart: Option<&rom::Assets>, server: u8) -> String {
    let level = if server < FIRST_METEOR_SERVER {
        server
    } else {
        server - FIRST_METEOR_SERVER + 1
    };
    let level = t!(lang, "brother-server-level", level = level as i64);
    match cart.and_then(|c| c.server_name(server)) {
        Some(name) => t!(lang, "brother-server-named", server = level, name = name.to_string()),
        None => level,
    }
}

/// "Satellite Server" or "Meteor Server".
pub(crate) fn server_kind_label(lang: &LanguageIdentifier, meteor: bool) -> String {
    if meteor {
        t!(lang, "brother-server-meteor-kind")
    } else {
        t!(lang, "brother-server-satellite-kind")
    }
}

/// The server a slot holding `server` takes when it switches to the
/// Meteor (`meteor`) or Satellite Servers: the same level if no other
/// slot holds it, else the first free level of that kind; `None` when
/// none is free.
fn switched_server(save: &Save, slot: usize, server: u8, meteor: bool) -> Option<u8> {
    let level = if server < FIRST_METEOR_SERVER { server } else { server - FIRST_METEOR_SERVER + 1 };
    let range = if meteor { FIRST_METEOR_SERVER..=NUM_SERVERS } else { 1..=FIRST_METEOR_SERVER - 1 };
    let free = free_servers(save, slot);
    let same = if meteor { FIRST_METEOR_SERVER + level - 1 } else { level };
    if range.contains(&same) && free.contains(&same) {
        return Some(same);
    }
    free.into_iter().find(|s| range.contains(s))
}

/// A server card's Satellite / Meteor Server picker, at the card line's
/// size; switching keeps the level where it can ([`switched_server`]).
fn card_server_kind_input<'a>(lang: &LanguageIdentifier, save: &Save, slot: usize, server: u8) -> Element<'a, Action> {
    let meteor = server >= FIRST_METEOR_SERVER;
    let labels = vec![server_kind_label(lang, false), server_kind_label(lang, true)];
    let targets = [
        switched_server(save, slot, server, false),
        switched_server(save, slot, server, true),
    ];
    let picked = labels.clone();
    pick_list(labels, Some(server_kind_label(lang, meteor)), move |label: String| {
        let i = picked.iter().position(|l| *l == label).unwrap_or(0);
        match targets[i] {
            Some(to) if to != server => Action::Game(Arc::new(SetBrotherServer(slot, to))),
            _ => Action::Game(Arc::new(crate::noise_cards::Unchanged)),
        }
    })
    .style(widgets::chunky_pick_list)
    .padding(CARD_NOISE_PADDING)
    .text_size(TEXT_BODY)
    .into()
}

/// One server in a card's level picker, compared by server.
#[derive(Clone)]
struct ServerChoice {
    server: u8,
    label: String,
}

impl PartialEq for ServerChoice {
    fn eq(&self, other: &Self) -> bool {
        self.server == other.server
    }
}

impl std::fmt::Display for ServerChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// A server card's compact level picker, in the Noise picker's place and
/// size: the levels of its kind (Satellite or Meteor) no other slot holds.
fn card_server_input<'a>(
    lang: &LanguageIdentifier,
    cart: Option<&rom::Assets>,
    save: &Save,
    slot: usize,
    server: u8,
) -> Element<'a, Action> {
    let meteor = server >= FIRST_METEOR_SERVER;
    let mut servers: Vec<u8> = free_servers(save, slot)
        .into_iter()
        .filter(|&s| (s >= FIRST_METEOR_SERVER) == meteor)
        .collect();
    if !servers.contains(&server) {
        servers.push(server);
        servers.sort_unstable();
    }
    let choice = |s: u8| ServerChoice { server: s, label: server_level_label(lang, cart, s) };
    let choices: Vec<ServerChoice> = servers.into_iter().map(choice).collect();
    // Without the room a pick list adds before its arrow (its left padding
    // counted twice), so it clears the card's title at 175%.
    crate::flow::trim(
        pick_list(choices, Some(choice(server)), move |c: ServerChoice| {
            Action::Game(Arc::new(SetBrotherServer(slot, c.server)))
        })
        .style(widgets::chunky_pick_list)
        .padding(CARD_NOISE_PADDING)
        .text_size(TEXT_CAPTION + 1.0),
        CARD_NOISE_PADDING[1],
    )
}

/// An Opponent Noise record's line in the picker: its name and Noise.
fn opponent_noise_label(lang: &LanguageIdentifier, save: &Save, n: usize) -> String {
    match save.opponent_noise(n) {
        Some(o) => format!("{} ({})", o.name, noise_label(lang, o.noise)),
        None => format!("#{}", n + 1),
    }
}

/// An Opponent Noise slot's record picker: the owned records no other
/// slot holds, none picked while the slot holds none of them.
fn opponent_noise_input<'a>(lang: &LanguageIdentifier, save: &Save, slot: usize, n: usize) -> Element<'a, Action> {
    let records = free_opponent_noise(save, slot);
    let labels: Vec<String> = records.iter().map(|&r| opponent_noise_label(lang, save, r)).collect();
    let current = records.iter().position(|&r| r == n).map(|i| labels[i].clone());
    let picked = labels.clone();
    pick_list(labels, current, move |label: String| {
        let i = picked.iter().position(|l| *l == label).unwrap_or(0);
        Action::Game(Arc::new(SetBrotherOpponentNoise(slot, records[i])))
    })
    .placeholder(t!(lang, "brother-opponent-noise-pick"))
    .padding(style::CONTROL_PADDING)
    .text_size(TEXT_BODY)
    .width(Length::Fixed(TEXT_FIELD_WIDTH))
    .style(widgets::chunky_pick_list)
    .into()
}

/// The game versions in the picker's order.
const VERSIONS: [Version; 2] = [Version::BlackAce, Version::RedJoker];

pub(crate) fn version_label(lang: &LanguageIdentifier, version: Version) -> String {
    match version {
        Version::BlackAce => t!(lang, "brother-version-black-ace"),
        Version::RedJoker => t!(lang, "brother-version-red-joker"),
    }
}

/// A Brother's game version picker.
fn version_input<'a>(lang: &LanguageIdentifier, save: &Save, profile: usize) -> Element<'a, Action> {
    edit_choice(
        VERSIONS.iter().map(|&v| version_label(lang, v)).collect(),
        VERSIONS.iter().position(|&v| v == save.profile_version(profile)).unwrap_or(0),
        Length::Fixed(TEXT_FIELD_WIDTH),
        move |n| Action::Game(Arc::new(SetProfileVersion(profile, VERSIONS[n]))),
    )
}

/// A card's Noise form picker: [`noise_input`]'s choices, small enough to
/// sit on the card's title line.
fn card_noise_input<'a>(lang: &LanguageIdentifier, save: &Save, profile: usize) -> Element<'a, Action> {
    noise_pick_list(lang, save, profile)
        .padding(CARD_NOISE_PADDING)
        .text_size(TEXT_CAPTION + 1.0)
        .into()
}

/// The message's two lines as two fields; each keeps the other line.
fn message_input<'a>(save: &Save, profile: usize) -> Element<'a, Action> {
    let message = save.profile_text(profile, ProfileText::Message);
    let (first, second) = message.split_once('\n').unwrap_or((&message, ""));
    let (first, second) = (first.to_string(), second.to_string());
    let line = |value: &str, other: String, is_first: bool| {
        edit_field(value, Length::Fixed(TEXT_FIELD_WIDTH), move |s| {
            let joined = if is_first { format!("{s}\n{other}") } else { format!("{other}\n{s}") };
            set_text(profile, ProfileText::Message, joined)
        })
    };
    column![line(&first, second.clone(), true), line(&second, first.clone(), false)].spacing(4).into()
}

/// A profile's page: a Brother's game version, its text fields and Noise
/// form, its numbers, then its flavor text.
fn page<'a>(
    lang: &'a LanguageIdentifier,
    save: &'a Save,
    cart: Option<&'a rom::Assets>,
    edit: &'a EditState,
    profile: usize,
) -> Element<'a, Action> {
    let title =
        if profile == 0 { t!(lang, "brother-mega-man") } else { t!(lang, "brother-slot", slot = profile as i64) };
    let header = row![
        button(text(format!("← {}", t!(lang, "brother-back"))).size(TEXT_BODY))
            .on_press(Action::SelectBrother(None))
            .padding(style::CONTROL_PADDING)
            .style(widgets::neutral),
        text(title).size(TEXT_BODY),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    // The editor body takes the full height and doesn't scroll by
    // itself, so the fields go in an editor pane, which does.
    let pane = move |body: Element<'a, Action>| {
        editor_pane(
            container(header).width(Fill).padding(style::HEADER_PADDING),
            container(body).width(Fill).padding([8, 12]),
        )
    };

    let chars = |field: ProfileText| t!(lang, "brother-hint-chars", count = field.line_len() as i64);
    let max = |field: ProfileNumber| t!(lang, "brother-hint-max", max = field.max() as i64);
    let pair = |a: ProfileNumber, b: ProfileNumber| -> Element<'a, Action> {
        row![number_input(save, edit, profile, a), number_input(save, edit, profile, b)].spacing(8).into()
    };
    // A Brother slot's page opens with its type. Only a real Brother's
    // and an Opponent Noise's profile mean anything, so an empty, server
    // or pending slot's page ends there.
    let mut fields = column![].spacing(12);
    let holds = if profile == 0 { BrotherSlot::Brother } else { save.brother_slot(profile) };
    if profile != 0 {
        // The type, and beside it (as the team name's tick) the slot's
        // Brother card switch.
        let mut slot_kind = row![slot_kind_input(lang, save, profile)].spacing(12).align_y(Alignment::Center);
        if save.has_brother_card(profile) {
            slot_kind = slot_kind.push(folder_tick(lang, save, profile, true));
        }
        fields = fields.push(field_row(
            t!(lang, "brother-field-slot"),
            t!(lang, "brother-hint-slot"),
            slot_kind.into(),
        ));
        match holds {
            BrotherSlot::Server(server) => {
                fields = fields.push(field_row(
                    t!(lang, "brother-field-server"),
                    t!(lang, "brother-hint-server"),
                    row![server_input(lang, cart, save, profile, server), access_card(cart, server)]
                        .spacing(12)
                        .align_y(Alignment::Center)
                        .into(),
                ));
                // The cards, and at their top right the button that
                // shows them on a screen of their own, twice as big.
                let zoom = tooltip(
                    button(Icon::ZoomIn.widget().size(TEXT_BODY))
                        .on_press(Action::ZoomServerCards(true))
                        .padding(style::CONTROL_PADDING)
                        .style(widgets::neutral),
                    container(text(t!(lang, "brother-server-zoom")).size(TEXT_CAPTION))
                        .padding(6)
                        .style(tooltip_style),
                    tooltip::Position::Bottom,
                );
                fields = fields.push(row![server_preview(cart, server, 1), zoom].spacing(8));
                return pane(fields.into());
            }
            BrotherSlot::OpponentNoise(n) => {
                let records = free_opponent_noise(save, profile);
                let input: Element<'a, Action> = if records.is_empty() {
                    caption(t!(lang, "brother-opponent-noise-none"))
                } else {
                    opponent_noise_input(lang, save, profile, n)
                };
                fields = fields.push(field_row(
                    t!(lang, "brother-field-opponent-noise"),
                    t!(lang, "brother-hint-opponent-noise"),
                    row![input, opponent_card(cart, save.profile_noise(profile))]
                        .spacing(12)
                        .align_y(Alignment::Center)
                        .into(),
                ));
            }
            BrotherSlot::Brother => {}
            _ => return pane(fields.into()),
        }
    }
    // Of an Opponent Noise's profile the game reads the name, Noise form,
    // White Card (its own tab), nothing else.
    let opponent = matches!(holds, BrotherSlot::OpponentNoise(_));
    // The game version next. Mega Man's own is the cart's; only a
    // Brother's can change. No traced code reads an Opponent Noise's.
    if profile != 0 && !opponent {
        fields = fields.push(field_row(
            t!(lang, "brother-field-version"),
            t!(lang, "brother-hint-version"),
            // The picker, then the version's icon.
            row![version_input(lang, save, profile), version_icon(cart, save.profile_version(profile), 2.0)]
                .spacing(12)
                .align_y(Alignment::Center)
                .into(),
        ));
    }
    // The Noise form: a Brother's hint says Rogue isn't normal for one,
    // and a Rogue Brother gets the warning sign; Mega Man's says he only
    // has none early in the story, and with none he gets the sign.
    let rogue = rogue_brother(save, profile);
    let mut noise_label_row = row![text(t!(lang, "brother-field-noise")).size(TEXT_BODY)]
        .spacing(4)
        .align_y(Alignment::Center);
    if rogue {
        noise_label_row = noise_label_row.push(rogue_warning(lang));
    }
    if no_noise_player(save, profile) {
        noise_label_row = noise_label_row.push(no_noise_warning(lang));
    }
    if profile == 0 && rogue_player_with_brothers(save) {
        noise_label_row = noise_label_row.push(rogue_player_warning(lang));
    }
    let mut noise_label_col = column![noise_label_row].spacing(2);
    if profile != 0 {
        noise_label_col = noise_label_col.push(caption(t!(lang, "brother-hint-noise-rogue")));
    } else {
        noise_label_col = noise_label_col.push(caption(t!(lang, "brother-hint-noise-none")));
    }
    let noise_row: Element<'a, Action> = row![
        noise_label_col.width(Length::Fixed(LABEL_WIDTH)),
        // The picker, then the form's face and page 2 symbol.
        row![
            archive_override_tip(lang, save, cart, profile, noise_input(lang, save, profile, Length::Fixed(TEXT_FIELD_WIDTH))),
            row![
                art(cart, Art::Portrait, save.profile_noise(profile), portrait_times()),
                art(cart, Art::Symbol, save.profile_noise(profile), 2.0),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into();
    // Name, Message, then the Noise form (an Opponent Noise has no
    // message, and its page ends with its Noise).
    let mut fields = fields.push(field_row(
        t!(lang, "brother-field-name"),
        chars(ProfileText::Name),
        text_input(save, profile, ProfileText::Name),
    ));
    if !opponent {
        fields = fields.push(field_row(
            t!(lang, "brother-field-message"),
            t!(lang, "brother-hint-message"),
            message_input(save, profile),
        ));
    }
    let fields = fields.push(noise_row);
    if opponent {
        return pane(fields.into());
    }
    let fields = fields.extend([
        field_row(t!(lang, "brother-field-team"), chars(ProfileText::Team), team_input(lang, save, profile)),
        field_row(t!(lang, "brother-field-team-logo"), t!(lang, "brother-hint-team-logo"), team_logo_input(lang, save, cart, edit, profile)),
        field_row(
            t!(lang, "brother-field-purpose"),
            chars(ProfileText::Purpose),
            text_input(save, profile, ProfileText::Purpose),
        ),
        // Mega Man's: first the Link Power the game computes, with the
        // Link Power screen's pen beside it, then the stored one, which
        // is never shown in game (recomputed when the Ability Wave opens).
        if profile == 0 {
            column![
                field_row(
                    t!(lang, "brother-field-link-power-calculated"),
                    t!(lang, "brother-hint-link-power-calculated"),
                    row![
                        text(save.computed_link_power().to_string()).size(TEXT_BODY + 8.0),
                        crate::link_power::open_button(lang, TEXT_BODY, style::CONTROL_PADDING),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .into(),
                ),
                field_row(
                    t!(lang, "brother-field-link-power-shown"),
                    t!(lang, "brother-hint-link-power-stored", max = ProfileNumber::LinkPowerShown.max() as i64),
                    number_input(save, edit, profile, ProfileNumber::LinkPowerShown),
                ),
            ]
            .spacing(12)
            .into()
        } else {
            field_row(
                t!(lang, "brother-field-link-power-shown"),
                t!(lang, "brother-hint-link-power-shown", max = ProfileNumber::LinkPowerShown.max() as i64),
                number_input(save, edit, profile, ProfileNumber::LinkPowerShown)
            )
        },
        field_row(
            t!(lang, "brother-field-link-power-given"),
            t!(lang, "brother-hint-link-power-given", max = ProfileNumber::LinkPowerGiven.max() as i64),
            number_input(save, edit, profile, ProfileNumber::LinkPowerGiven)
        ),
        field_row(
            t!(lang, "brother-field-ds-wireless"),
            max(ProfileNumber::DsWirelessBattles),
            pair(ProfileNumber::DsWirelessBattles, ProfileNumber::DsWirelessWins)
        ),
        field_row(
            t!(lang, "brother-field-online"),
            max(ProfileNumber::OnlineBattles),
            pair(ProfileNumber::OnlineBattles, ProfileNumber::OnlineWins)
        ),
        field_row(
            t!(lang, "brother-field-online-null"),
            t!(lang, "brother-hint-max", max = Save::profile_number_max(profile, ProfileNumber::OnlineNullMatches) as i64),
            number_input(save, edit, profile, ProfileNumber::OnlineNullMatches)
        ),
    ]);

    // The flavor text: the three the profile page shows, then the five
    // the game keeps but doesn't show.
    let flavor_field =
        |label: String, field: ProfileText, hint: String| field_row(label, hint, text_input(save, profile, field));
    let hidden = |field: ProfileText| format!("{}; {}", chars(field), t!(lang, "brother-hint-not-shown"));
    let flavor = column![
        text(t!(lang, "brother-flavor")).size(TEXT_BODY),
        flavor_field(t!(lang, "brother-field-fav-card"), ProfileText::FavCard, chars(ProfileText::FavCard)),
        flavor_field(t!(lang, "brother-field-fav-boss"), ProfileText::FavBoss, chars(ProfileText::FavBoss)),
        flavor_field(
            t!(lang, "brother-field-weakness"),
            ProfileText::Weakness,
            format!("{}; {}", chars(ProfileText::Weakness), t!(lang, "brother-hint-weakness"))
        ),
        flavor_field(t!(lang, "brother-field-hometown"), ProfileText::Hometown, hidden(ProfileText::Hometown)),
        flavor_field(t!(lang, "brother-field-fav-sport"), ProfileText::FavSport, hidden(ProfileText::FavSport)),
        flavor_field(t!(lang, "brother-field-one-liner"), ProfileText::OneLiner, hidden(ProfileText::OneLiner)),
        flavor_field(
            t!(lang, "brother-field-disliked-food"),
            ProfileText::DislikedFood,
            hidden(ProfileText::DislikedFood)
        ),
        flavor_field(t!(lang, "brother-field-fav-game"), ProfileText::FavGame, hidden(ProfileText::FavGame)),
    ]
    .spacing(12);

    pane(column![fields, flavor].spacing(24).into())
}

/// The tab as text: Mega Man's line, then a line per Brother slot.
pub fn as_text(loaded: &OpenSave) -> Option<String> {
    let save = save_of(loaded)?;
    let mut out = format!(
        "{}\t{}\t{} LP\n",
        save.profile_text(0, ProfileText::Name),
        save.profile_text(0, ProfileText::Team),
        save.link_power()
    );
    for slot in 1..=6 {
        if save.brother_kind(slot) == REAL_BROTHER {
            out.push_str(&format!(
                "{slot}\t{}\t{}\t+{} LP\n",
                save.profile_text(slot, ProfileText::Name),
                save.profile_text(slot, ProfileText::Team),
                link_power_given(save, slot)
            ));
        } else {
            out.push_str(&format!("{slot}\t—\n"));
        }
    }
    Some(out)
}
