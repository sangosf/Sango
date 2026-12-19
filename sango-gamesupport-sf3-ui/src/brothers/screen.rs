//! The Brother screen and the tab's entry points (view, editor, text),
//! and a server's cards on a screen of their own.

use iced::widget::{button, column, container, row, stack, text, Space};
use iced::{Alignment, Element, Fill, Length};
use sango_gamesupport_common_ui::editor::loaded::OpenSave;
use sango_gamesupport_common_ui::editor::view::{placeholder, Action, State};
use sango_gamesupport_common_ui::style::{self, TEXT_BODY};
use sango_gamesupport_common_ui::t;
use sango_gamesupport_common_ui::widgets;
use sango_gamesupport_sf3_dataview::rom;
use sango_gamesupport_sf3_dataview::save::{BrotherSlot, ProfileText, Save, SLOT_REAL_BROTHER};
use unic_langid::LanguageIdentifier;

use super::cards::{brother_card, mega_man_card, with_copy_paste, Beside, BELOW_HEIGHT, CARD_WIDTH};
use super::labels::{link_power_given, server_label};
use super::page::page;
use super::pictures::{server_preview, server_preview_size};
use super::team_lines::{team_lines, SCREEN_GAP};
use crate::abilities::{cart_of, save_of};
use crate::window_overlay::window_overlay;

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
        if save.brother_kind(slot) == SLOT_REAL_BROTHER {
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
