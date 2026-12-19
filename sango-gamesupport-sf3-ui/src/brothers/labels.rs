//! The Brother tab's words: captions, names, slot kinds, server names
//! and the Link Power a Brother gives.

use iced::widget::text;
use iced::Element;
use sango_gamesupport_common_ui::editor::view::Action;
use sango_gamesupport_common_ui::style::{TEXT_BODY, TEXT_CAPTION};
use sango_gamesupport_common_ui::t;
use sango_gamesupport_common_ui::widgets::muted_text_style;
use sango_gamesupport_sf3_dataview::rom;
use sango_gamesupport_sf3_dataview::save::{
    ProfileNumber, Save, FIRST_METEOR_SERVER, SLOT_OPPONENT_NOISE, SLOT_PENDING, SLOT_REAL_BROTHER, SLOT_SERVER,
};
use unic_langid::LanguageIdentifier;

pub(crate) fn caption<'a>(label: String) -> Element<'a, Action> {
    text(label).size(TEXT_CAPTION).style(muted_text_style).into()
}

/// A profile's name; an empty one (a Brother can have none) says so.
pub(super) fn name<'a>(lang: &LanguageIdentifier, name: String) -> Element<'a, Action> {
    if name.is_empty() {
        text(t!(lang, "brother-no-name")).size(TEXT_BODY).style(muted_text_style).into()
    } else {
        text(name).size(TEXT_BODY).into()
    }
}

/// What a slot that holds no real Brother says instead of a profile.
pub(crate) fn kind_label(lang: &LanguageIdentifier, kind: u8) -> String {
    match kind {
        SLOT_PENDING => t!(lang, "brother-slot-pending"),
        SLOT_REAL_BROTHER => t!(lang, "brother-slot-brother"),
        SLOT_SERVER => t!(lang, "brother-slot-server"),
        SLOT_OPPONENT_NOISE => t!(lang, "brother-slot-opponent-noise"),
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
pub(super) fn link_power_given(save: &Save, profile: usize) -> u16 {
    save.profile_number(profile, ProfileNumber::LinkPowerGiven).min(ProfileNumber::LinkPowerGiven.max())
}
