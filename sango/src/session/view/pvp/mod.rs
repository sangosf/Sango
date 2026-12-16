//! Live-PvP session view: the setup drawers and their edge handles,
//! the telemetry deck (see [`telemetry`]), and the disconnect /
//! reconnect modals. The [`Message`]s those controls emit are handled in
//! [`crate::session::update::pvp`].

use super::*;
use crate::session::pvp::PvpSession;
pub use crate::session::update::pvp::Message;
use crate::session::Message as SessionMessage;
use crate::ui::theme::player_color;
use sango_gamesupport::OpaqueBuildWarnings;
// Explicit so these win over iced's prelude `column!`/`row!` macros (see mod.rs).
use sweeten::widget::{column, row};

mod telemetry;
pub use telemetry::{NETGRAPH_CACHED, NETGRAPH_NO_LINES, NETGRAPH_TEST};
use telemetry::{frame_delay_overlay, telemetry_panel};

/// Docked sidebar surface for the PvP setup drawers — flush with
/// its screen edge, full height, square corners, no border or
/// shadow. A near-opaque scrim in the page background so the save
/// view inside stays readable over the bezel art without reading
/// as a floating card.
fn setup_sidebar_plate(theme: &iced::Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(iced::Background::Color(iced::Color {
            a: 0.95,
            ..theme.palette().background
        })),
        text_color: Some(theme.palette().text),
        ..Default::default()
    }
}

/// Width of the resize grip carved out of a setup drawer's inner
/// edge — the strip that takes the drag. Deliberately wider than what
/// it paints ([`SETUP_GRIP_RULE_W`]): the edge has to be easy to hit,
/// but a 6px band running the drawer's full height would read as a
/// structural divider rather than a hairline.
const SETUP_GRIP_W: f32 = 6.0;

/// Painted width of the grip — a hairline hugging the pane's true
/// inner edge, inside the wider hit band.
const SETUP_GRIP_RULE_W: f32 = 1.0;

/// The grip's hairline: a faint vertical rule down the drawer's inner
/// edge. It's the only resting mark that the edge is draggable — the
/// resize cursor takes over the moment the pointer is on it.
fn setup_grip_plate(theme: &iced::Theme) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(iced::Background::Color(iced::Color {
            a: 0.08,
            ..theme.palette().text
        })),
        ..Default::default()
    }
}

/// Live PvP: emulator with setup-drawer slots, the drawer edge
/// handles, the drawers themselves, telemetry, and the
/// disconnect / reconnect modals.
pub(crate) fn view<'a>(p: &'a PvpSession, ctx: Ctx<'a>) -> Element<'a, SessionMessage> {
    let Ctx { lang, state, .. } = ctx;
    let now = iced::time::Instant::now();
    let show_netgraph = !ctx.hide_netgraph;
    let frame = framebuffer_view(
        ctx,
        None,
        iced::alignment::Horizontal::Center,
        iced::alignment::Vertical::Center,
    );
    // The telemetry bar takes its height off the bottom of the game
    // region; the same off the top keeps the screen centred in the window
    // rather than pushed up by the bar, unless the user lets it move.
    let top = if show_netgraph && !ctx.netgraph_moves_screen { state.telemetry_height } else { 0.0 };
    let frame = container(frame)
        .padding(iced::Padding {
            top,
            ..Default::default()
        })
        .width(Fill)
        .height(Fill)
        .into();
    let panes = state.pvp_panes.as_ref();
    // A claimed slot reserves its drawer's current width, so a resize
    // drag walks the emulator's edge along with the pane's.
    let slots = [
        panes
            .filter(|p| p.local_loaded.is_some() && state.self_panel.shown())
            .map(|p| p.pane_width(0)),
        panes
            .filter(|p| p.opponent_loaded.is_some() && state.opponent_panel.shown())
            .map(|p| p.pane_width(1)),
    ];
    let body = emulator_body(frame, slots);
    let mut game_stack = stack![body];
    // A drawer pane mid-animation draws in iced's floating layer, above every
    // base stack layer. The build warning is hoisted alongside it so the
    // warning stays explicit; the top-right commands remain below the drawer.
    let drawer_moving = state.self_panel.is_animating(now) || state.opponent_panel.is_animating(now);
    if state.controls_anim.visible(now) {
        // The setup toggles ride the screen edges as drawer handles
        // (the replay transport's slot in the layer order).
        let colors = p.firmware_colors();
        game_stack = game_stack.push(setup_handles_overlay_with_tints(
            lang,
            state,
            state.controls_anim.progress(now),
            [true; 2],
            move |theme, side| player_color(theme, colors[side]),
        ));
        // Settings + tear-down, top-right; a live link routes the
        // tear-down through the disconnect confirm (whose copy
        // carries the unplug framing); once the link is already gone
        // (`latency()` = None ⇒ remote dropped) there's nothing left
        // to protect, so it closes directly. Pushed BEFORE the setup
        // drawers so an open drawer layers over them rather than the
        // buttons intruding on the pane.
        let tear_down_msg = if p.latency().is_some() {
            SessionMessage::Pvp(Message::OpenDisconnectConfirm)
        } else {
            SessionMessage::Close
        };
        game_stack = game_stack.push(corner_commands_overlay(lang, state, tear_down_msg, slots[1].is_some()));
    }
    // Setup drawers — above the corner commands, within the game region. The
    // telemetry panel occupies its own layout region below this whole stack.
    for pane in setup_drawers_overlay(lang, state, [true; 2]) {
        game_stack = game_stack.push(pane.map(SessionMessage::Pvp));
    }
    // Drag capture, above the drawers: a Stack takes the topmost
    // non-None mouse interaction, so this has to outrank the pane's
    // own `Idle` for the resize cursor to hold across the drawer the
    // user is sizing (see `pane_resize_capture`).
    if panes.is_some_and(|p| p.pane_drag.is_some()) {
        game_stack = game_stack.push(pane_resize_capture().map(SessionMessage::Pvp));
    }
    // Advisory only: invalid committed builds never alter the running
    // session, but remain explicit until the player dismisses this card.
    // The match's result can't be trusted: shown whether or not the
    // netgraph is, until dismissed. Both at the top of the game, one
    // under the other: in the usual layouts the top is the battle view,
    // and the touch screen below stays clear.
    if let Some(o) = warning_cards_overlay(
        build_warning_card(lang, state),
        match_warning_card(lang, p.console_split(), p.desync(), state),
    ) {
        game_stack = game_stack.push(keep_above_drawers(o.map(SessionMessage::Pvp), drawer_moving));
    }
    if let Some(o) = spectate_details_overlay(lang, state) {
        game_stack = game_stack.push(keep_above_drawers(o.map(SessionMessage::Pvp), drawer_moving));
    }

    // The enabled netgraph has its own status region below the game stack.
    let game = container(game_stack).width(Fill).height(Fill);
    let layout = column![game]
        .push_maybe(
            show_netgraph.then(|| telemetry_panel(lang, p, state, ctx.net_sim_tester).map(SessionMessage::Pvp)),
        )
        .width(Fill)
        .height(Fill);
    let mut stacked = stack![layout];

    if show_netgraph {
        if let Some(o) = frame_delay_overlay(lang, p, state) {
            stacked = stacked.push(o.map(SessionMessage::Pvp));
        }
        if ctx.net_sim_tester {
            if let Some(o) = telemetry::net_sim_overlay(lang, state) {
                stacked = stacked.push(o.map(SessionMessage::Pvp));
            }
        }
    }

    if let Some(o) = disconnect_overlay(lang, state) {
        stacked = stacked.push(o);
    }
    // The auto-reconnect modal. Above the disconnect-confirm so that if
    // the link drops while that prompt is open, "Reconnecting…" reads over it.
    if let Some(o) = reconnecting_overlay(lang, p) {
        stacked = stacked.push(o);
    }
    finish_session_stack(ctx, stacked)
}

/// The spectators card under the corner buttons: the match's spectate
/// link and this player's spectator password, each with a copy button,
/// and whether the match is in the public list. Opened by its corner
/// button; nothing here touches the match.
fn spectate_details_overlay<'a>(lang: &'a LanguageIdentifier, state: &'a State) -> Option<Element<'a, Message>> {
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
    let panel = iced::widget::mouse_area(panel).on_press(Message::Nothing);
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

/// A non-modal, height-capped warning for the opponent's invalid committed
/// build. Their save is validated locally from the exact bytes the match runs,
/// so a modified peer cannot suppress the warning by lying on the wire.
/// Exact opponent details are shown even when their setup drawer is blinded:
/// once the build violates the rules, the violations take precedence over the
/// setup-privacy preference.
fn build_warning_card(lang: &LanguageIdentifier, state: &State) -> Option<Element<'static, Message>> {
    const WARNING_WIDTH: f32 = 600.0;
    const WARNING_MAX_HEIGHT: f32 = 360.0;

    let panes = state.pvp_panes.as_ref()?;
    if panes.build_warning_dismissed {
        return None;
    }
    let warnings = panes.opponent_build_warnings.as_ref()?;

    let warning_text_style = |theme: &iced::Theme| iced::widget::text::Style {
        color: Some(theme.palette().warning),
    };
    let header = row![
        Icon::AlertTriangle
            .widget()
            .size(TEXT_BODY + 2.0)
            .style(warning_text_style),
        text(t!(lang, "session-build-warning-title"))
            .size(TEXT_BODY + 2.0)
            .style(warning_text_style),
        horizontal_space(),
        widgets::icon_button(
            Icon::X,
            t!(lang, "session-build-warning-dismiss"),
            Message::DismissBuildWarning,
            [4.0, 4.0],
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let expanded = panes.build_warning_violations_expanded;
    let toggle = widgets::labeled_icon_button(
        if expanded { Icon::ChevronUp } else { Icon::ChevronDown },
        if expanded {
            t!(lang, "session-build-warning-hide-violations")
        } else {
            t!(lang, "session-build-warning-show-violations")
        },
        Message::ToggleBuildWarningViolations,
        [6.0, 8.0],
        widgets::neutral,
    );
    let mut body = column![header, toggle].spacing(10).width(Fill);
    if expanded {
        let violations = build_warning_violations(warnings, lang);
        body = body.push(
            iced::widget::scrollable(violations)
                .style(widgets::chunky_scrollable)
                .height(Length::Shrink)
                .width(Fill),
        );
    }
    let panel = container(body)
        .width(Length::Fixed(WARNING_WIDTH))
        .max_height(WARNING_MAX_HEIGHT)
        .padding(16)
        .style(build_warning_plate);

    // Claim only the card's own mouse region (see `warning_cards_overlay`).
    Some(iced::widget::mouse_area(panel).interaction(iced::mouse::Interaction::Idle).into())
}

/// The warning cards, top-centre of the game region, one under the other.
/// Each card claims only its own mouse region; the rest of this
/// full-region placement stays transparent, so controls and gameplay input
/// outside the cards remain usable while they are visible.
fn warning_cards_overlay(
    build: Option<Element<'static, Message>>,
    match_: Option<Element<'static, Message>>,
) -> Option<Element<'static, Message>> {
    if build.is_none() && match_.is_none() {
        return None;
    }
    Some(
        container(column![].push_maybe(build).push_maybe(match_).spacing(8))
            .width(Fill)
            .height(Fill)
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Top)
            .padding(16)
            .into(),
    )
}

/// A non-modal warning that the match's result can't be trusted: the
/// pair's two consoles split (player 1's console and player 2's are
/// showing two different fights, on both PCs alike), or the two PCs'
/// simulations desynced. The match plays on either way. Under the build
/// warning, until dismissed; a finding that turns up after a dismiss
/// brings it back.
fn match_warning_card(
    lang: &LanguageIdentifier,
    split: Option<sango_session::pvp::ConsoleSplit>,
    desync: Option<sango_session::pvp::Desync>,
    state: &State,
) -> Option<Element<'static, Message>> {
    const WARNING_WIDTH: f32 = 600.0;

    let panes = state.pvp_panes.as_ref()?;
    let [split_dismissed, desync_dismissed] = panes.match_warning_dismissed;
    let split = split.filter(|_| !split_dismissed);
    let desync = desync.filter(|_| !desync_dismissed);
    if split.is_none() && desync.is_none() {
        return None;
    }

    let warning_text_style = |theme: &iced::Theme| iced::widget::text::Style {
        color: Some(theme.palette().warning),
    };
    let mut findings: Vec<(String, String)> = Vec::new();
    if let Some(s) = split {
        findings.push((
            t!(lang, "session-console-split-title"),
            t!(lang, "session-console-split-body", round = s.round as i64),
        ));
    }
    if let Some(d) = desync {
        findings.push((
            t!(lang, "session-desync-title"),
            t!(lang, "session-desync-body", time = match_time(d.first_tick)),
        ));
    }
    let mut body = column![].spacing(10).width(Fill);
    for (i, (title, detail)) in findings.into_iter().enumerate() {
        let mut header = row![
            Icon::AlertTriangle
                .widget()
                .size(TEXT_BODY + 2.0)
                .style(warning_text_style),
            text(title).size(TEXT_BODY + 2.0).style(warning_text_style),
            horizontal_space(),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if i == 0 {
            header = header.push(widgets::icon_button(
                Icon::X,
                t!(lang, "session-match-warning-dismiss"),
                Message::DismissMatchWarning,
                [4.0, 4.0],
            ));
        }
        body = body.push(header).push(text(detail).size(TEXT_BODY));
    }
    let panel = container(body)
        .width(Length::Fixed(WARNING_WIDTH))
        .padding(16)
        .style(build_warning_plate);
    // Only the card's own region takes the mouse, as with the build
    // warning.
    Some(iced::widget::mouse_area(panel).interaction(iced::mouse::Interaction::Idle).into())
}

/// How far into the match tick `tick` is, `m:ss` (the DS's 59.8261 frames
/// a second, one tick each).
fn match_time(tick: u32) -> String {
    let secs = (f64::from(tick) / 59.8261) as u32;
    format!("{}:{:02}", secs / 60, secs % 60)
}

fn build_warning_violations(warnings: &OpaqueBuildWarnings, lang: &LanguageIdentifier) -> Element<'static, Message> {
    let mut rows = column![].spacing(4);
    for violation in warnings.format(lang) {
        rows = rows.push(
            row![
                text("•").size(TEXT_CAPTION),
                text(violation).size(TEXT_CAPTION).width(Fill),
            ]
            .spacing(7)
            .align_y(Alignment::Start),
        );
    }
    rows.into()
}

fn build_warning_plate(theme: &iced::Theme) -> iced::widget::container::Style {
    let warning = theme.palette().warning;
    let background = widgets::mix(
        theme.palette().background,
        warning,
        if theme.extended_palette().is_dark { 0.13 } else { 0.08 },
    );
    iced::widget::container::Style {
        background: Some(iced::Background::Color(background)),
        text_color: Some(theme.palette().text),
        border: iced::Border {
            radius: widgets::tech_radius(12.0),
            width: 1.5,
            color: iced::Color { a: 0.85, ..warning },
        },
        shadow: iced::Shadow {
            color: iced::Color { a: 0.22, ..warning },
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
        snap: false,
    }
}

/// The PvP setup drawers, one overlay layer per visible pane. Each
/// is a docked sidebar flush with its screen edge — full height,
/// square corners, only the content padded — whose width
/// `emulator_body`'s drawer slots reserve in the layout while it's
/// open, and whose inner edge is the grip that resizes it (the
/// docked outer edge never moves). Rendered as stack layers (rather
/// than row members) so the drawers sit ABOVE the corner commands — an open
/// drawer covers the Settings / Close buttons instead of having them intrude
/// on its content. Telemetry is outside this stack in its own bottom region.
/// Mid-slide the panes draw in iced's floating layer, above every base layer
/// (see `anim::slide_in` / `keep_above_drawers`).
pub(in crate::session::view) fn setup_drawers_overlay<'a>(
    lang: &'a LanguageIdentifier,
    state: &'a State,
    seats: [bool; 2],
) -> Vec<Element<'a, Message>> {
    let now = iced::time::Instant::now();
    let Some(s) = state.pvp_panes.as_ref() else {
        return Vec::new();
    };
    let setup_pane = |panel: Element<'a, Message>, side: usize, progress: f32| -> Element<'a, Message> {
        let on_left = side == 0;
        let width = s.pane_width(side);
        let body = container(panel).width(Fill).height(Fill).padding(style::PANE_PADDING);
        // The inner edge doubles as the drawer's resize grip — carved
        // out of the pane's own width, so a drag moves that edge while
        // the outer one stays docked to the screen. The band is the hit
        // area; the hairline it paints sits at the far side of it, on
        // the pane's actual edge.
        let rule = container(iced::widget::Space::new().width(Fill).height(Fill))
            .width(iced::Length::Fixed(SETUP_GRIP_RULE_W))
            .height(Fill)
            .style(setup_grip_plate);
        let grip = iced::widget::mouse_area(
            container(rule)
                // Whole screen pixels: on the opponent drawer the grip comes
                // before the body, and 6 px at 125% (7.5 screen px) would
                // put the whole body half a screen pixel off the grid.
                .width(iced::Length::Fixed({
                    let scale = sango_ui::widgets::pixel_scale();
                    (SETUP_GRIP_W * scale).round() / scale
                }))
                .height(Fill)
                .align_x(if on_left {
                    iced::alignment::Horizontal::Right
                } else {
                    iced::alignment::Horizontal::Left
                }),
        )
        .interaction(iced::mouse::Interaction::ResizingHorizontally)
        .on_press(Message::StartPaneResize(side, width));
        // Explicitly Fill, not the row's default Shrink: the body has
        // to claim everything the fixed-width plate isn't giving the
        // grip.
        let inner = if on_left { row![body, grip] } else { row![grip, body] }
            .width(Fill)
            .height(Fill);
        let pane = container(inner)
            .width(iced::Length::Fixed(width))
            .height(Fill)
            .style(setup_sidebar_plate);
        // An opaque plate must be opaque to the mouse too: iced's
        // Stack lets the cursor reach lower layers anywhere the
        // upper one reports no interaction, so without this a
        // click on a quiet patch of the pane would press the
        // corner commands hidden beneath it.
        let pane = iced::widget::mouse_area(pane).interaction(iced::mouse::Interaction::Idle);
        // The drawer slides its full width in and out — it docks flush
        // with its screen edge, so travel and width are the same thing.
        let from_dx = if on_left { -width } else { width };
        anim::slide_in(pane, progress, iced::Vector::new(from_dx, 0.0))
    };
    // No cover gate (`streamer_mode` false): opening a drawer is already
    // the choice to see that setup, so it shows straight away.
    let mut panes: Vec<Element<'a, Message>> = Vec::new();
    if let Some(me) = s
        .local_loaded
        .as_ref()
        .filter(|_| seats[0] && (state.self_panel.shown() || state.self_panel.is_animating(now)))
    {
        let panel = me
            .editor
            .view(lang, me, false, None, None, false, false)
            .map(Message::SelfSaveView);
        let pane = setup_pane(panel, 0, state.self_panel.progress(now));
        panes.push(
            container(pane)
                .width(Fill)
                .height(Fill)
                .align_x(iced::alignment::Horizontal::Left)
                .into(),
        );
    }
    if let Some(opponent) = s
        .opponent_loaded
        .as_ref()
        .filter(|_| seats[1] && (state.opponent_panel.shown() || state.opponent_panel.is_animating(now)))
    {
        let panel = opponent
            .editor
            .view(lang, opponent, false, None, None, false, false)
            .map(Message::OpponentSaveView);
        let pane = setup_pane(panel, 1, state.opponent_panel.progress(now));
        panes.push(
            container(pane)
                .width(Fill)
                .height(Fill)
                .align_x(iced::alignment::Horizontal::Right)
                .into(),
        );
    }
    panes
}

/// The full-window layer that owns the cursor while a drawer edge is
/// being dragged. `mouse_area` only reports moves and releases over
/// its OWN bounds, so the 6px grip alone would drop the drag the
/// instant the cursor outran it; this covers the whole window instead
/// and reports window-relative x. Leaving the window ends the drag
/// too — the release that happens out there never comes back.
///
/// It sets no `on_press`, so it captures nothing: clicks still reach
/// the layers below once the drag is over and the layer is gone.
pub(in crate::session::view) fn pane_resize_capture<'a>() -> Element<'a, Message> {
    iced::widget::mouse_area(iced::widget::Space::new().width(Fill).height(Fill))
        .interaction(iced::mouse::Interaction::ResizingHorizontally)
        .on_move(|p| Message::PaneResizeMoved(p.x))
        .on_release(Message::EndPaneResize)
        .on_exit(Message::EndPaneResize)
        .into()
}

/// Hoist a persistent chrome layer into iced's floating layer —
/// an invisible sub-pixel translation — so it keeps drawing above
/// a drawer pane mid-animation (which floats, and floats render
/// above every base stack layer; among floats, tree order wins, and this layer
/// comes after the drawer). Used by the build warning, whose advisory must not
/// disappear during a drawer transition. Only applied while a drawer is
/// actually moving: hoisted permanently, it would also paint over modals.
fn keep_above_drawers(el: Element<'_, SessionMessage>, drawer_moving: bool) -> Element<'_, SessionMessage> {
    if drawer_moving {
        iced::widget::float(el)
            .translate(|_bounds, _viewport| iced::Vector::new(0.0, 0.001))
            .into()
    } else {
        el
    }
}

/// Setup-panel handles with the replay view's standard seat colors.
pub(in crate::session::view) fn setup_handles_overlay<'a>(
    lang: &'a LanguageIdentifier,
    state: &'a State,
    hide_progress: f32,
    seats: [bool; 2],
) -> Element<'a, SessionMessage> {
    setup_handles_overlay_with_tints(lang, state, hide_progress, seats, |_, side| {
        [widgets::FIELD_RED, widgets::FIELD_BLUE][side]
    })
}

/// Setup-panel handles, riding the screen edges they control.
/// The local setup sits on the left and the opponent on the right in live PvP.
/// Each is drawn as a tab emerging from its edge — square
/// against the edge, rounded on the inner corners — with a
/// chevron that points the way the click will move the drawer
/// (inward to open, back out to close) tinted in the side's
/// accent. They ride the shared auto-hide, slipping out through
/// their own edges; the opponent handle isn't rendered at all
/// while the peer has blinded their setup.
pub(in crate::session::view) fn setup_handles_overlay_with_tints<'a>(
    lang: &'a LanguageIdentifier,
    state: &'a State,
    hide_progress: f32,
    seats: [bool; 2],
    accent_for: impl Fn(&Theme, usize) -> Color + Copy + 'a,
) -> Element<'a, SessionMessage> {
    let now = iced::time::Instant::now();
    let panes = state.pvp_panes.as_ref();

    // `side`: which screen edge the tab grows out of (0 = left).
    // `drawer_progress`: how far the tab's drawer is out (0..1) —
    // the tab rides the drawer's moving inner edge.
    // `drawer_width`: that drawer's travel, so the tab lands on the
    // edge wherever the user has dragged it.
    let handle = |side: usize,
                  open: bool,
                  drawer_progress: f32,
                  drawer_width: f32,
                  label: String,
                  msg: Option<SessionMessage>|
     -> Element<'a, SessionMessage> {
        let on_left = side == 0;
        // Open chevrons point back toward the edge (push the
        // drawer shut), closed ones inward (pull it open).
        let icon = match (on_left, open) {
            (true, false) | (false, true) => Icon::ChevronRight,
            (true, true) | (false, false) => Icon::ChevronLeft,
        };
        // Square against the edge, rounded inner corners.
        let radius = if on_left {
            iced::border::Radius {
                top_left: 0.0,
                top_right: 8.0,
                bottom_right: 8.0,
                bottom_left: 0.0,
            }
        } else {
            iced::border::Radius {
                top_left: 8.0,
                top_right: 0.0,
                bottom_right: 0.0,
                bottom_left: 8.0,
            }
        };
        let enabled = msg.is_some();
        let style = move |theme: &iced::Theme, status: iced::widget::button::Status| {
            let accent = accent_for(theme, side);
            let mut st = if open {
                // Lit accent plate while the pane is out.
                widgets::tinted_button(theme, status, accent)
            } else {
                telemetry_plate_button(theme, status)
            };
            if !open {
                // The chevron carries the side's identity even at
                // rest; a disabled handle goes muted instead.
                st.text_color = if enabled { accent } else { widgets::muted_color(theme) };
            }
            st.border.radius = radius;
            // No glow shadow on a flush tab — it would paint a
            // halo onto the screen edge.
            st.shadow = iced::Shadow::default();
            st
        };
        let mut btn = button(
            container(icon.widget().size(14.0))
                .width(Fill)
                .height(Fill)
                .center(Fill),
        )
        .padding(0)
        .width(iced::Length::Fixed(18.0))
        .height(iced::Length::Fixed(56.0))
        .style(style);
        if let Some(m) = msg {
            btn = btn.on_press(m);
        }
        let tip = iced::widget::tooltip(
            btn,
            widgets::tooltip_bubble(label),
            if on_left {
                iced::widget::tooltip::Position::Right
            } else {
                iced::widget::tooltip::Position::Left
            },
        )
        .gap(4);
        let pinned = iced::widget::mouse_area(tip)
            .on_enter(SessionMessage::ControlsHovered(true))
            .on_exit(SessionMessage::ControlsHovered(false));
        // Riding the drawer's inner edge is LAYOUT (edge padding),
        // not a Float translation: a floating element draws in
        // iced's overlay layer above everything, so a permanently
        // translated handle would sit on top of the settings /
        // disconnect modals whenever a drawer is open.
        let ride = drawer_progress * drawer_width;
        let positioned: Element<'a, SessionMessage> = container(pinned)
            .padding(iced::Padding {
                top: 0.0,
                right: if on_left { 0.0 } else { ride },
                bottom: 0.0,
                left: if on_left { ride } else { 0.0 },
            })
            .into();
        // The auto-hide slide through the screen edge stays a
        // Float (it needs to go off-screen), but it's transient —
        // suppressed entirely while the drawer is out at all,
        // where a tab twitching toward the edge would read as a
        // glitch (and an open drawer needs its close affordance).
        let hide = if drawer_progress > 0.0 {
            0.0
        } else {
            (1.0 - hide_progress) * if on_left { -28.0 } else { 28.0 }
        };
        if hide == 0.0 {
            positioned
        } else {
            iced::widget::float(positioned)
                .translate(move |_bounds, _viewport| iced::Vector::new(hide, 0.0))
                .into()
        }
    };

    let mut edges = row![].width(Fill).align_y(Alignment::Center);
    // A viewer's drawers are the players', by name.
    let label = |side: usize, own: String| match panes.and_then(|p| p.viewer_names.as_ref()) {
        Some(names) => t!(lang, "session-spectate-setup-of", seat = side + 1, name = names[side].as_str()),
        None => own,
    };
    if let Some(panes) = panes.filter(|panes| seats[0] && panes.local_loaded.is_some()) {
        edges = edges.push(handle(
            0,
            state.self_panel.shown(),
            state.self_panel.progress(now),
            panes.pane_width(0),
            label(0, t!(lang, "session-self")),
            Some(SessionMessage::Pvp(Message::ToggleSelfPanel)),
        ));
    }
    edges = edges.push(horizontal_space());
    // No tab at all when the peer blinded their setup — a
    // permanently dead handle is just clutter on the edge.
    if let Some(panes) = panes.filter(|panes| seats[1] && panes.opponent_loaded.is_some()) {
        edges = edges.push(handle(
            1,
            state.opponent_panel.shown(),
            state.opponent_panel.progress(now),
            panes.pane_width(1),
            label(1, t!(lang, "session-opponent")),
            Some(SessionMessage::Pvp(Message::ToggleOpponentPanel)),
        ));
    }

    container(edges)
        .width(Fill)
        .height(Fill)
        .align_y(iced::alignment::Vertical::Center)
        .into()
}

/// Disconnect confirmation modal (PvP-only). Centered panel with a
/// dimmed click-to-dismiss backdrop — same shape as app.rs's
/// in-session Settings modal so the two read as the same family
/// of "this interrupts what you're doing" dialogs. Sits above
/// the options popover in the stack so it covers the menu if
/// the user somehow re-opened it.
fn disconnect_overlay<'a>(lang: &'a LanguageIdentifier, state: &'a State) -> Option<Element<'a, SessionMessage>> {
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
fn reconnecting_overlay<'a>(lang: &'a LanguageIdentifier, pvp: &'a PvpSession) -> Option<Element<'a, SessionMessage>> {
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

#[cfg(test)]
mod build_warning_tests {
    use super::*;
    use sango_library::lang::FALLBACK_LANG;

    #[derive(Debug)]
    struct TestBuildWarnings;

    impl sango_gamesupport::BuildWarnings for TestBuildWarnings {
        fn format(&self, lang: &LanguageIdentifier) -> Vec<String> {
            vec![if lang.language.as_str() == "ja" {
                "シークレットチップ：使用不可".to_string()
            } else {
                "SecretChip: illegal".to_string()
            }]
        }
    }

    #[test]
    fn warning_chrome_is_translated_in_every_supported_language() {
        let english = [
            t!(&FALLBACK_LANG, "session-build-warning-title"),
            t!(&FALLBACK_LANG, "session-build-warning-show-violations"),
            t!(&FALLBACK_LANG, "session-build-warning-hide-violations"),
        ];
        for language in crate::i18n::SUPPORTED_LANGS.iter().skip(1) {
            assert_ne!(t!(language, "session-build-warning-title"), english[0]);
            assert_ne!(t!(language, "session-build-warning-show-violations"), english[1]);
            assert_ne!(t!(language, "session-build-warning-hide-violations"), english[2]);
        }
    }

    #[test]
    fn match_warning_is_translated_in_every_supported_language() {
        let keys = [
            "session-console-split-title",
            "session-desync-title",
            "session-match-warning-dismiss",
        ];
        fn split(language: &LanguageIdentifier) -> String {
            t!(language, "session-console-split-body", round = 7i64)
        }
        fn desync(language: &LanguageIdentifier) -> String {
            t!(language, "session-desync-body", time = match_time(25_000))
        }
        let english = (keys.map(|key| crate::i18n::t(&FALLBACK_LANG, key)), split(&FALLBACK_LANG), desync(&FALLBACK_LANG));
        for language in crate::i18n::SUPPORTED_LANGS.iter() {
            let (body, detail) = (split(language), desync(language));
            assert!(body.contains('7') && body.contains("logs/netplay"), "{language}: {body}");
            assert!(detail.contains("6:57") && detail.contains("logs/netplay"), "{language}: {detail}");
            if *language != FALLBACK_LANG {
                for (key, english) in keys.iter().zip(&english.0) {
                    assert_ne!(&crate::i18n::t(language, key), english, "{language}: {key}");
                }
                assert_ne!(body, english.1, "{language}");
                assert_ne!(detail, english.2, "{language}");
            }
        }
    }

    #[test]
    fn match_warning_shows_until_dismissed() {
        let mut state = State::new();
        state.pvp_panes = Some(crate::session::update::pvp::PvpPanes {
            local_loaded: None,
            opponent_loaded: None,
            opponent_build_warnings: None,
            build_warning_dismissed: false,
            build_warning_violations_expanded: false,
            match_warning_dismissed: [false; 2],
            pane_widths: [320.0, 320.0],
            pane_drag: None,
            spectate: None,
            spectate_details_shown: false,
            viewer_names: None,
        });
        let split = Some(sango_session::pvp::ConsoleSplit {
            first_tick: 24870,
            round: 2,
            frames: 3,
        });
        let desync = Some(sango_session::pvp::Desync { first_tick: 600, checks: 1 });
        assert!(match_warning_card(&FALLBACK_LANG, None, None, &state).is_none());
        assert!(match_warning_card(&FALLBACK_LANG, split, None, &state).is_some());
        // Dismissed for the split: a desync found later brings it back.
        state.pvp_panes.as_mut().unwrap().match_warning_dismissed = [true, false];
        assert!(match_warning_card(&FALLBACK_LANG, split, None, &state).is_none());
        assert!(match_warning_card(&FALLBACK_LANG, split, desync, &state).is_some());
        // No card, no overlay.
        assert!(warning_cards_overlay(None, None).is_none());
        assert!(warning_cards_overlay(None, match_warning_card(&FALLBACK_LANG, split, desync, &state)).is_some());
    }

    #[test]
    fn match_time_reads_as_minutes_and_seconds() {
        assert_eq!(match_time(0), "0:00");
        assert_eq!(match_time(59), "0:00");
        assert_eq!(match_time(60), "0:01");
        assert_eq!(match_time(25_000), "6:57");
        assert_eq!(match_time(24870), "6:55");
    }

    #[test]
    fn blinded_opponent_still_gets_an_exact_warning() {
        let mut state = State::new();
        state.pvp_panes = Some(crate::session::update::pvp::PvpPanes {
            local_loaded: None,
            // `None` is exactly how a blinded opponent is represented.
            opponent_loaded: None,
            opponent_build_warnings: Some(std::sync::Arc::new(TestBuildWarnings)),
            build_warning_dismissed: false,
            build_warning_violations_expanded: false,
            match_warning_dismissed: [false; 2],
            pane_widths: [320.0, 320.0],
            pane_drag: None,
            spectate: None,
            spectate_details_shown: false,
            viewer_names: None,
        });

        assert!(build_warning_card(&FALLBACK_LANG, &state).is_some());
        assert_eq!(
            state
                .pvp_panes
                .as_ref()
                .unwrap()
                .opponent_build_warnings
                .as_ref()
                .unwrap()
                .format(&FALLBACK_LANG),
            ["SecretChip: illegal"]
        );
        assert_eq!(
            state
                .pvp_panes
                .as_ref()
                .unwrap()
                .opponent_build_warnings
                .as_ref()
                .unwrap()
                .format(&"ja-JP".parse().unwrap()),
            ["シークレットチップ：使用不可"]
        );

        assert!(!state.pvp_panes.as_ref().unwrap().build_warning_violations_expanded);
        let _ = crate::session::update::pvp::update(&mut state, Message::ToggleBuildWarningViolations, &FALLBACK_LANG);
        assert!(state.pvp_panes.as_ref().unwrap().build_warning_violations_expanded);
    }
}
