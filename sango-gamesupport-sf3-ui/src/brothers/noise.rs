//! Noise forms on the Brother tab: the forms a picker offers, the form
//! the pictures show (a Transformation Archive's for Mega Man), its
//! labels and pickers.

use std::sync::Arc;

use iced::widget::{container, row, text, tooltip};
use iced::{Element, Length};
use sango_gamesupport_common_ui::editor::view::{tooltip_style, Action};
use sango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use sango_gamesupport_common_ui::t;
use sango_gamesupport_common_ui::widgets::{self, muted_text_style};
use sango_gamesupport_sf3_dataview::edit::SetProfileNoise;
use sango_gamesupport_sf3_dataview::rom;
use sango_gamesupport_sf3_dataview::save::{BrotherSlot, Save, NUM_NOISE_FORMS, OPPONENT_NOISE_FORMS};
use sweeten::widget::pick_list;
use unic_langid::LanguageIdentifier;

/// The Noise forms a profile's picker offers: all of them, but an
/// Opponent Noise's only Libra to Wolf.
fn noise_forms(save: &Save, profile: usize) -> Vec<u8> {
    if matches!(save.brother_slot(profile), BrotherSlot::OpponentNoise(_)) {
        OPPONENT_NOISE_FORMS.collect()
    } else {
        (0..NUM_NOISE_FORMS).collect()
    }
}

/// The padding of a card's Noise form picker: smaller than a page's, so
/// it fits on the card's title line.
pub(super) const CARD_NOISE_PADDING: [f32; 2] = [2.0, 7.0];

/// The Noise form a profile's pictures show: for Mega Man, the equipped
/// folder's Transformation Archive's when it has one (the form he fights
/// in), else the saved one. The pickers keep the saved one.
pub(crate) fn shown_noise(save: &Save, cart: Option<&rom::Assets>, profile: usize) -> u8 {
    match (profile, save.archive_noise(crate::folders::archives(cart))) {
        (0, Some(noise)) => noise,
        _ => save.profile_noise(profile),
    }
}

/// A profile's Noise form as text in view mode, in the Transformation
/// Archive red while an archive's form stands in for Mega Man's.
pub(crate) fn shown_noise_text<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    cart: Option<&rom::Assets>,
    profile: usize,
    size: f32,
    muted: bool,
) -> iced::widget::Text<'a> {
    let label = text(noise_label(lang, shown_noise(save, cart, profile))).size(size);
    if profile == 0 && save.archive_noise(crate::folders::archives(cart)).is_some() {
        label.style(|theme: &iced::Theme| iced::widget::text::Style {
            color: Some(crate::folders::transformation_archive_color(theme)),
        })
    } else if muted {
        label.style(muted_text_style)
    } else {
        label
    }
}

/// `content` (Mega Man's Noise text or picker) with an "Overridden by
/// <archive>" tip, the archive's name red, while the equipped folder's
/// Transformation Archive's form stands in for his; else as it is.
pub(crate) fn archive_override_tip<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    cart: Option<&rom::Assets>,
    profile: usize,
    content: impl Into<Element<'a, Action>>,
) -> Element<'a, Action> {
    let archive = (profile == 0 && save.archive_noise(crate::folders::archives(cart)).is_some())
        .then(|| crate::folders::archive_name(save, cart, save.equipped_folder()))
        .flatten();
    let Some(archive) = archive else {
        return content.into();
    };
    let tip = row![
        text(format!("{} ", t!(lang, "sf3-noise-overridden-by"))).size(TEXT_CAPTION),
        text(archive).size(TEXT_CAPTION).style(|_: &iced::Theme| iced::widget::text::Style {
            // The dark mode red: the tip is black in both themes.
            color: Some(crate::folders::transformation_archive_color(&iced::Theme::Dark)),
        }),
    ];
    tooltip(content, container(tip).padding(6).style(tooltip_style), tooltip::Position::Top).into()
}

pub(crate) fn noise_label(lang: &LanguageIdentifier, noise: u8) -> String {
    match noise {
        0 => t!(lang, "noise-form-none"),
        1 => t!(lang, "noise-form-libra"),
        2 => t!(lang, "noise-form-corvus"),
        3 => t!(lang, "noise-form-cancer"),
        4 => t!(lang, "noise-form-gemini"),
        5 => t!(lang, "noise-form-ophiuca"),
        6 => t!(lang, "noise-form-cygnus"),
        7 => t!(lang, "noise-form-taurus"),
        8 => t!(lang, "noise-form-virgo"),
        9 => t!(lang, "noise-form-crown"),
        10 => t!(lang, "noise-form-wolf"),
        _ => t!(lang, "noise-form-rogue"),
    }
}

/// A Noise form picker offering [`noise_forms`]. It shows the form the
/// save holds even when the list lacks it (an Opponent Noise with no
/// Noise), until another is picked.
pub(crate) fn noise_pick_list<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    profile: usize,
) -> sweeten::widget::PickList<'a, String, Vec<String>, String, Action> {
    let forms = noise_forms(save, profile);
    let labels: Vec<String> = forms.iter().map(|&n| noise_label(lang, n)).collect();
    let current = Some(noise_label(lang, save.profile_noise(profile)));
    pick_by_label(labels, current, move |i| Action::Game(Arc::new(SetProfileNoise(profile, forms[i]))))
}

/// A pick list of `labels` showing `current`, which hands `on_pick` the
/// picked label's place in `labels` (the first's if none matches).
pub(super) fn pick_by_label<'a>(
    labels: Vec<String>,
    current: Option<String>,
    on_pick: impl Fn(usize) -> Action + 'a,
) -> sweeten::widget::PickList<'a, String, Vec<String>, String, Action> {
    let picked = labels.clone();
    pick_list(labels, current, move |label: String| {
        on_pick(picked.iter().position(|l| *l == label).unwrap_or(0))
    })
    .style(widgets::chunky_pick_list)
}

/// A page's Noise form picker ([`noise_pick_list`]).
pub(super) fn noise_input<'a>(lang: &LanguageIdentifier, save: &Save, profile: usize, width: Length) -> Element<'a, Action> {
    noise_pick_list(lang, save, profile)
        .padding(style::CONTROL_PADDING)
        .text_size(TEXT_BODY)
        .width(width)
        .into()
}

/// A card's Noise form picker: [`noise_input`]'s choices, small enough to
/// sit on the card's title line.
pub(super) fn card_noise_input<'a>(lang: &LanguageIdentifier, save: &Save, profile: usize) -> Element<'a, Action> {
    noise_pick_list(lang, save, profile)
        .padding(CARD_NOISE_PADDING)
        .text_size(TEXT_CAPTION + 1.0)
        .into()
}
