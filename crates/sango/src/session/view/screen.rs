//! The session view: the active session's screen over the emulator
//! body, with the overlays every kind shares.

use super::*;

/// A directional player marker in the original 8-pixel legend slot.
pub(super) fn player_arrow<'a, M: 'a>(arrow: Icon, firmware_color: Option<u8>) -> Element<'a, M> {
    arrow
        .widget()
        .size(12.0)
        .width(8.0)
        .align_x(iced::alignment::Horizontal::Center)
        .wrapping(iced::advanced::text::Wrapping::None)
        .style(move |theme| iced::widget::text::Style {
            color: Some(crate::ui::theme::player_color(theme, firmware_color)),
        })
        .into()
}

/// The active session's screen, or nothing while none is running.
pub fn view(ctx: Ctx<'_>) -> Element<'_, Message> {
    let Some(session) = ctx.state.active.as_deref() else {
        return iced::widget::Space::new().width(Fill).height(Fill).into();
    };
    // Each session kind assembles its own screen. The engine-side
    // trait deliberately knows nothing about rendering, so this is the
    // one place a session's concrete kind picks its view.
    if let Some(s) = session.downcast_ref::<crate::session::replay::ReplaySession>() {
        // Shown as the match its player played (Debug tab).
        match ctx.state.match_look {
            Some(frame_delay) if ctx.state.live.is_none() => pvp::replay_as_match(s, frame_delay, ctx),
            _ => replay::view(s, ctx),
        }
    } else if let Some(s) = session.downcast_ref::<crate::session::pvp::PvpSession>() {
        pvp::view(s, ctx)
    } else if session
        .downcast_ref::<crate::session::singleplayer::SinglePlayerSession>()
        .is_some()
    {
        singleplayer::view(ctx)
    } else if let Some(s) = session.downcast_ref::<crate::session::training::TrainingSession>() {
        training::view(s, ctx)
    } else {
        // Unreachable today — the four kinds above are the only
        // Session impls anywhere.
        iced::widget::Space::new().width(Fill).height(Fill).into()
    }
}

/// The cursor where nothing under it asks for one of its own: hidden once
/// it has sat still. Anything of the UI does ask (a panel's plain parts
/// for `Idle`), so it stays visible there.
pub fn idle_cursor(state: &State) -> iced::mouse::Interaction {
    if state.cursor_hidden {
        iced::mouse::Interaction::Hidden
    } else {
        iced::mouse::Interaction::None
    }
}

/// Shared closer for every session screen: the topmost Esc
/// hold-to-quit chip, then the cursor-wake mouse area.
/// iced's mouse_area, not sweeten's: sweeten 0.14 gates all its
/// enter/move/exit dispatches on the cursor being inside the
/// bounds, which makes `on_exit` unreachable (the cursor is
/// outside by definition when it fires).
pub(super) fn finish_session_stack<'a>(
    ctx: Ctx<'a>,
    mut stacked: iced::widget::Stack<'a, Message>,
) -> Element<'a, Message> {
    let (lang, state) = (ctx.lang, ctx.state);
    if ctx.show_fps {
        stacked = stacked.push(hud::fps_overlay(state));
    }
    // Topmost: the Esc hold-to-quit countdown chip (see
    // `exit_hold_overlay` for why it outranks even the reconnect
    // modal).
    if let Some(o) = exit_hold_overlay(lang, state) {
        stacked = stacked.push(o);
    }
    iced::widget::mouse_area(stacked)
        .on_move(|_| Message::MouseMoved)
        .on_right_press(Message::RightPressed)
        .interaction(idle_cursor(state))
        .into()
}

/// Body: framebuffer + optional setup panes over a pure-black backdrop
/// that spans the full body width.
/// `slots` are the PvP setup-drawer slots (`[left, right]`), each
/// `Some(width)` while that drawer holds the row open — see the
/// comment on `drawer_slot` below; always `[None, None]` outside PvP.
pub(super) fn emulator_body<'a>(frame: Element<'a, Message>, slots: [Option<f32>; 2]) -> Element<'a, Message> {
    let frame_container = container(frame).center(Fill);
    let backdrop: Element<'a, Message> = container(iced::widget::Space::new().width(Fill).height(Fill))
        .style(|_: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(iced::Color::BLACK)),
            ..Default::default()
        })
        .into();

    // Left/right drawer SLOTS for PvP. The panes themselves render
    // as overlay layers in [`view`] (`setup_drawers_overlay`) so
    // they can layer above the corner commands; the row only claims
    // their width so the emulator docks aside. The space is claimed
    // eagerly and handed back eagerly: an OPEN drawer holds its slot
    // (while the pane slides in over it), but the moment it starts
    // closing the slot collapses — the emulator expands right away —
    // and the exit slide plays out over the reflowed body. The
    // matching edge handle rides the drawer's inner edge either way
    // (`setup_handles_overlay`). A slot's width is its drawer's, so a
    // resize drag moves the emulator's edge in step with the pane's.
    let drawer_slot = |w: f32| iced::widget::Space::new().width(iced::Length::Fixed(w)).height(Fill);
    let mut content_row = row![].spacing(0).height(Fill).width(Fill);
    if let Some(w) = slots[0] {
        content_row = content_row.push(drawer_slot(w));
    }
    content_row = content_row.push(container(frame_container).width(Fill).height(Fill));
    if let Some(w) = slots[1] {
        content_row = content_row.push(drawer_slot(w));
    }
    let body = stack![backdrop, Element::from(content_row)];
    container(body).width(Fill).height(Fill).into()
}
