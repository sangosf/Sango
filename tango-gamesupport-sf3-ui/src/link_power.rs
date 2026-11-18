//! The Link Power screen (editing), opened from the Overview's Link Power
//! and from Mega Man's page on the Brother tab: where his Link Power comes
//! from (`LinkPower_Compute`), with the parts the Brother tab doesn't
//! edit: the NPC Brothers the story makes (+0x3ab4), their help quests,
//! and Brother battles (+0x3d19). Every change here also writes the new
//! total as his stored Link Power (+0x60), as the game does when the
//! Ability Wave opens.

use std::sync::Arc;

use iced::widget::{button, column, container, mouse_area, row, text, tooltip};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use tango_gamesupport_common_ui::editor::loaded::OpenSave;
use tango_gamesupport_common_ui::editor::view::{edit_number_field, editor_pane, placeholder, tooltip_style, Action, EditState};
use tango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use tango_gamesupport_common_ui::t;
use tango_gamesupport_common_ui::widgets::{self, muted_text_style};
use tango_gamesupport_sf3_dataview::edit::{SetBrotherBattleLinkPower, SetHelpQuestDone, SetNpcBrother};
use tango_gamesupport_sf3_dataview::save::{LINK_POWER_NPC_BROTHERS, MAX_BROTHER_BATTLE_LINK_POWER};
use unic_langid::LanguageIdentifier;

use crate::abilities::{cart_of, save_of};

/// The Brother battles field's key (its own, for its emptied state).
const BATTLES_FIELD_KEY: u32 = 0x2820;
/// The NPC Brothers' name column.
const NAME_WIDTH: f32 = 180.0;
/// The Link Power column.
const POWER_WIDTH: f32 = 56.0;
/// The parts' label column.
const LABEL_WIDTH: f32 = 220.0;

/// The pen that opens the screen, with its tooltip: `size` its icon's
/// size, `padding` the button's.
pub(crate) fn open_button<'a>(lang: &LanguageIdentifier, size: f32, padding: [f32; 2]) -> Element<'a, Action> {
    tooltip(
        button(Icon::Pencil.widget().size(size))
            .on_press(Action::LinkPowerPage(true))
            .padding(padding)
            .style(widgets::neutral),
        container(text(t!(lang, "sf3-link-power-edit")).size(TEXT_CAPTION)).padding(6).style(tooltip_style),
        tooltip::Position::Bottom,
    )
    .into()
}

/// [`open_button`] with `label` after the pen, the pen the caption's size
/// and the label `size`, with no more padding than the label's own line.
pub(crate) fn open_button_labelled<'a>(lang: &LanguageIdentifier, label: String, size: f32) -> Element<'a, Action> {
    tooltip(
        button(
            row![Icon::Pencil.widget().size(TEXT_CAPTION), text(label).size(size)]
                .spacing(4)
                .align_y(Alignment::Center),
        )
        .on_press(Action::LinkPowerPage(true))
        .padding([0.0, 4.0])
        .style(widgets::neutral),
        container(text(t!(lang, "sf3-link-power-edit")).size(TEXT_CAPTION)).padding(6).style(tooltip_style),
        tooltip::Position::Bottom,
    )
    .into()
}

fn caption<'a>(label: String) -> Element<'a, Action> {
    text(label).size(TEXT_CAPTION).style(muted_text_style).into()
}

/// The screen: the parts and their total, the NPC Brothers, then Brother
/// battles, with a button back to where it was opened.
pub(crate) fn page<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, edit: &'a EditState) -> Element<'a, Action> {
    let Some(save) = save_of(loaded) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let cart = cart_of(loaded);
    let header = row![
        button(text(format!("← {}", t!(lang, "sf3-link-power-back"))).size(TEXT_BODY))
            .on_press(Action::LinkPowerPage(false))
            .padding(style::CONTROL_PADDING)
            .style(widgets::neutral),
        text(t!(lang, "sf3-link-power-title")).size(TEXT_BODY),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    // The parts, one per line, then the total.
    let parts = save.link_power_parts();
    let part = |label: String, hint: String, value: u16| -> Element<'a, Action> {
        row![
            column![text(label).size(TEXT_BODY), caption(hint)].spacing(2).width(Length::Fixed(LABEL_WIDTH)),
            text(format!("+{value}")).size(TEXT_BODY),
        ]
        .spacing(12)
        .align_y(Alignment::Center)
        .into()
    };
    let sums = column![
        part(t!(lang, "sf3-link-power-brothers"), t!(lang, "sf3-link-power-brothers-hint"), parts.brothers),
        part(t!(lang, "sf3-link-power-team"), t!(lang, "sf3-link-power-team-hint"), parts.team),
        part(t!(lang, "sf3-link-power-npcs"), t!(lang, "sf3-link-power-npcs-hint"), parts.npcs),
        part(t!(lang, "sf3-link-power-battles"), t!(lang, "sf3-link-power-battles-hint"), parts.battles),
        row![
            column![
                text(t!(lang, "sf3-link-power-total")).size(TEXT_BODY),
                caption(t!(lang, "sf3-link-power-total-hint", stored = save.link_power() as i64)),
            ]
            .spacing(2)
            .width(Length::Fixed(LABEL_WIDTH)),
            text(parts.total().to_string()).size(TEXT_BODY + 8.0),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    ]
    .spacing(12);

    // The NPC Brothers: a tick each, its Link Power, and for the four
    // with a help quest, the quest's flag.
    let list = save.npc_brothers();
    let full = !list.contains(&0);
    let mut npcs = column![
        text(t!(lang, "sf3-link-power-npcs")).size(TEXT_BODY + 2.0),
        caption(t!(lang, "sf3-link-power-npc-list-hint", used = list.iter().filter(|&&n| n != 0).count() as i64)),
    ]
    .spacing(8);
    let tick = |on: bool, label: Option<String>, action: Option<Box<dyn Fn(bool) -> Action + 'a>>| {
        let mut tick = iced::widget::checkbox(on).size(TEXT_BODY).text_size(TEXT_BODY).style(widgets::chunky_checkbox);
        if let Some(label) = label {
            tick = tick.label(label);
        }
        if let Some(action) = action {
            tick = tick.on_toggle(action);
        }
        tick
    };
    for &(id, quest, without, with) in &LINK_POWER_NPC_BROTHERS {
        let name = cart
            .and_then(|c| c.character_name(id))
            .map(str::to_owned)
            .unwrap_or_else(|| t!(lang, "sf3-link-power-character", id = id as i64));
        let on = save.has_npc_brother(id);
        // A full list takes no one new, as in the game.
        let toggle: Option<Box<dyn Fn(bool) -> Action>> =
            (on || !full).then(|| Box::new(move |on| Action::Game(Arc::new(SetNpcBrother(id, on)))) as Box<_>);
        let done = quest.is_some_and(|f| save.help_quest_done(f));
        let power = if on { if done { with } else { without } } else { 0 };
        let mut line = row![
            container(tick(on, Some(name), toggle)).width(Length::Fixed(NAME_WIDTH)),
            text(format!("+{power}")).size(TEXT_BODY).width(Length::Fixed(POWER_WIDTH)),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        if let Some(flag) = quest {
            let quest_tick = tick(
                done,
                Some(t!(lang, "sf3-link-power-help-quest", with = with as i64)),
                Some(Box::new(move |on| Action::Game(Arc::new(SetHelpQuestDone(flag, on))))),
            );
            line = line.push(tooltip(
                quest_tick,
                container(text(t!(lang, "sf3-link-power-help-quest-tip", flag = format!("{flag:#06x}"))).size(TEXT_CAPTION))
                    .padding(6)
                    .style(tooltip_style),
                tooltip::Position::Bottom,
            ));
        }
        npcs = npcs.push(line);
    }
    // Characters the list holds that give no Link Power (none of the
    // story's, as far as is known): shown so they can be taken out.
    for id in list.into_iter().filter(|&n| n != 0 && !LINK_POWER_NPC_BROTHERS.iter().any(|b| b.0 == n)) {
        let name = cart
            .and_then(|c| c.character_name(id))
            .map(|n| format!("{n} ({id})"))
            .unwrap_or_else(|| t!(lang, "sf3-link-power-character", id = id as i64));
        npcs = npcs.push(
            row![
                container(tick(true, Some(name), Some(Box::new(move |on| Action::Game(Arc::new(SetNpcBrother(id, on)))))))
                    .width(Length::Fixed(NAME_WIDTH)),
                text("+0").size(TEXT_BODY).width(Length::Fixed(POWER_WIDTH)),
                caption(t!(lang, "sf3-link-power-other-character")),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        );
    }

    // Brother battles.
    let battles = row![
        column![
            text(t!(lang, "sf3-link-power-battles")).size(TEXT_BODY + 2.0),
            caption(t!(lang, "sf3-link-power-battles-field-hint", max = MAX_BROTHER_BATTLE_LINK_POWER as i64)),
        ]
        .spacing(2)
        .width(Length::Fixed(LABEL_WIDTH)),
        edit_number_field(
            BATTLES_FIELD_KEY,
            save.brother_battle_link_power() as u32,
            MAX_BROTHER_BATTLE_LINK_POWER as u32,
            edit,
            Length::Fixed(80.0),
            |v| Action::Game(Arc::new(SetBrotherBattleLinkPower(v as u8))),
        ),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    editor_pane(
        container(header).width(Fill).padding(style::HEADER_PADDING),
        container(column![sums, npcs, battles].spacing(28)).width(Fill).padding([8, 12]),
    )
}

/// `under` (a screen the Link Power screen opens from), with the screen
/// laid over it while open. `under` is always the stack's first layer,
/// open or not, so iced keeps its widget state (its scroll position)
/// across opening and closing. The screen stands on the plate color,
/// hiding what is under it, and claims the mouse everywhere, so the
/// wheel and clicks never reach the screen under it.
pub(crate) fn over<'a>(under: Element<'a, Action>, screen: Option<Element<'a, Action>>) -> Element<'a, Action> {
    let mut layers = iced::widget::Stack::new().width(Fill).height(Fill).push(under);
    if let Some(screen) = screen {
        let cover = container(screen)
            .width(Fill)
            .height(Fill)
            .style(|theme: &iced::Theme| container::Style {
                background: Some(widgets::plate_color(theme).into()),
                ..Default::default()
            });
        layers = layers.push(mouse_area(cover).interaction(iced::mouse::Interaction::Idle));
    }
    layers.into()
}
