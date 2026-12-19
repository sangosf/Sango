//! The Brother tab's warning signs: a Rogue Brother, Mega Man with no
//! Noise form or with Rogue Noise and Brothers, too many BCD Access Ports.

use iced::widget::{row, text};
use iced::{Alignment, Element};
use lucide_icons::Icon;
use sango_gamesupport_common_ui::editor::view::Action;
use sango_gamesupport_common_ui::style::TEXT_CAPTION;
use sango_gamesupport_common_ui::t;
use sango_gamesupport_sf3_dataview::save::{BrotherSlot, Save, MAX_SERVER_SLOTS, SLOT_REAL_BROTHER, SLOT_SERVER};
use unic_langid::LanguageIdentifier;

use super::labels::caption;
use crate::caption_tooltip;

/// Rogue's Noise form number.
const ROGUE: u8 = 11;

/// Whether a Brother slot's profile has Rogue Noise, which a Brother
/// can't normally have.
pub(crate) fn rogue_brother(save: &Save, profile: usize) -> bool {
    profile != 0 && save.brother_kind(profile) == SLOT_REAL_BROTHER && save.profile_noise(profile) == ROGUE
}

/// The small warning sign beside a Rogue Brother, its reason on hover.
pub(super) fn rogue_warning<'a>(lang: &LanguageIdentifier) -> Element<'a, Action> {
    warning_sign(t!(lang, "brother-hint-noise-rogue"))
}

/// Whether Mega Man has no Noise form, which the game only allows early
/// in the story.
pub(super) fn no_noise_player(save: &Save, profile: usize) -> bool {
    profile == 0 && save.profile_noise(0) == 0
}

/// The small warning sign beside Mega Man with no Noise form.
pub(super) fn no_noise_warning<'a>(lang: &LanguageIdentifier) -> Element<'a, Action> {
    warning_sign(t!(lang, "brother-hint-noise-none"))
}

/// Whether Mega Man has Rogue Noise and still a real Brother or an
/// Opponent Noise. The game doesn't allow it (a real Brother even makes
/// it drop Rogue, RE notes docs/save.md `func_0202cb08`), so Sango only
/// warns.
pub(super) fn rogue_player_with_brothers(save: &Save) -> bool {
    save.profile_noise(0) == ROGUE && (1..=6).any(|s| save.brother_or_opponent(s))
}

/// The small warning sign for a Rogue Mega Man with Brothers.
pub(super) fn rogue_player_warning<'a>(lang: &LanguageIdentifier) -> Element<'a, Action> {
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
    if rogue_player_with_brothers(save) && save.brother_or_opponent(slot) {
        signs.push(rogue_player_warning(lang));
    }
    if matches!(save.brother_slot(slot), BrotherSlot::Server(_)) && too_many_servers(save) {
        signs.push(warning_sign(t!(lang, "brother-hint-too-many-servers", max = MAX_SERVER_SLOTS as i64)));
    }
    signs
}

/// `caption` followed by `signs` (warning signs), if any.
pub(super) fn caption_with_signs<'a>(caption_text: String, signs: Vec<Element<'a, Action>>) -> Element<'a, Action> {
    if signs.is_empty() {
        return caption(caption_text);
    }
    row![caption(caption_text)].extend(signs).spacing(4).align_y(Alignment::Center).into()
}

/// Whether the save holds more BCD Access Port slots than the game's
/// [`MAX_SERVER_SLOTS`] (Sango won't add one past it, but a save can be
/// edited by hand).
fn too_many_servers(save: &Save) -> bool {
    save.slots_of_kind(SLOT_SERVER).count() > MAX_SERVER_SLOTS
}

/// A small red warning sign, `reason` on hover.
fn warning_sign<'a>(reason: String) -> Element<'a, Action> {
    caption_tooltip(
        Icon::TriangleAlert
            .widget()
            .size(TEXT_CAPTION + 1.0)
            .style(|theme: &iced::Theme| text::Style { color: Some(theme.palette().danger) }),
        reason,
    )
}

/// Whether Mega Man has Rogue Noise: the Brother screen then shows the
/// Rogue card in empty slots.
pub(super) fn rogue_player(save: &Save) -> bool {
    save.profile_noise(0) == ROGUE
}
