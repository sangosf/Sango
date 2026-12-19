//! Session screens. Each session kind composes its own from the shared
//! pieces here: the emulator body over its backdrop, the framebuffer
//! presentation ([`frame`]), the floating HUD ([`hud`]), and the
//! priming notice ([`priming`]).

use super::*;
// Explicit so this wins over iced's prelude `row!` macro, which
// would otherwise clash with the sweeten ones re-exported via `super::*`.
use sweeten::widget::row;

mod frame;
mod hud;
mod priming;
pub mod pvp;
pub use pvp::{NETGRAPH_CACHED, NETGRAPH_NO_LINES, NETGRAPH_TEST};
pub mod replay;
pub mod results;
pub mod singleplayer;
pub mod training;
pub(crate) use frame::{forget_view_hold, hold_frames, live_opponent_view, view_hold_pending, HeldFrames};
use frame::{framebuffer_view, pip_overlay, stacked_framebuffers};
pub use frame::{bar_rest, editor_frames, game_window_view, GameScreen, PIP_MARGIN};
pub(crate) use frame::{joint_view, layout_context, layout_key, live_custom_screens_hidden, pov_stacking};
use hud::{
    corner_commands_overlay, exit_hold_overlay, hud_chip_plate, lit_plate_button, telemetry_plate_button,
    CONTROLS_SLIDE,
};
pub use results::results_view;

/// A directional player marker in the original 8-pixel legend slot.
fn player_arrow<'a, M: 'a>(arrow: Icon, firmware_color: Option<u8>) -> Element<'a, M> {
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

/// Pre-digested view of the watched replay's export job, for the
/// transport bar's clip strip. The job itself lives in the replays
/// tab's per-replay state (the App owns it and its canceller); the
/// session view only renders what it's handed.
#[derive(Clone, Copy)]
pub struct ClipJob<'a> {
    /// The bar's fill, 0 to 1.
    pub fraction: f32,
    /// Every frame is in and the encoders are finishing.
    pub finalizing: bool,
    /// Speed and time left, once they can be told.
    pub rate: Option<crate::tabs::replays::ExportRate>,
    /// Set once the export finished: `Ok` = saved, `Err` = the
    /// failure line.
    pub result: Option<Result<(), &'a crate::tabs::replays::ExportError>>,
    /// Cancel was clicked but the encoder thread hasn't wound down
    /// yet — "Cancelling…" chrome.
    pub cancelling: bool,
}

/// The replay export settings as the clip strip shows them: the scale
/// picker's pick, and the rest (which come from the Render popover)
/// summed up in one line, so a clip's video holds no surprises.
#[derive(Clone, Copy)]
pub struct ClipExport {
    pub scale: crate::ui::widgets::ExportScale,
    pub summary: crate::tabs::replays::ExportSummary,
}

/// Everything a session's view needs from the app, bundled so each
/// kind's entry point stays one argument wide.
#[derive(Clone, Copy)]
pub struct Ctx<'a> {
    pub lang: &'a LanguageIdentifier,
    pub state: &'a State,
    pub fractional_scaling: bool,
    /// Whether the PvP telemetry bar may push the game screen up (see
    /// [`crate::config::Config::netgraph_moves_screen`]).
    pub netgraph_moves_screen: bool,
    /// Omit the netgraph and its frame-delay popover during a match.
    pub hide_netgraph: bool,
    /// The netgraph's network conditions flyout (Debug tab).
    pub net_sim_tester: bool,
    /// The frames-per-second chip in the session's corner.
    pub show_fps: bool,
    pub show_replay_inputs: bool,
    /// The whose-view card shown, and where it was dragged.
    pub show_replay_pov: bool,
    pub replay_pov_place: Option<crate::config::PadPlace>,
    /// How modes with two perspectives present the auxiliary surface.
    /// Read live from config so replay and training switch immediately.
    pub opponent_view: crate::config::OpponentView,
    /// How a DS session's screens are laid out in the pane, for each
    /// configuration. Read live from config, so a change re-lays out an
    /// active session.
    pub ds_displays: crate::config::DsDisplays,
    /// How the presented DS console's picture is rendered (live).
    pub ds_renderer: sango_match::DisplayRenderer,
    /// The replay player's own 3D renderer setting, for its bar's menus
    /// (a replay session's `ds_renderer` is this one).
    pub replay_rendering: crate::config::DsRendering,
    /// Which players' pads the input display shows (player 1, player 2).
    pub replay_input_players: [bool; 2],
    /// Where the replay input display's pads were dragged.
    pub replay_input_pads: [Option<crate::config::PadPlace>; 2],
    /// The input display pads' colors, from the active theme.
    pub pad_colors: crate::replay_inputs::Colors,
    /// Quality mode used by replay exports: `0` is raw output at native
    /// resolution; `1..=10` is lossy at that integer upscale (only raw
    /// or MP4 with a set video size). Owned by the replays tab, but
    /// surfaced in the replay clip strip too.
    pub clip_export: ClipExport,
    pub clip_job: Option<ClipJob<'a>>,
    /// How many replays are waiting behind this one. The queue itself lives
    /// in the replays tab; the transport bar only needs the count, to say so
    /// and to offer the skip. `0` = nothing queued, and the bar shows neither.
    pub queued: usize,
    /// Whether a finished replay starts the next queued one by itself
    /// (config). The bar's autoplay chip shows it, beside the skip.
    pub autoplay_queue: bool,
    pub effect: &'static Effect,
    /// The game is drawn in windows of its own: the main window's game
    /// pane says so instead.
    pub game_elsewhere: bool,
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
        replay::view(s, ctx)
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

/// Shared closer for every session screen: the topmost Esc
/// hold-to-quit chip, then the cursor-wake mouse area.
/// iced's mouse_area, not sweeten's: sweeten 0.14 gates all its
/// enter/move/exit dispatches on the cursor being inside the
/// bounds, which makes `on_exit` unreachable (the cursor is
/// outside by definition when it fires).
fn finish_session_stack<'a>(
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
        .into()
}

/// Most names a "who is watching" tooltip lists; the rest are counted.
const VIEWER_NAMES_SHOWN: usize = 20;

/// The tooltip of a spectator count: "N spectators watching.", then who
/// (nicknames; anonymous ones aren't named), the first
/// [`VIEWER_NAMES_SHOWN`] and "and N more". `own`: this viewer's own
/// nickname, marked "(you)" once (empty: not watching, or anonymous).
pub(crate) fn viewers_tip(lang: &LanguageIdentifier, count: u32, names: &[String], own: &str) -> String {
    let mut tip = t!(lang, "session-spectate-streaming-tip", viewers = count);
    let mut you = !own.is_empty();
    for name in names.iter().take(VIEWER_NAMES_SHOWN) {
        tip.push('\n');
        if you && name == own {
            you = false;
            tip.push_str(&t!(lang, "spectate-viewers-you", name = name.as_str()));
        } else {
            tip.push_str(name);
        }
    }
    if names.len() > VIEWER_NAMES_SHOWN {
        tip.push('\n');
        tip.push_str(&t!(lang, "spectate-viewers-more", count = (names.len() - VIEWER_NAMES_SHOWN) as i64));
    }
    tip
}

/// Localized label for one opponent-surface presentation. Shared by the
/// replay and training menus so the same setting reads identically in both.
pub(crate) fn opponent_view_label(lang: &LanguageIdentifier, view: crate::config::OpponentView) -> String {
    match view {
        crate::config::OpponentView::Off => t!(lang, "opponent-view-off"),
        crate::config::OpponentView::PictureInPicture => t!(lang, "opponent-view-picture-in-picture"),
        crate::config::OpponentView::StackVertically => t!(lang, "opponent-view-stack-vertically"),
        crate::config::OpponentView::StackHorizontally => t!(lang, "opponent-view-stack-horizontally"),
    }
}

/// Platform-native chord for one replay opponent-view preset. The digit
/// is the view's place in `OpponentView::ORDER`, the same one the
/// replay key handler reads.
fn opponent_view_shortcut(view: crate::config::OpponentView) -> String {
    let digit = char::from(view.shortcut_digit());
    if cfg!(target_os = "macos") {
        format!("⌥{digit}")
    } else {
        format!("Alt+{digit}")
    }
}

/// The four checked rows used by each opponent-view dropdown. Replay
/// menus show their direct preset shortcuts; training shares the choices
/// but not the replay-only keyboard handler, so its rows omit them.
fn opponent_view_items<M>(
    lang: &LanguageIdentifier,
    selected: crate::config::OpponentView,
    message: impl Fn(crate::config::OpponentView) -> M,
    show_shortcuts: bool,
) -> Vec<widgets::MenuItem<M>> {
    crate::config::OpponentView::ORDER
        .into_iter()
        .map(|view| {
            let item = widgets::MenuItem::toggle(opponent_view_label(lang, view), message(view), view == selected);
            if show_shortcuts {
                item.shortcut(opponent_view_shortcut(view))
            } else {
                item
            }
        })
        .collect()
}

/// Glyph for the menu's current presentation. Off uses a neutral multi-view
/// affordance; the three active choices name their actual geometry.
fn opponent_view_icon(view: crate::config::OpponentView) -> Icon {
    match view {
        crate::config::OpponentView::Off => Icon::GalleryHorizontal,
        crate::config::OpponentView::PictureInPicture => Icon::PictureInPicture2,
        crate::config::OpponentView::StackHorizontally => Icon::Columns,
        crate::config::OpponentView::StackVertically => Icon::Rows,
    }
}

/// Where the main perspective sits inside its half of a stacked layout.
/// Docking both frames against their shared seam prevents integer scaling
/// from leaving an empty band between them.
fn main_frame_alignment(view: crate::config::OpponentView) -> (iced::alignment::Horizontal, iced::alignment::Vertical) {
    match view {
        crate::config::OpponentView::StackHorizontally => {
            (iced::alignment::Horizontal::Right, iced::alignment::Vertical::Center)
        }
        crate::config::OpponentView::StackVertically => {
            (iced::alignment::Horizontal::Center, iced::alignment::Vertical::Bottom)
        }
        _ => (iced::alignment::Horizontal::Center, iced::alignment::Vertical::Center),
    }
}
/// Body: framebuffer + optional setup panes over a pure-black backdrop
/// that spans the full body width.
/// `slots` are the PvP setup-drawer slots (`[left, right]`), each
/// `Some(width)` while that drawer holds the row open — see the
/// comment on `drawer_slot` below; always `[None, None]` outside PvP.
fn emulator_body<'a>(frame: Element<'a, Message>, slots: [Option<f32>; 2]) -> Element<'a, Message> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::OpponentView;
    use crate::session::update::replay::{keyboard_shortcut, Message};
    use iced::keyboard::key::{Code, Physical};
    use iced::keyboard::{Event, Key, Location, Modifiers};

    fn alt_digit(code: Code) -> Event {
        Event::KeyPressed {
            key: Key::Unidentified,
            modified_key: Key::Unidentified,
            physical_key: Physical::Code(code),
            location: Location::Standard,
            modifiers: Modifiers::ALT,
            text: None,
            repeat: false,
        }
    }

    #[test]
    fn opponent_view_menus_list_stack_vertically_before_stack_horizontally() {
        assert_eq!(
            OpponentView::ORDER,
            [
                OpponentView::Off,
                OpponentView::PictureInPicture,
                OpponentView::StackVertically,
                OpponentView::StackHorizontally,
            ]
        );
        let lang: LanguageIdentifier = "en-US".parse().unwrap();
        assert_eq!(opponent_view_label(&lang, OpponentView::ORDER[2]), "Stack vertically");
        assert_eq!(opponent_view_label(&lang, OpponentView::ORDER[3]), "Stack horizontally");
        assert_eq!(opponent_view_items(&lang, OpponentView::Off, |v| v, true).len(), OpponentView::ORDER.len());
    }

    #[test]
    fn the_shown_opponent_view_chord_is_the_one_the_handler_reads() {
        let codes = [Code::Digit1, Code::Digit2, Code::Digit3, Code::Digit4];
        for (i, view) in OpponentView::ORDER.into_iter().enumerate() {
            let digit = (i + 1).to_string();
            assert!(opponent_view_shortcut(view).ends_with(&digit), "{view:?}");
            assert!(
                matches!(keyboard_shortcut(&alt_digit(codes[i]), 1.0), Some(Message::SetOpponentView(v)) if v == view),
                "{view:?}"
            );
        }
        assert!(opponent_view_shortcut(OpponentView::StackVertically).ends_with('3'));
        assert!(opponent_view_shortcut(OpponentView::StackHorizontally).ends_with('4'));
        assert_eq!(OpponentView::from_shortcut_digit(b'0'), None);
        assert_eq!(OpponentView::from_shortcut_digit(b'5'), None);
    }
}
