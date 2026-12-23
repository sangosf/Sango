//! The spectating details card, and the disconnect and reconnecting
//! modals.

use super::*;
use sweeten::widget::column;

/// The spectators card under the corner buttons: the match's spectate
/// link and this player's spectator password, each with a copy button,
/// and whether the match is in the public list. Opened by its corner
/// button; nothing here touches the match.
pub(super) fn spectate_details_overlay<'a>(lang: &'a LanguageIdentifier, state: &'a State) -> Option<Element<'a, Message>> {
    let panes = state.pvp_panes.as_ref()?;
    if !panes.spectate_details_shown {
        return None;
    }
    let info = panes.spectate.as_ref()?;
    // "Copied!" once clicked, until the cursor leaves the button.
    let copy = |label: String, msg: Message, which: crate::session::Copied| {
        let label = if state.copied == Some(which) { t!(lang, "session-copied") } else { label };
        iced::widget::mouse_area(
            iced::widget::tooltip(
                button(Icon::ClipboardCopy.widget().size(14.0))
                    .padding([4.0, 6.0])
                    .style(widgets::neutral)
                    .on_press(msg),
                widgets::tooltip_bubble(label),
                iced::widget::tooltip::Position::Bottom,
            )
            .gap(4),
        )
        .on_exit(Message::CopiedSeen)
    };
    let field = |caption: String, value: String, copy_label: String, msg: Message, which: crate::session::Copied| {
        column![
            text(caption).size(TEXT_CAPTION).style(widgets::muted_text_style),
            row![
                text(value).size(TEXT_BODY).font(iced::Font::MONOSPACE),
                copy(copy_label, msg, which),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(2)
    };
    let listing = if info.listed {
        t!(lang, "session-spectate-listed")
    } else {
        t!(lang, "session-spectate-unlisted")
    };
    let body = column![
        row![
            Icon::Eye.widget().size(TEXT_BODY),
            text(t!(lang, "session-spectate-title")).size(TEXT_BODY),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        field(
            t!(lang, "session-spectate-link"),
            info.link(),
            t!(lang, "session-spectate-copy-link"),
            Message::CopySpectateLink,
            crate::session::Copied::SpectateLink,
        ),
        field(
            t!(lang, "session-spectate-password"),
            info.password.clone(),
            t!(lang, "session-spectate-copy-password"),
            Message::CopySpectatePassword,
            crate::session::Copied::SpectatePassword,
        ),
        text(t!(lang, "session-spectate-password-tip"))
            .size(TEXT_CAPTION)
            .style(widgets::muted_text_style),
        text(listing).size(TEXT_CAPTION).style(widgets::muted_text_style),
    ]
    .spacing(8)
    .width(Length::Fixed(380.0));
    // The theme's panel, as the netgraph's frame-delay popover: the
    // warning plate (yellow) is the build warning's alone.
    let panel = container(body).padding(14).style(widgets::panel);
    // A press on the card stays on it; anywhere else closes it.
    let panel = iced::widget::mouse_area(panel)
        .on_press(Message::Nothing)
        .interaction(iced::mouse::Interaction::Idle);
    let away = iced::widget::mouse_area(iced::widget::Space::new().width(Fill).height(Fill))
        .on_press(Message::ToggleSpectateDetails);
    Some(
        stack![
            away,
            container(panel)
                .width(Fill)
                .height(Fill)
                .align_x(iced::alignment::Horizontal::Right)
                .align_y(iced::alignment::Vertical::Top)
                .padding(iced::Padding {
                    top: 56.0,
                    right: 12.0,
                    ..Default::default()
                }),
        ]
        .into(),
    )
}

/// Disconnect confirmation modal (PvP-only). Centered panel with a
/// dimmed click-to-dismiss backdrop — same shape as app.rs's
/// in-session Settings modal so the two read as the same family
/// of "this interrupts what you're doing" dialogs. Sits above
/// the options popover in the stack so it covers the menu if
/// the user somehow re-opened it.
pub(super) fn disconnect_overlay<'a>(lang: &'a LanguageIdentifier, state: &'a State) -> Option<Element<'a, SessionMessage>> {
    let now = iced::time::Instant::now();
    if !state.disconnect.visible(now) {
        return None;
    }
    let progress = state.disconnect.progress(now);
    let title = text(t!(lang, "playback-disconnect-prompt")).size(TEXT_BODY + 4.0);
    let body_text = text(t!(lang, "playback-disconnect-detail")).style(widgets::muted_text_style);
    let cancel_btn = widgets::labeled_icon_button(
        Icon::X,
        t!(lang, "playback-cancel"),
        SessionMessage::Pvp(Message::CloseDisconnectConfirm),
        [8.0, 14.0],
        widgets::neutral,
    );
    let disconnect_btn = widgets::labeled_icon_button(
        Icon::Unplug,
        t!(lang, "playback-disconnect"),
        SessionMessage::Close,
        [8.0, 14.0],
        widgets::danger_button,
    );
    let buttons = row![horizontal_space(), cancel_btn, disconnect_btn]
        .spacing(8)
        .align_y(Alignment::Center);
    let panel = container(column![title, body_text, buttons].spacing(14).width(Fill))
        .width(iced::Length::Fixed(420.0))
        .padding(20)
        .style(widgets::panel);
    // Dim + click-swallow + centering come from the shared
    // scaffolding; the dismiss handler is only armed while the
    // modal is actually open so a click during the fade-out can't
    // re-fire the close.
    Some(widgets::modal_layer(
        anim::pop(panel, progress, 8.0),
        0.55 * progress,
        SessionMessage::NoOp,
        state
            .disconnect
            .shown()
            .then_some(SessionMessage::Pvp(Message::CloseDisconnectConfirm)),
    ))
}

/// The automatic mid-match reconnect modal: shown while a dropped direct link is
/// being transparently rebuilt ([`PvpSession::is_reconnecting`]). The emulator
/// is paused underneath, so this is a static notice rather than an animated
/// one — plus a Disconnect escape hatch (routes through [`Message::Close`], same
/// as the confirm dialog's) so the user can abandon the wait. Pushed last in
/// [`view`] so it sits above every other layer.
pub(super) fn reconnecting_overlay<'a>(lang: &'a LanguageIdentifier, pvp: &'a PvpSession) -> Option<Element<'a, SessionMessage>> {
    if !pvp.is_reconnecting() {
        return None;
    }
    let title = text(t!(lang, "playback-reconnecting")).size(TEXT_BODY + 4.0);
    let body_text = text(t!(lang, "playback-reconnecting-detail")).style(widgets::muted_text_style);
    // Depleting bar for the time left before give-up, in place of a text
    // countdown: it fills the panel width (no wrap/min-width pitfall) and the
    // coordinator ticks the session redraw ~30 fps while paused so it eases down.
    let time_left = pvp.reconnect_progress().unwrap_or(0.0);
    let progress = iced::widget::progress_bar(0.0..=1.0, time_left)
        .length(Fill)
        .girth(6.0)
        .style(|theme: &iced::Theme| iced::widget::progress_bar::Style {
            background: iced::Background::Color(iced::Color {
                a: 0.12,
                ..iced::Color::WHITE
            }),
            bar: iced::Background::Color(theme.extended_palette().primary.base.color),
            border: iced::Border {
                radius: 3.0.into(),
                ..Default::default()
            },
        });
    let disconnect_btn = widgets::labeled_icon_button(
        Icon::Unplug,
        t!(lang, "playback-disconnect"),
        SessionMessage::Close,
        [8.0, 14.0],
        widgets::danger_button,
    );
    let buttons = row![horizontal_space(), disconnect_btn]
        .spacing(8)
        .align_y(Alignment::Center);
    let panel = container(column![title, body_text, progress, buttons].spacing(14).width(Fill))
        .width(iced::Length::Fixed(420.0))
        .padding(20)
        .style(widgets::panel);
    // Solid dim, no dismiss-on-press: the user leaves only via Disconnect (or
    // the link returning, which clears the overlay on its own).
    Some(widgets::modal_layer(panel.into(), 0.55, SessionMessage::NoOp, None))
}
