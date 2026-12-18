//! The Overview tab: the whole save at a glance, laid out like the
//! game's Mega Man screen and a card viewer's panels. Mega Man's
//! profile (name, Noise, game version, max HP) and his Param box (the
//! Mega and Giga limits, the Support, the ability effects, the Noise
//! Cards' ones gray while Noise Cards are off), the Mega Weapon (picked
//! here while editing), the equipped abilities, the Noise Cards and
//! their Noise Hand, the Purpose Card, and the six Brothers with their
//! Noise, White Cards, Mega and Giga. Everything but the Mega Weapon is
//! edited on its own tab; the Miscellaneous tab's settings aren't shown.

use std::sync::Arc;

use iced::widget::{column, container, row, scrollable, stack, text, Space};
use iced::{Alignment, Element, Fill, Length};
use sango_gamesupport_common_ui::dataview::rom::ChipClass;
use sango_gamesupport_common_ui::editor::loaded::OpenSave;
use sango_gamesupport_common_ui::editor::view::{
    caption_on_baseline, edit_choice, edit_number_field, editor_pane, folder, placeholder, tooltip_style, Action, EditState,
    State, Tab,
};
use sango_gamesupport_common_ui::editor::view::tab_icon;
use sango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use sango_gamesupport_common_ui::t;
use sango_gamesupport_common_ui::widgets::{self, muted_text_style};
use sango_gamesupport_sf3_dataview::edit::{
    EquipFolder, SetHpMemories, SetMainMenuStar, SetMegaWeapon, SetPlayTime, SetZenny, MAX_ZENNY,
};
use sango_gamesupport_sf3_dataview::noise;
use sango_gamesupport_sf3_dataview::rom::{self, FIRST_MEGA_WEAPON, NUM_MEGA_WEAPONS};
use sango_gamesupport_sf3_dataview::save::{
    BrotherSlot, MainMenuStar, Param, ProfileText, Save, Version, FIRST_BROTHER_FOLDER, MAIN_MENU_STARS, MAX_PLAY_TIME,
    PLAY_TIME_TICKS_PER_SECOND, FIRST_METEOR_SERVER, FOLDER_SIZE, HP_MEMORY_HP,
    MAX_HP_MEMORIES, NO_PURPOSE, NUM_FOLDERS, NUM_HP_MEMORY_KINDS,
};
use unic_langid::LanguageIdentifier;

use crate::abilities::{self, cart_of, save_of};
use crate::brothers::{self, Art, REAL_BROTHER};
use crate::noise_cards::Art as NoiseArt;
use crate::rich_pick_list::rich_pick_list_down;
use crate::{folders, noise_cards, purpose, white_cards};

/// The Folder pane's folder picker (edit mode), as wide as the Folder
/// tab's.
const FOLDER_PICKER_WIDTH: f32 = 210.0;
/// A Param box ability column: the longest names (8 letters) and a gap.
const PARAM_COLUMN_WIDTH: f32 = 110.0;
/// An equipped ability column: name and P value.
const ABILITY_COLUMN_WIDTH: f32 = 150.0;
/// The Battle Card whose art stands for each Mega Weapon (the user's
/// picks, 2026-11-06, Aqua Fang 2026-12-14); the SF1/SF2 ones come from those ROMs when the ROM
/// scan found one. Zenny Finder's is the Results screen's Zenny picture.
const MEGA_WEAPON_ART: [Option<NoiseArt>; NUM_MEGA_WEAPONS] = [
    Some(NoiseArt::Sf3(0x00c)), // Pointed Fangs: Beast Slap 1
    Some(NoiseArt::Sf1(0x061)), // Star Hoop: SyncHook1 (SF1)
    Some(NoiseArt::Sf3(0x115)), // Shadow Claw: Beast Slap X
    Some(NoiseArt::Sf2(0x02e)), // Quick Ring: FireRing1 (SF2)
    Some(NoiseArt::Sf3(0x03c)), // Aqua Fang: Bubble Hook 1 (owner, 2026-12-14)
    Some(NoiseArt::Sf3(0x0e4)), // Storm Hoop: Puff Blast 3
    Some(NoiseArt::Sf3(0x04b)), // Paralyze Wing: Thunder Head 1
    Some(NoiseArt::Sf1(0x0cc)), // Rapid-Fire Claw: WolfWoodsSP (SF1)
    None,                       // Zenny Finder: the Results screen's Zenny ([`zenny_art`])
    Some(NoiseArt::Sf3(0x0f9)), // Titan Glove: Destroy Upper
    Some(NoiseArt::Sf2(0x049)), // Flash Band: FlckrKck1 (SF2)
    Some(NoiseArt::Sf3(0x0ed)), // Kaiser Knuckle: PoisKnukle
    Some(NoiseArt::Sf1(0x02a)), // Virus Claw: GhostPulse3 (SF1)
    Some(NoiseArt::Sf1(0x028)), // Hypno Eye: GhstPulse1 (SF1)
    Some(NoiseArt::Sf3(0x025)), // Impact Roar: Buki2
    Some(NoiseArt::Sf3(0x10f)), // Card Finder: Mega Boost
    Some(NoiseArt::Sf1(0x062)), // Cosmic Rave: SyncHook2 (SF1)
    Some(NoiseArt::Sf2(0x01d)), // Chivalry: Guardian (SF2)
    Some(NoiseArt::Sf3(0x0ee)), // White Fang: Freeze Knuckle
    Some(NoiseArt::Sf3(0x00f)), // Gale Claw: Windy Attack 1
    Some(NoiseArt::Sf3(0x01c)), // Danger Ring: BlackInk
    Some(NoiseArt::Sf2(0x0f0)), // BN Blaster EX: BusterMax (SF2)
];
const ZENNY_FINDER: u16 = 0x1808;
/// The card whose picture stands for the default Support: SpiritFury.
const DEFAULT_SUPPORT_ART: u16 = 0x08b;

/// The cart's Zenny picture as the popover and list icon draw it, made
/// once per cart.
fn zenny_art(
    cart: &rom::Assets,
) -> Option<(
    (u32, u32, iced::widget::image::Handle),
    sango_gamesupport_common_ui::editor::loaded::ArtIcons,
)> {
    type Art = Option<(
        (u32, u32, iced::widget::image::Handle),
        sango_gamesupport_common_ui::editor::loaded::ArtIcons,
    )>;
    static HANDLES: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<usize, Art>>> =
        std::sync::LazyLock::new(Default::default);
    HANDLES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(cart.load_id())
        .or_insert_with(|| {
            let picture = cart.zenny_picture()?.clone();
            let icons = sango_gamesupport_common_ui::editor::loaded::art_icons(&picture);
            let (w, h) = picture.dimensions();
            Some((
                (w, h, iced::widget::image::Handle::from_rgba(w, h, picture.into_raw())),
                icons,
            ))
        })
        .clone()
}

/// Rows keep a card row's height, which its 28 px picture sets.
const ROW_HEIGHT: f32 = 28.0;

/// A panel: its title over its body, in a pane.
fn panel<'a>(
    title: String,
    extra: Option<Element<'a, Action>>,
    body: Element<'a, Action>,
    fold: &Fold,
    bit: u8,
    tab: Tab,
    right: Vec<Element<'a, Action>>,
) -> Element<'a, Action> {
    // A caption beside the title sits on its baseline (see `baseline_row`).
    let mut name = row![tab_title(title.clone(), tab)].spacing(8).align_y(Alignment::Start);
    if let Some(extra) = extra {
        name = name.push(caption_on_baseline(extra));
    }
    panel_with_head(vec![name.into(), go_to(fold.lang, title, tab)], body, fold, bit, right)
}

/// A section's title after its tab's icon (the tab strip's), both
/// body size so the head keeps its height.
fn tab_title<'a>(title: String, tab: Tab) -> Element<'a, Action> {
    row![tab_icon(tab).widget().size(TEXT_BODY), text(title).size(TEXT_BODY)]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
}

/// A "Go to <tab>" button for a section's head, on the chevron's plate
/// and as tall as the title line: it opens the section's own tab.
fn go_to<'a>(lang: &LanguageIdentifier, tab_name: String, tab: Tab) -> Element<'a, Action> {
    go_to_button(text(t!(lang, "sf3-overview-go-to", tab = tab_name)).size(TEXT_CAPTION).into(), tab)
}

/// [`go_to`] with the tab's icon in the button before the text, for a
/// tab the section doesn't name (the Brothers' White Cards and Brother
/// Folders, the Param list's Abilities and Noise Cards).
fn go_to_with_icon<'a>(lang: &LanguageIdentifier, tab_name: String, tab: Tab) -> Element<'a, Action> {
    let content = row![
        tab_icon(tab).widget().size(TEXT_CAPTION),
        text(t!(lang, "sf3-overview-go-to", tab = tab_name)).size(TEXT_CAPTION),
    ]
    .spacing(4)
    .align_y(Alignment::Center);
    go_to_button(content.into(), tab)
}

fn go_to_button<'a>(content: Element<'a, Action>, tab: Tab) -> Element<'a, Action> {
    iced::widget::button(content)
        .on_press(Action::SelectTab(tab))
        .padding([((TEXT_BODY - TEXT_CAPTION) * 1.3) / 2.0, 8.0])
        .style(dropdown_plate)
        .into()
}

/// The Overview sections' bits in [`State::overview_collapsed`], each
/// hidden by the button at its head's end. Mega Man's has none.
const FOLDER_SECTION: u8 = 1 << 0;
const ABILITIES_SECTION: u8 = 1 << 1;
const BROTHERS_SECTION: u8 = 1 << 2;
const PURPOSES_SECTION: u8 = 1 << 3;

/// Which Overview sections are hidden, and the button that hides or
/// shows one.
struct Fold<'l> {
    lang: &'l LanguageIdentifier,
    collapsed: u8,
}

impl Fold<'_> {
    fn hidden(&self, bit: u8) -> bool {
        self.collapsed & bit != 0
    }

    /// A chevron on a dropdown's plate, with its hover and pressed glow,
    /// as tall as a head's title line so it changes no head's height
    /// (caption-size icon, the padding making up the taller line): up to
    /// hide, down to show.
    fn button<'a>(&self, bit: u8) -> Element<'a, Action> {
        let hidden = self.hidden(bit);
        let icon = if hidden { lucide_icons::Icon::ChevronDown } else { lucide_icons::Icon::ChevronUp };
        let tip = if hidden { t!(self.lang, "sf3-overview-section-show") } else { t!(self.lang, "sf3-overview-section-hide") };
        iced::widget::tooltip(
            iced::widget::button(icon.widget().size(TEXT_CAPTION))
                .on_press(Action::SetOverviewCollapsed(bit, !hidden))
                .padding([((TEXT_BODY - TEXT_CAPTION) * 1.3) / 2.0, 6.0])
                .style(dropdown_plate),
            container(text(tip).size(TEXT_CAPTION)).padding(6).style(tooltip_style),
            iced::widget::tooltip::Position::Bottom,
        )
        .into()
    }
}

/// A button drawn as [`widgets::chunky_pick_list`] draws a dropdown:
/// its plate, the border glowing on hover and more when pressed, the
/// content white (dark theme).
fn dropdown_plate(theme: &iced::Theme, status: iced::widget::button::Status) -> iced::widget::button::Style {
    use iced::widget::button::Status;
    use sweeten::widget::pick_list::Status as Pick;
    let look = widgets::chunky_pick_list(
        theme,
        match status {
            Status::Active | Status::Disabled => Pick::Active,
            Status::Hovered => Pick::Hovered,
            Status::Pressed => Pick::Opened { is_hovered: true },
        },
    );
    // White on the dark theme's plate, the text's own color on the light
    // one's (white there would vanish).
    let text_color = if theme.extended_palette().is_dark { iced::Color::WHITE } else { look.text_color };
    iced::widget::button::Style {
        background: Some(look.background),
        text_color,
        border: look.border,
        ..Default::default()
    }
}

/// A section head's parts side by side, 8 apart, wrapping whole onto
/// further lines.
fn head_bar<'a>(parts: Vec<Element<'a, Action>>) -> sango_gamesupport_common_ui::editor::view::WrapBar<'a, Action> {
    sango_gamesupport_common_ui::editor::view::wrap_bar().spacing(8.0).line_spacing(4.0).extend(parts)
}

/// [`panel`] with its own head parts, for one with a control in it. The
/// section's button ends the head, `right` (more "Go to" buttons) just
/// before it; hidden, the head is all it shows. The head's parts (the
/// title, each "Go to" button) wrap onto further lines, whole, when the
/// section is too narrow for them.
fn panel_with_head<'a>(
    head: Vec<Element<'a, Action>>,
    body: Element<'a, Action>,
    fold: &Fold,
    bit: u8,
    right: Vec<Element<'a, Action>>,
) -> Element<'a, Action> {
    let mut head = head_bar(head);
    for button in right {
        head = head.push_end(button);
    }
    let head = head.push_end(fold.button(bit));
    if fold.hidden(bit) {
        return container(container(head).width(Fill).padding(style::HEADER_PADDING))
            .width(Fill)
            .style(widgets::pane)
            .into();
    }
    container(column![
        container(head).width(Fill).padding(style::HEADER_PADDING),
        container(body).width(Fill).padding(iced::Padding {
            top: 0.0,
            right: 12.0,
            bottom: 10.0,
            left: 12.0,
        }),
    ])
    .width(Fill)
    .style(widgets::pane)
    .into()
}

/// The padding each of `count` cells of a [`hover_grid`] takes, `per_row`
/// to a row, `column_gap` and `row_gap` logical pixels apart (whole
/// screen pixels). The gaps are the cells' own padding, half to each
/// neighbor, inside their flyouts' hover areas, so the areas meet midway:
/// moving from one cell to the next goes straight from one flyout to the
/// next instead of dropping it in between, which flickers.
fn hover_paddings(count: usize, per_row: usize, column_gap: f32, row_gap: f32) -> Vec<iced::Padding> {
    let halves = |gap: f32| {
        let scale = widgets::pixel_scale();
        let pixels = (gap * scale).round();
        let before = (pixels / 2.0).floor();
        (before / scale, (pixels - before) / scale)
    };
    let (left_of, right_of) = halves(column_gap);
    let (above, below) = halves(row_gap);
    let per_row = per_row.max(1);
    let rows = count.div_ceil(per_row);
    (0..count)
        .map(|i| {
            let (r, c) = (i / per_row, i % per_row);
            iced::Padding {
                top: if r > 0 { below } else { 0.0 },
                bottom: if r + 1 < rows { above } else { 0.0 },
                left: if c > 0 { right_of } else { 0.0 },
                right: if c + 1 < per_row { left_of } else { 0.0 },
            }
        })
        .collect()
}

/// Cells built with their [`hover_paddings`], `per_row` to a row with no
/// space between them (their padding is the space).
fn hover_grid<'a>(cells: Vec<Element<'a, Action>>, per_row: usize) -> Element<'a, Action> {
    let mut grid = column![];
    let mut cells = cells.into_iter().peekable();
    while cells.peek().is_some() {
        grid = grid.push(row(cells.by_ref().take(per_row.max(1))));
    }
    grid.into()
}

/// `content` dimmed, as the editor tabs wash out what is turned off: a
/// layer of the background over it, pictures and all.
fn dimmed<'a>(content: Element<'a, Action>) -> Element<'a, Action> {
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

/// `content`, [`dimmed`] when `off`.
fn dimmed_if<'a>(content: Element<'a, Action>, off: bool) -> Element<'a, Action> {
    if off {
        dimmed(content)
    } else {
        content
    }
}

/// `inner` with `pad` around it.
fn padded<'a>(inner: Element<'a, Action>, pad: iced::Padding) -> Element<'a, Action> {
    container(inner).padding(pad).into()
}

fn caption<'a>(label: String) -> Element<'a, Action> {
    text(label).size(TEXT_CAPTION).style(muted_text_style).into()
}

/// A Battle Card's name off the cart.
fn card_name(loaded: &OpenSave, card: u16) -> String {
    loaded
        .assets
        .chip(card as usize)
        .and_then(|c| c.name())
        .unwrap_or_else(|| format!("{card:#05x}"))
}

/// The "Turned off" mark beside a panel title.
fn off_mark<'a>(lang: &LanguageIdentifier, on: bool) -> Option<Element<'a, Action>> {
    (!on).then(|| caption(t!(lang, "sf3-overview-off")))
}

/// Mega Man: face, name, Noise, game version, max HP and Link Power,
/// then his White Card and his Mega Weapon.
fn profile_panel<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    cart: &rom::Assets,
    param: &Param,
    editing: bool,
) -> Element<'a, Action> {
    let version = save.profile_version(0);
    let name = save.profile_text(0, ProfileText::Name);
    let shown = if name.is_empty() {
        t!(lang, "brother-no-name")
    } else {
        name.clone()
    };
    // The Noise form, then the Brothers page's warning signs (no Noise,
    // or Rogue with Brothers).
    let noise_row = |noise: Element<'a, Action>| -> Element<'a, Action> {
        row![noise]
            .extend(brothers::player_noise_signs(lang, save))
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
    };
    let noise_text = || text(brothers::noise_label(lang, save.profile_noise(0))).size(TEXT_BODY);
    let version_row = || row![
        brothers::version_icon(Some(cart), version, 1.0),
        text(brothers::version_label(lang, version)).size(TEXT_BODY),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    let lines_of = |editing: bool| -> Element<'a, Action> {
        if editing {
            // The name field and Noise picker lie over the view's lines, as
            // wide as they are and each as tall as its line, so editing moves
            // nothing: under them the view's lines, see-through where covered.
            let under = column![
                text(shown.clone()).size(TEXT_BODY + 4.0).color(iced::Color::TRANSPARENT),
                noise_row(noise_text().color(iced::Color::TRANSPARENT).into()),
                version_row(),
            ]
            .spacing(4);
            // Text a size down from the line's, the padding making up the
            // taller line (both 1.3 line heights), so each box is its line's
            // height.
            let field = sweeten::widget::text_input("", &name)
                .on_input(|s| brothers::set_text(0, ProfileText::Name, s))
                .padding([(4.0 * 1.3) / 2.0, 4.0])
                .size(TEXT_BODY)
                .width(Fill)
                .style(widgets::chunky_text_input);
            let picker = brothers::noise_pick_list(lang, save, 0)
                .padding([((TEXT_BODY - TEXT_CAPTION) * 1.3) / 2.0, 4.0])
                .text_size(TEXT_CAPTION)
                .width(Fill);
            let picker = brothers::archive_override_tip(lang, save, Some(cart), 0, picker);
            let over = column![field, noise_row(picker)].spacing(4).width(Fill);
            stack![under, over].width(Length::Shrink).height(Length::Shrink).into()
        } else {
            let shown = text(shown.clone()).size(TEXT_BODY + 4.0);
            let shown = if name.is_empty() { shown.style(muted_text_style) } else { shown };
            let noise = brothers::archive_override_tip(
                lang,
                save,
                Some(cart),
                0,
                brothers::shown_noise_text(lang, save, 0, TEXT_BODY, false),
            );
            column![shown, noise_row(noise), version_row()]
                .spacing(4)
                .into()
        }
    };
    // As wide in both modes (the wider's width), so editing moves nothing
    // after them.
    let lines = crate::flow::reserve(lines_of(editing), lines_of(!editing), false);
    // While editing, a pen left of MAX HP opens the HP Memory screen.
    // MAX HP, and Link Power beside it: gray, the caption's size (the owner's pick).
    let gray_label = |label: String| -> Element<'a, Action> { text(label).size(TEXT_CAPTION).style(muted_text_style).into() };
    let hp_pen = || {
        iced::widget::tooltip(
            iced::widget::button(lucide_icons::Icon::Pencil.widget().size(TEXT_BODY))
                .on_press(Action::OverviewHpMemory(true))
                .padding(style::CONTROL_PADDING)
                .style(widgets::neutral),
            container(text(t!(lang, "sf3-overview-hp-memory-edit")).size(TEXT_CAPTION))
                .padding(6)
                .style(tooltip_style),
            iced::widget::tooltip::Position::Bottom,
        )
    };
    let hp_of = |editing: bool| -> Element<'a, Action> {
        let max_hp = text(param.max_hp.to_string()).size(TEXT_BODY + 8.0);
        let max_hp: Element<'a, Action> = if editing {
            row![
                hp_pen(),
                max_hp,
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
        } else {
            max_hp.into()
        };
        // While editing, the words Link Power are a button, with a pen the
        // caption's size before them, that opens the Link Power screen; the
        // number, white, stays outside it.
        let number = text(save.computed_link_power().to_string()).size(TEXT_CAPTION);
        let link_power: Element<'a, Action> = if editing {
            row![
                crate::link_power::open_button_labelled(lang, t!(lang, "sf3-link-power-title"), TEXT_CAPTION),
                number,
            ]
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
        } else {
            row![caption(t!(lang, "sf3-link-power-title")), number]
                .spacing(4)
                .align_y(Alignment::Center)
                .into()
        };
        column![
            gray_label(t!(lang, "sf3-overview-max-hp")),
            max_hp,
            link_power,
        ]
        .spacing(2)
        .align_x(Alignment::End)
        .into()
    };
    // As wide in both modes, so the pens editing adds don't squeeze the
    // Mega Weapon onto another line.
    let hp = crate::flow::reserve(hp_of(editing), hp_of(!editing), true);
    // On a line of their own below the others, at its left: each label,
    // then its number big, then its pen while editing (the owner's
    // layout).
    let hp_line_of = |editing: bool| -> Element<'a, Action> {
        let part = |label: String, number: String, pen: Element<'a, Action>| -> Element<'a, Action> {
            let mut part = row![gray_label(label), text(number).size(TEXT_BODY + 8.0)]
                .spacing(8)
                .align_y(Alignment::Center);
            if editing {
                part = part.push(pen);
            }
            part.into()
        };
        row![
            part(t!(lang, "sf3-overview-max-hp"), param.max_hp.to_string(), hp_pen().into()),
            part(
                t!(lang, "sf3-link-power-title"),
                save.computed_link_power().to_string(),
                crate::link_power::open_button(lang, TEXT_BODY, style::CONTROL_PADDING),
            ),
        ]
        // 16 apart, not 24 (the owner's pick), so the Weapon centres more often.
        .spacing(16)
        .align_y(Alignment::Center)
        .into()
    };
    let hp_line = crate::flow::reserve(hp_line_of(editing), hp_line_of(!editing), false);
    // Beside the Mega/Giga and Support part: each number big after its
    // label, the label a button with a small pen before it while editing
    // (the owner's layout), so editing adds little width.
    // While editing, the gaps shrink by what the buttons add (4 px of
    // padding after a label; padding, pen and 4 px before Link Power's), so
    // every label and number stays where view mode has it and only MAX
    // HP's pen sticks out on the left; view mode keeps room for it there.
    let (label_gap, part_gap) = (8.0, 24.0);
    let button_pre = 4.0 + TEXT_CAPTION + 4.0;
    let hp_shared_of = |editing: bool| -> Element<'a, Action> {
        let part = |label: Element<'a, Action>, number: String| -> Element<'a, Action> {
            row![label, text(number).size(TEXT_BODY + 8.0)]
                .spacing(if editing { label_gap - 4.0 } else { label_gap })
                .align_y(Alignment::Center)
                .into()
        };
        let max_hp_label: Element<'a, Action> = if editing {
            iced::widget::tooltip(
                iced::widget::button(
                    row![
                        lucide_icons::Icon::Pencil.widget().size(TEXT_CAPTION),
                        text(t!(lang, "sf3-overview-max-hp")).size(TEXT_CAPTION)
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .on_press(Action::OverviewHpMemory(true))
                .padding([0.0, 4.0])
                .style(widgets::neutral),
                container(text(t!(lang, "sf3-overview-hp-memory-edit")).size(TEXT_CAPTION))
                    .padding(6)
                    .style(tooltip_style),
                iced::widget::tooltip::Position::Bottom,
            )
            .into()
        } else {
            gray_label(t!(lang, "sf3-overview-max-hp"))
        };
        let link_power_label = if editing {
            crate::link_power::open_button_labelled(lang, t!(lang, "sf3-link-power-title"), TEXT_CAPTION)
        } else {
            gray_label(t!(lang, "sf3-link-power-title"))
        };
        row![
            part(max_hp_label, param.max_hp.to_string()),
            part(link_power_label, save.computed_link_power().to_string()),
        ]
        .spacing(if editing { (part_gap - button_pre).max(0.0) } else { part_gap })
        .align_y(Alignment::Center)
        .into()
    };
    let hp_shared = crate::flow::reserve(hp_shared_of(editing), hp_shared_of(!editing), true);
    // One line: face, name, Noise and version; the Mega and Giga limits
    // and the Support card; the Mega Weapon; max HP and Link Power at the
    // end.
    let number = |label: String, value: String| -> Element<'a, Action> {
        row![
            text(label).size(TEXT_BODY).style(muted_text_style),
            text(value).size(TEXT_BODY)
        ]
        .spacing(8)
        .into()
    };
    let mut limits = column![row![
        number(t!(lang, "sf3-overview-mega"), param.mega.to_string()),
        number(t!(lang, "sf3-overview-giga"), param.giga.to_string()),
    ]
    .spacing(16)]
    .spacing(6);
    // The Support card's picture before its name, as the Weapon's, with the
    // battle cards' flyout.
    if let Some(card) = param.support {
        let id = card as usize;
        let chip = loaded.assets.chip(id);
        let picture = folder::chip_popover(
            folder::icon_cell(loaded, folder::chip_icon_handle(loaded, id)),
            loaded.chip_images.get(id).cloned().flatten(),
            folder::card_description(chip.as_ref().and_then(|c| c.description()), id),
            folder::chip_tint(chip.as_deref()),
        );
        limits = limits.push(
            row![
                text(t!(lang, "sf3-overview-support")).size(TEXT_BODY).style(muted_text_style),
                picture,
                text(card_name(loaded, card)).size(TEXT_BODY),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    } else {
        // No Support ability: Support Use keeps its default, shown with
        // Spirit Fury's picture (the owner's pick). The flyout shows only
        // the picture: the card's description and class colour aren't the
        // default Support's.
        let id = DEFAULT_SUPPORT_ART as usize;
        let picture = folder::chip_popover(
            folder::icon_cell(loaded, folder::chip_icon_handle(loaded, id)),
            loaded.chip_images.get(id).cloned().flatten(),
            None,
            None,
        );
        limits = limits.push(
            row![
                text(t!(lang, "sf3-overview-support")).size(TEXT_BODY).style(muted_text_style),
                picture,
                text(t!(lang, "sf3-overview-support-default")).size(TEXT_BODY),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    container(
        // The parts wrap onto another line when they don't fit side by
        // side, nothing shrunk. The Weapon takes the rest of its line, its
        // description wrapping there. When the Weapon's least doesn't fit,
        // Max HP and Link Power go below the others first (on one line),
        // then the Mega/Giga and Support part; the Weapon moves down only
        // when it doesn't fit even then.
        crate::flow::flow(
            vec![
                // Editing, his own form, as the picker has it.
                brothers::art(
                    Some(cart),
                    Art::Portrait,
                    if editing { save.profile_noise(0) } else { brothers::shown_noise(save, 0) },
                    brothers::portrait_times(),
                ),
                lines,
            ],
            limits.into(),
            weapon_body(lang, loaded, save, cart, editing, true),
            // The least it needs, as in view mode, so editing never
            // moves it down.
            weapon_body(lang, loaded, save, cart, false, false),
            hp,
            hp_line,
            hp_shared,
            16.0,
            10.0,
        ),
    )
    .width(Fill)
    .padding([10, 12])
    .style(widgets::pane)
    .into()
}

/// One of the Param box's ability lines: its name, gray when it is the
/// Noise Cards' and they are off; its description on hover, and where
/// it comes from.
fn param_ability<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    cart: &rom::Assets,
    a: &sango_gamesupport_sf3_dataview::save::ParamAbility,
    noise_on: bool,
    pad: iced::Padding,
) -> Element<'a, Action> {
    let label = text(abilities::name(cart, abilities::joker(save), a.id)).size(TEXT_BODY);
    let description = cart
        .ability(a.id)
        .map(|x| x.description.clone())
        .filter(|d| !d.is_empty());
    let note = a.noise.then(|| {
        if noise_on {
            t!(lang, "sf3-overview-from-noise-cards")
        } else {
            t!(lang, "sf3-overview-from-noise-cards-off")
        }
    });
    let inner = container(label)
        .padding([2, 0])
        .width(Length::Fixed(PARAM_COLUMN_WIDTH));
    let inner = dimmed_if(inner.into(), a.noise && !noise_on);
    folder::detail_popover_with_issue(padded(inner, pad), None, description, None, note)
}

/// The abilities frame: the equipped abilities against the Link Power
/// and the Noise Cards to the right, with a tick that shows only the
/// game's Param box list of every ability effect (the Noise Cards' dimmed
/// while off) in their place.
///
/// Laid out for the width there is, nothing shrunk: the abilities (and
/// the effects) two to a line when two fit, else one; the Noise Cards
/// beside them when they fit there too, else under them.
fn abilities_frame<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    shown: bool,
    inverted: bool,
    fold: &Fold,
) -> Element<'a, Action> {
    // Hidden: one line, the two sections' titles and the button.
    // Hidden: one line, the title it has shown (Param while the effect
    // list is ticked), its Go to buttons, the tick and the chevron.
    if fold.hidden(ABILITIES_SECTION) {
        let head = if shown {
            vec![
                param_title(lang),
                go_to_with_icon(lang, t!(lang, "save-tab-abilities"), Tab::Abilities),
                go_to_with_icon(lang, t!(lang, "save-tab-noise-cards"), Tab::NoiseCards),
            ]
        } else {
            vec![
                abilities_noise_title(lang),
                go_to(lang, t!(lang, "save-tab-abilities"), Tab::Abilities),
                go_to(lang, t!(lang, "save-tab-noise-cards"), Tab::NoiseCards),
            ]
        };
        return container(
            head_bar(head)
                .push(only_effects_tick(lang, shown))
                .push_end(fold.button(ABILITIES_SECTION)),
        )
        .width(Fill)
        .padding([10, 12])
        .style(widgets::pane)
        .into();
    }
    let frame = iced::widget::responsive(move |size| {
        let (Some(save), Some(cart)) = (save_of(loaded), cart_of(loaded)) else {
            return Space::new().into();
        };
        abilities_layout(lang, loaded, save, cart, shown, inverted, size.width)
    })
    .height(Length::Shrink);
    // The button in the frame's top right corner, on its first line,
    // over the content so it moves none of it.
    let button = container(fold.button(ABILITIES_SECTION))
        .width(Fill)
        .align_x(Alignment::End)
        .padding([10, 12]);
    container(stack![container(frame).width(Fill).padding([10, 12]), button].width(Fill))
        .width(Fill)
        .style(widgets::pane)
        .into()
}

/// "Show only abilities effect list": on, the Param box's whole list of
/// ability effects takes the frame's place.
fn only_effects_tick<'a>(lang: &LanguageIdentifier, shown: bool) -> Element<'a, Action> {
    iced::widget::checkbox(shown)
        .label(t!(lang, "sf3-overview-only-effects"))
        .size(TEXT_BODY)
        .text_size(TEXT_CAPTION)
        .style(widgets::chunky_checkbox)
        .on_toggle(Action::SetOverviewAbilitiesShown)
        .into()
}

/// "Param" after the LayoutList icon, the effect list's title.
fn param_title<'a>(lang: &LanguageIdentifier) -> Element<'a, Action> {
    row![
        lucide_icons::Icon::LayoutList.widget().size(TEXT_BODY),
        text(t!(lang, "sf3-overview-param")).size(TEXT_BODY),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

/// "Abilities & Noise Cards", each after its tab's icon, for the frame
/// while hidden.
fn abilities_noise_title<'a>(lang: &LanguageIdentifier) -> Element<'a, Action> {
    row![
        tab_title(t!(lang, "save-tab-abilities"), Tab::Abilities),
        text(t!(lang, "sf3-overview-and")).size(TEXT_BODY),
        tab_title(t!(lang, "save-tab-noise-cards"), Tab::NoiseCards),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

/// The space between the abilities' columns, and between them and the
/// Noise Cards beside them.
const ABILITY_COLUMN_GAP: f32 = 12.0;
const NOISE_BESIDE_GAP: f32 = 24.0;
/// The least width the Noise Cards' rows take beside the abilities: a
/// row's stripe, suit, picture and a name and effect on one line.
const NOISE_MIN_WIDTH: f32 = 280.0;

/// [`abilities_frame`]'s content for `width` logical pixels.
fn abilities_layout<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &'a Save,
    cart: &'a rom::Assets,
    shown: bool,
    inverted: bool,
    width: f32,
) -> Element<'a, Action> {
    let param = save.param(cart);
    let columns_width = |column: f32| 2.0 * column + ABILITY_COLUMN_GAP;
    let left_width = columns_width(ABILITY_COLUMN_WIDTH);
    let beside = width >= left_width + NOISE_BESIDE_GAP + NOISE_MIN_WIDTH;
    let columns = |column: f32| if beside || width >= columns_width(column) { 2 } else { 1 };
    // The tick under the list: on, the Param box's whole list of ability
    // effects takes the section's place, as many to a line as fit.
    let only = only_effects_tick(lang, shown);
    if shown {
        let per_row = (((width + ABILITY_COLUMN_GAP) / (PARAM_COLUMN_WIDTH + ABILITY_COLUMN_GAP)).floor() as usize).max(1);
        let pads = hover_paddings(param.abilities.len(), per_row, ABILITY_COLUMN_GAP, 2.0);
        let lines: Vec<Element<'a, Action>> = param
            .abilities
            .iter()
            .zip(pads)
            .map(|(a, pad)| param_ability(lang, save, cart, a, param.noise_on, pad))
            .collect();
        let list = if lines.is_empty() {
            caption(t!(lang, "sf3-overview-none"))
        } else {
            hover_grid(lines, per_row)
        };
        // The Param list stands for both sections: their Go to buttons
        // after its title.
        let head = head_bar(vec![
            param_title(lang),
            go_to_with_icon(lang, t!(lang, "save-tab-abilities"), Tab::Abilities),
            go_to_with_icon(lang, t!(lang, "save-tab-noise-cards"), Tab::NoiseCards),
        ]);
        return column![head, list, only]
            .spacing(8)
            .into();
    }
    let left = column![abilities_section(lang, loaded, save, cart, columns(ABILITY_COLUMN_WIDTH)), only].spacing(8);
    let noise = container(noise_section(lang, loaded, save, cart, inverted)).width(Fill);
    if beside {
        row![left, noise].spacing(NOISE_BESIDE_GAP).align_y(Alignment::Start).into()
    } else {
        column![left, noise].spacing(NOISE_BESIDE_GAP).into()
    }
}

/// The Mega Weapon: its name (a picker while editing), its Buster levels
/// and what it does, the name, levels and description wrapping in a
/// narrow line. Without `with_description`, the least it needs, the
/// parts that can't wrap: the label, picture and picker, and its widest
/// level.
fn weapon_body<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    cart: &rom::Assets,
    editing: bool,
    with_description: bool,
) -> Element<'a, Action> {
    let equipped = save.mega_weapon();
    let weapons = cart.mega_weapons();
    // The picker as wide as the longest name, never cut: the least the
    // Weapon needs (in view mode too, so editing moves nothing) holds it.
    let picker = || -> Element<'a, Action> {
        let labels: Vec<String> = weapons.iter().map(|w| w.name.clone()).collect();
        let ids: Vec<u16> = weapons.iter().map(|w| w.id).collect();
        let selected = ids.iter().position(|&id| id == equipped).unwrap_or(0);
        edit_choice(labels, selected, Length::Shrink, move |i| {
            Action::Game(Arc::new(SetMegaWeapon(ids[i])))
        })
    };
    let name: Element<'a, Action> = if editing {
        picker()
    } else {
        let label = cart
            .mega_weapon(equipped)
            .map(|w| w.name.clone())
            .unwrap_or_else(|| format!("{equipped:#06x}"));
        text(label).size(TEXT_BODY).into()
    };
    // The weapon's stand-in Battle Card art (the user's picks) before its
    // name, as the Purposes show theirs; hovered, the bigger picture.
    let art = MEGA_WEAPON_ART
        .get(equipped.wrapping_sub(FIRST_MEGA_WEAPON) as usize)
        .copied()
        .flatten();
    // Zenny Finder: the Results screen's Zenny coins.
    let zenny = (equipped == ZENNY_FINDER).then(|| zenny_art(cart)).flatten();
    let icon = match &zenny {
        Some((_, icons)) => Some(folder::art_icon_handle(icons)),
        None => art.and_then(|a| noise_cards::art_icon(loaded, a)),
    };
    let image = match zenny {
        Some((image, _)) => Some(image),
        None => art.and_then(|a| noise_cards::art_image(loaded, a)),
    };
    let cell = folder::icon_cell(loaded, icon);
    let cell = match image {
        Some(image) => folder::detail_popover_with_issue(cell, Some(image), None, None, None),
        None => cell,
    };
    let label = || {
        text(t!(lang, "sf3-overview-mega-weapon"))
            .size(TEXT_BODY)
            .style(muted_text_style)
    };
    let level = |label: String, n: u8| -> Element<'a, Action> {
        row![
            text(label).size(TEXT_BODY).style(muted_text_style),
            text(n.to_string()).size(TEXT_BODY)
        ]
        .spacing(6)
        .into()
    };
    let levels = |w: &rom::MegaWeapon| -> [Element<'a, Action>; 3] {
        [
            level(t!(lang, "sf3-overview-weapon-attack"), w.attack),
            level(t!(lang, "sf3-overview-weapon-rapid"), w.rapid),
            level(t!(lang, "sf3-overview-weapon-charge"), w.charge),
        ]
    };
    if !with_description {
        // The levels stacked, so the column is as wide as the widest.
        let least = column![row![label(), cell, picker()].spacing(8).align_y(Alignment::Center)];
        return match cart.mega_weapon(save.mega_weapon_in_battle()) {
            Some(w) => least.extend(levels(w)).into(),
            None => least.into(),
        };
    }
    // The label only as wide as itself, so the weapon sits close to it.
    let mut body = column![row![
        label(),
        cell,
        name
    ]
    .spacing(8)
    .align_y(Alignment::Center)]
    .spacing(6);
    if !save.mega_weapon_owned(equipped) {
        body = body.push(
            text(t!(lang, "sf3-overview-weapon-not-owned"))
                .size(TEXT_CAPTION)
                .style(|theme: &iced::Theme| text::Style {
                    color: Some(theme.palette().danger),
                }),
        );
    }
    if let Some(w) = cart.mega_weapon(save.mega_weapon_in_battle()) {
        // Onto more lines when the Weapon's line is narrow.
        body = body.push(row(levels(w)).spacing(16).wrap().vertical_spacing(2));
        if with_description && !w.description.is_empty() {
            body = body.push(
                text(w.description.replace('\n', " "))
                    .size(TEXT_CAPTION)
                    .style(muted_text_style),
            );
        }
    }
    body.into()
}

/// The equipped abilities and their P values, two to a line, against the
/// Link Power.
fn abilities_section<'a>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    save: &Save,
    cart: &rom::Assets,
    per_row: usize,
) -> Element<'a, Action> {
    let joker = abilities::joker(save);
    let equipped: Vec<u16> = save.equipped_abilities().into_iter().filter(|&a| a != 0).collect();
    let p = |id: u16| cart.ability(id).map_or(0, |a| a.capacity as u32);
    let used: u32 = equipped.iter().map(|&id| p(id)).sum();
    let capacity = save.computed_link_power() as u32;
    let total = text(t!(lang, "ability-wave", used = used as i64, capacity = capacity as i64)).size(TEXT_CAPTION);
    let total: Element<'a, Action> = if used > capacity {
        total
            .style(|theme: &iced::Theme| text::Style {
                color: Some(theme.palette().danger),
            })
            .into()
    } else {
        total.style(muted_text_style).into()
    };
    let cell = |id: u16, pad: iced::Padding| -> Element<'a, Action> {
        let inner = row![
            text(abilities::name(cart, joker, id)).size(TEXT_BODY),
            caption_on_baseline(text(format!("{}p", p(id))).size(TEXT_CAPTION).style(muted_text_style)),
        ]
        .spacing(6)
        // On the name's baseline, see `baseline_row`.
        .align_y(Alignment::Start);
        let description = cart
            .ability(id)
            .map(|a| a.description.clone())
            .filter(|d| !d.is_empty());
        folder::detail_popover_with_issue(
            padded(
                container(inner)
                    .padding([2, 0])
                    .width(Length::Fixed(ABILITY_COLUMN_WIDTH))
                    .into(),
                pad,
            ),
            None,
            description,
            abilities::accent(cart, id),
            None,
        )
    };
    let body: Element<'a, Action> = if equipped.is_empty() {
        caption(t!(lang, "sf3-overview-none"))
    } else {
        let pads = hover_paddings(equipped.len(), per_row, ABILITY_COLUMN_GAP, 2.0);
        let cells = equipped.iter().zip(pads).map(|(&id, pad)| cell(id, pad)).collect();
        hover_grid(cells, per_row)
    };
    column![
        // On one baseline, as in a panel's head.
        head_bar(vec![
            row![
                tab_title(t!(lang, "save-tab-abilities"), Tab::Abilities),
                caption_on_baseline(total),
            ]
            .spacing(8)
            .align_y(Alignment::Start)
            .into(),
            go_to(lang, t!(lang, "save-tab-abilities"), Tab::Abilities),
        ]),
        body
    ]
    // The ABILITY card under the list, as the battle cards' icons.
    .push(abilities::ability_card(loaded, cart, true).map(|card| container(card).padding(iced::Padding { top: 4.0, ..Default::default() })))
    .spacing(4)
    .into()
}

/// The Noise Cards, a row each as on their tab, then their Noise Hand;
/// gray while Noise Cards are off.
fn noise_section<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    cart: &rom::Assets,
    inverted: bool,
) -> Element<'a, Action> {
    let on = save.noise_cards_on();
    let equipped = noise_cards::packed(save, cart);
    let mut list = column![].spacing(widgets::row_gap());
    let shown: Vec<&rom::NoiseCard> = equipped.iter().filter_map(|&n| cart.noise_card(n as usize)).collect();
    let pads = hover_paddings(shown.len(), 1, 0.0, widgets::row_gap());
    let mut rows = vec![];
    for (card, pad) in shown.into_iter().zip(pads) {
        let [suit, icon, rest] = noise_cards::cells(loaded, cart, card, inverted);
        let stripe = noise_cards::accent(card);
        let inner = row![
            container(Space::new())
                .width(Length::Fixed(4.0))
                .height(Length::Fixed(ROW_HEIGHT))
                .style(move |_: &iced::Theme| container::Style {
                    background: stripe.filter(|_| on).map(iced::Background::Color),
                    ..Default::default()
                }),
            suit,
            icon,
            rest,
        ]
        .spacing(8)
        .height(Length::Fixed(ROW_HEIGHT))
        .align_y(Alignment::Center);
        let inner = dimmed_if(inner.into(), !on);
        rows.push(noise_cards::with_description(loaded, cart, card, None, None, padded(inner, pad)));
    }
    if !rows.is_empty() {
        list = list.push(hover_grid(rows, 1));
    }
    if equipped.is_empty() {
        list = list.push(caption(t!(lang, "sf3-overview-none")));
    }
    // Under the cards, the Noise Hand's mark and what it adds.
    let cards: Vec<&rom::NoiseCard> = equipped.iter().filter_map(|&n| cart.noise_card(n as usize)).collect();
    if !cards.is_empty() {
        let hand = noise::noise_hand(&cards);
        let bonus = if hand.bonus.is_empty() {
            t!(lang, "noise-card-hand-no-bonus-row")
        } else {
            hand.bonus
                .iter()
                .map(|&a| abilities::name(cart, abilities::joker(save), a))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let t = text(bonus).size(TEXT_CAPTION);
        let hand_row = row![
            noise_cards::hand_mark(noise_cards::hand_name(lang, cart, &hand), hand.hand),
            Element::from(t),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        list = list.push(container(dimmed_if(hand_row.into(), !on)).padding([4, 0]));
    }
    let mut head = row![tab_title(t!(lang, "save-tab-noise-cards"), Tab::NoiseCards)]
        .spacing(8)
        .align_y(Alignment::Start);
    if let Some(off) = off_mark(lang, on) {
        head = head.push(caption_on_baseline(off));
    }
    let head = head_bar(vec![head.into(), go_to(lang, t!(lang, "save-tab-noise-cards"), Tab::NoiseCards)]);
    column![
        container(head).padding(iced::Padding {
            top: 0.0,
            bottom: 4.0,
            ..Default::default()
        }),
        list
    ]
    .into()
}

/// The Purpose Card: each place's owner, art and Purpose, then the
/// bonuses; gray while the card is off.
fn purpose_panel<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    cart: &rom::Assets,
    fold: &Fold,
) -> Element<'a, Action> {
    let on = save.purposes_on();
    // Places next to each other with the same Purpose (and the same say
    // in the bonuses) make one row with their count; empty places none.
    let mut groups: Vec<(u8, bool, usize)> = vec![];
    for profile in save.purpose_order() {
        let p = save.profile_purpose(profile);
        if p >= NO_PURPOSE {
            continue;
        }
        let counts = save.on_players_team(profile);
        match groups.last_mut() {
            Some((q, c, n)) if *q == p && *c == counts => *n += 1,
            _ => groups.push((p, counts, 1)),
        }
    }
    let mut list = column![].spacing(widgets::row_gap());
    let pads = hover_paddings(groups.len(), 1, 0.0, widgets::row_gap());
    let mut rows = vec![];
    for ((p, counts, n), pad) in groups.into_iter().zip(pads) {
        let name = text(purpose::purpose_name(lang, Some(cart), p))
            .size(TEXT_BODY)
            .width(Fill);
        // The count red for a Purpose that doesn't apply (off the team).
        let count = text(format!("{n}×")).size(TEXT_BODY);
        let count = if counts {
            count
        } else {
            count.style(|theme: &iced::Theme| text::Style {
                color: Some(theme.palette().danger),
            })
        };
        let inner = row![
            // As far from the art as from the pane's edge (12 px).
            container(count).padding(iced::Padding {
                right: 4.0,
                ..Default::default()
            }),
            purpose::art_cell(loaded, p),
            name,
        ]
        .spacing(8)
        .height(Length::Fixed(ROW_HEIGHT))
        .align_y(Alignment::Center);
        let issue = (!counts).then(|| t!(lang, "purpose-off-team"));
        rows.push(folder::detail_popover_with_issue(
            padded(dimmed_if(inner.into(), !on || !counts), pad),
            purpose::purpose_art_image(loaded, p),
            purpose::purpose_effect(lang, Some(cart), p),
            None,
            issue,
        ));
    }
    if !rows.is_empty() {
        list = list.push(hover_grid(rows, 1));
    }
    let bonuses = purpose::bonus_lines(lang, Some(cart), save);
    if !bonuses.is_empty() {
        let t = text(bonuses.join(", ")).size(TEXT_CAPTION);
        list = list.push(container(dimmed_if(t.into(), !on)).padding([4, 0]));
    }
    panel(t!(lang, "save-tab-purpose"), off_mark(lang, on), list.into(), fold, PURPOSES_SECTION, Tab::Purpose, vec![])
}

/// A Mega or Giga card's picture as the Folder strip draws it, its name
/// and description on hover, `pad` (its share of the gaps) inside the
/// hover area.
fn class_icon<'a>(loaded: &'a OpenSave, card: u16, pad: iced::Padding) -> Element<'a, Action> {
    let chip = loaded.assets.chip(card as usize);
    let mut description = chip.as_ref().and_then(|c| c.name()).unwrap_or_default();
    if let Some(d) = chip.as_ref().and_then(|c| c.description()) {
        description = format!("{description}\n{d}");
    }
    folder::chip_popover(
        padded(folder::strip_card_picture(loaded, card as usize), pad),
        loaded.chip_images.get(card as usize).cloned().flatten(),
        folder::card_description(Some(description), card as usize),
        folder::chip_tint(chip.as_deref()),
    )
}

/// What a Brother row shows besides the name: Brothers alike in all of
/// it share one row, their names joined.
#[derive(PartialEq)]
pub(crate) struct BrotherLook {
    slot: BrotherSlot,
    noise: u8,
    white_card: Option<[u16; 4]>,
    /// Every Mega, then every Giga, in their folder.
    class_cards: Vec<u16>,
    off_in_folder: bool,
}

/// The Megas, then the Gigas, in Brother `slot`'s (1-6) folder, in
/// folder order: those that can come up in the Brother Roulette.
fn class_cards(loaded: &OpenSave, save: &Save, slot: usize) -> Vec<u16> {
    let cards: Vec<u16> = (0..FOLDER_SIZE)
        .map(|i| save.folder_card(FIRST_BROTHER_FOLDER + slot - 1, i))
        .collect();
    let of = |class: ChipClass| {
        cards.iter().copied().filter(move |&c| {
            c != 0
                && c != 0xffff
                && loaded.assets.chip(c as usize).is_some_and(|x| x.class() == class)
                && loaded.assets.in_brother_roulette(c as usize)
        })
    };
    of(ChipClass::Mega).chain(of(ChipClass::Giga)).collect()
}

pub(crate) fn brother_look(loaded: &OpenSave, save: &Save, cart: &rom::Assets, slot: usize) -> BrotherLook {
    let real = save.brother_kind(slot) == REAL_BROTHER;
    let with_profile = matches!(
        save.brother_slot(slot),
        BrotherSlot::Brother | BrotherSlot::OpponentNoise(_)
    );
    BrotherLook {
        slot: save.brother_slot(slot),
        noise: if with_profile { save.profile_noise(slot) } else { 0 },
        // A Brother's empty set shows the Roulette's fallback cards, as the
        // White Cards tab does.
        white_card: white_cards::holds_profile(save, slot)
            .then(|| white_cards::profile_cards(cart, slot, save.profile_white_card(slot)).0),
        class_cards: if real { class_cards(loaded, save, slot) } else { vec![] },
        off_in_folder: save.has_brother_card(slot) && !save.brother_card_on(slot),
    }
}

/// One row for the Brother slots `slots`, all alike ([`BrotherLook`]):
/// face or card, their names (or what the slots hold, with a count),
/// their White Card and, for real Brothers, the Mega and Giga of their
/// folders.
fn brother_row<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    cart: &rom::Assets,
    slots: &[usize],
    look: &BrotherLook,
) -> Element<'a, Action> {
    let first = slots[0];
    // Their names, comma-separated and wrapping; a nameless one says
    // "(no name)" in gray, as the Brothers tab does.
    let names = || -> Element<'a, Action> {
        let count = slots.len();
        let words = slots.iter().enumerate().map(|(i, &s)| -> Element<'a, Action> {
            let name = save.profile_text(s, ProfileText::Name);
            let comma = if i + 1 < count { "," } else { "" };
            if name.is_empty() {
                row![
                    text(t!(lang, "brother-no-name")).size(TEXT_BODY).style(muted_text_style),
                    text(comma).size(TEXT_BODY),
                ]
                .into()
            } else {
                text(format!("{name}{comma}")).size(TEXT_BODY).into()
            }
        });
        iced::widget::Row::with_children(words).spacing(4).wrap().into()
    };
    // The Brothers page's warning signs for these slots (alike, so the
    // first's), after the row's first line.
    let mut signs = Some(brothers::slot_signs(lang, save, first));
    let mut with_signs = |line: Element<'a, Action>| -> Element<'a, Action> {
        let signs = signs.take().unwrap_or_default();
        if signs.is_empty() {
            return line;
        }
        row![line].extend(signs).spacing(4).align_y(Alignment::Center).into()
    };
    let mut lines = column![].spacing(2);
    // Screen pixels per picture pixel for the faces and cards: 1 up to
    // 150% display and UI scale, 2 from 175% (the owner's pick).
    let times = if widgets::pixel_scale() >= 1.75 - 1e-3 { 2.0 } else { 1.0 };
    // Each slot type drawn as the Brother tab draws it: a Brother's Noise
    // face, an Opponent Noise's or a server's card from the Brother screen.
    let face: Element<'a, Action> = match look.slot {
        BrotherSlot::Brother => {
            lines = lines
                .push(with_signs(names().into()))
                .push(caption(brothers::noise_label(lang, look.noise)));
            brothers::art(Some(cart), Art::Portrait, look.noise, times / widgets::pixel_scale())
        }
        BrotherSlot::OpponentNoise(_) => {
            lines = lines.push(with_signs(names().into())).push(caption(format!(
                "{} · {}",
                t!(lang, "brother-slot-opponent-noise"),
                brothers::noise_label(lang, look.noise)
            )));
            brothers::opponent_card_times(Some(cart), look.noise, times)
        }
        BrotherSlot::Server(server) => {
            lines = lines
                .push(with_signs(text(brothers::server_kind_label(lang, server >= FIRST_METEOR_SERVER)).size(TEXT_BODY).into()))
                .push(caption(brothers::server_level_label(lang, Some(cart), server)));
            brothers::access_card_times(Some(cart), server, times)
        }
        _ => {
            lines = lines.push(
                text(brothers::kind_label(lang, save.brother_kind(first)))
                    .size(TEXT_BODY)
                    .style(muted_text_style),
            );
            // As wide as a Brother's face (40 px), so the count before it
            // sits where a Brother row's does.
            Space::new().width(Length::Fixed(40.0 * times / widgets::pixel_scale())).into()
        }
    };
    if look.off_in_folder {
        lines = lines.push(caption(t!(lang, "sf3-overview-off-in-folder")));
    }
    // One column as wide as a Brother screen card (80 px) for the
    // Opponent Noise and server cards; Brothers and empty slots put the
    // count of slots the row stands for there, a Brother's face pushed to
    // its right edge, lined up with the cards' edge.
    // The cards are drawn whole (80 px), but their last columns are
    // transparent: a Brother's face ends where they visibly end.
    let (card_width, visible_width) = cart.access_card(false).map_or((80, 80), |p| {
        let visible = p
            .enumerate_pixels()
            .filter(|(_, _, px)| px.0[3] != 0)
            .map(|(x, _, _)| x + 1)
            .max()
            .unwrap_or(p.width());
        (p.width(), visible)
    });
    let scale = widgets::pixel_scale() / times;
    let column_width = Length::Fixed(card_width as f32 / scale);
    let face: Element<'a, Action> = match look.slot {
        BrotherSlot::OpponentNoise(_) | BrotherSlot::Server(_) => container(face).width(column_width).into(),
        _ => row![
            // The count halfway between the pane's edge (12 px of padding
            // before this column) and the face.
            Space::new().width(Fill),
            text(format!("{}×", slots.len())).size(TEXT_BODY),
            Space::new().width(Fill),
            Space::new().width(Length::Fixed(12.0)),
            face,
            Space::new().width(Length::Fixed((card_width - visible_width) as f32 / scale)),
        ]
        .width(column_width)
        .align_y(Alignment::Center)
        .into(),
    };
    let mut r = row![face, container(lines).width(Fill)]
        .spacing(10)
        .align_y(Alignment::Center);
    // The White Cards in one column whatever comes after them: the Megas
    // and Gigas in a fixed-width cell after, empty for an Opponent Noise.
    if let Some(cards) = look.white_card {
        // As far apart as the Folder strip's cards, their hover areas
        // meeting midway.
        let gap = (folder::strip_gap() * widgets::pixel_scale()).round() as u32;
        r = r.push(white_cards::art_grid_spaced(loaded, cards, gap, true));
    }
    // The Megas stacked, then the Gigas stacked beside them, as far apart
    // as the Folder strip's cards (the gaps their hover areas), so a
    // folder of several never squeezes them.
    let class_of = |c: u16| loaded.assets.chip(c as usize).map(|x| x.class());
    let megas: Vec<u16> = look.class_cards.iter().copied().filter(|&c| class_of(c) == Some(ChipClass::Mega)).collect();
    let gigas: Vec<u16> = look.class_cards.iter().copied().filter(|&c| class_of(c) == Some(ChipClass::Giga)).collect();
    let gap = folder::strip_gap();
    let both = !megas.is_empty() && !gigas.is_empty();
    let stack_of = |cards: &[u16], side: iced::Padding| -> Element<'a, Action> {
        let pads = hover_paddings(cards.len(), 1, 0.0, gap);
        column(cards.iter().zip(pads).map(|(&c, pad)| {
            class_icon(
                loaded,
                c,
                iced::Padding {
                    left: side.left,
                    right: side.right,
                    ..pad
                },
            )
        }))
        .into()
    };
    let between = hover_paddings(2, 2, gap, 0.0);
    let (before, after) = (between[0].right, between[1].left);
    let scale = widgets::pixel_scale();
    let card = (folder::chip_icon_box(loaded).0 * scale).round().max(1.0) / scale;
    let mut icons = row![].align_y(Alignment::Center);
    // Gigas keep the second column without Megas.
    if megas.is_empty() && !gigas.is_empty() {
        icons = icons.push(Space::new().width(Length::Fixed(card + gap)));
    }
    if !megas.is_empty() {
        icons = icons.push(stack_of(
            &megas,
            iced::Padding {
                right: if both { before } else { 0.0 },
                ..iced::Padding::ZERO
            },
        ));
    }
    if !gigas.is_empty() {
        icons = icons.push(stack_of(
            &gigas,
            iced::Padding {
                left: if both { after } else { 0.0 },
                ..iced::Padding::ZERO
            },
        ));
    }
    // As wide as a Mega and a Giga in every row, so the White Cards before
    // them line up from row to row.
    r = r.push(container(icons).width(Length::Fixed(2.0 * card + gap)));
    container(dimmed_if(r.into(), look.off_in_folder)).padding([4, 0]).width(Fill).into()
}

fn brothers_panel<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    cart: &rom::Assets,
    fold: &Fold,
) -> Element<'a, Action> {
    let mut groups: Vec<(Vec<usize>, BrotherLook)> = vec![];
    for slot in 1..=6 {
        let look = brother_look(loaded, save, cart, slot);
        match groups.iter_mut().find(|(_, l)| *l == look) {
            Some((slots, _)) => slots.push(slot),
            None => groups.push((vec![slot], look)),
        }
    }
    let mut list = column![].spacing(4);
    for (slots, look) in &groups {
        list = list.push(brother_row(lang, loaded, save, cart, slots, look));
    }
    // The tabs of what Brothers bring, before the chevron.
    let right = vec![
        go_to_with_icon(lang, t!(lang, "save-tab-white-cards"), Tab::WhiteCards),
        go_to_with_icon(lang, t!(lang, "save-tab-brother-folders"), Tab::BrotherFolders),
    ];
    panel(t!(lang, "save-tab-brothers"), None, list.into(), fold, BROTHERS_SECTION, Tab::Brothers, right)
}

/// The equipped folder's cards by picture only, then what battles add
/// to it, as the game's folder screen does: Mega Man's White Cards
/// (marked W) and each Brother card, drawn at the cards' scale; the ones
/// the folder screen has switched off dimmed.
fn folder_panel<'a>(
    lang: &LanguageIdentifier,
    loaded: &'a OpenSave,
    save: &Save,
    cart: &rom::Assets,
    editing: bool,
    fold: &Fold,
) -> Element<'a, Action> {
    let white_mark = folder::StripMark {
        label: "W",
        color: iced::Color::from_rgb8(0xfa, 0xfa, 0xfa),
        text: iced::Color::from_rgb8(0x79, 0x79, 0x79),
    };
    let mut extra: Vec<folder::StripItem> = vec![];
    // Switched off on the folder screen, they stay, dimmed.
    let white_off = !save.player_white_card_on();
    extra.extend(
        white_cards::set_cards(cart, save.profile_white_card(0))
            .into_iter()
            .filter(|&c| c != 0)
            .map(|c| folder::StripItem::Card(c as usize, Some(white_mark), white_off)),
    );
    // The Brother cards at the scale the cards' 72-pixel-wide pictures
    // are drawn at.
    let times = folder::chip_icon_box(loaded).0 * widgets::pixel_scale() / rom::CARD_PICTURE_SIZE.0 as f32;
    extra.extend(
        (1..=6)
            .filter_map(|slot| brothers::folder_card(cart, save, slot, times)),
    );
    let strip = folder::icon_strip(loaded, None, extra)
        .unwrap_or_else(|| caption(t!(lang, "sf3-overview-none")));
    // The shown folder's name after the title, as the Folder tab names it
    // ("Folder n" without one).
    let folder = save.equipped_folder();
    if editing {
        // While editing, the name is a picker of the four folders, as the
        // Folder tab's (Transformation Archive names red); picking one
        // equips it. Caption-size text, the padding making up the title's
        // taller line (both 1.3 line heights), so the head keeps its
        // height.
        let lines: Vec<_> = (0..NUM_FOLDERS).map(|f| folders::label(lang, save, Some(cart), f)).collect();
        // Its "E" a size smaller than the Folder tab's, to fit the small
        // field (owner, 2026-12-16).
        let width = crate::rich_pick_list::fit_width_down(&lines, TEXT_CAPTION, [0.0, 4.0], 1).max(FOLDER_PICKER_WIDTH);
        let picker = rich_pick_list_down(
            lines,
            folders::label(lang, save, Some(cart), folder),
            |f| Action::Game(Arc::new(EquipFolder(f))),
            width,
            [((TEXT_BODY - TEXT_CAPTION) * 1.3) / 2.0, 4.0],
            TEXT_CAPTION,
            1,
        );
        let head = row![
            tab_title(t!(lang, "sf3-overview-folders"), Tab::Folder),
            picker,
        ]
            .spacing(8)
            .align_y(Alignment::Center);
        let head = vec![head.into(), go_to(lang, t!(lang, "save-tab-folder"), Tab::Folder)];
        return panel_with_head(head, strip, fold, FOLDER_SECTION, vec![]);
    }
    let name = text(folders::name(lang, save, folder)).size(TEXT_CAPTION);
    // A Transformation Archive folder's name is red, as on the Folder tab.
    let name: Element<'a, Action> = match folders::name_color(save, folder) {
        Some(color) => name.style(move |theme: &iced::Theme| iced::widget::text::Style { color: Some(color(theme)) }).into(),
        None => name.style(muted_text_style).into(),
    };
    // Its Transformation Archive after it in brackets, the archive's name
    // red, as in the Folder tab's picker.
    let name: Element<'a, Action> = match folders::archive_name(save, Some(cart), folder) {
        Some(archive) => row![
            name,
            text(" [").size(TEXT_CAPTION).style(muted_text_style),
            text(archive).size(TEXT_CAPTION).style(|theme: &iced::Theme| iced::widget::text::Style {
                color: Some(folders::transformation_archive_color(theme)),
            }),
            text("]").size(TEXT_CAPTION).style(muted_text_style),
        ]
        .into(),
        None => name,
    };
    // Titled "Folder", as the Folder tab, its button naming the
    // Folder tab.
    let head = row![
        tab_title(t!(lang, "sf3-overview-folders"), Tab::Folder),
        caption_on_baseline(name),
    ]
    .spacing(8)
    .align_y(Alignment::Start);
    let head = vec![head.into(), go_to(lang, t!(lang, "save-tab-folder"), Tab::Folder)];
    panel_with_head(head, strip, fold, FOLDER_SECTION, vec![])
}

fn body<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    editing: bool,
    shown: bool,
    inverted: bool,
    collapsed: u8,
) -> Element<'a, Action> {
    let (Some(save), Some(cart)) = (save_of(loaded), cart_of(loaded)) else {
        return placeholder(t!(lang, "save-empty"));
    };
    // Side by side while each column gets its least width, else every
    // section in one column (the in-battle setup review is narrow), in
    // the owner's order: Player, Brothers, Folders, Abilities & Noise
    // Cards, Purposes.
    iced::widget::responsive(move |size| {
        let param = save.param(cart);
        let fold = Fold { lang, collapsed };
        let profile = profile_panel(lang, loaded, save, cart, &param, editing);
        let folder = folder_panel(lang, loaded, save, cart, editing, &fold);
        let abilities = abilities_frame(lang, loaded, shown, inverted, &fold);
        let brothers = brothers_panel(lang, loaded, save, cart, &fold);
        let purposes = purpose_panel(lang, loaded, save, cart, &fold);
        if size.width >= 2.0 * OVERVIEW_COLUMN_MIN_WIDTH + style::PANE_GAP {
            let left = column![profile, folder, abilities]
                .spacing(style::PANE_GAP)
                .width(Length::FillPortion(1));
            let right = column![brothers, purposes]
                .spacing(style::PANE_GAP)
                .width(Length::FillPortion(1));
            row![left, right]
                .spacing(style::PANE_GAP)
                .width(Fill)
                .align_y(Alignment::Start)
                .into()
        } else {
            column![profile, brothers, folder, abilities, purposes]
                .spacing(style::PANE_GAP)
                .width(Fill)
                .into()
        }
    })
    .height(Length::Shrink)
    .into()
}

/// The least width of an Overview column side by side: the Brothers
/// head (title, two Go to buttons, chevron) and a Brother row (card
/// column, name, White Cards, Mega and Giga) whole, nothing cut off.
const OVERVIEW_COLUMN_MIN_WIDTH: f32 = 480.0;

/// `inverted`: the Noise Cards tab's "Invert Noise Card name and effect" tick;
/// `collapsed`: the hidden sections ([`State::overview_collapsed`]).
pub fn render<'a>(
    lang: &'a LanguageIdentifier,
    loaded: &'a OpenSave,
    shown: bool,
    inverted: bool,
    collapsed: u8,
) -> Element<'a, Action> {
    body(lang, loaded, false, shown, inverted, collapsed)
}

/// While editing, the Mega Weapon is picked here; the rest is edited on
/// its own tab. The editor gets the whole height with no scrollable
/// around it (unlike the view), so it brings its own.
pub fn render_edit<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, state: &'a State) -> Element<'a, Action> {
    if let Some(edit) = state.editing.as_ref().filter(|e| e.overview_hp_memory) {
        return hp_memory_page(lang, loaded, edit);
    }
    let overview: Element<'a, Action> = scrollable(widgets::scroll_snap(body(
        lang,
        loaded,
        true,
        state.overview_abilities_shown,
        state.noise_card_inverted,
        state.overview_collapsed,
    )))
        .style(widgets::chunky_scrollable)
        .spacing(style::PANE_GAP)
        .width(Fill)
        .height(Fill)
        .into();
    // The Link Power screen, over the Overview.
    let screen = state
        .editing
        .as_ref()
        .filter(|e| e.link_power_page)
        .map(|edit| crate::link_power::page(lang, loaded, edit));
    crate::link_power::over(overview, screen)
}

/// The HP Memory screen (editing): how many HP Memories of each kind are
/// collected and the base MAX HP they make (100, plus 10 per HPMem10 and
/// 20 per HPMem20, at most 1000), with a button back to the Overview, as
/// the Brother tab's pages.
fn hp_memory_page<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, edit: &'a EditState) -> Element<'a, Action> {
    let (Some(save), Some(cart)) = (save_of(loaded), cart_of(loaded)) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let header = row![
        iced::widget::button(text(format!("← {}", t!(lang, "sf3-overview-hp-memory-back"))).size(TEXT_BODY))
            .on_press(Action::OverviewHpMemory(false))
            .padding(style::CONTROL_PADDING)
            .style(widgets::neutral),
        text(t!(lang, "sf3-overview-hp-memory")).size(TEXT_BODY),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    let field = |label: String, hint: String, input: Element<'a, Action>| -> Element<'a, Action> {
        row![
            column![text(label).size(TEXT_BODY), caption(hint)].spacing(2).width(Length::Fixed(HP_MEMORY_LABEL_WIDTH)),
            input
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
    };
    let mut fields = column![].spacing(12);
    for kind in 0..NUM_HP_MEMORY_KINDS {
        let name = cart
            .hp_memory_name(kind)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("{:#06x}", 0x2800 + kind));
        let hint = t!(
            lang,
            "sf3-overview-hp-memory-hint",
            hp = HP_MEMORY_HP[kind] as i64,
            max = MAX_HP_MEMORIES as i64
        );
        let input = edit_number_field(
            HP_MEMORY_FIELD_KEY + kind as u32,
            save.hp_memories(kind) as u32,
            MAX_HP_MEMORIES as u32,
            edit,
            Length::Fixed(80.0),
            move |count| Action::Game(Arc::new(SetHpMemories(kind, count as u8))),
        );
        fields = fields.push(field(name, hint, input));
    }
    let total = |label: String, hint: String, value: u32| {
        field(label, hint, text(value.to_string()).size(TEXT_BODY + 8.0).into())
    };
    fields = fields.push(total(
        t!(lang, "sf3-overview-hp-memory-base"),
        t!(lang, "sf3-overview-hp-memory-base-hint"),
        save.base_hp(),
    ));
    editor_pane(
        container(header).width(Fill).padding(style::HEADER_PADDING),
        container(fields).width(Fill).padding([8, 12]),
    )
}

/// The HP Memory screen's label column.
const HP_MEMORY_LABEL_WIDTH: f32 = 220.0;
/// Its number fields' keys (each field's own, for its emptied state),
/// apart from the Brother pages' (profile * 8 + field).
const HP_MEMORY_FIELD_KEY: u32 = 0x2800;

/// The play time fields' keys: hours, minutes, seconds.
const PLAY_TIME_FIELD_KEY: u32 = 0x2810;
const ZENNY_FIELD_KEY: u32 = 0x2818;
/// The clock's top hour: [`MAX_PLAY_TIME`] ticks are 999:59:59.99.
const MAX_PLAY_HOURS: u32 = MAX_PLAY_TIME / (3600 * PLAY_TIME_TICKS_PER_SECOND);
/// A lit star, the title screen's gold.
const STAR_LIT: iced::Color = iced::Color::from_rgb(0.97, 0.78, 0.19);

/// The bar above the tabs on the Overview: the play time and the main
/// menu's 8 stars, both editable while editing (the stars as toggles,
/// each naming what lights it).
pub(crate) fn bar_controls<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    cart: Option<&rom::Assets>,
    edit: Option<&EditState>,
) -> Element<'a, Action> {
    let mut bar = sango_gamesupport_common_ui::editor::view::wrap_bar().spacing(16.0);
    if let Some(ticks) = save.play_time() {
        let per_hour = 3600 * PLAY_TIME_TICKS_PER_SECOND;
        let per_minute = 60 * PLAY_TIME_TICKS_PER_SECOND;
        // Hours and minutes, as the game's menu shows it (no seconds).
        let (h, m) = (ticks / per_hour, ticks % per_hour / per_minute);
        let label = caption(t!(lang, "sf3-play-time"));
        let clock: Element<'a, Action> = match edit {
            Some(edit) => {
                // Each field keeps the other and the ticks under a minute.
                let set = move |part: usize| {
                    move |v: u32| {
                        let (h, m) = if part == 0 { (v, m) } else { (h, v) };
                        Action::Game(Arc::new(SetPlayTime(h * per_hour + m * per_minute + ticks % per_minute)))
                    }
                };
                row![
                    edit_number_field(PLAY_TIME_FIELD_KEY, h, MAX_PLAY_HOURS, edit, Length::Fixed(64.0), set(0)),
                    text(":").size(TEXT_BODY),
                    crate::boss_records::two_digit_field(PLAY_TIME_FIELD_KEY + 1, m, 59, edit, set(1)),
                ]
                .spacing(4)
                .align_y(Alignment::Center)
                .into()
            }
            None => text(format!("{h}:{m:02}")).size(TEXT_BODY).into(),
        };
        let time = row![label, clock].spacing(8).align_y(Alignment::Center);
        bar = bar.push(iced::widget::tooltip(
            time,
            container(text(t!(lang, "sf3-play-time-tip")).size(TEXT_CAPTION)).padding(6).style(tooltip_style),
            iced::widget::tooltip::Position::Bottom,
        ));
    }
    // The Zenny, before the marks: a number field while editing.
    let zenny: Element<'a, Action> = match edit {
        Some(edit) => edit_number_field(ZENNY_FIELD_KEY, save.zenny(), MAX_ZENNY, edit, Length::Fixed(88.0), |z| {
            Action::Game(Arc::new(SetZenny(z)))
        }),
        None => text(save.zenny().to_string()).size(TEXT_BODY).into(),
    };
    bar = bar.push(
        row![caption(t!(lang, "sf3-zenny")), zenny]
            .spacing(8)
            .align_y(Alignment::Center),
    );
    let version = save.version();
    let mark = |star: MainMenuStar| -> Element<'a, Action> {
        let lit = save.main_menu_star(star);
        let icon = title_mark(cart, star, lit);
        let inner: Element<'a, Action> = if edit.is_some() {
            iced::widget::button(icon)
                .on_press(Action::Game(Arc::new(SetMainMenuStar(star, !lit))))
                .padding(0)
                .style(widgets::flat)
                .into()
        } else {
            container(icon).into()
        };
        iced::widget::tooltip(
            inner,
            container(text(star_label(lang, star, version)).size(TEXT_CAPTION)).padding(6).style(tooltip_style),
            iced::widget::tooltip::Position::Bottom,
        )
        .into()
    };
    // The top row (gold), then the bottom row (silver), a gap between.
    // Taller than the bar's controls, they bleed into its padding rather
    // than make it taller.
    let marks_row = |bottom: bool| {
        sango_gamesupport_common_ui::editor::view::bleed(
            iced::widget::Row::with_children(
                MAIN_MENU_STARS.iter().filter(|s| s.bottom_row() == bottom).map(|&s| mark(s)),
            )
            .spacing(2)
            .align_y(Alignment::Center),
            crate::BAR_CONTROL_HEIGHT,
        )
    };
    let count = MAIN_MENU_STARS.iter().filter(|&&s| save.main_menu_star(s)).count();
    // The caption stays with the top row; the bottom row follows it as
    // close as the marks are to each other, and wraps by itself.
    bar = bar.push(
        sango_gamesupport_common_ui::editor::view::wrap_bar()
            .spacing(2.0)
            .push(
                row![
                    // As tall as the play time's line and centered the same
                    // way, so both captions sit on one line.
                    row![caption(t!(lang, "sf3-main-menu-stars", count = count as i64))]
                        .height(Length::Fixed(TEXT_BODY * 1.3))
                        .align_y(Alignment::Center),
                    marks_row(false),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .push(marks_row(true)),
    );
    bar.into()
}

/// Not obtained, a mark is drawn at this opacity.
const MARK_DIMMED: f32 = 0.3;

/// A title screen mark as the cart draws it (the stars 32x32, the version
/// emblem cropped to its pixels), one screen pixel per sprite pixel,
/// dimmed when not obtained; a plain star when the cart's files don't
/// decode. Made once per picture and kept.
pub(crate) fn title_mark<'a>(cart: Option<&rom::Assets>, star: MainMenuStar, lit: bool) -> Element<'a, Action> {
    use iced::widget::image;
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    static HANDLES: LazyLock<Mutex<HashMap<Vec<u8>, (u32, u32, image::Handle)>>> = LazyLock::new(Default::default);
    let Some(picture) = cart.and_then(|c| c.title_mark(star)) else {
        let icon = lucide_icons::Icon::Star.widget().size(TEXT_BODY + 2.0);
        let icon = if lit { icon.color(STAR_LIT) } else { icon.style(muted_text_style) };
        return container(icon).padding(2).into();
    };
    let (w, h, handle) = HANDLES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(picture.as_raw().clone())
        .or_insert_with(|| {
            let crop = opaque_crop(picture);
            (crop.width(), crop.height(), image::Handle::from_rgba(crop.width(), crop.height(), crop.into_raw()))
        })
        .clone();
    let scale = 1.0 / widgets::pixel_scale();
    widgets::pixel_snap(
        image(handle)
            .width(Length::Fixed(w as f32 * scale))
            .height(Length::Fixed(h as f32 * scale))
            .filter_method(image::FilterMethod::Nearest)
            .opacity(if lit { 1.0 } else { MARK_DIMMED }),
    )
}

/// A picture cut to the box of its non-transparent pixels.
fn opaque_crop(picture: &rom::Picture) -> rom::Picture {
    let opaque = |x: u32, y: u32| picture.get_pixel(x, y).0[3] != 0;
    let (w, h) = picture.dimensions();
    let xs: Vec<u32> = (0..w).filter(|&x| (0..h).any(|y| opaque(x, y))).collect();
    let ys: Vec<u32> = (0..h).filter(|&y| (0..w).any(|x| opaque(x, y))).collect();
    match (xs.first(), xs.last(), ys.first(), ys.last()) {
        (Some(&l), Some(&r), Some(&t), Some(&b)) => {
            ::image::imageops::crop_imm(picture, l, t, r - l + 1, b - t + 1).to_image()
        }
        _ => picture.clone(),
    }
}

/// What lights a main menu star, with its flags.
fn star_label(lang: &LanguageIdentifier, star: MainMenuStar, version: Version) -> String {
    let flags = star
        .flags(version)
        .iter()
        .map(|f| format!("{f:#05X}").replace("0X", "0x"))
        .collect::<Vec<_>>()
        .join(", ");
    let key = match star {
        MainMenuStar::Emblem if version == Version::BlackAce => "sf3-star-emblem-ba",
        MainMenuStar::Emblem => "sf3-star-emblem-rj",
        MainMenuStar::StandardComplete => "sf3-star-s-comp",
        MainMenuStar::MegaComplete => "sf3-star-m-comp",
        MainMenuStar::GigaComplete => "sf3-star-g-comp",
        MainMenuStar::Sirius => "sf3-star-ss",
        MainMenuStar::AceJoker => "sf3-star-aj",
        MainMenuStar::Sigma => "sf3-star-sigma",
        MainMenuStar::Rogue => "sf3-star-rogue",
    };
    sango_gamesupport_common_ui::i18n::t_args(lang, key, &[("flags", flags.into())])
}

/// The tab as text: the profile, the Param box, the Mega Weapon, the
/// abilities, Noise Cards, Purposes and Brothers.
pub fn as_text(lang: &LanguageIdentifier, loaded: &OpenSave) -> Option<String> {
    let (save, cart) = (save_of(loaded)?, cart_of(loaded)?);
    let param = save.param(cart);
    let joker = abilities::joker(save);
    let mut out = String::new();
    out.push_str(&format!(
        "{}\t{}\t{}\n",
        save.profile_text(0, ProfileText::Name),
        brothers::noise_label(lang, save.profile_noise(0)),
        brothers::version_label(lang, save.profile_version(0)),
    ));
    out.push_str(&format!("{}\t{}\n", t!(lang, "sf3-overview-max-hp"), param.max_hp));
    out.push_str(&format!(
        "{} {}\t{} {}\n",
        t!(lang, "sf3-overview-mega"),
        param.mega,
        t!(lang, "sf3-overview-giga"),
        param.giga
    ));
    if let Some(id) = param.support {
        out.push_str(&format!(
            "{}\t{}\n",
            t!(lang, "sf3-overview-support"),
            card_name(loaded, id)
        ));
    }
    let lines: Vec<String> = param
        .abilities
        .iter()
        .filter(|a| !a.noise || param.noise_on)
        .map(|a| abilities::name(cart, joker, a.id))
        .collect();
    out.push_str(&format!("{}\n", lines.join(", ")));
    if let Some(w) = cart.mega_weapon(save.mega_weapon()) {
        out.push_str(&format!(
            "{}\t{}\t{}/{}/{}\n",
            t!(lang, "sf3-overview-mega-weapon"),
            w.name,
            w.attack,
            w.rapid,
            w.charge
        ));
    }
    out.push('\n');
    out.push_str(&abilities::as_text(loaded).unwrap_or_default());
    if let Some(noise) = noise_cards::as_text(lang, loaded) {
        out.push('\n');
        out.push_str(&noise);
    }
    if let Some(p) = purpose::as_text(lang, loaded) {
        out.push('\n');
        out.push_str(&p);
    }
    out.push('\n');
    for slot in 1..=6 {
        let name = save.profile_text(slot, ProfileText::Name);
        out.push_str(&format!(
            "{}\t{}\t{}\n",
            t!(lang, "brother-slot", slot = slot as i64),
            if save.brother_kind(slot) == REAL_BROTHER {
                name
            } else {
                brothers::kind_label(lang, save.brother_kind(slot))
            },
            brothers::noise_label(lang, save.profile_noise(slot)),
        ));
    }
    Some(out)
}
