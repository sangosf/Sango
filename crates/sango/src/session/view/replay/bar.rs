//! The floating replay bar and its strip: the scrubber, the clip strip
//! and the speed and display toggles.

use super::*;
use sweeten::widget::{column, row};

/// The floating replay transport: the transport / toggles strip in a
/// [`widgets::panel`] plate, bottom-anchored over the emulator and
/// spanning the window (the scrubber is Fill-width). Hiding slides it
/// past the window's bottom edge — iced has no subtree opacity to
/// fade with, but fully clearing the edge reads the same. The bar's
/// own hover pin keeps it up while the cursor rests on it.
pub(super) fn replay_controls<'a>(
    lang: &'a LanguageIdentifier,
    r: &'a ReplaySession,
    state: &'a State,
    show_replay_inputs: bool,
    show_replay_pov: bool,
    input_players: [bool; 2],
    opponent_view: crate::config::OpponentView,
    pov: (crate::config::OpponentView, bool),
    rendering: crate::config::DsRendering,
    clip_export: ClipExport,
    clip_job: Option<ClipJob<'a>>,
    queued: usize,
    autoplay_queue: bool,
) -> Element<'a, SessionMessage> {
    let now = iced::time::Instant::now();
    let hide_progress = state.controls_anim.progress(now);
    let panel = container(replay_bar(
        lang,
        r,
        state,
        show_replay_inputs,
        show_replay_pov,
        input_players,
        opponent_view,
        pov,
        rendering,
        clip_export,
        clip_job,
        queued,
        autoplay_queue,
    ))
    .width(Fill)
    .style(hud_chip_plate);
    // The bar's own messages are replay-local; lift them into the
    // session message space before the shared hover-pin wrapper.
    let panel = Element::from(panel).map(SessionMessage::Replay);
    // iced's mouse_area — sweeten's `on_exit` never fires (see the
    // note in `finish_session_stack`), which left the hover pin stuck
    // and the bar permanently visible. `on_press` is a capture sink: a click on
    // the bar's plate (between controls) re-asserts the pin instead
    // of falling through to the screen's play/pause toggle.
    let hover_pin = iced::widget::mouse_area(panel)
        .on_enter(SessionMessage::ControlsHovered(true))
        .on_exit(SessionMessage::ControlsHovered(false))
        .on_press(SessionMessage::ControlsHovered(true));
    let slid = anim::slide_in(hover_pin, hide_progress, iced::Vector::new(0.0, CONTROLS_SLIDE));
    container(slid)
        .width(Fill)
        .height(Fill)
        .align_x(iced::alignment::Horizontal::Center)
        .align_y(iced::alignment::Vertical::Bottom)
        .padding(12)
        .into()
}

/// The replay bar's strip: full transport (play/pause + scrubber +
/// tick readouts), the clip strip when it's open, and the speed and
/// display toggles. Other session kinds have no transport; their few
/// controls live in the corner commands ([`corner_commands_overlay`]).
/// A transport bar button's tooltip, empty while one of the bar's menus
/// is open: drawn later, a tooltip covered the open menu.
pub(super) struct BarTip<'a>(Element<'a, Message>);

impl<'a> BarTip<'a> {
    pub(super) fn gap(self, _gap: impl Into<iced::Pixels>) -> Self {
        self
    }
}

impl<'a> From<BarTip<'a>> for Element<'a, Message> {
    fn from(tip: BarTip<'a>) -> Self {
        tip.0
    }
}

pub(super) fn bar_tip<'a>(
    menu_open: bool,
    content: impl Into<Element<'a, Message>>,
    bubble: impl Into<Element<'a, Message>>,
    position: iced::widget::tooltip::Position,
) -> BarTip<'a> {
    // The tooltip stays (the widget tree keeps its shape, so an open
    // menu keeps its state); only what it shows goes.
    let bubble: Element<'a, Message> = if menu_open { iced::widget::Space::new().into() } else { bubble.into() };
    BarTip(iced::widget::tooltip(content, bubble, position).gap(4).into())
}

fn replay_bar<'a>(
    lang: &'a LanguageIdentifier,
    r: &'a ReplaySession,
    state: &'a State,
    show_replay_inputs: bool,
    show_replay_pov: bool,
    input_players: [bool; 2],
    opponent_view: crate::config::OpponentView,
    pov: (crate::config::OpponentView, bool),
    rendering: crate::config::DsRendering,
    clip_export: ClipExport,
    clip_job: Option<ClipJob<'a>>,
    queued: usize,
    autoplay_queue: bool,
) -> Element<'a, Message> {
    // No ellipsis popover for replays — the speed picker sits
    // directly in the bar, and Settings + Close float top-right
    // (see `corner_commands_overlay`).
    // Speed: a dropdown of the steps, triggered by a chip wearing the
    // same plate chrome as the toggles beside it. The current step
    // carries the menu's check and the tooltip names it; the plate
    // lights up while off realtime.
    let current = r.speed();
    let speed_idx = SPEED_STEPS
        .iter()
        .position(|&v| current == v)
        .expect("replay speed is always a transport preset");
    let speed_step_label = |v: f32| {
        if v.fract() == 0.0 {
            format!("{}×", v as i32)
        } else {
            format!("{:.1}×", v)
        }
    };
    let custom_screen_speedup = r.custom_screen_speedup();
    let speed_engaged = speed_idx != 1 || custom_screen_speedup;
    let speed_style = lit_plate_button(speed_engaged);
    let mut speed_items: Vec<widgets::MenuItem<Message>> = SPEED_STEPS
        .iter()
        .enumerate()
        .map(|(i, &v)| widgets::MenuItem::toggle(speed_step_label(v), Message::SetSpeed(v), i == speed_idx))
        .collect();
    let custom_screen_speedup_label = t!(lang, "playback-speed-custom-screen");
    speed_items.push(widgets::MenuItem::toggle(
        custom_screen_speedup_label.clone(),
        Message::ToggleCustomScreenSpeedup,
        custom_screen_speedup,
    ));
    let speed_tooltip = if custom_screen_speedup {
        format!(
            "{}: {} · {}",
            t!(lang, "playback-speed"),
            speed_step_label(SPEED_STEPS[speed_idx]),
            custom_screen_speedup_label,
        )
    } else {
        format!(
            "{}: {}",
            t!(lang, "playback-speed"),
            speed_step_label(SPEED_STEPS[speed_idx]),
        )
    };
    let speed_menu = bar_tip(state.bar_menu_open, 
        widgets::MenuButton::new(
            container(Icon::Gauge.widget().size(16.0))
                .width(iced::Length::Fixed(18.0))
                .height(iced::Length::Fixed(18.0))
                .center(Fill),
            speed_items,
            true,
            [7.0, 7.0],
            crate::ui::style::STANDARD_PADDING,
            speed_style,
        )
        // Short labels + a check: the default pane would be mostly air.
        .menu_width(240.0)
        // Pin the bar + keep the strip expanded while the pane is up:
        // iced hides the cursor from the base tree while any overlay
        // is open (Cursor::Unavailable), so the hover pin goes blind —
        // and gets actively cleared by its own on_exit — exactly when
        // the chrome must not hide or collapse under the open menu.
        .on_toggle(Message::BarMenuToggled),
        widgets::tooltip_bubble(speed_tooltip),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4);

    // Input display toggle: quiet plate at rest, lit glyph + tinted
    // hairline while the overlay is on — the setup handles'
    // "identity in the glyph" treatment, not a full CTA fill.
    // Input display: a menu with the display itself (also `I`) and which
    // players' pads it shows, named by player number and nickname.
    let input_toggle_style = lit_plate_button(show_replay_inputs);
    let mut input_items = vec![widgets::MenuItem::toggle(
        t!(lang, "playback-input-display-show"),
        Message::ToggleInputDisplay,
        show_replay_inputs,
    )
    .shortcut("I")];
    for player in 0..2usize {
        let name = r
            .metadata()
            .side(player as u8)
            .map(|s| s.nickname.clone())
            .filter(|n| !n.is_empty());
        let mut label = t!(lang, "playback-input-display-player", number = (player + 1) as i64);
        if let Some(name) = name {
            label = format!("{label} · {name}");
        }
        if player == r.local_player() {
            label = format!("{label} ({})", t!(lang, "playback-input-display-recorder"));
        }
        input_items.push(widgets::MenuItem::toggle(
            label,
            Message::SetInputPlayer(player, !input_players[player]),
            input_players[player],
        ));
    }
    // The whose-view card, left of the input display.
    let pov_toggle = bar_tip(
        state.bar_menu_open,
        button(
            container(Icon::Eye.widget().size(16.0))
                .width(iced::Length::Fixed(18.0))
                .height(iced::Length::Fixed(18.0))
                .center(Fill),
        )
        // Sized as the bar's other buttons: unsized, its centred icon
        // filled the whole bar.
        .padding(0)
        .width(iced::Length::Fixed(32.0))
        .height(iced::Length::Fixed(32.0))
        .style(lit_plate_button(show_replay_pov))
        .on_press(Message::TogglePovCard),
        widgets::tooltip_bubble(t!(lang, "playback-pov-card")),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4);
    let input_toggle = bar_tip(state.bar_menu_open, 
        widgets::MenuButton::new(
            container(Icon::Gamepad2.widget().size(16.0))
                .width(iced::Length::Fixed(18.0))
                .height(iced::Length::Fixed(18.0))
                .center(Fill),
            input_items,
            true,
            [7.0, 7.0],
            crate::ui::style::STANDARD_PADDING,
            input_toggle_style,
        )
        .menu_width(300.0)
        .on_toggle(Message::BarMenuToggled),
        widgets::tooltip_bubble(t!(lang, "playback-input-display")),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4);

    // Opponent view: one menu replaces the old binary PiP toggle. The
    // selected row owns both whether the auxiliary renderer runs and how its
    // surface is laid out; non-Off choices light the trigger like the other
    // display controls.
    let opponent_view_style = lit_plate_button(opponent_view != crate::config::OpponentView::Off);
    let opponent_view_menu = bar_tip(state.bar_menu_open, 
        widgets::MenuButton::new(
            container(opponent_view_icon(opponent_view).widget().size(16.0))
                .width(iced::Length::Fixed(18.0))
                .height(iced::Length::Fixed(18.0))
                .center(Fill),
            opponent_view_items(lang, opponent_view, Message::SetOpponentView, true),
            true,
            [7.0, 7.0],
            crate::ui::style::STANDARD_PADDING,
            opponent_view_style,
        )
        // Room for the longest label ("(top screen)" added) beside its key.
        .menu_width(380.0)
        .on_toggle(Message::BarMenuToggled),
        widgets::tooltip_bubble(format!(
            "{} ({}): {}",
            t!(lang, "playback-opponent-view"),
            opponent_view_shortcut(opponent_view),
            opponent_view_label(lang, opponent_view)
        )),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4);

    // 3D renderer: the player's own choice, apart from the one matches
    // use. One menu picks the renderer (and its one option); while an
    // OpenGL renderer is picked, a second picks its internal resolution.
    let renderer_menu = {
        use crate::config::DsRenderer3d as R;
        let with = |f: fn(&mut crate::config::DsRendering)| {
            let mut r = rendering;
            f(&mut r);
            Message::SetRendering(r)
        };
        let kind_label = |kind: R| match kind {
            R::Software => t!(lang, "settings-ds-renderer-software"),
            R::OpenGl => t!(lang, "settings-ds-renderer-opengl"),
            R::OpenGlCompute => t!(lang, "settings-ds-renderer-opengl-compute"),
        };
        let mut items: Vec<widgets::MenuItem<Message>> = [R::Software, R::OpenGl, R::OpenGlCompute]
            .into_iter()
            .map(|kind| {
                let mut r = rendering;
                r.renderer = kind;
                widgets::MenuItem::toggle(kind_label(kind), Message::SetRendering(r), rendering.renderer == kind)
            })
            .collect();
        match rendering.renderer {
            R::Software => {}
            R::OpenGl => items.push(widgets::MenuItem::toggle(
                t!(lang, "settings-ds-better-polygons"),
                with(|r| r.better_polygons = !r.better_polygons),
                rendering.better_polygons,
            )),
            R::OpenGlCompute => items.push(widgets::MenuItem::toggle(
                t!(lang, "settings-ds-hires-coordinates"),
                with(|r| r.hires_coordinates = !r.hires_coordinates),
                rendering.hires_coordinates,
            )),
        }
        bar_tip(state.bar_menu_open, 
            widgets::MenuButton::new(
                container(Icon::Box.widget().size(16.0))
                    .width(iced::Length::Fixed(18.0))
                    .height(iced::Length::Fixed(18.0))
                    .center(Fill),
                items,
                true,
                [7.0, 7.0],
                crate::ui::style::STANDARD_PADDING,
                lit_plate_button(rendering.renderer != R::Software),
            )
            .menu_width(300.0)
            .on_toggle(Message::BarMenuToggled),
            widgets::tooltip_bubble(format!(
                "{}: {}",
                t!(lang, "settings-ds-renderer"),
                kind_label(rendering.renderer)
            )),
            iced::widget::tooltip::Position::Top,
        )
        .gap(4)
    };
    let resolution_menu: Option<Element<'a, Message>> =
        (rendering.renderer != crate::config::DsRenderer3d::Software).then(|| {
            let scale = rendering.scale.clamp(1, 16);
            let items: Vec<widgets::MenuItem<Message>> = (1..=16u8)
                .map(|s| {
                    let mut r = rendering;
                    r.scale = s;
                    widgets::MenuItem::toggle(
                        format!("{s}× ({}×{})", 256 * s as u32, 192 * s as u32),
                        Message::SetRendering(r),
                        s == scale,
                    )
                })
                .collect();
            bar_tip(state.bar_menu_open, 
                widgets::MenuButton::new(
                    container(text(format!("{scale}×")).size(TEXT_CAPTION))
                        .height(iced::Length::Fixed(18.0))
                        .center_y(Fill),
                    items,
                    true,
                    [7.0, 9.0],
                    crate::ui::style::STANDARD_PADDING,
                    lit_plate_button(true),
                )
                .menu_width(200.0)
                .on_toggle(Message::BarMenuToggled),
                widgets::tooltip_bubble(match super::frame::needed_scale(state, opponent_view).filter(|&n| n < scale) {
                    // Lowered to what the screens are drawn at.
                    Some(lowered) => t!(lang, "session-resolution-lowered", scale = scale as i64, lowered = lowered as i64),
                    None => t!(lang, "session-resolution", scale = scale as i64),
                }),
                iced::widget::tooltip::Position::Top,
            )
            .gap(4)
            .into()
        });

    // Perspective swap: the main screen shows the opponent's re-simulated
    // view; the PiP (if on) carries the local screen. Same chip recipe.
    let swapped = r.swap_perspective();
    let swap_toggle_style = lit_plate_button(swapped);
    let swap_toggle = bar_tip(state.bar_menu_open, 
        button(
            container(Icon::ArrowLeftRight.widget().size(16.0))
                .width(iced::Length::Fixed(18.0))
                .height(iced::Length::Fixed(18.0))
                .center(Fill),
        )
        .padding(0)
        .width(iced::Length::Fixed(32.0))
        .height(iced::Length::Fixed(32.0))
        .style(swap_toggle_style)
        .on_press(Message::ToggleSwapPerspective),
        widgets::tooltip_bubble(t!(lang, "playback-swap-perspective")),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4);

    // Clip tools live behind one scissors toggle so the resting bar
    // stays a transport, not an editor: toggling expands the clip
    // strip (see [`clip_strip`]) between the scrubber and this row.
    let tools_open = state.scrub.tools_open;
    let (mark_in, mark_out) = (state.scrub.mark_in, state.scrub.mark_out);
    let clip_toggle_style = lit_plate_button(tools_open);
    let clip_toggle = bar_tip(state.bar_menu_open, 
        button(
            container(Icon::Scissors.widget().size(16.0))
                .width(iced::Length::Fixed(18.0))
                .height(iced::Length::Fixed(18.0))
                .center(Fill),
        )
        .padding(0)
        .width(iced::Length::Fixed(32.0))
        .height(iced::Length::Fixed(32.0))
        .style(clip_toggle_style)
        .on_press(Message::ToggleClipTools),
        widgets::tooltip_bubble(t!(lang, "playback-clip-tools")),
        iced::widget::tooltip::Position::Top,
    )
    .gap(4);

    // YouTube-style rows: [scrubber, full width] / [play + readout +
    // spacer + chips].
    let total = r.total_ticks().max(1);
    // A replay's clicks are held to what the keyframe pass has covered;
    // a live match can be sought anywhere it has received: a seek ahead
    // walks from the playhead, one back lands on the nearest keyframe.
    let seekable = if r.is_live() { total } else { r.prefetch_progress().min(total) };
    let scrub = scrubber::Scrubber::new(
        playhead_tick(r, state),
        total,
        seekable,
        Message::ScrubPreview,
        Message::ScrubCommit,
        Message::ScrubHover,
    )
    .round_boundaries(r.round_boundaries())
    .clip_marks((mark_in, mark_out))
    .view();

    // The clip strip's slot is always in the tree, collapsed to a
    // sliver rather than unmounted: iced diffs widget state by tree
    // position, so mounting it on toggle would shift the controls
    // subtree and reset its widget state mid-interaction — the speed
    // menu's open dropdown died exactly that way.
    let clip_row: Element<'a, Message> = if tools_open {
        clip_strip(lang, state, clip_export, clip_job)
    } else {
        iced::widget::Space::new().height(0.001).into()
    };

    let controls = row![].spacing(10).align_y(Alignment::Center);
    // A live match plays forward only: no scrub bar, transport, speed or
    // clips; the LIVE status and the display toggles.
    if state.live.is_some() {
        let controls = controls
            .push_maybe(live_badge(lang, r, state))
            .push(
                text(format_tick(r.current_tick()))
                    .size(14)
                    .font(iced::Font::MONOSPACE)
                    .style(widgets::muted_text_style),
            )
            .push(pov_line(lang, r, pov))
            .push_maybe(live_viewers_chip(lang, state))
            .push(iced::widget::space::horizontal())
            .push(pov_toggle)
            .push(input_toggle)
            .push(opponent_view_menu)
            .push(swap_toggle)
            .push(renderer_menu)
            .push_maybe(resolution_menu);
        return column![].spacing(4).padding([8, 8]).width(Fill).push(controls).into();
    }
    let controls = replay_transport(lang, r, state, controls, queued, autoplay_queue, pov_line(lang, r, pov))
        .push(clip_toggle)
        .push(speed_menu)
        .push(pov_toggle)
        .push(input_toggle)
        .push(opponent_view_menu)
        .push(swap_toggle)
        .push(renderer_menu)
        .push_maybe(resolution_menu);

    column![]
        .spacing(4)
        .padding([8, 8])
        .width(Fill)
        .push(scrub)
        .push(clip_row)
        .push(controls)
        .into()
}
