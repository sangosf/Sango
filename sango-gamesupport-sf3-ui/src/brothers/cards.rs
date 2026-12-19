//! The Brother screen's cards: a Brother slot's and Mega Man's, the wash
//! over a switched-off one, and the copy, paste and folder buttons beside
//! them.

use std::sync::Arc;

use iced::widget::{button, column, container, row, stack, text, Space};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use sango_gamesupport_common_ui::editor::view::{brother_clipboard, Action};
use sango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use sango_gamesupport_common_ui::t;
use sango_gamesupport_common_ui::widgets::{self, muted_text_style};
use sango_gamesupport_sf3_dataview::edit::{PasteBrother, SetBrotherCardOn};
use sango_gamesupport_sf3_dataview::rom;
use sango_gamesupport_sf3_dataview::save::{BrotherSlot, ProfileText, Save, Version, FIRST_METEOR_SERVER};
use unic_langid::LanguageIdentifier;

use super::labels::{caption, kind_label, link_power_given, name};
use super::noise::{archive_override_tip, card_noise_input, shown_noise, shown_noise_text};
use super::pictures::{access_card, art, opponent_card, portrait_times, rogue_empty_card, version_icon, Art};
use super::signs::{
    caption_with_signs, no_noise_player, no_noise_warning, rogue_player, rogue_player_warning,
    rogue_player_with_brothers, slot_signs,
};
use super::slot_inputs::{card_server_input, card_server_kind_input, server_kind_label, server_level_label};
use super::team_lines::TEAM_BAR_RED;
use crate::caption_tooltip;

pub(super) const CARD_WIDTH: f32 = 300.0;
/// A card's least height, and its padding top and bottom.
const CARD_HEIGHT: f32 = 88.0;
const CARD_PADDING: f32 = 8.0;
/// A card's corner radius ([`widgets::pane`]'s).
pub(super) const CARD_RADIUS: f32 = 4.0;

/// A card's height: [`CARD_HEIGHT`], or as tall as a face needs at a
/// display scale where its whole pixel size outgrows that.
pub(super) fn card_height() -> f32 {
    let face = 48.0 * portrait_times();
    CARD_HEIGHT.max(face + 2.0 * CARD_PADDING)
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
        _ => archive_override_tip(
            lang,
            save,
            cart,
            profile,
            shown_noise_text(lang, save, cart, profile, TEXT_CAPTION, true),
        ),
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

/// The folder screen's switch for a slot's Brother card (editing only):
/// a tick with its words beside it (`labelled`, a Brother's page) or on
/// hover (under the card's copy and paste buttons).
pub(super) fn folder_tick<'a>(lang: &LanguageIdentifier, save: &Save, slot: usize, labelled: bool) -> Element<'a, Action> {
    let mut tick = iced::widget::checkbox(save.brother_card_on(slot))
        .size(TEXT_BODY)
        .text_size(TEXT_BODY)
        .style(widgets::chunky_checkbox)
        .on_toggle(move |on| Action::Game(Arc::new(SetBrotherCardOn(slot, on))));
    if labelled {
        return tick.label(t!(lang, "brother-enabled-in-folder")).into();
    }
    tick = tick.size(TEXT_BODY);
    caption_tooltip(tick, t!(lang, "brother-enabled-in-folder"))
}

/// Brother slot `slot` (1-6): its Noise face, its name, team and the Link
/// Power it gives. A slot that holds no real Brother still keeps its last
/// profile in the save, so it still has a Noise form and a page.
pub(super) fn brother_card<'a>(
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
    let check = caption_tooltip(
        Icon::Check.widget().size(TEXT_BODY).color(TEAM_BAR_RED),
        t!(lang, "brother-on-players-team"),
    );
    row![caption(team), check].spacing(4).align_y(Alignment::Center).into()
}

/// Mega Man's own profile, captioned "Player" like a Brother slot: face,
/// name, team and the Link Power the Brothers add up to.
pub(super) fn mega_man_card<'a>(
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
        vec![art(
            cart,
            Art::Portrait,
            if editing { save.profile_noise(0) } else { shown_noise(save, cart, 0) },
            portrait_times(),
        )],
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
    caption_tooltip(
        button(icon.widget().size(TEXT_BODY))
            .on_press_maybe(action)
            .padding(style::CONTROL_PADDING)
            .style(widgets::neutral),
        tip,
    )
}

/// Where a card's copy and paste buttons go: on its outer side, or
/// under it (Mega Man's, in the middle).
#[derive(Clone, Copy)]
pub(super) enum Beside {
    Left,
    Right,
    Below,
}

/// The room Mega Man's copy and paste buttons take under his card: a
/// button's height ([`TEXT_BODY`] icon, [`style::CONTROL_PADDING`]).
pub(super) const BELOW_HEIGHT: f32 = 30.0;

/// A card while editing with its copy and paste buttons, `beside` it;
/// paste is grayed out with nothing copied, or a copy the slot can't take
/// (a 4th BCD Access Port).
pub(super) fn with_copy_paste<'a>(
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
