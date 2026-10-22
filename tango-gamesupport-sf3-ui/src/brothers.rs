//! The Brother tab: Mega Man's profile in the middle and the six Brother
//! slots around it, the way the game's Brother screen lays them out
//! (slots 1-3 down the left, 4-6 down the right).

use iced::widget::{column, container, row, text};
use iced::{Alignment, Element, Fill, Length};
use tango_gamesupport_common_ui::editor::loaded::OpenSave;
use tango_gamesupport_common_ui::editor::view::{placeholder, Action};
use tango_gamesupport_common_ui::style::{TEXT_BODY, TEXT_CAPTION};
use tango_gamesupport_common_ui::t;
use tango_gamesupport_common_ui::widgets::{self, muted_text_style};
use tango_gamesupport_sf3_dataview::save::Save;
use unic_langid::LanguageIdentifier;

use crate::abilities::save_of;

/// The slot kind of a real Brother; only these give Link Power.
const REAL_BROTHER: u8 = 2;
/// The most Link Power the game counts from one Brother.
const MAX_LINK_POWER_GIVEN: u16 = 130;

const CARD_WIDTH: f32 = 220.0;
const CARD_HEIGHT: f32 = 88.0;

fn card<'a>(lines: Vec<Element<'a, Action>>) -> Element<'a, Action> {
    container(column(lines).spacing(4))
        .width(Length::Fixed(CARD_WIDTH))
        .height(Length::Fixed(CARD_HEIGHT))
        .padding([8, 12])
        .style(widgets::pane)
        .into()
}

fn caption<'a>(label: String) -> Element<'a, Action> {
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
fn kind_label(lang: &LanguageIdentifier, kind: u8) -> String {
    match kind {
        1 => t!(lang, "brother-slot-pending"),
        3 => t!(lang, "brother-slot-server"),
        4 => t!(lang, "brother-slot-npc"),
        _ => t!(lang, "brother-slot-empty"),
    }
}

/// Brother slot `slot` (1-6): its name, team and the Link Power it gives.
fn brother_card<'a>(lang: &LanguageIdentifier, save: &Save, slot: usize) -> Element<'a, Action> {
    let mut lines = vec![caption(t!(lang, "brother-slot", slot = slot as i64))];
    let kind = save.brother_kind(slot);
    if kind == REAL_BROTHER {
        lines.push(name(lang, save.profile_name(slot)));
        lines.push(caption(save.profile_team_name(slot)));
        let given = save.profile_link_power_given(slot).min(MAX_LINK_POWER_GIVEN);
        lines.push(text(t!(lang, "brother-link-power-given", power = given as i64)).size(TEXT_BODY).into());
    } else {
        lines.push(text(format!("— {}", kind_label(lang, kind))).size(TEXT_BODY).style(muted_text_style).into());
    }
    card(lines)
}

/// Mega Man's own profile: name, team and the Link Power the Brothers
/// add up to.
fn mega_man_card<'a>(lang: &LanguageIdentifier, save: &Save) -> Element<'a, Action> {
    card(vec![
        name(lang, save.profile_name(0)),
        caption(save.profile_team_name(0)),
        text(t!(lang, "brother-link-power", power = save.link_power() as i64)).size(TEXT_BODY).into(),
    ])
}

pub fn render<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave) -> Element<'a, Action> {
    let Some(save) = save_of(loaded) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let side = |slots: [usize; 3]| column(slots.map(|s| brother_card(lang, save, s))).spacing(12);
    container(
        row![side([1, 2, 3]), container(mega_man_card(lang, save)).center_y(Length::Shrink), side([4, 5, 6]),]
            .spacing(24)
            .align_y(Alignment::Center),
    )
    .center_x(Fill)
    .padding(16)
    .into()
}

/// The tab as text: Mega Man's line, then a line per Brother slot.
pub fn as_text(loaded: &OpenSave) -> Option<String> {
    let save = save_of(loaded)?;
    let mut out = format!("{}\t{}\t{} LP\n", save.profile_name(0), save.profile_team_name(0), save.link_power());
    for slot in 1..=6 {
        if save.brother_kind(slot) == REAL_BROTHER {
            out.push_str(&format!(
                "{slot}\t{}\t{}\t+{} LP\n",
                save.profile_name(slot),
                save.profile_team_name(slot),
                save.profile_link_power_given(slot).min(MAX_LINK_POWER_GIVEN)
            ));
        } else {
            out.push_str(&format!("{slot}\t—\n"));
        }
    }
    Some(out)
}
