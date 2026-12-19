//! A profile's Team logo: drawn from the save or the cart, its picker,
//! and PNG import and export.

use std::sync::Arc;

use iced::widget::{button, column, image, row, text, Space};
use iced::{Alignment, Element, Length};
use lucide_icons::Icon;
use sango_gamesupport_common_ui::editor::view::{edit_choice, Action, EditState};
use sango_gamesupport_common_ui::style::{self, TEXT_BODY};
use sango_gamesupport_common_ui::t;
use sango_gamesupport_common_ui::widgets;
use sango_gamesupport_sf3_dataview::edit::{SetProfileEmblem, SetProfileLogo};
use sango_gamesupport_sf3_dataview::rom;
use sango_gamesupport_sf3_dataview::save::{encode_emblem, EmblemError, ProfileText, Save, EMBLEM_SIZE};
use unic_langid::LanguageIdentifier;

use super::inputs::TEXT_FIELD_WIDTH;

/// A profile's team logo at `times` screen pixels per logo pixel,
/// whatever the display and UI scale, on the [`rom::TEAM_LOGO_CANVAS`] so
/// its own picture (the save's, 40x48) and a team's logo from the cart
/// (logo number 1-10) take the same space and sit where the game draws
/// them. A team's logo without its cart, or a number the game doesn't
/// know, leaves the space empty. Made once per logo and kept (iced
/// uploads an image once per handle; [`crate::memo`]): a team's per cart,
/// the save's own by its saved bytes.
pub(crate) fn team_logo<'a>(save: &Save, cart: Option<&rom::Assets>, profile: usize, times: f32) -> Element<'a, Action> {
    static TEAMS: crate::memo::Memo<u8, Option<image::Handle>> = crate::memo::Memo::new();
    static OWN: crate::memo::Memo<Vec<u8>, Option<image::Handle>> = crate::memo::Memo::new();
    let (w, h) = rom::TEAM_LOGO_CANVAS;
    let scale = times / widgets::pixel_scale();
    let (width, height) = (Length::Fixed(w as f32 * scale), Length::Fixed(h as f32 * scale));
    let logo = save.profile_logo(profile);
    let made = |picture: ::image::RgbaImage| image::Handle::from_rgba(w, h, picture.into_raw());
    let handle = if logo == 0 {
        OWN.get(crate::memo::NO_OWNER, save.profile_emblem_bytes(profile).to_vec(), || {
            let (ew, eh) = EMBLEM_SIZE;
            ::image::RgbaImage::from_raw(ew, eh, save.profile_emblem_rgba(profile))
                .map(|p| made(rom::hand_drawn_logo_canvas(&p)))
        })
    } else {
        cart.and_then(|c| TEAMS.get(c.load_id(), logo, || c.team_logo(logo).cloned().map(made)))
    };
    let Some(handle) = handle else {
        return Space::new().width(width).height(height).into();
    };
    widgets::pixel_snap(image(handle).width(width).height(height).filter_method(image::FilterMethod::Nearest))
}

/// The team logo picker: the profile's own picture, then the ten teams'
/// logos by their Purpose text from the cart. A number the game doesn't
/// know is listed while the profile holds it.
fn team_logo_pick<'a>(lang: &LanguageIdentifier, save: &Save, cart: Option<&rom::Assets>, profile: usize) -> Element<'a, Action> {
    let current = save.profile_logo(profile);
    let mut logos: Vec<u8> = (0..rom::NUM_TEAM_LOGOS as u8).collect();
    if !logos.contains(&current) {
        logos.push(current);
    }
    let labels = logos
        .iter()
        .map(|&n| match n {
            0 => t!(lang, "brother-logo-own"),
            n if (n as usize) < rom::NUM_TEAM_LOGOS => match cart.and_then(|c| c.team_purpose(n)) {
                Some(purpose) => purpose.to_string(),
                None => t!(lang, "brother-logo-team", number = n as i64),
            },
            n => t!(lang, "brother-logo-unknown", number = n as i64),
        })
        .collect();
    let selected = logos.iter().position(|&n| n == current).unwrap_or(0);
    edit_choice(labels, selected, Length::Fixed(TEXT_FIELD_WIDTH), move |i| {
        Action::Game(Arc::new(SetProfileLogo(profile, logos[i])))
    })
}

/// The profile page's Team logo at 2x, its picker, then Import PNG and
/// Export PNG, and under them why the last import or export failed, if it
/// did (until the logo changes or the page is left). Import makes the
/// picture the shown logo; Export saves the profile's own picture, so it
/// is off while a team's logo is picked.
pub(super) fn team_logo_input<'a>(
    lang: &LanguageIdentifier,
    save: &Save,
    cart: Option<&rom::Assets>,
    edit: &EditState,
    profile: usize,
) -> Element<'a, Action> {
    let bytes = save.profile_emblem_bytes(profile).to_vec();
    let import_lang = lang.clone();
    let import_bytes = bytes.clone();
    let import = button(text(t!(lang, "brother-logo-import")).size(TEXT_BODY))
        .on_press_with(move || import_team_logo(&import_lang, profile, &import_bytes))
        .padding(style::CONTROL_PADDING)
        .style(widgets::neutral);
    let export_lang = lang.clone();
    let rgba = save.profile_emblem_rgba(profile);
    let name = save.profile_text(profile, ProfileText::Name);
    let export_bytes = bytes.clone();
    let mut export = button(text(t!(lang, "brother-logo-export")).size(TEXT_BODY))
        .padding(style::CONTROL_PADDING)
        .style(widgets::neutral);
    if save.profile_logo(profile) == 0 {
        export = export.on_press_with(move || export_team_logo(&export_lang, profile, &name, &rgba, &export_bytes));
    }
    let line = row![team_logo(save, cart, profile, 2.0), team_logo_pick(lang, save, cart, profile), import, export]
        .spacing(12)
        .align_y(Alignment::Center);
    let notice = edit
        .brother_logo_notice
        .as_ref()
        .filter(|(p, logo, _)| *p == profile && *logo == bytes)
        .map(|(_, _, message)| message.clone());
    let Some(message) = notice else {
        return line.into();
    };
    let danger = |theme: &iced::Theme| text::Style { color: Some(theme.palette().danger) };
    let warning = row![
        Icon::TriangleAlert.widget().size(TEXT_BODY).style(danger),
        text(message).size(TEXT_BODY).style(danger),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    column![line, warning].spacing(8).into()
}

/// The page's Team logo warning, shown until the logo (`logo`, its bytes
/// now) changes.
fn logo_warning(profile: usize, logo: &[u8], message: String) -> Action {
    Action::BrotherLogoNotice(Some((profile, logo.to_vec(), message)))
}

/// Ask for a PNG and, if it is exactly 40x48 with at most 15 colors
/// besides transparent, make it the profile's Team logo. Anything else
/// is refused with a warning on the page saying why: the picture is the user's to
/// get right, nothing is scaled or cut down. Cancelling changes nothing.
fn import_team_logo(lang: &LanguageIdentifier, profile: usize, logo: &[u8]) -> Action {
    let stay = Action::SelectBrother(Some(profile));
    let title = t!(lang, "brother-logo-import-title");
    let Some(path) = rfd::FileDialog::new().set_title(&title).add_filter("PNG", &["png"]).pick_file() else {
        return stay;
    };
    let file = path.display().to_string();
    let picture = match ::image::open(&path) {
        Ok(p) => p.to_rgba8(),
        Err(e) => return logo_warning(profile, logo, t!(lang, "brother-logo-bad-file", file = file, error = e.to_string())),
    };
    let (w, h) = picture.dimensions();
    if (w, h) != EMBLEM_SIZE {
        return logo_warning(profile, logo, t!(lang, "brother-logo-bad-size", width = w as i64, height = h as i64));
    }
    let rgba = picture.into_raw();
    match encode_emblem(&rgba) {
        Ok(_) => Action::Game(Arc::new(SetProfileEmblem(profile, rgba))),
        Err(EmblemError::Colors(n)) => {
            logo_warning(profile, logo, t!(lang, "brother-logo-too-many-colors", count = n as i64))
        }
        Err(EmblemError::Size(w, h)) => {
            logo_warning(profile, logo, t!(lang, "brother-logo-bad-size", width = w as i64, height = h as i64))
        }
    }
}

/// Ask where to save the profile's Team logo and write it there as a
/// 40x48 PNG, transparent where the game draws nothing.
fn export_team_logo(lang: &LanguageIdentifier, profile: usize, name: &str, rgba: &[u8], logo: &[u8]) -> Action {
    let stay = Action::SelectBrother(Some(profile));
    let title = t!(lang, "brother-logo-export-title");
    let base: String = name.chars().filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_').collect();
    let base = base.trim();
    let logo_name = t!(lang, "brother-logo-default-filename");
    let file_name = if base.is_empty() { format!("{logo_name}.png") } else { format!("{base} {logo_name}.png") };
    let Some(path) = rfd::FileDialog::new()
        .set_title(&title)
        .add_filter("PNG", &["png"])
        .set_file_name(&file_name)
        .save_file()
    else {
        return stay;
    };
    let (w, h) = EMBLEM_SIZE;
    let saved = ::image::RgbaImage::from_raw(w, h, rgba.to_vec())
        .ok_or_else(|| t!(lang, "brother-logo-error-picture-size"))
        .and_then(|p| p.save_with_format(&path, ::image::ImageFormat::Png).map_err(|e| e.to_string()));
    match saved {
        Ok(()) => stay,
        Err(error) => {
            logo_warning(profile, logo, t!(lang, "brother-logo-export-failed", file = path.display().to_string(), error = error))
        }
    }
}
