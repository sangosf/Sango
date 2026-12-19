//! The Folder tab's controls, in the empty left side of the bar above
//! the tabs: a dropdown of the save's four folders, whose pick the shared
//! folder view shows and edits. In edit mode the bar also renames the
//! folder, equips it, and marks it as a Transformation Archive folder,
//! which the game doesn't let you edit or hold to the folder rules. A
//! folder holding a Transformation Archive shows the archive's cards with
//! a "Replaced by" note, and a "Show original cards" tick for the save's
//! own cards under it ([`FIRST_OWN_CARDS_FOLDER`]). The
//! Brother Folders tab's bar turns on Advanced Mode, which then picks the
//! Brother.

use std::sync::Arc;

use iced::widget::{button, checkbox, container, row, text, tooltip};
use iced::{Alignment, Element, Length};
use sweeten::widget::{pick_list, text_input};
use sango_gamesupport_common_ui::editor::loaded::OpenSave;
use sango_gamesupport_common_ui::editor::view::{folder_group_tick, wrap_bar, Action, Tab};
use sango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use sango_gamesupport_common_ui::t;
use sango_gamesupport_common_ui::widgets::{self, muted_text_style};
use lucide_icons::Icon;
use sango_gamesupport_common_ui::editor::view::brother_clipboard;
use sango_gamesupport_sf3_dataview::edit::{
    EquipFolder, PasteBrother, PutBrothersOnTeam, SetFolderArchive, SetFolderChecked, SetFolderName,
};
use sango_gamesupport_sf3_dataview::save::{
    view_folder, ProfileText, Save, Version, FIRST_BROTHER_FOLDER, FIRST_OWN_CARDS_FOLDER, NUM_ARCHIVE_FOLDERS,
    NUM_BROTHER_FOLDERS, NUM_FOLDERS,
};
use unic_langid::LanguageIdentifier;

use crate::rich_pick_list::{fit_width, rich_pick_list, Span, ThemeColor};
use sango_gamesupport_sf3_dataview::rom;

const PICKER_WIDTH: f32 = 210.0;
const NAME_FIELD_WIDTH: f32 = 130.0;
/// Folder 4 (entry 0x3003): the game never lets you edit it, whatever
/// its flag says.
const NEVER_EDITABLE: usize = 3;

/// One line of the dropdown: two folders can share a name.
#[derive(Clone, PartialEq, Eq)]
struct Choice {
    folder: usize,
    label: String,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// The color of a Transformation Archive folder's name, in the folder
/// picker and on the Overview: #d34949 in light mode; in dark mode
/// #f25c5c, the same hue lighter and more saturated (about 5:1 on
/// #202020, where #d34949 gets about 3.8:1).
pub(crate) fn transformation_archive_color(theme: &iced::Theme) -> iced::Color {
    if theme.extended_palette().is_dark {
        iced::Color::from_rgb8(0xf2, 0x5c, 0x5c)
    } else {
        iced::Color::from_rgb8(0xd3, 0x49, 0x49)
    }
}

/// Whether the Folder tab's pick (`folder`, else the equipped one) shows a
/// Transformation Archive's cards rather than the save's.
/// Whether the shown folder (`folder`, else the equipped one) is marked
/// as a Transformation Archive folder.
pub(crate) fn marked_as_archive(loaded: &OpenSave, folder: Option<usize>) -> bool {
    let Some(save) = crate::abilities::save_of(loaded) else {
        return false;
    };
    let shown = folder.filter(|&f| f < FIRST_OWN_CARDS_FOLDER + NUM_FOLDERS).unwrap_or(save.equipped_folder());
    !save.folder_checked(view_folder(shown).0)
}

pub(crate) fn shows_archive(loaded: &OpenSave, folder: Option<usize>) -> bool {
    let Some(save) = crate::abilities::save_of(loaded) else {
        return false;
    };
    let shown = folder.filter(|&f| f < FIRST_OWN_CARDS_FOLDER + NUM_FOLDERS).unwrap_or(save.equipped_folder());
    let archives = archives(crate::abilities::cart_of(loaded));
    matches!(view_folder(shown), (f, false) if save.folder_archive_loaded(f, archives).is_some())
}

/// The Transformation Archives of the loaded cart, none without one.
pub(crate) fn archives(cart: Option<&rom::Assets>) -> &[rom::Archive] {
    cart.map_or(&[], rom::Assets::archives)
}

/// A folder's name, or "Folder n" for one without.
pub(crate) fn name(lang: &LanguageIdentifier, save: &Save, folder: usize) -> String {
    match save.folder_name(folder) {
        name if name.is_empty() => t!(lang, "sf3-folder-n", folder = folder as i64 + 1),
        name => name,
    }
}

/// The color a folder's name is drawn in: red for a folder marked as a
/// Transformation Archive folder that holds no archive, else the text's
/// own (with an archive, only the archive's name is red).
pub(crate) fn name_color(save: &Save, cart: Option<&rom::Assets>, folder: usize) -> Option<ThemeColor> {
    (!save.folder_checked(folder) && save.folder_archive_loaded(folder, archives(cart)).is_none())
        .then_some(transformation_archive_color as ThemeColor)
}

/// The name of the archive the folder holds, in the loaded cart's
/// language.
pub(crate) fn archive_name(save: &Save, cart: Option<&rom::Assets>, folder: usize) -> Option<String> {
    Some(save.folder_archive_loaded(folder, archives(cart))?.name.clone())
}

/// A folder's line in the picker: the folder list's "E" on the equipped
/// one, its name, then the archive it holds in brackets and red. Without
/// the cart's "E" the equipped one ends in " (Equipped)" instead. The
/// Overview's folder picker uses it too.
/// [`crate::brothers::cart_handle`] keys of the folder screen's EQUIPD
/// label (on 1, off 0) and the folder list's "E".
const EQUIPPED_LABEL_KEY: u8 = 40;
const EQUIPPED_FOLDER_KEY: u8 = 41;

pub(crate) fn label(lang: &LanguageIdentifier, save: &Save, cart: Option<&rom::Assets>, folder: usize) -> Vec<Span> {
    let mut line = vec![];
    // The equipped folder's name follows the folder list's "E", as the
    // game's does (owner, 2026-12-15); the others' get no room for it.
    let mut marked = false;
    if folder == save.equipped_folder() {
        if let Some(mark) = cart.and_then(|c| crate::brothers::cart_handle(c, (EQUIPPED_FOLDER_KEY, 0), |c| c.equipped_folder_mark().cloned())) {
            line.push(Span { text: String::new(), color: None, picture: Some(mark) });
            line.push(Span::plain(" "));
            marked = true;
        }
    }
    line.push(Span { text: name(lang, save, folder), color: name_color(save, cart, folder), picture: None });
    if let Some(archive) = archive_name(save, cart, folder) {
        line.push(Span::plain(" ["));
        line.push(Span { text: archive, color: Some(transformation_archive_color), picture: None });
        line.push(Span::plain("]"));
    }
    if folder == save.equipped_folder() && !marked {
        line.push(Span::plain(format!(" ({})", t!(lang, "sf3-folder-equipped"))));
    }
    line
}

/// The marked folder's archive: "No Archive" (entry +2 = 1, only
/// marked) or one of the 30, their names red as in the folder picker.
fn archive_picker<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    cart: Option<&rom::Assets>,
    folder: usize,
) -> Element<'a, Action> {
    let ids: Vec<u16> = (0..rom::NUM_ARCHIVES as u16).map(|k| rom::FIRST_ARCHIVE_ID + k).collect();
    let archive_label = |id: u16| {
        let name = cart
            .and_then(|c| c.archive(id))
            .map(|a| a.name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("0x{id:04X}"));
        vec![Span { text: name, color: Some(transformation_archive_color), picture: None }]
    };
    let mut lines = vec![vec![Span::plain(t!(lang, "sf3-folder-no-archive"))]];
    lines.extend(ids.iter().map(|&id| archive_label(id)));
    let held = save.folder_archive(folder);
    let selected = ids.iter().position(|&id| id == held).map_or(0, |i| i + 1);
    let shown = lines[selected].iter().map(|s| Span { text: s.text.clone(), color: s.color, picture: s.picture.clone() }).collect();
    let padding = style::CONTROL_PADDING;
    let width = fit_width(&lines, TEXT_BODY, padding);
    rich_pick_list(
        lines,
        shown,
        move |i| {
            let id = if i == 0 { 1 } else { ids[i - 1] };
            Action::Game(Arc::new(SetFolderArchive(folder, id)))
        },
        width,
        padding,
        TEXT_BODY,
    )
}

/// A game switch's tick for a tab's bar (the Purpose Card's and Noise
/// Cards' "Turned On", Mega Man's White Card's), like the Brother Folders'
/// Advanced Mode tick, with what it does on hover. It changes the save,
/// so only while editing.
/// Why the player's folder editor can't take `id` though the card table
/// has it: one of the GX cards the game never gave out, or a Giga of the
/// other version (shown, grayed out, so it can be found). None for the
/// rest; Brother folders go by their Brother (see `brother_folders`).
pub fn unobtainable_reason(lang: &LanguageIdentifier, loaded: &OpenSave, folder_idx: usize, id: usize) -> Option<String> {
    use sango_gamesupport_sf3_dataview::save::FIRST_BROTHER_FOLDER;
    // A folder marked as a Transformation Archive folder isn't checked:
    // it may hold either version's cards and unobtainable ones (owner,
    // 2026-12-16).
    if loaded.save.view_chips(loaded.assets.as_ref()).is_some_and(|v| !v.folder_checked(folder_idx)) {
        return None;
    }
    if crate::abilities::cart_of(loaded).is_some_and(|cart| cart.never_obtainable(id)) {
        return Some(t!(lang, "sf3-card-never-obtainable"));
    }
    if folder_idx >= FIRST_BROTHER_FOLDER {
        return None;
    }
    let (save, cart) = (crate::abilities::save_of(loaded)?, crate::abilities::cart_of(loaded)?);
    let version = cart.exclusive_giga_version(id)?;
    (version != save.version())
        .then(|| t!(lang, "sf3-card-version-only", version = crate::brothers::version_label(lang, version)))
}

/// A tooltip that follows the pointer: snapped whole, its wrapped lines
/// whole screen pixels apart, so none jiggles against the others as it
/// moves (the card flyout's fix).
fn follow_tip<'a>(tip: String) -> Element<'a, Action> {
    widgets::pixel_snap(
        container(text(tip).size(TEXT_CAPTION).line_height(widgets::whole_line_height(TEXT_CAPTION)))
            .padding(8)
            .style(widgets::tooltip_chrome),
    )
}

pub fn switch_control<'a>(
    label: String,
    on: bool,
    editing: bool,
    tip: String,
    edit: impl Fn(bool) -> Action + 'a,
) -> Element<'a, Action> {
    let mut tick = checkbox(on)
        .label(label)
        .size(TEXT_BODY)
        .text_size(TEXT_BODY)
        .style(widgets::chunky_checkbox);
    if editing {
        tick = tick.on_toggle(edit);
    }
    tooltip(
        tick,
        follow_tip(tip),
        tooltip::Position::FollowCursor,
    )
    .gap(8)
    .into()
}

/// The Brother tab's bar, editing: a button that puts every real Brother
/// on Mega Man's team, grayed out when they all are or he has no team
/// name, its tooltip saying which; then one that pastes the copied
/// Brother over all six slots, grayed out with nothing copied (a 4th BCD
/// Access Port is left out).
pub fn brother_team_control<'a>(lang: &LanguageIdentifier, save: &Save, editing: bool) -> Element<'a, Action> {
    if !editing {
        return iced::widget::Space::new().into();
    }
    let off_team = save.brothers_off_team();
    let has_team = !save.profile_text(0, ProfileText::Team).is_empty();
    let tip = if !has_team {
        t!(lang, "sf3-brothers-to-team-no-name")
    } else if off_team.is_empty() {
        t!(lang, "sf3-brothers-to-team-done")
    } else {
        t!(lang, "sf3-brothers-to-team-tip")
    };
    let put = button(text(t!(lang, "sf3-brothers-to-team")).size(TEXT_BODY))
        .padding(style::CONTROL_PADDING)
        .style(widgets::neutral)
        .on_press_maybe((has_team && !off_team.is_empty()).then(|| Action::Game(Arc::new(PutBrothersOnTeam))));
    let put = tooltip(
        put,
        follow_tip(tip),
        tooltip::Position::FollowCursor,
    )
    .gap(8);
    // The copied Brother over every slot, the ones it can go in.
    let paste = brother_clipboard().and_then(|copy| {
        let slots: Vec<usize> = (1..=6).filter(|&s| save.can_paste_brother(s, &copy)).collect();
        (!slots.is_empty()).then(|| Action::Game(Arc::new(PasteBrother(slots, copy))))
    });
    let paste = button(
        row![
            Icon::ClipboardPaste.widget().size(TEXT_BODY),
            text(t!(lang, "sf3-brothers-paste-all")).size(TEXT_BODY)
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding(style::CONTROL_PADDING)
    .style(widgets::neutral)
    .on_press_maybe(paste);
    wrap_bar().spacing(12.0).push(put).push(paste).into()
}

/// The Brother Folders tab's bar: the Advanced Mode tick and, with it on,
/// which Brother's folder `folder` shows.
pub fn brother_controls<'a>(lang: &LanguageIdentifier, folder: Option<usize>, advanced: bool) -> Element<'a, Action> {
    let mode = checkbox(advanced)
        .label(t!(lang, "sf3-brother-folders-advanced-mode"))
        .on_toggle(Action::SetBrotherFoldersAdvanced)
        .size(TEXT_BODY)
        .text_size(TEXT_BODY)
        .style(widgets::chunky_checkbox);
    let mut controls = wrap_bar().spacing(12.0).push(mode);
    if !advanced {
        return container(controls).padding([0.0, 6.0]).into();
    }
    let choices: Vec<Choice> = (0..NUM_BROTHER_FOLDERS)
        .map(|brother| Choice {
            folder: FIRST_BROTHER_FOLDER + brother,
            label: t!(lang, "sf3-folder-brother-n", brother = brother as i64 + 1),
        })
        .collect();
    let current = choices.iter().find(|c| Some(c.folder) == folder).cloned();
    let picker = pick_list(choices, current, |c: Choice| Action::ShowFolder(c.folder))
        .padding(style::CONTROL_PADDING)
        .text_size(TEXT_BODY)
        .width(Length::Fixed(PICKER_WIDTH))
        .style(widgets::chunky_pick_list);
    controls = controls.push(picker);
    container(controls).padding([0.0, 6.0]).into()
}

/// The bar's controls for the shown folder (`folder`, else the equipped
/// one). `editing` adds what changes it; viewing, the "Group by card"
/// tick follows the pick, then the ticks that show the White Cards and
/// the Brother cards after the folder's (owner, 2026-12-14).
pub fn controls<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    folder: Option<usize>,
    editing: bool,
    state: &sango_gamesupport_common_ui::editor::view::State,
    loaded: &OpenSave,
) -> Element<'a, Action> {
    let equipped = save.equipped_folder();
    // The own-cards view of a folder is that folder in the picker.
    let (folder, own_cards) = match folder.map(view_folder) {
        Some((f, own)) if f < NUM_FOLDERS => (f, own),
        _ => (equipped, false),
    };
    let checked = save.folder_checked(folder);
    let cart = crate::abilities::cart_of(loaded);
    let archive = archive_name(save, cart, folder);

    let lines: Vec<Vec<Span>> = (0..NUM_FOLDERS).map(|f| label(lang, save, cart, f)).collect();
    let picker_padding = style::CONTROL_PADDING;
    let width = fit_width(&lines, TEXT_BODY, picker_padding).max(PICKER_WIDTH);
    let picker = rich_pick_list(
        lines,
        label(lang, save, cart, folder),
        Action::ShowFolder,
        width,
        picker_padding,
        TEXT_BODY,
    );

    let mut controls = wrap_bar().spacing(12.0).push(picker);
    let tick = |on: bool, label: String, toggle: fn(bool) -> Action| {
        checkbox(on)
            .label(label)
            .on_toggle(toggle)
            .size(TEXT_BODY)
            .text_size(12)
            .style(widgets::chunky_checkbox)
    };
    // The ticks that show the White Cards and the Brother cards after
    // the folder's, viewing (the editor has its own, on its Mega / Giga
    // line).
    let show_ticks = || {
        [
            tick(
                state.folder_show_white_cards,
                t!(lang, "sf3-folder-show-white-cards"),
                Action::ToggleFolderShowWhiteCards,
            ),
            tick(
                state.folder_show_brother_cards,
                t!(lang, "sf3-folder-show-brother-cards"),
                Action::ToggleFolderShowBrotherCards,
            ),
        ]
    };
    if !editing {
        controls = controls.push(folder_group_tick(lang, state.folder_grouped));
        for t in show_ticks() {
            controls = controls.push(t);
        }
    }
    if editing {
        let name_red = name_color(save, cart, folder);
        controls = controls
            // The "Name" label and its field are one part: they wrap together.
            .push(
                row![
                    text(t!(lang, "sf3-folder-name")).size(TEXT_BODY),
                    text_input("", &save.folder_name(folder))
                        .on_input(move |s| Action::Game(Arc::new(SetFolderName(folder, s))))
                        .padding(style::CONTROL_PADDING)
                        .size(TEXT_BODY)
                        .width(Length::Fixed(NAME_FIELD_WIDTH))
                        // A Transformation Archive folder's name is red here too.
                        .style(move |theme: &iced::Theme, status| {
                            let mut style = widgets::chunky_text_input(theme, status);
                            if let Some(color) = name_red {
                                style.value = color(theme);
                            }
                            style
                        }),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            )
            // Built as the Edit and Play buttons are (icon, label, the
            // shared padding), so it is exactly as tall; yellow as Play is.
            .push(widgets::labeled_icon_button_maybe(
                lucide_icons::Icon::FolderCheck,
                t!(lang, "sf3-folder-equip"),
                (folder != equipped).then(|| Action::Game(Arc::new(EquipFolder(folder)))),
                style::CONTROL_PADDING,
                widgets::primary_button,
            ))
            .push(
                tooltip(
                    checkbox(!checked)
                        .label(t!(lang, "sf3-folder-transformation-archive"))
                        .on_toggle(move |marked| Action::Game(Arc::new(SetFolderChecked(folder, !marked))))
                        .size(TEXT_BODY)
                        .text_size(TEXT_BODY)
                        .style(widgets::chunky_checkbox),
                    follow_tip(t!(lang, "sf3-folder-transformation-archive-tip")),
                    tooltip::Position::FollowCursor,
                )
                .gap(8),
            );
        // Marked (any folder; Folder 4 too, though the game only adds
        // archives to 1-3): which archive it
        // holds, "No Archive" (the tick's plain mark) first.
        if !checked && folder < NUM_ARCHIVE_FOLDERS {
            controls = controls.push(archive_picker(lang, save, cart, folder));
        }
        // Not marked, the ticks that show the White Cards and the Brother
        // cards after the folder's follow the mark's tick (each while the
        // folder has that kind); marked, they're on the folder's own lines
        // (owner, 2026-12-16).
        if checked {
            let extras = folder_extras(lang, loaded, false);
            let has = |card: bool| {
                extras.iter().any(|e| {
                    matches!(e.item, sango_gamesupport_common_ui::editor::view::folder::StripItem::Card(..)) == card
                })
            };
            let big_tick = |on: bool, label: String, toggle: fn(bool) -> Action| {
                checkbox(on)
                    .label(label)
                    .on_toggle(toggle)
                    .size(TEXT_BODY)
                    .text_size(TEXT_BODY)
                    .style(widgets::chunky_checkbox)
            };
            if has(true) {
                controls = controls.push(big_tick(
                    state.folder_show_white_cards,
                    t!(lang, "sf3-folder-show-white-cards"),
                    Action::ToggleFolderShowWhiteCards,
                ));
            }
            if has(false) {
                controls = controls.push(big_tick(
                    state.folder_show_brother_cards,
                    t!(lang, "sf3-folder-show-brother-cards"),
                    Action::ToggleFolderShowBrotherCards,
                ));
            }
        }
    }

    if archive.is_some() {
        controls = controls
            .push(
                checkbox(own_cards)
                    .label(t!(lang, "sf3-folder-show-original"))
                    .on_toggle(move |on| Action::ShowFolder(if on { FIRST_OWN_CARDS_FOLDER + folder } else { folder }))
                    .size(TEXT_BODY)
                    .text_size(TEXT_BODY)
                    .style(widgets::chunky_checkbox),
            );
    }

    if folder == NEVER_EDITABLE {
        controls = controls.push(
            text(t!(lang, "sf3-folder-never-editable"))
                .size(TEXT_CAPTION)
                .style(muted_text_style),
        );
    }
    container(controls).padding([0.0, 6.0]).into()
}

/// The White Cards' mark: "W" in the folder screen's White Card white
/// (owner, 2026-12-14), its words in the Overview strip's gray.
pub(crate) const WHITE_CARD_MARK: sango_gamesupport_common_ui::editor::view::folder::StripMark =
    sango_gamesupport_common_ui::editor::view::folder::StripMark {
        label: "W",
        color: iced::Color::from_rgb8(0xfb, 0xfb, 0xfb),
        text: iced::Color::from_rgb8(0x79, 0x79, 0x79),
    };

/// The White Cards' stripe, the one a White card's row has.
const WHITE_CARD_STRIPE: iced::Color = iced::Color::from_rgb8(0xc0, 0xc0, 0xc0);

/// What the game's folder screen lists after a folder's 30 cards, in its
/// order (owner, 2026-12-14): Mega Man's White Cards, marked "W", then
/// the Brother cards, each grayed out while the folder screen has it
/// switched off. In the editor a click on one switches it, as its own
/// tab's tick does (the White Cards' one switch turns all four, as in
/// the game), and its edit button goes to that tab.
pub(crate) fn folder_extras(lang: &LanguageIdentifier, loaded: &OpenSave, stack: bool) -> Vec<sango_gamesupport_common_ui::editor::view::folder::FolderExtra> {
    use sango_gamesupport_common_ui::editor::view::folder::{chip_icon_box, FolderExtra, StripItem};
    use sango_gamesupport_sf3_dataview::edit::{SetBrotherCardsOn, SetPlayerWhiteCardOn};
    use sango_gamesupport_sf3_dataview::save::ProfileText;
    let (Some(save), Some(cart)) = (crate::abilities::save_of(loaded), crate::abilities::cart_of(loaded)) else {
        return vec![];
    };
    let mut extras = vec![];
    let white_on = save.player_white_card_on();
    for card in crate::white_cards::set_cards(cart, save.profile_white_card(0)).into_iter().filter(|&c| c != 0) {
        extras.push(FolderExtra {
            item: StripItem::Card(card as usize, Some(WHITE_CARD_MARK), !white_on),
            name: vec![],
            icons: None,
            accent: Some(WHITE_CARD_STRIPE),
            count: 1,
            // The game's one switch: all four at once.
            switch: Some(Action::Game(Arc::new(SetPlayerWhiteCardOn(!white_on)))),
            edit: Some((
                Action::SelectTab(Tab::WhiteCards),
                t!(lang, "sf3-overview-go-to", tab = t!(lang, "save-tab-white-cards")),
            )),
            badge: None,
        });
    }
    // The Brother cards' pictures at the scale the cards' pictures are
    // drawn at, as the Overview's strip draws them.
    let times = chip_icon_box(loaded).0 * widgets::pixel_scale() / rom::CARD_PICTURE_SIZE.0 as f32;
    // Brothers alike in all the Overview's Brothers list compares (and in
    // version, which colors the card) stack in one row, as they do there
    // (owner, 2026-12-14), their names joined; not while editing (`stack`
    // false), where each Brother keeps a row of its own.
    let mut groups: Vec<(Vec<usize>, (crate::overview::BrotherLook, Version))> = vec![];
    for slot in 1..=6 {
        let look = (crate::overview::brother_look(loaded, save, cart, slot), save.profile_version(slot));
        match groups.iter_mut().find(|(_, l)| stack && *l == look) {
            Some((slots, _)) => slots.push(slot),
            None => groups.push((vec![slot], look)),
        }
    }
    for (slots, _) in groups {
        let slot = slots[0];
        let Some((item, icons)) = crate::brothers::folder_card_and_icons(cart, save, slot, times, true) else {
            continue;
        };
        // Named as the game names a Brother card: the Brother's name; a
        // Satellite or Meteor Server its level and name ("Meteor Server
        // LV8 Theta", owner 2026-12-15). A nameless Brother says "(no
        // name)" in gray, as the Brothers tab does.
        let name = slots
            .iter()
            .map(|&s| {
                if let sango_gamesupport_sf3_dataview::save::BrotherSlot::Server(server) = save.brother_slot(s) {
                    return (crate::brothers::server_label(lang, Some(cart), server), false);
                }
                let name = save.profile_text(s, ProfileText::Name);
                if name.is_empty() { (t!(lang, "brother-no-name"), true) } else { (name, false) }
            })
            .collect::<Vec<_>>();
        let on = save.brother_card_on(slot);
        extras.push(FolderExtra {
            item,
            name,
            icons,
            accent: None,
            count: slots.len(),
            switch: Some(Action::Game(Arc::new(SetBrotherCardsOn(slots, !on)))),
            edit: Some((
                Action::SelectTab(Tab::Brothers),
                t!(lang, "sf3-overview-go-to", tab = t!(lang, "save-tab-brothers")),
            )),
            // The folder screen's EQUIPD label on the card, lit while it
            // is on (owner, 2026-12-15).
            badge: crate::brothers::cart_handle(cart, (EQUIPPED_LABEL_KEY, on as usize), |c| {
                c.equipped_label(on).cloned()
            }),
        });
    }
    extras
}
