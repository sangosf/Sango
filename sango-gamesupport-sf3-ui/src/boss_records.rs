//! The Miscellaneous tab's Records section, after the game's Record
//! screen (ov127, RE notes `docs/galaxy_advance.md`): a row per boss
//! whose time sets a Galaxy Advance's damage (the GA card, the boss's [R]
//! name, the damage, Mega Man's time and the best time among him and his
//! real Brothers), and beside them the picked boss's Brother Rankings.
//! While editing, each row's "Listed in game" tick is the game flag the
//! Record screen needs to list it, and the rankings pane edits every
//! profile's time for that boss.

use std::sync::Arc;

use iced::widget::{button, checkbox, column, container, image, row, scrollable, text, tooltip, Space};
use sweeten::widget::text_input;
use iced::{Alignment, Element, Fill, Length, Theme};
use lucide_icons::Icon;
use sango_gamesupport_common_ui::editor::loaded::OpenSave;
use sango_gamesupport_common_ui::editor::view::{baseline_row, caption_on_baseline, edit_number_field, Action, EditState};
use sango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use sango_gamesupport_common_ui::t;
use sango_gamesupport_common_ui::widgets::{self, muted_text_style};
use sango_gamesupport_sf3_dataview::edit::{SetAllBossTimes, SetBossRecordShown, SetBossTime};
use sango_gamesupport_sf3_dataview::rom;
use sango_gamesupport_sf3_dataview::save::{ProfileText, Save, NO_BOSS_TIME, NUM_PROFILES};
use unic_langid::LanguageIdentifier;

use crate::purpose::owner_label;

/// Number field keys ([`edit_number_field`]): three per profile.
const TIME_KEY: u32 = 0x2000;
const NAME_WIDTH: f32 = 120.0;
const PART_WIDTH: f32 = 52.0;
/// The minutes field's top. The Record screen shows at most 9:59:99
/// (`func_ov127_021672d0` shows anything slower as that); the save holds
/// more, and the Times pane says so.
const MAX_MINUTES: u32 = 59;
/// The time a profile gets when "Has a time" is ticked: 9:59:99, the
/// slowest the Record screen shows, so the GA keeps its lowest damage
/// until a time is typed.
const NEW_TIME: u32 = 9 << 16 | 59 << 8 | 99;

/// A packed time's hours, minutes, seconds and hundredths.
fn parts(time: u32) -> [u32; 4] {
    [time >> 24, time >> 16 & 0xff, time >> 8 & 0xff, time & 0xff]
}

/// A time as the Record screen writes it, "0:00:01" (minutes, seconds,
/// hundredths), with the hours before them if there are any; no time is
/// "-:--:--".
fn time_label(time: u32) -> String {
    if time == NO_BOSS_TIME {
        return "-:--:--".into();
    }
    match parts(time) {
        [0, m, s, h] => format!("{m}:{s:02}:{h:02}"),
        [hours, m, s, h] => format!("{hours}:{m:02}:{s:02}:{h:02}"),
    }
}

/// The GA damage the Record screen shows (`func_020226e4` with both
/// parts): the base the best time picks, plus the folder screen's bonus.
fn damage(save: &Save, cart: &rom::Assets, card: usize) -> Option<(u32, u32)> {
    Some((save.ga_damage(cart, card)?, save.card_attack_bonus(cart, card)))
}

/// A card's picture at 1 screen pixel per picture pixel (2 from 175%
/// display scale up), or its space when the cart has none.
fn card_art<'a>(loaded: &OpenSave, card: usize) -> Element<'a, Action> {
    match loaded.chip_images.get(card).cloned().flatten() {
        Some((w, h, handle)) => {
            // One screen pixel per picture pixel, two from 175% up.
            let times = if widgets::pixel_scale() >= 1.75 { 2.0 } else { 1.0 };
            let width = w as f32 * times / widgets::pixel_scale();
            widgets::pixel_snap(
                image(handle)
                    .width(Length::Fixed(width))
                    .height(Length::Fixed(width * h as f32 / w as f32))
                    .filter_method(image::FilterMethod::Nearest),
            )
        }
        None => Space::new().width(Length::Fixed(72.0)).height(Length::Fixed(56.0)).into(),
    }
}

/// A row's plate: the pane's, with the accent border when it's the
/// picked boss.
fn row_style(selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |theme, status| {
        let pane = widgets::pane(theme);
        let primary = theme.palette().primary;
        let border = iced::Border {
            width: if selected { 2.0 } else { 1.0 },
            color: if selected { primary } else { pane.border.color },
            ..pane.border
        };
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let plate = widgets::plate_color(theme);
        let background = if hover { widgets::mix(plate, primary, 0.08) } else { plate };
        button::Style {
            background: Some(iced::Background::Color(background)),
            text_color: pane.text_color.unwrap_or(theme.palette().text),
            border,
            ..Default::default()
        }
    }
}

/// An icon and a time, as the row's two times sit.
fn labelled_time<'a>(icon: Icon, label: String, time: u32) -> Element<'a, Action> {
    let content = row![icon.widget().size(TEXT_BODY), text(time_label(time)).size(TEXT_BODY)]
        .spacing(6)
        .align_y(Alignment::Center);
    tip(content, label)
}

/// One boss's row: art, name and damage, then Mega Man's time and the
/// best one. A row the game doesn't list yet is dimmed with a note; while
/// editing its tick says whether the game lists it.
fn boss_row<'a>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    save: &Save,
    cart: &rom::Assets,
    index: usize,
    boss: &rom::BossRecord,
    selected: bool,
    editing: bool,
) -> Element<'a, Action> {
    let card = boss.card as usize;
    let shown = save.boss_record_shown(boss.flag);
    let card_name = loaded.assets.chip(card).and_then(|c| c.name()).unwrap_or_default();
    let damage: Element<'a, Action> = match damage(save, cart, card) {
        Some((base, bonus)) => {
            let total = text((base + bonus).to_string()).size(TEXT_BODY);
            if bonus > 0 {
                baseline_row([
                    total.into(),
                    caption_on_baseline(text(format!("({base}+{bonus})")).size(TEXT_CAPTION).style(muted_text_style)),
                ])
                .spacing(4)
                    .into()
            } else {
                total.into()
            }
        }
        None => text("-").size(TEXT_BODY).into(),
    };
    let listed: Element<'a, Action> = if editing {
        let flag = boss.flag;
        checkbox(shown)
            .label(t!(lang, "sf3-records-listed"))
            .on_toggle(move |on| Action::Game(Arc::new(SetBossRecordShown(flag, on))))
            .size(TEXT_CAPTION)
            .text_size(TEXT_CAPTION)
            .style(widgets::chunky_checkbox)
            .into()
    } else if shown {
        Space::new().into()
    } else {
        text(t!(lang, "sf3-records-not-listed")).size(TEXT_CAPTION).style(muted_text_style).into()
    };
    let info = column![
        row![
            text(boss.name.clone()).size(TEXT_BODY).width(Fill),
            tip(
                baseline_row([
                    caption_on_baseline(text(t!(lang, "sf3-records-damage")).size(TEXT_CAPTION).style(muted_text_style)),
                    damage,
                ])
                .spacing(6),
                t!(lang, "sf3-records-damage-tip", card = card_name),
            ),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
        row![
            labelled_time(Icon::User, t!(lang, "sf3-records-own-tip"), save.boss_time(0, boss.record)),
            labelled_time(Icon::Users, t!(lang, "sf3-records-best-tip"), save.best_boss_time(boss.record)),
        ]
        .spacing(24)
        .align_y(Alignment::Center),
        listed,
    ]
    .spacing(4)
    .width(Fill);
    let content = row![card_art(loaded, card), info].spacing(12).align_y(Alignment::Center);
    let plate = button(content)
        .padding([6, 10])
        .width(Fill)
        .style(row_style(selected))
        .on_press(Action::SelectMiscBoss(index));
    plate.into()
}

/// `inner` with `label` on hover, in the editor's tooltip bubble.
fn tip<'a>(inner: impl Into<Element<'a, Action>>, label: String) -> Element<'a, Action> {
    tooltip(inner, widgets::tooltip_bubble(label), tooltip::Position::Bottom).into()
}

/// The picked boss's Brother Rankings, as the game ranks them: Mega Man
/// and each real Brother with a time, fastest first, an equal time
/// sharing the rank, the rest of the 7 rows empty.
fn rankings<'a>(lang: &LanguageIdentifier, save: &Save, boss: &rom::BossRecord) -> Element<'a, Action> {
    let mut times: Vec<(u32, usize)> = save
        .boss_time_profiles()
        .into_iter()
        .map(|p| (save.boss_time(p, boss.record), p))
        .filter(|&(t, _)| t != NO_BOSS_TIME)
        .collect();
    times.sort_by_key(|&(t, _)| t);
    let mut lines: Vec<Element<'a, Action>> = vec![];
    let mut rank = 0;
    for (i, &(time, profile)) in times.iter().enumerate() {
        if i == 0 || times[i - 1].0 != time {
            rank = i + 1;
        }
        lines.push(ranking_line(format!("{rank}:"), profile_name(lang, save, profile), Some(owner_label(lang, profile)), time));
    }
    while lines.len() < NUM_PROFILES {
        lines.push(ranking_line("-:".into(), text("-----------").size(TEXT_BODY), None, NO_BOSS_TIME));
    }
    column(lines).spacing(widgets::row_gap() + 4.0).into()
}

/// A profile's name; a nameless one (a Brother can have none) says
/// "(no name)" in gray, as the Brothers tab does.
fn profile_name<'a>(lang: &LanguageIdentifier, save: &Save, profile: usize) -> iced::widget::Text<'a, Theme> {
    let name = save.profile_text(profile, ProfileText::Name);
    if name.is_empty() {
        text(t!(lang, "brother-no-name")).size(TEXT_BODY).style(muted_text_style)
    } else {
        text(name).size(TEXT_BODY)
    }
}

fn ranking_line<'a>(rank: String, name: iced::widget::Text<'a, Theme>, owner: Option<String>, time: u32) -> Element<'a, Action> {
    let mut who = baseline_row([name.into()]);
    if let Some(owner) = owner {
        who = who.push(caption_on_baseline(text(owner).size(TEXT_CAPTION).style(muted_text_style)));
    }
    row![
        text(rank).size(TEXT_BODY).width(Length::Fixed(28.0)),
        who.width(Fill),
        text(time_label(time)).size(TEXT_BODY),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

/// The picked boss's times while editing: every profile, Mega Man first.
/// One whose slot doesn't hold a real Brother keeps its time but the game
/// doesn't count it, so it's shown and not edited.
fn time_editor<'a>(lang: &LanguageIdentifier, save: &Save, boss: &rom::BossRecord, edit: &EditState) -> Element<'a, Action> {
    let counted = save.boss_time_profiles();
    let record = boss.record;
    let lines: Vec<Element<'a, Action>> = (0..NUM_PROFILES)
        .map(|profile| {
            let time = save.boss_time(profile, record);
            let who = column![
                text(owner_label(lang, profile)).size(TEXT_CAPTION).style(muted_text_style),
                profile_name(lang, save, profile),
            ]
            .spacing(2)
            .width(Length::Fixed(NAME_WIDTH));
            if !counted.contains(&profile) {
                return row![
                    who,
                    text(t!(lang, "sf3-records-not-counted", time = time_label(time)))
                        .size(TEXT_CAPTION)
                        .style(muted_text_style)
                        .width(Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into();
            }
            let has = checkbox(time != NO_BOSS_TIME)
                .on_toggle(move |on| {
                    Action::Game(Arc::new(SetBossTime(profile, record, if on { NEW_TIME } else { NO_BOSS_TIME })))
                })
                .size(TEXT_BODY)
                .style(widgets::chunky_checkbox);
            let mut line = row![who, tip(has, t!(lang, "sf3-records-has-time-tip"))]
                .spacing(8)
                .align_y(Alignment::Center);
            if time != NO_BOSS_TIME {
                let [_, m, s, h] = parts(time);
                // Typing a part writes the whole time again, without hours.
                let set = move |part: usize| {
                    move |v: u32| {
                        let mut p = [m, s, h];
                        p[part] = v;
                        Action::Game(Arc::new(SetBossTime(profile, record, p[0] << 16 | p[1] << 8 | p[2])))
                    }
                };
                let key = |part: u32| TIME_KEY + 3 * profile as u32 + part;
                line = line
                    .push(edit_number_field(key(0), m, MAX_MINUTES, edit, Length::Fixed(PART_WIDTH), set(0)))
                    .push(text(":").size(TEXT_BODY))
                    .push(two_digit_field(key(1), s, 59, edit, set(1)))
                    .push(text(":").size(TEXT_BODY))
                    .push(two_digit_field(key(2), h, 99, edit, set(2)));
            } else {
                line = line.push(text(t!(lang, "sf3-records-no-time")).size(TEXT_CAPTION).style(muted_text_style));
            }
            line.into()
        })
        .collect();
    column(lines).spacing(10).into()
}

/// A two-digit time field (seconds, hundredths, the play time's
/// minutes). It keeps the digits as typed while it has focus, filling
/// from the left as a clock does ("1" is 10, "01" is 1; past `max` it
/// takes `max`), and shows
/// them padded ("01") once it loses focus. Emptied, it stays empty while
/// typed in and takes 0 ("00") when it loses focus.
pub(crate) fn two_digit_field<'a>(
    key: u32,
    value: u32,
    max: u32,
    edit: &EditState,
    on_value: impl Fn(u32) -> Action + 'a,
) -> Element<'a, Action> {
    let draft = edit.field_draft.as_ref().filter(|(k, _)| *k == key).map(|(_, t)| t.clone());
    let shown = draft.clone().unwrap_or_else(|| format!("{value:02}"));
    let edit_of = |action: Action| match action {
        Action::Game(e) => Some(e),
        _ => None,
    };
    // Only an emptied field writes on blur: its 0.
    let blur = Action::FieldBlurred(key, draft.as_deref().filter(|t| t.is_empty()).and_then(|_| edit_of(on_value(0))));
    text_input("00", &shown)
        .on_input(move |typed| {
            let mut digits: String = typed.chars().filter(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() {
                return Action::TypeField(key, digits, None);
            }
            // The digits fill the field from the left, as a clock's do: a
            // single digit is the tens ("1" is 10, not 01). Past the
            // field's top (a third digit, or 75 seconds): its top, as the
            // minutes field does.
            let typed_value = match digits.len() {
                1 => digits.parse::<u32>().unwrap_or(0) * 10,
                2 => digits.parse::<u32>().unwrap_or(0),
                _ => u32::MAX,
            };
            if typed_value > max {
                digits = max.to_string();
            }
            Action::TypeField(key, digits, edit_of(on_value(typed_value.min(max))))
        })
        .on_blur(blur)
        .padding(style::CONTROL_PADDING)
        .size(TEXT_BODY)
        .width(Length::Fixed(PART_WIDTH))
        .style(widgets::chunky_text_input)
        .into()
}

/// The section: the rows on the left, the picked boss's rankings (or,
/// while editing, its times) on the right.
pub fn render<'a>(
    lang: &LanguageIdentifier,
    loaded: &OpenSave,
    save: &Save,
    cart: Option<&rom::Assets>,
    picked: usize,
    edit: Option<&EditState>,
) -> Element<'a, Action> {
    let Some(cart) = cart.filter(|c| !c.boss_records().is_empty()) else {
        return container(text(t!(lang, "sf3-records-no-cart")).size(TEXT_BODY).style(muted_text_style))
            .padding([8, 12])
            .width(Fill)
            .style(widgets::pane)
            .into();
    };
    let bosses = cart.boss_records();
    let picked = picked.min(bosses.len() - 1);
    let rows: Vec<Element<'a, Action>> = bosses
        .iter()
        .enumerate()
        .map(|(i, boss)| boss_row(lang, loaded, save, cart, i, boss, i == picked, edit.is_some()))
        .collect();
    let list = column![
        column![
            text(t!(lang, "sf3-records-title")).size(TEXT_BODY),
            text(t!(lang, "sf3-records-hint")).size(TEXT_CAPTION).style(muted_text_style),
        ]
        .spacing(2),
        column(rows).spacing(6),
    ]
    .spacing(12)
    .width(Fill);
    // The rows scroll on their own and the rankings / times pane stays in
    // view beside them, scrolling inside itself when it doesn't fit.
    let list = scrollable(widgets::scroll_snap(container(list).padding(iced::Padding { right: 14.0, ..Default::default() })))
        .style(widgets::chunky_scrollable)
        .width(Length::FillPortion(1))
        .height(Fill);
    let boss = &bosses[picked];
    let side_body = match edit {
        Some(edit) => time_editor(lang, save, boss, edit),
        None => rankings(lang, save, boss),
    };
    let side_title = if edit.is_some() { t!(lang, "sf3-records-times") } else { t!(lang, "sf3-records-rankings") };
    let side = container(
        column![
            column![
                row![
                    text(side_title).size(TEXT_BODY),
                    // Top-aligned, its first line on the title's baseline:
                    // the note wraps in a narrow pane.
                    caption_on_baseline(
                        text(if edit.is_some() { t!(lang, "sf3-records-times-cap") } else { String::new() })
                            .size(TEXT_CAPTION)
                            .style(muted_text_style),
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Start),
                text(boss.name.clone()).size(TEXT_CAPTION).style(muted_text_style),
            ]
            .spacing(2),
            side_body,
        ]
        .spacing(12),
    )
    .padding([8, 12])
    .width(Fill)
    .style(widgets::pane);
    let mut side = column![side].spacing(10).width(Fill);
    if edit.is_some() {
        let records: Vec<u16> = bosses.iter().map(|b| b.record).collect();
        side = side.push(
            button(text(t!(lang, "sf3-records-set-all-zero")).size(TEXT_BODY))
                .padding(style::CONTROL_PADDING)
                .style(widgets::neutral)
                .on_press(Action::Game(Arc::new(SetAllBossTimes(records, 0)))),
        );
    }
    let side = scrollable(widgets::scroll_snap(container(side).padding(iced::Padding { right: 14.0, ..Default::default() })))
        .style(widgets::chunky_scrollable)
        .width(Length::FillPortion(1))
        .height(Fill);
    container(row![list, side].spacing(style::PANE_GAP).align_y(Alignment::Start))
        .padding([8, 12])
        .width(Fill)
        .height(Fill)
        .style(widgets::pane)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_written_like_the_record_screen() {
        assert_eq!(time_label(0x0000_0001), "0:00:01");
        assert_eq!(time_label(0x0000_0c00), "0:12:00");
        assert_eq!(time_label(0x0001_0203), "1:02:03");
        assert_eq!(time_label(0x0100_0000), "1:00:00:00");
        assert_eq!(time_label(NO_BOSS_TIME), "-:--:--");
    }
}
