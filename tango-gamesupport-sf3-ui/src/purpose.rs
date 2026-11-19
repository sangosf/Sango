//! The Purpose Card tab: the profiles' Purposes in the order the game
//! keeps them (save +0x721f), each marked with its owner ("Player",
//! "Brother 3"). A mark is red when its Purpose doesn't count: a Brother
//! not on Mega Man's team keeps its place but gives nothing. The editor
//! is the Noise Cards editor's two panes: the card's places on the left,
//! dragged to reorder the owners, and the ten Purposes on the right.
//! Under the places, the bonuses they add up to, as the game's Purpose
//! Card screen lists them. A profile missing from the order (the game
//! leaves it off the card, its Purpose not counting) is listed after the
//! places, washed out, with a button that puts it back last.
//!
//! The Purposes' names, what each adds (`gPurposeTable`) and the bonuses'
//! names all come off the cart (US or JP); the locale's strings stand in
//! only when the cart's assets aren't loaded. Each Purpose shows a Battle
//! Card's art ([`PURPOSE_ART`]), read from the ROMs like the Noise Cards'.

use std::sync::Arc;

use iced::widget::{button, column, container, mouse_area, row, scrollable, stack, text, tooltip, Space};
use iced::{Alignment, Element, Fill, Length};
use tango_gamesupport_common_ui::editor::loaded::OpenSave;
use tango_gamesupport_common_ui::editor::view::{
    baseline_row, caption_on_baseline, clear_all_button, drag_handle, drag_scrolling, edit_row_wrap, editor_pane, editor_panes, folder, limit_caption, placeholder,
    remove_button_right, reorder_list, tooltip_style, Action, DragEvent, State,
};
use lucide_icons::Icon;
use tango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use tango_gamesupport_common_ui::t;
use tango_gamesupport_common_ui::widgets::{self, muted_text_style};
use tango_gamesupport_sf3_dataview::edit::{SetProfilePurpose, SetProfilePurposes, SetPurposeOrder};
use tango_gamesupport_sf3_dataview::rom::{self, PURPOSE_LABEL_ACCESS, PURPOSE_LABEL_TURN};
use tango_gamesupport_sf3_dataview::save::{Save, Version, NO_PURPOSE, NUM_PROFILES, NUM_PURPOSES};
use unic_langid::LanguageIdentifier;

use crate::abilities::{cart_of, save_of};
use crate::noise_cards::{art_icon, art_image, Art, Unchanged};
use Art::{Sf2, Sf3};

/// Rows keep the Noise Cards tab's row height: 28 px inside their 3 px
/// of padding top and bottom (rows with a picture add the padding to it, so
/// the picture isn't squeezed).
const ROW_HEIGHT: f32 = 28.0;

/// The least the "Compact images" pictures shrink to: half their size.
const MIN_SCALE: f32 = 0.5;

/// A place's (and a library row's) height and vertical padding with its
/// picture at `scale` of its list size: 34 and 3 at full size, down to a
/// bonus's row height (28) at half, the padding what a place's remove
/// button leaves.
fn place_metrics(scale: f32) -> (f32, f32) {
    let t = ((scale - MIN_SCALE) / (1.0 - MIN_SCALE)).clamp(0.0, 1.0);
    let least_pad = ((ROW_HEIGHT - (TEXT_BODY * 1.3 + 6.0)) / 2.0).max(0.0);
    (ROW_HEIGHT + 6.0 * t, least_pad + (3.0 - least_pad) * t)
}

/// "Compact images": the pictures' scale (1 down to [`MIN_SCALE`]) that
/// lets the editor's 7 places and its bonuses' `bonus_rows` rows all show
/// in `height`, the pictures and rows shrinking only as far as needed.
fn compact_scale(height: f32, bonus_rows: usize) -> f32 {
    let gap = widgets::row_gap();
    let n = bonus_rows.max(1) as f32;
    // The places' header holds Clear all (a control-padded button).
    let places_header = 2.0 * style::HEADER_PADDING[0] + TEXT_BODY * 1.3 + 2.0 * style::CONTROL_PADDING[0];
    let bonuses_header = 2.0 * style::HEADER_PADDING[0] + TEXT_BODY * 1.3;
    // 2 px spare: rounding to whole screen pixels left the scrollbar
    // showing a pixel short.
    let bonuses = bonuses_header + n * ROW_HEIGHT + (n - 1.0) * gap + 2.0;
    let per_row = (height - style::PANE_GAP - bonuses - places_header - (NUM_PROFILES as f32 - 1.0) * gap)
        / NUM_PROFILES as f32;
    // Row height is linear in the scale (place_metrics).
    (MIN_SCALE + (per_row - ROW_HEIGHT) / 6.0 * (1.0 - MIN_SCALE)).clamp(MIN_SCALE, 1.0)
}
/// "Brother 6" as a caption (about 47 px, kept on one line), so the gap
/// after it to the Purpose matches the pane's edge to the caption.
const OWNER_WIDTH: f32 = 50.0;

/// The Battle Card whose art stands for each Purpose (the user's picks).
/// Ultimate Elec Master's GNull Stage is SF2's, shown only with an SF2
/// ROM in the ROM folder.
const PURPOSE_ART: [Art; NUM_PURPOSES as usize] = [
    Sf3(0x066), // Ultimate Battle Master: Mad Vulcan 1
    Sf3(0x033), // Ultimate Fire Master: Mech Flame 1
    Sf3(0x091), // Ultimate Aqua Master: Ice Stage
    Sf2(0x07b), // Ultimate Elec Master: GNullStage (SF2)
    Sf3(0x090), // Ultimate Wood Master: Grass Stage
    Sf3(0x087), // Ultimate Sword Master: Super Barrier
    Sf3(0x009), // Ultimate Break Master: Drill Arm 1
    Sf3(0x088), // Ultimate Guard Master: Aura
    Sf3(0x092), // Ultimate Paralyze Master: Paralyze Stage
    Sf3(0x001), // Ultimate Finalize: Cannon
];

/// The Purpose's art as a list icon, in the Folder rows' icon cell (bare
/// without art).
pub(crate) fn art_cell<'a>(loaded: &OpenSave, purpose: u8) -> Element<'a, Action> {
    folder::icon_cell(
        loaded,
        PURPOSE_ART.get(purpose as usize).and_then(|&art| art_icon(loaded, art)),
    )
}

/// [`art_cell`], or under a `scale` of 1 the same picture that much
/// smaller (smoothed), in a cell as wide (the "Compact images" tick).
fn art_cell_sized<'a>(loaded: &OpenSave, purpose: u8, scale: f32) -> Element<'a, Action> {
    if scale >= 1.0 {
        return art_cell(loaded, purpose);
    }
    let (w, h) = folder::chip_icon_box(loaded);
    let (w, h) = (w * scale, h * scale);
    let picture: Element<'a, Action> = match PURPOSE_ART.get(purpose as usize).and_then(|&art| art_icon(loaded, art)) {
        Some(handle) => iced::widget::image(handle)
            .width(Length::Fixed(w))
            .height(Length::Fixed(h))
            .filter_method(iced::widget::image::FilterMethod::Linear)
            .into(),
        None => Space::new().into(),
    };
    container(picture).width(Length::Fixed(w)).center_x(Length::Fixed(w)).into()
}

/// The Purpose's art for the hover popover.
pub(crate) fn purpose_art_image(loaded: &OpenSave, purpose: u8) -> Option<(u32, u32, iced::widget::image::Handle)> {
    art_image(loaded, *PURPOSE_ART.get(purpose as usize)?)
}

pub(crate) fn purpose_name(lang: &LanguageIdentifier, cart: Option<&rom::Assets>, purpose: u8) -> String {
    if let Some(name) = cart
        .and_then(|c| c.purpose(purpose as usize))
        .map(|p| p.name.clone())
        .filter(|n| !n.is_empty())
    {
        return name;
    }
    match purpose {
        0 => t!(lang, "purpose-0"),
        1 => t!(lang, "purpose-1"),
        2 => t!(lang, "purpose-2"),
        3 => t!(lang, "purpose-3"),
        4 => t!(lang, "purpose-4"),
        5 => t!(lang, "purpose-5"),
        6 => t!(lang, "purpose-6"),
        7 => t!(lang, "purpose-7"),
        8 => t!(lang, "purpose-8"),
        9 => t!(lang, "purpose-9"),
        _ => t!(lang, "purpose-none"),
    }
}

/// What a Purpose adds when Finalizing: its abilities' names off the
/// cart, or the locale's summary (RE notes `docs/noise_and_abilities.md`).
pub(crate) fn purpose_effect(lang: &LanguageIdentifier, cart: Option<&rom::Assets>, purpose: u8) -> Option<String> {
    if let Some(cart) = cart {
        let names: Vec<String> = cart
            .purpose(purpose as usize)?
            .abilities
            .iter()
            .filter_map(|&id| cart.ability(id).map(|a| a.name.clone()))
            .filter(|n| !n.is_empty())
            .collect();
        if !names.is_empty() {
            return Some(names.join(", "));
        }
    }
    Some(match purpose {
        0 => t!(lang, "purpose-effect-0"),
        1 => t!(lang, "purpose-effect-1"),
        2 => t!(lang, "purpose-effect-2"),
        3 => t!(lang, "purpose-effect-3"),
        4 => t!(lang, "purpose-effect-4"),
        5 => t!(lang, "purpose-effect-5"),
        6 => t!(lang, "purpose-effect-6"),
        7 => t!(lang, "purpose-effect-7"),
        8 => t!(lang, "purpose-effect-8"),
        9 => t!(lang, "purpose-effect-9"),
        _ => return None,
    })
}

pub(crate) fn owner_label(lang: &LanguageIdentifier, profile: usize) -> String {
    if profile == 0 {
        t!(lang, "brother-player")
    } else {
        t!(lang, "brother-slot", slot = profile as i64)
    }
}

/// The owner's mark: a caption like the Brother tab's "Brother N", red
/// when its Purpose doesn't count.
fn owner_mark<'a>(lang: &LanguageIdentifier, profile: usize, counts: bool) -> Element<'a, Action> {
    let label = text(owner_label(lang, profile))
        .size(TEXT_CAPTION)
        .wrapping(text::Wrapping::None)
        .width(Length::Fixed(OWNER_WIDTH));
    if counts {
        label.style(muted_text_style).into()
    } else {
        label
            .style(|theme: &iced::Theme| text::Style {
                color: Some(theme.palette().danger),
            })
            .into()
    }
}

/// One place on the card: its owner's mark, the Purpose's art (at
/// `scale`), then its name with its effect right after it.
fn cells<'a>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    cart: Option<&rom::Assets>,
    save: &Save,
    profile: usize,
    scale: f32,
) -> iced::widget::Row<'a, Action> {
    let purpose = save.profile_purpose(profile);
    let name = text(purpose_name(lang, cart, purpose)).size(TEXT_BODY);
    let name: Element<'a, Action> = if purpose >= NO_PURPOSE {
        name.style(muted_text_style).into()
    } else {
        name.into()
    };
    row![owner_mark(lang, profile, save.on_players_team(profile))]
        .push(art_cell_sized(loaded, purpose, scale))
        .push(name_with_effect(lang, cart, purpose, name))
}

/// A Purpose's `name`, then its effect as a caption right after it.
fn name_with_effect<'a>(
    lang: &LanguageIdentifier,
    cart: Option<&rom::Assets>,
    purpose: u8,
    name: Element<'a, Action>,
) -> Element<'a, Action> {
    let mut parts = vec![name];
    if let Some(effect) = purpose_effect(lang, cart, purpose) {
        parts.push(caption_on_baseline(text(effect).size(TEXT_CAPTION).style(muted_text_style)));
    }
    baseline_row(parts).width(Fill).into()
}

/// The Purpose's effect on hover, and why it doesn't count if it doesn't.
fn with_description<'a>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    cart: Option<&rom::Assets>,
    save: &Save,
    profile: usize,
    inner: Element<'a, Action>,
) -> Element<'a, Action> {
    let issue = (!save.on_players_team(profile)).then(|| t!(lang, "purpose-off-team"));
    let purpose = save.profile_purpose(profile);
    folder::detail_popover_with_issue(
        inner,
        purpose_art_image(loaded, purpose),
        purpose_effect(lang, cart, purpose),
        None,
        issue,
    )
}

/// The profiles the card's order leaves out, in profile order.
fn missing(order: &[usize]) -> Vec<usize> {
    (0..NUM_PROFILES).filter(|p| !order.contains(p)).collect()
}

/// `content` washed out the way a Purpose row nothing can take is. A
/// switched-off Purpose Card or Noise Card list washes its rows the same way.
pub(crate) fn washed_out<'a>(content: Element<'a, Action>) -> Element<'a, Action> {
    stack![
        content,
        container(Space::new())
            .width(Fill)
            .height(Fill)
            .style(|theme: &iced::Theme| container::Style {
                background: Some(iced::Background::Color(iced::Color {
                    a: 0.6,
                    ..widgets::plate_color(theme)
                })),
                ..Default::default()
            }),
    ]
    .into()
}

/// Whether a place's profile is one whose Purpose is in play: Mega
/// Man's, or a slot that holds a Brother. Any other slot type (empty,
/// Opponent Noise, a BCD Access Port) keeps its place and Purpose in the
/// save, dimmed.
fn counts(save: &Save, profile: usize) -> bool {
    profile == 0 || save.brother_kind(profile) == crate::brothers::REAL_BROTHER
}

/// A profile missing from the card's order: its place's cells, then
/// `trailing`, in a list row washed out from edge to edge; hovered, its
/// Purpose and why it doesn't count.
fn missing_row<'a>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    cart: Option<&rom::Assets>,
    save: &Save,
    profile: usize,
    row_idx: usize,
    leading: Option<Element<'a, Action>>,
    trailing: Option<Element<'a, Action>>,
    scale: f32,
) -> Element<'a, Action> {
    let (height, pad) = place_metrics(scale);
    let mut inner = cells(lang, loaded, cart, save, profile, scale)
        .spacing(8)
        .height(Length::Fixed(height))
        .align_y(Alignment::Center)
        .padding([pad, 12.0]);
    if let Some(t) = trailing {
        inner = inner.push(t);
    }
    let purpose = save.profile_purpose(profile);
    let row = washed_out(edit_row_wrap(inner.into(), None, row_idx, leading));
    folder::detail_popover_with_issue(
        row,
        purpose_art_image(loaded, purpose),
        purpose_effect(lang, cart, purpose),
        None,
        Some(t!(lang, "purpose-not-on-card")),
    )
}

/// How many places have a Purpose, of how many there are.
fn count_caption<'a>(lang: &LanguageIdentifier, save: &Save, order: &[usize]) -> Element<'a, Action> {
    let set = order.iter().filter(|&&p| save.profile_purpose(p) < NO_PURPOSE).count();
    limit_caption(
        t!(
            lang,
            "purpose-edit-count",
            count = set as i64,
            limit = order.len() as i64
        ),
        false,
    )
    .into()
}

fn header<'a>(lang: &LanguageIdentifier, save: &Save, order: &[usize]) -> Element<'a, Action> {
    container(
        baseline_row([
            text(t!(lang, "purpose-edit-purposes")).size(TEXT_BODY).into(),
            caption_on_baseline(count_caption(lang, save, order)),
        ]),
    )
    .width(Fill)
    .padding(style::HEADER_PADDING)
    .into()
}

/// The editor's head: [`header`]'s title and count, then a gray tip on
/// right-clicking a Purpose (the spare width, wrapping first) and Clear
/// All, which takes every profile's Purpose off.
fn edit_header<'a>(lang: &LanguageIdentifier, save: &Save, order: &[usize]) -> Element<'a, Action> {
    let clear_all = clear_all_button(
        lang,
        Action::Game(Arc::new(SetProfilePurposes((0..NUM_PROFILES).map(|p| (p, NO_PURPOSE)).collect()))),
    );
    // The tip takes the spare width, its text wrapping there; under
    // TIP_MIN_WIDTH of it, it moves to a line of its own.
    const TIP_MIN_WIDTH: f32 = 140.0;
    container(
        tango_gamesupport_common_ui::editor::view::wrap_bar()
            .push(baseline_row([
                text(t!(lang, "purpose-edit-purposes")).size(TEXT_BODY).into(),
                caption_on_baseline(count_caption(lang, save, order)),
            ]))
            .push_stretch(
                text(t!(lang, "purpose-edit-fill-tip"))
                    .size(TEXT_CAPTION)
                    .style(muted_text_style)
                    .width(Fill)
                    .align_x(iced::alignment::Horizontal::Right),
                TIP_MIN_WIDTH,
            )
            .push_end(clear_all),
    )
    .width(Fill)
    .padding(style::HEADER_PADDING)
    .into()
}

/// The read-only tab: the card's places in order, one row each.
/// One of the abilities that are left one per group.
fn ability_name(lang: &LanguageIdentifier, cart: Option<&rom::Assets>, ability: u16) -> String {
    if let Some(name) = cart_ability_name(cart, ability) {
        return name;
    }
    match ability {
        0x3847 => t!(lang, "purpose-bonus-cannon-cs"),
        0x3848 => t!(lang, "purpose-bonus-mad-vulcan-cs"),
        0x3849 => t!(lang, "purpose-bonus-mech-flame-cs"),
        0x384a => t!(lang, "purpose-bonus-drill-arm-cs"),
        0x384b => t!(lang, "purpose-bonus-plasma-spread-cs"),
        0x384c => t!(lang, "purpose-bonus-super-barrier"),
        0x384d => t!(lang, "purpose-bonus-aura"),
        0x384e => t!(lang, "purpose-bonus-grass-panel"),
        0x384f => t!(lang, "purpose-bonus-ice-panel"),
        0x3850 => t!(lang, "purpose-bonus-gnull-panel"),
        0x3851 => t!(lang, "purpose-bonus-holy-panel"),
        _ => t!(lang, "purpose-bonus-paralyze-panel"),
    }
}

/// An ability's name off the cart.
fn cart_ability_name(cart: Option<&rom::Assets>, ability: u16) -> Option<String> {
    cart?.ability(ability).map(|a| a.name.clone()).filter(|n| !n.is_empty())
}

/// The first "cards 3+ Attack Stars" ability (Normal, then Fire, Aqua,
/// Elec, Wood, Sword, Break).
const STAR_ABILITIES: u16 = 0x3887;

fn star_kind(lang: &LanguageIdentifier, kind: usize) -> String {
    match kind {
        0 => t!(lang, "purpose-stars-normal"),
        1 => t!(lang, "purpose-stars-fire"),
        2 => t!(lang, "purpose-stars-aqua"),
        3 => t!(lang, "purpose-stars-elec"),
        4 => t!(lang, "purpose-stars-wood"),
        5 => t!(lang, "purpose-stars-sword"),
        _ => t!(lang, "purpose-stars-break"),
    }
}

/// The card's bonuses as the game's Purpose Card screen lists them: the
/// numbers added up, then the one Charge Shot, barrier and panel left.
///
/// With the cart's assets: the Purposes' abilities as its `gPurposeTable`
/// gives them, the numbers under the screen's own labels ("Turn +2"),
/// the Attack Stars under their abilities' names ("NrmlStar +3").
pub(crate) fn bonus_lines(lang: &LanguageIdentifier, cart: Option<&rom::Assets>, save: &Save) -> Vec<String> {
    let b = match cart {
        Some(cart) => save.purpose_bonuses_with(|p| cart.purpose(p as usize).map(|p| p.abilities.clone())),
        None => save.purpose_bonuses(),
    };
    let label = |index: usize| cart.and_then(|c| c.purpose_card_label(index));
    let mut lines = Vec::new();
    if b.finalize_turns > 0 {
        lines.push(match label(PURPOSE_LABEL_TURN) {
            Some(turn) => format!("{turn} +{}", b.finalize_turns),
            None => t!(
                lang,
                "purpose-bonus-finalize-turns",
                count = b.finalize_turns as i64
            ),
        });
    }
    if b.access_lv > 0 {
        lines.push(match label(PURPOSE_LABEL_ACCESS) {
            Some(access) => format!("{access} +{}", b.access_lv),
            None => t!(lang, "purpose-bonus-access-lv", count = b.access_lv as i64),
        });
    }
    for (kind, &stars) in b.attack_stars.iter().enumerate() {
        if stars > 0 {
            lines.push(match cart_ability_name(cart, STAR_ABILITIES + kind as u16) {
                Some(name) => format!("{name} +{stars}"),
                None => t!(
                    lang,
                    "purpose-bonus-attack-stars",
                    kind = star_kind(lang, kind),
                    count = stars as i64
                ),
            });
        }
    }
    for ability in [b.charge_shot, b.barrier, b.panel].into_iter().flatten() {
        lines.push(ability_name(lang, cart, ability));
    }
    lines
}

/// The bonuses' header: the title, then a gray note on the order the
/// Purposes apply in.
fn bonuses_header<'a>(lang: &LanguageIdentifier) -> Element<'a, Action> {
    container(
        baseline_row([
            text(t!(lang, "purpose-bonuses")).size(TEXT_BODY).into(),
            caption_on_baseline(
                text(t!(lang, "purpose-order-tip"))
                    .size(TEXT_CAPTION)
                    .style(muted_text_style)
                    .width(Fill),
            ),
        ])
        .width(Fill),
    )
    .width(Fill)
    .padding(style::HEADER_PADDING)
    .into()
}

/// The bonuses in one wrapping line under their header, as the
/// Overview's Purpose Card section lists them: the editor's bonuses pane
/// when it is too short for rows.
fn bonuses_inline<'a>(lang: &LanguageIdentifier, cart: Option<&rom::Assets>, save: &Save) -> Element<'a, Action> {
    let lines = bonus_lines(lang, cart, save);
    let line = if lines.is_empty() {
        text(t!(lang, "purpose-bonuses-none")).size(TEXT_CAPTION).style(muted_text_style)
    } else {
        text(lines.join(", ")).size(TEXT_CAPTION)
    };
    editor_pane(bonuses_header(lang), container(line).width(Fill).padding([0, 12]))
}

/// The bonuses, under their own header: as tall as they need, or with
/// `fill` the rest of the column's height.
fn bonuses_pane<'a>(
    lang: &LanguageIdentifier,
    cart: Option<&rom::Assets>,
    save: &Save,
    fill: bool,
) -> Element<'a, Action> {
    let header = bonuses_header(lang);
    let lines = bonus_lines(lang, cart, save);
    let mut list = column![].spacing(widgets::row_gap());
    if lines.is_empty() {
        list = list.push(
            container(
                text(t!(lang, "purpose-bonuses-none"))
                    .size(TEXT_BODY)
                    .style(muted_text_style),
            )
            .padding([3, 12]),
        );
    }
    for (i, line) in lines.into_iter().enumerate() {
        let inner = row![text(line).size(TEXT_BODY).width(Fill)]
            .height(Length::Fixed(ROW_HEIGHT))
            .align_y(Alignment::Center)
            .padding([3, 12]);
        list = list.push(edit_row_wrap(container(inner).into(), None, i, None));
    }
    if fill {
        return editor_pane(header, widgets::hover_gaps(list));
    }
    container(column![header, widgets::hover_gaps(list)])
        .width(Fill)
        .height(Length::Shrink)
        .style(widgets::pane)
        .into()
}

/// Screen pixels per art pixel for the mugshot (`banner` false) and the
/// METEOR SERVER ACCESS banner, by zoom (DPI scale times UI scale): both
/// 1 up to 100%; at 125% the mugshot 2, the banner 1; both 2 at 150%;
/// at 175% the mugshot 3, the banner 2; both 3 from 200%.
fn version_art_times(banner: bool) -> f32 {
    let zoom = widgets::pixel_scale();
    match zoom {
        z if z <= 1.0 + 1e-3 => 1.0,
        z if z <= 1.25 + 1e-3 => {
            if banner {
                1.0
            } else {
                2.0
            }
        }
        z if z < 1.75 - 1e-3 => 2.0,
        z if z <= 1.75 + 1e-3 => {
            if banner {
                2.0
            } else {
                3.0
            }
        }
        _ => 3.0,
    }
}

/// `picture` without its fully transparent rows and columns at the edges.
fn drawn(picture: &rom::Picture) -> rom::Picture {
    let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, p) in picture.enumerate_pixels() {
        if p.0[3] != 0 {
            (left, top, right, bottom) = (left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1));
        }
    }
    if left >= right {
        return picture.clone();
    }
    image::imageops::crop_imm(picture, left, top, right - left, bottom - top).to_image()
}

/// Black Ace's or Red Joker's mugshot from the cart, at
/// [`version_art_times`].
fn version_mugshot<'a>(cart: &rom::Assets, version: Version) -> Option<Element<'a, Action>> {
    version_art(cart, (version == Version::RedJoker) as u8, |c| c.version_mugshot(version).cloned())
}

/// Black Ace's or Red Joker's METEOR SERVER ACCESS banner from the
/// Custom Screen (128x64), at [`version_art_times`].
fn version_banner<'a>(cart: &rom::Assets, version: Version) -> Option<Element<'a, Action>> {
    version_art(cart, 2 + (version == Version::RedJoker) as u8, |c| c.version_banner(version).cloned())
}

/// A cart picture (`key` tells them apart; 2 and up are banners) at
/// [`version_art_times`], whole screen pixels per art pixel, cut to
/// the part that is drawn (the banners have empty space around them), so
/// spacing and alignment go by what shows.
fn version_art<'a>(cart: &rom::Assets, key: u8, picture: impl FnOnce(&rom::Assets) -> Option<rom::Picture>) -> Option<Element<'a, Action>> {
    static HANDLES: std::sync::LazyLock<
        std::sync::Mutex<std::collections::HashMap<(usize, u8), Option<(u32, u32, iced::widget::image::Handle)>>>,
    > = std::sync::LazyLock::new(Default::default);
    let (w, h, handle) = HANDLES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry((cart as *const rom::Assets as usize, key))
        .or_insert_with(|| {
            let picture = drawn(&picture(cart)?);
            let (w, h) = picture.dimensions();
            Some((w, h, iced::widget::image::Handle::from_rgba(w, h, picture.into_raw())))
        })
        .clone()?;
    let scale = version_art_times(key >= 2) / widgets::pixel_scale();
    Some(
        iced::widget::image(handle)
            .width(Length::Fixed(w as f32 * scale))
            .height(Length::Fixed(h as f32 * scale))
            .filter_method(iced::widget::image::FilterMethod::Nearest)
            .into(),
    )
}

pub fn render<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave) -> Element<'a, Action> {
    let Some(save) = save_of(loaded) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let cart = cart_of(loaded);
    // Side by side while each pane gets its least width, else the
    // Bonuses under the places (the in-battle setup review is narrow).
    iced::widget::responsive(move |size| {
        let order = save.purpose_order();
        let mut list = column![].spacing(widgets::row_gap());
        for (i, &profile) in order.iter().enumerate() {
            let inner = cells(lang, loaded, cart, save, profile, 1.0)
                .spacing(8)
                .height(Length::Fixed(ROW_HEIGHT + 6.0))
                .align_y(Alignment::Center)
                .padding([3, 12]);
            let row = edit_row_wrap(container(inner).into(), None, i, None);
            let row = if save.purposes_on() && counts(save, profile) { row } else { washed_out(row) };
            list = list.push(with_description(lang, loaded, cart, save, profile, row));
        }
        for (i, profile) in missing(&order).into_iter().enumerate() {
            list = list.push(missing_row(lang, loaded, cart, save, profile, order.len() + i, None, None, 1.0));
        }
        // Both panes say they're as tall as their rows: rows (their accent
        // stripe) ask to fill, and a row of panes that all fill has no
        // height to give them in the scrolling tab body.
        // Under the list, Mega Man's version's mugshot (Black Ace or Red
        // Joker, from the cart) at 1x or 2x, placed as the Abilities tab's
        // ABILITY card.
        // The version's METEOR SERVER ACCESS banner right of it.
        let mugshot = cart.and_then(|c| {
            let version = save.profile_version(0);
            let pictures: Vec<Element<'a, Action>> =
                [version_mugshot(c, version), version_banner(c, version)].into_iter().flatten().collect();
            (!pictures.is_empty()).then(|| {
                container(iced::widget::Row::with_children(pictures).spacing(12).align_y(Alignment::Center)).padding([10, 12])
            })
        });
        let places = container(column![header(lang, save, &order), widgets::hover_gaps(list)].push(mugshot))
            .width(Fill)
            .height(Length::Shrink)
            .style(widgets::pane);
        let bonuses = bonuses_pane(lang, cart, save, false);
        if size.width >= 2.0 * VIEW_PANE_MIN_WIDTH + style::PANE_GAP {
            row![places, bonuses]
                .spacing(style::PANE_GAP)
                .width(Fill)
                .align_y(Alignment::Start)
                .into()
        } else {
            column![places, bonuses].spacing(style::PANE_GAP).width(Fill).into()
        }
    })
    .height(Length::Shrink)
    .into()
}

/// The least width of a View pane side by side: a place's owner,
/// picture, name and effect, and the Bonuses' title with its note.
const VIEW_PANE_MIN_WIDTH: f32 = 420.0;

fn set_purpose(profile: usize, purpose: u8) -> Action {
    Action::Game(Arc::new(SetProfilePurpose(profile, purpose)))
}

/// `purpose` for every place in `open` (those without one).
fn fill_purpose(open: &[usize], purpose: u8) -> Action {
    Action::Game(Arc::new(SetProfilePurposes(open.iter().map(|&p| (p, purpose)).collect())))
}

/// The editor: the card's places (left), dragged to reorder their owners,
/// beside the ten Purposes (right). A place's Purpose can be removed; a
/// Purpose row goes to the first place without one, and is grayed out
/// when every place has one.
pub fn render_edit<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, state: &'a State) -> Element<'a, Action> {
    let (Some(_), Some(save)) = (state.editing.as_ref(), save_of(loaded)) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let cart = cart_of(loaded);
    let order = save.purpose_order();

    // The places without a Purpose, which a Purpose row or a place's
    // Purpose fills.
    let open: Vec<usize> = order
        .iter()
        .copied()
        .filter(|&p| save.profile_purpose(p) >= NO_PURPOSE)
        .collect();

    // ----- Left pane: the card's places, then the profiles it leaves out -----
    // Built for a picture scale ("Compact images").
    let open_library = open.clone();
    let left_for = move |scale: f32| -> Element<'a, Action> {
        let missing = missing(&order);
        let mut rows: Vec<Element<'a, Action>> = Vec::with_capacity(NUM_PROFILES);
        for place in 0..NUM_PROFILES {
            let row = match order.get(place) {
                Some(&profile) => {
                    let (height, pad) = place_metrics(scale);
                    let mut inner = cells(lang, loaded, cart, save, profile, scale)
                        .spacing(8)
                        .height(Length::Fixed(height))
                        .align_y(Alignment::Center)
                        .padding([pad, 12.0]);
                    let purpose = save.profile_purpose(profile);
                    if purpose < NO_PURPOSE {
                        // Right-clicked, the ✕ takes this Purpose from every
                        // place holding it.
                        let holders: Vec<usize> = order.iter().copied().filter(|&p| save.profile_purpose(p) == purpose).collect();
                        inner = inner.push(remove_button_right(
                            set_purpose(profile, NO_PURPOSE),
                            Some(Action::Game(Arc::new(SetProfilePurposes(
                                holders.into_iter().map(|p| (p, NO_PURPOSE)).collect(),
                            )))),
                        ));
                    }
                    let inner = with_description(lang, loaded, cart, save, profile, inner.into());
                    // A Purpose goes to the first place without one when
                    // clicked, to all of them when right-clicked; the press is
                    // its, so the row drags only by its grip.
                    let inner = match open.first() {
                        Some(&first) if purpose < NO_PURPOSE => mouse_area(inner)
                            .on_press(set_purpose(first, purpose))
                            .on_right_press(fill_purpose(&open, purpose))
                            .interaction(iced::mouse::Interaction::Pointer)
                            .into(),
                        _ => inner,
                    };
                    let row = edit_row_wrap(inner, None, place, Some(drag_handle()));
                    if save.purposes_on() && counts(save, profile) { row } else { washed_out(row) }
                }
                // The 7 places hold every profile once, so each place past
                // the order is a profile it leaves out.
                None => {
                    let profile = missing[place - order.len()];
                    let mut back = order.clone();
                    back.push(profile);
                    let put_back = tooltip(
                        button(Icon::Plus.widget().size(TEXT_BODY))
                            .on_press(Action::Game(Arc::new(SetPurposeOrder(back))))
                            .padding(style::CONTROL_PADDING)
                            .style(widgets::neutral),
                        container(text(t!(lang, "purpose-put-back")).size(TEXT_CAPTION))
                            .padding(6)
                            .style(tooltip_style),
                        tooltip::Position::Bottom,
                    );
                    missing_row(
                        lang,
                        loaded,
                        cart,
                        save,
                        profile,
                        place,
                        Some(Space::new().width(Length::Fixed(16.0)).into()),
                        Some(put_back.into()),
                        scale,
                    )
                }
            };
            rows.push(row);
        }
        // A drop moves an owner; a drop on an empty place moves it to the end.
        let moving = order.clone();
        let places = reorder_list(rows, move |ev| match ev {
            DragEvent::Dropped { index, target_index } if index < moving.len() => {
                let to = target_index.min(moving.len() - 1);
                let mut moved = moving.clone();
                let p = moved.remove(index);
                moved.insert(to, p);
                Action::Game(Arc::new(SetPurposeOrder(moved)))
            }
            _ => Action::Game(Arc::new(Unchanged)),
        });
        // Only as tall as the 7 places; the bonuses under it take the rest.
        let places_pane = container(column![
            edit_header(lang, save, &order),
            drag_scrolling(scrollable(places).style(widgets::chunky_scrollable).width(Fill))
        ])
        .width(Fill)
        .height(Length::Shrink)
        .style(widgets::pane);
        // Editing, the bonuses go under the places, keeping the two panes; the
        // gap between them drags, giving the bonuses more room and the places
        // less (they scroll), down to their header and one row.
        // Too short for 3 whole rows (or all, when fewer), the bonuses become
        // one wrapping line, as the Overview's Purpose Card section shows them.
        let rows = bonus_lines(lang, cart, save).len().clamp(1, 3) as f32;
        crate::split::split(
            places_pane.into(),
            bonuses_pane(lang, cart, save, true),
            bonuses_inline(lang, cart, save),
            TEXT_BODY * 1.3 + 2.0 * style::HEADER_PADDING[0] + rows * (ROW_HEIGHT + widgets::row_gap()),
            style::PANE_GAP,
            TEXT_BODY * 1.3 + 2.0 * style::HEADER_PADDING[0] + place_metrics(scale).0,
        )
    };

    // ----- Right pane: the Purposes -----
    let library_for = move |scale: f32| -> Element<'a, Action> {
        let mut library = column![].spacing(widgets::row_gap());
        for purpose in 0..NUM_PURPOSES {
            library = library.push(library_row(lang, loaded, cart, purpose, &open_library, scale));
        }
        widgets::hover_gaps(library)
    };
    // "Purposes", then the "Compact images" tick.
    let library_header_for = move || container(
        row![
            text(t!(lang, "purpose-edit-purposes")).size(TEXT_BODY),
            iced::widget::checkbox(state.purpose_compact_images)
                .label(t!(lang, "purpose-compact-images"))
                .on_toggle(Action::TogglePurposeCompactImages)
                .size(TEXT_BODY)
                .text_size(12)
                .style(widgets::chunky_checkbox),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding(style::HEADER_PADDING);
    // "Compact images": the pictures shrink, from the pane's height, as far
    // as the places and all the bonuses need to show at once, to half at
    // most (the owner's rule); the library's rows follow.
    if !state.purpose_compact_images {
        return editor_panes(left_for(1.0), editor_pane(library_header_for(), library_for(1.0)));
    }
    let bonus_rows = bonus_lines(lang, cart, save).len();
    let left = iced::widget::responsive(move |size| left_for(compact_scale(size.height, bonus_rows)));
    // The library pane is as tall as the left one: the same scale.
    let library = iced::widget::responsive(move |size| {
        let scale = compact_scale(size.height, bonus_rows);
        editor_pane(library_header_for(), library_for(scale))
    });
    editor_panes(left.into(), library.into())
}

/// One Purpose row: the whole row gives the Purpose to the first of
/// `open`, the places without one; right-clicked, to all of them. With no
/// such place it is washed out like the Noise Cards library's, its
/// tooltip saying why.
fn library_row<'a>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    cart: Option<&rom::Assets>,
    purpose: u8,
    open: &[usize],
    scale: f32,
) -> Element<'a, Action> {
    let inner = row![]
        .push(art_cell_sized(loaded, purpose, scale))
        .push(name_with_effect(lang, cart, purpose, text(purpose_name(lang, cart, purpose)).size(TEXT_BODY).into()))
        .spacing(8)
        // As tall as a place's row at this scale (34 down to 28 with padding).
        .height(Length::Fixed(place_metrics(scale).0 - 6.0))
        .align_y(Alignment::Center);
    let pad = 3.0;
    let content = row![
        Space::new().width(Length::Fixed(6.0)),
        container(inner).width(Fill).padding([pad, 12.0])
    ]
    .align_y(Alignment::Center);
    let mut body = button(content)
        .width(Fill)
        .padding(0)
        .style(widgets::list_item(false, purpose as usize));
    let issue = match open.first() {
        Some(&profile) => {
            body = body.on_press(set_purpose(profile, purpose));
            None
        }
        None => Some(t!(lang, "purpose-cannot-add-full")),
    };
    let row: Element<'a, Action> = if !open.is_empty() {
        mouse_area(body).on_right_press(fill_purpose(open, purpose)).into()
    } else {
        stack![
            body,
            container(Space::new())
                .width(Fill)
                .height(Fill)
                .style(|theme: &iced::Theme| container::Style {
                    background: Some(iced::Background::Color(iced::Color {
                        a: 0.6,
                        ..widgets::plate_color(theme)
                    })),
                    ..Default::default()
                }),
        ]
        .into()
    };
    folder::detail_popover_with_issue(row, purpose_art_image(loaded, purpose), None, None, issue)
}

/// The tab as text: a place a line, "Brother 3: Ultimate Finalize".
pub fn as_text(lang: &LanguageIdentifier, loaded: &OpenSave) -> Option<String> {
    let save = save_of(loaded)?;
    let cart = cart_of(loaded);
    let mut out = String::new();
    for profile in save.purpose_order() {
        out.push_str(&format!(
            "{}: {}",
            owner_label(lang, profile),
            purpose_name(lang, cart, save.profile_purpose(profile))
        ));
        if !save.on_players_team(profile) {
            out.push_str(&format!(" ({})", t!(lang, "purpose-off-team-short")));
        }
        out.push('\n');
    }
    for profile in missing(&save.purpose_order()) {
        out.push_str(&format!(
            "{}: {} ({})\n",
            owner_label(lang, profile),
            purpose_name(lang, cart, save.profile_purpose(profile)),
            t!(lang, "purpose-not-on-card-short")
        ));
    }
    out.push_str(&format!("\n{}:\n", t!(lang, "purpose-bonuses")));
    for line in bonus_lines(lang, cart, save) {
        out.push_str(&line);
        out.push('\n');
    }
    Some(out)
}
