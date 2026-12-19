//! A profile's page: its header, the slot's type and what it holds, then
//! the version, Noise, profile and flavor fields.

use std::ops::ControlFlow;

use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use sango_gamesupport_common_ui::editor::view::{editor_pane, Action, EditState};
use sango_gamesupport_common_ui::style::{self, TEXT_BODY};
use sango_gamesupport_common_ui::t;
use sango_gamesupport_common_ui::widgets;
use sango_gamesupport_sf3_dataview::rom;
use sango_gamesupport_sf3_dataview::save::{BrotherSlot, ProfileNumber, ProfileText, Save};
use unic_langid::LanguageIdentifier;

use super::cards::folder_tick;
use super::inputs::{
    chars_hint, field_row, max_hint, message_input, number_input, team_input, text_input, version_input, LABEL_WIDTH,
    TEXT_FIELD_WIDTH,
};
use super::labels::caption;
use super::noise::{archive_override_tip, noise_input};
use super::pictures::{access_card, art, opponent_card, portrait_times, server_preview, version_icon, Art};
use super::signs::{
    no_noise_player, no_noise_warning, rogue_brother, rogue_player_warning, rogue_player_with_brothers, rogue_warning,
};
use super::slot_inputs::{free_opponent_noise, opponent_noise_input, server_input, slot_kind_input};
use super::team_logo::team_logo_input;
use crate::caption_tooltip;

/// A page's header: the back button, then whose page it is.
fn page_header<'a>(lang: &LanguageIdentifier, profile: usize) -> iced::widget::Row<'a, Action> {
    let title =
        if profile == 0 { t!(lang, "brother-mega-man") } else { t!(lang, "brother-slot", slot = profile as i64) };
    row![
        button(text(format!("← {}", t!(lang, "brother-back"))).size(TEXT_BODY))
            .on_press(Action::SelectBrother(None))
            .padding(style::CONTROL_PADDING)
            .style(widgets::neutral),
        text(title).size(TEXT_BODY),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
}

/// A Brother slot's page opens with its type. Only a real Brother's
/// and an Opponent Noise's profile mean anything, so an empty, server
/// or pending slot's page ends there ([`ControlFlow::Break`]).
fn slot_fields<'a>(
    lang: &'a LanguageIdentifier,
    save: &'a Save,
    cart: Option<&'a rom::Assets>,
    profile: usize,
    holds: BrotherSlot,
    mut fields: iced::widget::Column<'a, Action>,
) -> ControlFlow<iced::widget::Column<'a, Action>, iced::widget::Column<'a, Action>> {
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
            let zoom = caption_tooltip(
                button(Icon::ZoomIn.widget().size(TEXT_BODY))
                    .on_press(Action::ZoomServerCards(true))
                    .padding(style::CONTROL_PADDING)
                    .style(widgets::neutral),
                t!(lang, "brother-server-zoom"),
            );
            fields = fields.push(row![server_preview(cart, server, 1), zoom].spacing(8));
            ControlFlow::Break(fields)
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
            ControlFlow::Continue(fields)
        }
        BrotherSlot::Brother => ControlFlow::Continue(fields),
        _ => ControlFlow::Break(fields),
    }
}

/// A Brother's game version field.
fn version_field<'a>(
    lang: &'a LanguageIdentifier,
    save: &'a Save,
    cart: Option<&'a rom::Assets>,
    profile: usize,
) -> Element<'a, Action> {
    field_row(
        t!(lang, "brother-field-version"),
        t!(lang, "brother-hint-version"),
        // The picker, then the version's icon.
        row![version_input(lang, save, profile), version_icon(cart, save.profile_version(profile), 2.0)]
            .spacing(12)
            .align_y(Alignment::Center)
            .into(),
    )
}

/// The Noise form: a Brother's hint says Rogue isn't normal for one,
/// and a Rogue Brother gets the warning sign; Mega Man's says he only
/// has none early in the story, and with none he gets the sign.
fn noise_field<'a>(
    lang: &'a LanguageIdentifier,
    save: &'a Save,
    cart: Option<&'a rom::Assets>,
    profile: usize,
) -> Element<'a, Action> {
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
    row![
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
    .into()
}

/// Link Power. Mega Man's: first the Link Power the game computes, with
/// the Link Power screen's pen beside it, then the stored one, which is
/// never shown in game (recomputed when the Ability Wave opens).
fn link_power_field<'a>(
    lang: &'a LanguageIdentifier,
    save: &'a Save,
    edit: &'a EditState,
    profile: usize,
) -> Element<'a, Action> {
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
            number_input(save, edit, profile, ProfileNumber::LinkPowerShown),
        )
    }
}

/// The fields after the Noise form: team, team logo, Purpose, Link
/// Power, then the battle counts.
fn profile_fields<'a>(
    lang: &'a LanguageIdentifier,
    save: &'a Save,
    cart: Option<&'a rom::Assets>,
    edit: &'a EditState,
    profile: usize,
) -> [Element<'a, Action>; 8] {
    let pair = |a: ProfileNumber, b: ProfileNumber| -> Element<'a, Action> {
        row![number_input(save, edit, profile, a), number_input(save, edit, profile, b)].spacing(8).into()
    };
    [
        field_row(t!(lang, "brother-field-team"), chars_hint(lang, ProfileText::Team), team_input(lang, save, profile)),
        field_row(t!(lang, "brother-field-team-logo"), t!(lang, "brother-hint-team-logo"), team_logo_input(lang, save, cart, edit, profile)),
        field_row(
            t!(lang, "brother-field-purpose"),
            chars_hint(lang, ProfileText::Purpose),
            text_input(save, profile, ProfileText::Purpose),
        ),
        link_power_field(lang, save, edit, profile),
        field_row(
            t!(lang, "brother-field-link-power-given"),
            t!(lang, "brother-hint-link-power-given", max = ProfileNumber::LinkPowerGiven.max() as i64),
            number_input(save, edit, profile, ProfileNumber::LinkPowerGiven)
        ),
        field_row(
            t!(lang, "brother-field-ds-wireless"),
            max_hint(lang, ProfileNumber::DsWirelessBattles),
            pair(ProfileNumber::DsWirelessBattles, ProfileNumber::DsWirelessWins)
        ),
        field_row(
            t!(lang, "brother-field-online"),
            max_hint(lang, ProfileNumber::OnlineBattles),
            pair(ProfileNumber::OnlineBattles, ProfileNumber::OnlineWins)
        ),
        field_row(
            t!(lang, "brother-field-online-null"),
            t!(lang, "brother-hint-max", max = Save::profile_number_max(profile, ProfileNumber::OnlineNullMatches) as i64),
            number_input(save, edit, profile, ProfileNumber::OnlineNullMatches)
        ),
    ]
}

/// The flavor text: the three the profile page shows, then the five
/// the game keeps but doesn't show.
fn flavor_fields<'a>(lang: &'a LanguageIdentifier, save: &'a Save, profile: usize) -> iced::widget::Column<'a, Action> {
    let chars = |field: ProfileText| chars_hint(lang, field);
    let flavor_field =
        |label: String, field: ProfileText, hint: String| field_row(label, hint, text_input(save, profile, field));
    let hidden = |field: ProfileText| format!("{}; {}", chars(field), t!(lang, "brother-hint-not-shown"));
    column![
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
    .spacing(12)
}

/// A profile's page: a Brother's game version, its text fields and Noise
/// form, its numbers, then its flavor text.
pub(super) fn page<'a>(
    lang: &'a LanguageIdentifier,
    save: &'a Save,
    cart: Option<&'a rom::Assets>,
    edit: &'a EditState,
    profile: usize,
) -> Element<'a, Action> {
    let header = page_header(lang, profile);

    // The editor body takes the full height and doesn't scroll by
    // itself, so the fields go in an editor pane, which does.
    let pane = move |body: Element<'a, Action>| {
        editor_pane(
            container(header).width(Fill).padding(style::HEADER_PADDING),
            container(body).width(Fill).padding([8, 12]),
        )
    };

    let mut fields = column![].spacing(12);
    let holds = if profile == 0 { BrotherSlot::Brother } else { save.brother_slot(profile) };
    if profile != 0 {
        fields = match slot_fields(lang, save, cart, profile, holds, fields) {
            ControlFlow::Continue(fields) => fields,
            ControlFlow::Break(fields) => return pane(fields.into()),
        };
    }
    // Of an Opponent Noise's profile the game reads the name, Noise form,
    // White Card (its own tab), nothing else.
    let opponent = matches!(holds, BrotherSlot::OpponentNoise(_));
    // The game version next. Mega Man's own is the cart's; only a
    // Brother's can change. No traced code reads an Opponent Noise's.
    if profile != 0 && !opponent {
        fields = fields.push(version_field(lang, save, cart, profile));
    }
    let noise_row = noise_field(lang, save, cart, profile);
    // Name, Message, then the Noise form (an Opponent Noise has no
    // message, and its page ends with its Noise).
    let mut fields = fields.push(field_row(
        t!(lang, "brother-field-name"),
        chars_hint(lang, ProfileText::Name),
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
    let fields = fields.extend(profile_fields(lang, save, cart, edit, profile));
    let flavor = flavor_fields(lang, save, profile);

    pane(column![fields, flavor].spacing(24).into())
}
