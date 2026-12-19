//! The game screens' pictures: the Results screen's cards, the title
//! screen's marks, the folder screen's card panel, the team logos, the
//! versions' mugshots and banners, the server cards and the Noise art.

use super::*;

/// The Results screen's Zenny picture: `btl_result.bin` entry 6, a
/// sprite file (four u32 offsets: tiles, palettes, frames, cells; the
/// same in all 4 versions). Frame 0 is the Zenny coins: 64 tiles laid out
/// as a Standard card picture, palette 0; colour 0 is see-through.
pub(super) fn zenny_picture(archive: &[u8]) -> Option<Picture> {
    results_picture(archive, RESULTS_ZENNY)
}

/// The Results screen's pictures in `btl_result.bin` entry 6, by its
/// animations (0-4: Zenny, HP+, HP MAX, NO DATA, BLANK OPP, as `mess_battle`
/// block 0 messages 48-52 name them): (first tile, palette). Each is 64
/// tiles laid out as a Standard card picture (RE notes `docs/card_art.md`).
const RESULTS_ZENNY: (usize, usize) = (0, 0);
/// "NO DATA": what Card Finder shows after a battle that drops no card.
pub(super) const RESULTS_NO_DATA: (usize, usize) = (192, 3);

/// One of the Results screen's pictures ([`RESULTS_ZENNY`]...): `first`
/// tile on, in palette `palette`; colour 0 see-through.
pub(super) fn results_picture(archive: &[u8], (first, palette): (usize, usize)) -> Option<Picture> {
    sprite_card(&archive_entry(archive, 6)?, first, palette)
}

/// The Results screen's ABILITY card, what it shows for an ability
/// reward: `btl_result_local.bin` entry 1 (in `com/` on every cart, the
/// same in all 4 versions), a sprite file of one frame, 64 tiles laid out
/// as a Standard card picture, palette 0.
pub(super) fn ability_picture(archive: &[u8]) -> Option<Picture> {
    sprite_card(&archive_entry(archive, 1)?, 0, 0)
}

/// A title screen mark (ov012 RJ US `0x0212e3e0` on sets each one's
/// animation): the stars are the language's `title_local.bin` entry 3,
/// animations S COMP 0, M COMP 1, G COMP 2, SS 3, AJ 4, Σ 5, Rogue 7
/// (gold palette 0 on the top row, silver 1 on the bottom, from the
/// animations); the version emblem is `title.bin` entry 17, animation 0.
pub(super) fn title_mark(cart: &nds::Cart, offsets: &Offsets, star: MainMenuStar) -> Option<Picture> {
    let (data, animation) = match star {
        MainMenuStar::Emblem => (archive_entry(cart.file("/datbin/com/title.bin"), 17)?, 0),
        star => {
            let local = offsets.marks.0.replace("subscreen_local", "title_local");
            let animation = match star {
                MainMenuStar::StandardComplete => 0,
                MainMenuStar::MegaComplete => 1,
                MainMenuStar::GigaComplete => 2,
                MainMenuStar::Sirius => 3,
                MainMenuStar::AceJoker => 4,
                MainMenuStar::Sigma => 5,
                _ => 7,
            };
            (archive_entry(cart.file(&local), 3)?, animation)
        }
    };
    let (cell, palette) = first_cell(&data, animation)?;
    menu_sprite_placed(&data, 0, cell, palette).map(|(img, _)| img)
}

/// The folder screen's card panel (the language's `subscreen_local.bin`
/// entry 0, cell 0, frame 0; ov112 resource slot 0x1e), whose palette is
/// the card's frame style: 6 for a Black Ace Brother's card, 9 for a Red
/// Joker one's (RJ US `func_ov137_021759e8`). Its picture window is the
/// 77x59 rectangle from (-49, -28) of the cell's origin; a Brother's
/// face is drawn over it.
pub(super) const CARD_PANEL_ENTRY: usize = 0;
/// The folder screen's EQUIPD label (frame 0 on, 1 off) and the folder
/// list's "E", in the language's `subscreen_local.bin`.
pub(super) const EQUIPPED_LABEL_ENTRY: usize = 4;
pub(super) const EQUIPPED_FOLDER_ENTRY: usize = 2;
pub(super) const CARD_PANEL_PALETTES: [usize; 2] = [6, 9];
const CARD_PANEL_WINDOW: (i32, i32) = (-49, -28);
pub(super) const CARD_PANEL_WINDOW_SIZE: (u32, u32) = (77, 59);
/// Where a Standard card's 72x54 picture sits in the window.
pub(super) const CARD_PANEL_PICTURE: (i32, i32) = (2, 2);
/// The panel's cell with the top left tab, which cell 0 leaves out, and
/// its frame with no label: the window's corner with only the line that
/// runs up from cell 0's (the others hold the class labels and their
/// patterns).
const CARD_PANEL_TAB_CELL: usize = 1;
const CARD_PANEL_PLAIN_TAB: usize = 1;

/// The window of the card panel in palette `palette`, cut to a Standard
/// card's picture (at [`CARD_PANEL_PICTURE`] in it).
pub(super) fn card_panel_background(data: &[u8], palette: usize) -> Option<image::RgbaImage> {
    let window = card_panel_window(data, palette)?;
    let (w, h) = CARD_PICTURE_SIZE;
    let (x, y) = CARD_PANEL_PICTURE;
    Some(image::imageops::crop_imm(&window, x as u32, y as u32, w, h).to_image())
}

/// The card panel's whole picture window in palette `palette`.
pub(super) fn card_panel_window(data: &[u8], palette: usize) -> Option<image::RgbaImage> {
    let (w, h) = CARD_PANEL_WINDOW_SIZE;
    let (x, y) = CARD_PANEL_WINDOW;
    let mut picture = image::RgbaImage::new(w, h);
    // Cell 0 leaves out the panel's top left 64x32, the tab, which the
    // tab's cell draws in a frame per tab; its bottom rows are the
    // window's top left corner, plain in the frame with no label.
    for (cell, frame) in [(CARD_PANEL_TAB_CELL, CARD_PANEL_PLAIN_TAB), (0, 0)] {
        let (part, (ox, oy)) = menu_sprite_placed(data, frame, cell, palette)?;
        image::imageops::overlay(&mut picture, &part, (-ox - x) as i64, (-oy - y) as i64);
    }
    Some(picture)
}

/// How many team logo numbers the game knows (`func_0202c0e0` reads any
/// other number as 0).
pub const NUM_TEAM_LOGOS: usize = 11;
/// The team logos' file IDs: the menu sprite archive's (`subscreen.bin`).
pub(super) const TEAM_LOGO_ARCHIVE: u32 = 0x5003;
/// The block of `mess_static.bin` with each team's Purpose text, by the
/// team's number (the same as its logo's; both languages).
pub(super) const TEAM_PURPOSES_BLOCK: usize = 1;
/// The block of `mess_static.bin` with the characters' names, by
/// character ID (3 Luna; both languages).
pub(super) const CHARACTER_NAMES_BLOCK: usize = 3;
/// The box every team logo is drawn in, so a hand-drawn one (40x48) and
/// the teams' (up to 52x56) sit where the game puts them: the sprite's
/// origin goes at [`TEAM_LOGO_ORIGIN`].
pub const TEAM_LOGO_CANVAS: (u32, u32) = (56, 56);
/// Black Ace's and Red Joker's mugshots in the field sprite archive,
/// counted from the Noise-less portrait ([`Offsets::portraits`]).
pub(super) const VERSION_MUGSHOT_BLACK_ACE: usize = 62;
pub(super) const VERSION_MUGSHOT_RED_JOKER: usize = 63;
/// The Custom Screen's METEOR SERVER ACCESS banners (shown when Finalize
/// can be used): `btl_custom_local.bin` entries 4 (Black Ace) and 5 (Red
/// Joker), 128x64, the same in all four carts.
pub(super) const VERSION_BANNERS: (&str, [usize; 2]) = ("/datbin/com/btl_custom_local.bin", [4, 5]);
pub const TEAM_LOGO_ORIGIN: (i32, i32) = (28, 29);
/// Where a hand-drawn logo's top left corner falls from the origin (its
/// frame, logo 0's sprite, is drawn from (-20, -24)).
pub const HAND_DRAWN_LOGO_AT: (i32, i32) = (-20, -24);

/// A sprite placed on the [`TEAM_LOGO_CANVAS`] with its origin at
/// [`TEAM_LOGO_ORIGIN`]; whatever falls outside is cut.
pub(super) fn team_logo_canvas(sprite: &Picture, origin: (i32, i32)) -> Picture {
    let (w, h) = TEAM_LOGO_CANVAS;
    let mut canvas = Picture::new(w, h);
    let (dx, dy) = (TEAM_LOGO_ORIGIN.0 - origin.0, TEAM_LOGO_ORIGIN.1 - origin.1);
    for (x, y, p) in sprite.enumerate_pixels() {
        let (cx, cy) = (x as i32 + dx, y as i32 + dy);
        if p.0[3] != 0 && (0..w as i32).contains(&cx) && (0..h as i32).contains(&cy) {
            canvas.put_pixel(cx as u32, cy as u32, *p);
        }
    }
    canvas
}

/// A hand-drawn team logo (40x48, from the save) on the
/// [`TEAM_LOGO_CANVAS`], where the game draws it.
pub fn hand_drawn_logo_canvas(logo: &Picture) -> Picture {
    team_logo_canvas(logo, (-HAND_DRAWN_LOGO_AT.0, -HAND_DRAWN_LOGO_AT.1))
}

/// The Custom Screen's server cards (a Brother slot that holds a BCD
/// Access Port server): `btl_custom_local.bin` entries 6 (Satellite
/// Server) and 7 (Meteor Server), menu sprites of 72x64 whose drawn part
/// is the top 72x54, a Standard card's picture, in their own palettes
/// (RE notes `docs/card_art.md`, "Brother and server cards"; the same in
/// all four versions).
pub(super) const BATTLE_SERVER_CARDS: (&str, [usize; 2]) = ("/datbin/com/btl_custom_local.bin", [6, 7]);

/// A battle server card, cut to the part that is drawn.
pub(super) fn battle_server_card(archive: &[u8], entry: usize) -> Option<Picture> {
    let card = menu_sprite(&archive_entry(archive, entry)?, 0, 0)?;
    let (w, h) = CARD_PICTURE_SIZE;
    (card.width() >= w && card.height() >= h).then(|| image::imageops::crop_imm(&card, 0, 0, w, h).to_image())
}

/// A Noise form's pictures.
pub struct NoiseArt {
    /// The face on the Brother screen and profile page 1, 40x48.
    pub portrait: Picture,
    /// The Noise card beside a Brother's face on the Brother screen, 40x48.
    pub card: Picture,
    /// The symbol in profile page 2's hexagon, 48x40.
    pub symbol: Picture,
}
