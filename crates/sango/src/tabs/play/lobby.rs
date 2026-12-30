//! The lobby — the Play tab's bottom band while a netplay attempt is
//! in flight, standing in for the link-code strip while the save view
//! above stays visible. Two stacked panes, hero then console: the
//! matchup (you / opponent cards over the VS splitter) and one
//! command bar underneath: Leave at the far-left exit door, then
//! what's happening (status / verdict, with the connection detail
//! tucked under it), what the terms are (the match settings cluster),
//! and the Ready CTA at the far right, where the idle strip parks its
//! Search button.
//!
//! Everything renders off [`Lobby`], the per-frame bundle the Play
//! tab assembles in [`super::State::view`], and [`Status`], the one
//! derived lifecycle fact that keeps the verdict line and the Ready
//! gate in agreement.

use crate::i18n::t;
use crate::library::game;
use crate::library::rom;
use crate::library::Catalog;
use crate::netplay::{self, Phase};
use crate::ui::style::{self, STANDARD_PADDING, TEXT_BODY, TEXT_CAPTION, TEXT_HEADING, TEXT_TITLE};
use crate::ui::widgets;
use iced::widget::{button, container, text};
use iced::{Alignment, Element, Fill, Length};
use lucide_icons::Icon;
use sweeten::widget::{column, row};
use sango_net_protocol::control::Settings;
use unic_langid::LanguageIdentifier;

use super::{ready_button_style, Message, ReadyPalette};

/// Command-bar metrics. A labeled settings column — one caption line
/// over a fixed control slot — is the tallest content in the live
/// bar, so its total defines the bar's height; the Leave button
/// (present in every state, including the failed lobby where the
/// settings and Ready are gone) rides in a wrapper pinned to the same
/// total, so the bar never changes height when the lobby dies.
const SETTING_CAPTION_LINE: f32 = 16.0;
const SETTING_GAP: f32 = 4.0;
const CONTROL_SLOT: f32 = 36.0;
const COMMAND_BAR_CONTENT: f32 = SETTING_CAPTION_LINE + SETTING_GAP + CONTROL_SLOT;
const SETTINGS_SPACING: f32 = 20.0;
const SETTINGS_STACK_SPACING: f32 = 6.0;
const DELAY_SLIDER: f32 = 160.0;
const DELAY_VALUE: f32 = 18.0;
const DELAY_SPACING: f32 = 10.0;
/// Between the bar's zones, and between Leave and the status.
const BAR_SPACING: f32 = 24.0;
const LEAVE_SPACING: f32 = 12.0;
const LEAVE_PAD: [f32; 2] = [10.0, 12.0];
const READY_TEXT: f32 = 16.0;
const READY_PAD: [f32; 2] = [10.0, 16.0];
const READY_ICON_GAP: f32 = 8.0;
/// The least room the status gets beside the controls: with less than
/// this, more of the settings are stacked.
const STATUS_MIN_WIDTH: f32 = 200.0;
/// The same once they all are: the bar is two settings tall then, so the
/// status has the height to wrap in.
const STATUS_MIN_WIDTH_STACKED: f32 = 140.0;

/// How the command bar fits its settings, from the widest window to the
/// narrowest. They stay on the right, beside Ready, in all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BarShape {
    /// Everything in one row.
    OneRow,
    /// Match type over Frame delay.
    DelayStacked,
    /// That, and "Don't allow spectators" over "Reveal setup".
    AllStacked,
    /// That, with the status on a line of its own over the bar.
    StatusAbove,
}

/// Copy-feedback key for the link-code copy button — the Play tab's
/// CopyText handler fires this once the code lands on the clipboard.
pub(super) const LINK_CODE_FLASH_KEY: &str = "lobby-link-code";

/// Everything the lobby needs to paint one frame. Settings round-trip
/// asynchronously, so either of `state.local` / `state.remote` may be
/// `None` for a tick.
pub(super) struct Lobby<'a> {
    pub(super) lang: &'a LanguageIdentifier,
    /// May be the App's exit snapshot rather than the live state while
    /// the lobby body is animating out — see `exit_snapshot` on
    /// [`super::LobbyBandCtx`]. Same goes for `phase`.
    pub(super) state: &'a netplay::LobbyState,
    /// Ready-ladder projection matching `state`'s vintage (live or
    /// exit-snapshot).
    pub(super) ready: netplay::ReadyView,
    pub(super) phase: &'a netplay::Phase,
    pub(super) local_game: Option<rom::GameRef>,
    pub(super) scanners: &'a Catalog,
    pub(super) has_save: bool,
    /// Local-side Settings synthesized from the current loadout, used
    /// to fill the "You" card before `state.local` lands.
    pub(super) local_fallback: Settings,
    pub(super) streamer_mode: bool,
    pub(super) handoff_pending: bool,
    pub(super) frame_delay: u32,
    /// Settings → Netplay's SF3 input delay removal
    /// (`config.sf3_direct_input`).
    pub(super) sf3_direct_input: bool,
    /// In-flight package downloads, so a `MissingPatch` verdict can say
    /// how the fetch it triggered is actually going.
    pub(super) downloads: &'a crate::library::download::Downloads,
}

impl<'a> Lobby<'a> {
    pub(super) fn view(self) -> Element<'a, Message> {
        let compat_ok = self.status().compat_ok();
        let failed = self.failed();
        let matchup_pane = self.matchup_pane(failed);
        // The bar stacks its settings when they don't fit beside each
        // other, so it has to know its width.
        let command_pane = iced::widget::responsive(move |size| {
            let inner = size.width - 2.0 * style::PANE_PADDING;
            self.command_pane(&self.status(), compat_ok, failed, self.bar_shape(inner))
        })
        .height(Length::Shrink);
        container(
            column![matchup_pane, command_pane]
                .spacing(style::PANE_GAP)
                .padding(style::PANE_GAP),
        )
        .width(Fill)
        .into()
    }

    /// Terminal failure — the connection is gone but the lobby chrome
    /// stays on screen until the user cancels out of it.
    fn failed(&self) -> bool {
        matches!(self.phase, Phase::Failed { .. })
    }

    /// Whether the *committed* match terms (match type, blind setup)
    /// should refuse input without changing layout: the connection is
    /// dead ([`Self::failed`]), or the match is spinning up off the
    /// committed state (`handoff_pending`) — changing terms then would
    /// contradict what both sides already agreed to fight with. Local
    /// presentation knobs (the frame-delay slider) and Leave stay live
    /// throughout: neither is part of the commitment.
    fn inert(&self) -> bool {
        self.failed() || self.handoff_pending
    }

    /// Derive this frame's lifecycle [`Status`] from the netplay phase
    /// + lobby state.
    fn status(&self) -> Status<'a> {
        match self.phase {
            Phase::Failed { error } => Status::Failed { error },
            // Matchmaking codes hit the server first ("Connecting to
            // matchmaking server…"); direct `/connect` codes dial
            // straight at the peer, so the matchmaking copy is wrong —
            // the status carries the distinction.
            Phase::Connecting {
                ident,
                waiting_for_opponent: false,
            } => Status::Connecting {
                direct: matches!(ident, netplay::LinkIdent::Direct(netplay::DirectRole::Connect { .. })),
            },
            Phase::Connecting {
                waiting_for_opponent: true,
                ..
            } => Status::WaitingForOpponent,
            Phase::Negotiating { .. } => Status::Negotiating,
            _ => match (self.state.local.as_ref(), self.state.remote.as_ref()) {
                (Some(l), Some(r)) => {
                    Status::Verdict(netplay::compat::check(l, r, self.scanners.compatibility_facts(l, r)))
                }
                _ => Status::Handshake,
            },
        }
    }

    /// The command bar under the matchup: the one pane that gathers
    /// everything the user reads and operates. Leave anchors the far
    /// left — the exit sits by the exit door, well away from the
    /// commit button — then the status stack (verdict line +
    /// connection detail), the match settings cluster, and the Ready
    /// CTA at the far right, where the idle strip parks its Search
    /// button. On failure the bar powers down: the settings and Ready
    /// disappear entirely (a dead lobby has nothing left to set or
    /// commit — Leave is the only move), and the pane picks up a
    /// faint red wash so it reads as dead at a glance — quiet on
    /// purpose; the icon + danger text of the status line carry the
    /// message, the wash just sets the mood.
    ///
    /// `shape` is how the settings are stacked in a narrower window (see
    /// [`Self::bar_shape`]). They stay beside Ready whatever it is, and
    /// Leave and Ready always keep their full size.
    fn command_pane(&self, status: &Status<'_>, compat_ok: bool, failed: bool, shape: BarShape) -> Element<'a, Message> {
        // 2 px between the lines: all three (status, connection,
        // Frame Delay warning) then fit in COMMAND_BAR_CONTENT while each
        // is one line, so the warning coming and going doesn't change the
        // bar's height there.
        //
        // A setting that keeps the players apart is named on lines of its
        // own over the bar instead: the status is too narrow for that.
        let setting = match status {
            Status::Verdict(netplay::compat::Verdict::SimVersionTooOld | netplay::compat::Verdict::SimVersionTooNew) => {
                self.setting_mismatch()
            }
            _ => None,
        };
        let mut status_col = column![].spacing(2);
        if setting.is_none() {
            status_col = status_col.push(self.status_line(status));
        }
        if let Some(line) = self.connection_line() {
            status_col = status_col.push(line);
        }
        if let Some(line) = self.frame_delay_warning() {
            status_col = status_col.push(line);
        }
        // Leave's wrapper carries the bar's fixed content height (see
        // COMMAND_BAR_CONTENT) — a strut, not a clip: if the
        // status wraps taller, the row still grows around it. The
        // status stack soaks up the slack so the settings + Ready
        // stay packed against the right edge; Leave sits tighter to
        // the status than the right-side zones sit to each other —
        // they read as one "where things stand" group.
        let leave = container(self.leave_button())
            .height(Length::Fixed(COMMAND_BAR_CONTENT))
            .align_y(iced::alignment::Vertical::Center);
        let status = status_col.width(Fill);
        let bar: Element<'a, Message> = if failed {
            row![leave, status].spacing(LEAVE_SPACING).align_y(Alignment::Center).into()
        } else {
            let controls = row![self.settings_cluster(shape), self.ready_button(compat_ok)]
                .spacing(BAR_SPACING)
                .align_y(Alignment::Center);
            if shape == BarShape::StatusAbove {
                let controls = row![leave, iced::widget::space::horizontal(), controls].align_y(Alignment::Center);
                column![status, controls].spacing(10).into()
            } else {
                // The row grows with the status (a Frame Delay warning that
                // wraps) and with stacked settings, everything in the
                // middle of it.
                let left = row![leave, status]
                    .spacing(LEAVE_SPACING)
                    .align_y(Alignment::Center)
                    .width(Fill);
                row![left, controls].spacing(BAR_SPACING).align_y(Alignment::Center).into()
            }
        };
        let pane_style: fn(&iced::Theme) -> iced::widget::container::Style = if failed {
            |theme: &iced::Theme| {
                let danger = theme.extended_palette().danger.strong.color;
                iced::widget::container::Style {
                    background: Some(iced::Background::Color(iced::Color { a: 0.08, ..danger })),
                    ..widgets::pane(theme)
                }
            }
        } else {
            widgets::pane
        };
        let mut content = column![].spacing(10);
        if let Some(setting) = setting {
            content = content.push(
                row![
                    Icon::AlertTriangle
                        .widget()
                        .size(TEXT_BODY)
                        .style(widgets::danger_text_style),
                    text(setting).size(TEXT_BODY).style(widgets::danger_text_style).width(Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }
        container(content.push(bar))
            .padding(style::PANE_PADDING)
            .width(Fill)
            .style(pane_style)
            .into()
    }

    /// The first shape the bar's controls fit in at `width`, in the
    /// current language.
    fn bar_shape(&self, width: f32) -> BarShape {
        let caption = |label: String| label_width(&label, TEXT_CAPTION);
        let icon_button = |size: f32, pad: f32| size + 2.0 * pad;
        // The picker is as wide as its widest option, plus its arrow.
        let picker = self
            .match_type_options()
            .iter()
            .map(|option| label_width(&option.label, TEXT_BODY))
            .fold(0.0, f32::max)
            + TEXT_BODY
            + 3.0 * STANDARD_PADDING[1];
        let delay = DELAY_SLIDER + DELAY_VALUE + icon_button(TEXT_BODY, STANDARD_PADDING[1]) + 2.0 * DELAY_SPACING;
        let match_type = caption(t!(self.lang, "lobby-match-type")).max(picker);
        let delay = caption(t!(self.lang, "settings-netplay-frame-delay")).max(delay);
        let spectators = caption(t!(self.lang, "spectate-dont-allow")).max(TEXT_HEADING);
        let reveal = caption(t!(self.lang, "lobby-reveal-mine")).max(TEXT_HEADING);
        let ready = READY_TEXT + READY_ICON_GAP + label_width(&self.widest_ready_label(), READY_TEXT) + 2.0 * READY_PAD[1];
        // What's left for the status beside settings this wide.
        let room = width - icon_button(TEXT_BODY, LEAVE_PAD[1]) - LEAVE_SPACING - 2.0 * BAR_SPACING - ready;
        let one_row = match_type + delay + spectators + reveal + 3.0 * SETTINGS_SPACING;
        let delay_stacked = match_type.max(delay) + spectators + reveal + 2.0 * SETTINGS_SPACING;
        let all_stacked = match_type.max(delay) + spectators.max(reveal) + SETTINGS_SPACING;
        if room - one_row >= STATUS_MIN_WIDTH {
            BarShape::OneRow
        } else if room - delay_stacked >= STATUS_MIN_WIDTH {
            BarShape::DelayStacked
        } else if room - all_stacked >= STATUS_MIN_WIDTH_STACKED {
            BarShape::AllStacked
        } else {
            BarShape::StatusAbove
        }
    }

    /// With SF3's own input delay removed, the original hardware's is 2
    /// battle frames (4 frames); below
    /// [`min_recommended_frame_delay`](sango_library::game::min_recommended_frame_delay)
    /// gets a warning under the status.
    fn frame_delay_warning(&self) -> Option<Element<'a, Message>> {
        let sf3 = self.local_game.filter(|&g| sango_library::game::is_sf3(g));
        let Some(game) = sf3 else {
            return None;
        };
        if !self.sf3_direct_input || self.frame_delay >= sango_library::game::min_recommended_frame_delay(game) {
            return None;
        }
        Some(
            row![
                Icon::AlertTriangle
                    .widget()
                    .size(TEXT_BODY)
                    .style(widgets::danger_text_style),
                text(t!(self.lang, "lobby-frame-delay-below-hardware"))
                    .size(TEXT_BODY)
                    .style(widgets::danger_text_style),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        )
    }

    /// Small line under the status, in one of two visually distinct
    /// states so a glance tells which one it's in. While dialing
    /// (Connecting / Negotiating) it's the *identifier*: a link glyph
    /// and the matchmaking code (or direct host / target), with a copy
    /// button so the code can be handed to the opponent straight from
    /// here. Once the connection is established it's the *wire*: an
    /// activity glyph and the live ping. Streamer privacy mode masks
    /// the code on screen — so a viewer can't scrape it and crash the
    /// lobby — but the copy button still copies the real one, so
    /// inviting someone doesn't require leaving streamer mode.
    /// (Direct host / target stay fully hidden in streamer mode: they
    /// can carry an address, and you typed them yourself anyway.) A
    /// failed lobby gets no line at all — the status line carries the
    /// failure.
    fn connection_line(&self) -> Option<Element<'a, Message>> {
        let lang = self.lang;
        let (glyph, label, copy): (Icon, String, Option<String>) = match self.phase {
            Phase::Lobby { .. } => {
                let d = self.state.latency_counter.latest()?;
                let ms = d.as_millis() as i64;
                let label = match self.state.connection_kind {
                    Some(netplay::ConnectionKind::Direct) => t!(lang, "lobby-latency-direct", ms = ms),
                    Some(netplay::ConnectionKind::Relayed) => t!(lang, "lobby-latency-relayed", ms = ms),
                    None => t!(lang, "lobby-latency", ms = ms),
                };
                // Same glyph as the telemetry panel's ping metric, so
                // "network latency" looks like one thing everywhere.
                (Icon::ChevronsLeftRightEllipsis, label, None)
            }
            Phase::Connecting { ident, .. } | Phase::Negotiating { ident } => {
                use netplay::{DirectRole, LinkIdent};
                match ident {
                    LinkIdent::Matchmaking(code) => {
                        let shown = if self.streamer_mode {
                            t!(lang, "lobby-link-code", code = "••••••".to_string())
                        } else {
                            t!(lang, "lobby-link-code", code = code.clone())
                        };
                        // Copies the invite link (its web page opens Sango
                        // searching on this code), not the bare code.
                        (Icon::Link, shown, Some(crate::spectate_link::web_play_link(code)))
                    }
                    LinkIdent::Direct(_) if self.streamer_mode => return None,
                    LinkIdent::Direct(DirectRole::Host { port }) => {
                        (Icon::Link, t!(lang, "lobby-direct-host", port = port.to_string()), None)
                    }
                    LinkIdent::Direct(DirectRole::Connect { addr }) => (
                        Icon::Link,
                        t!(lang, "lobby-direct-connect", target = addr.clone()),
                        None,
                    ),
                }
            }
            _ => return None,
        };
        let mut line = row![
            glyph.widget().size(TEXT_CAPTION).style(widgets::muted_text_style),
            text(label).size(TEXT_CAPTION).style(widgets::muted_text_style),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        if let Some(code) = copy {
            // Micro copy button, caption-sized so the subtitle stays
            // a subtitle. Flips to a "Copied!" check for a moment
            // after the copy lands.
            line = line.push(widgets::copy_icon_button(
                LINK_CODE_FLASH_KEY,
                Icon::ClipboardCopy,
                TEXT_CAPTION,
                t!(lang, "lobby-copy-invite-link"),
                t!(lang, "copied"),
                Some(Message::CopyText(code)),
                [2.0, 5.0],
            ));
        }
        Some(line.into())
    }

    /// Which netplay setting keeps the two players apart, on whose side it
    /// is off and where to turn it on; `None` when it isn't a setting.
    fn setting_mismatch(&self) -> Option<String> {
        use sango_library::game::SharedSetting;
        let lang = self.lang;
        let (mine, theirs) = (self.state.local.as_ref()?, self.state.remote.as_ref()?);
        let (local, remote) = (mine.game_info.as_ref()?, theirs.game_info.as_ref()?);
        let sim15 = (mine.sf3_sim15, theirs.sf3_sim15);
        let (family, variant) = &local.family_and_variant;
        let game = sango_library::game::find_by_family_and_variant(family, *variant)?;
        let lines: Vec<String> = sango_library::game::setting_mismatches(game, (local.sim_version, remote.sim_version), sim15)
            .into_iter()
            .map(|(setting, yours)| {
                let setting = match setting {
                    SharedSetting::DirectInput => t!(lang, "lobby-setting-direct-input"),
                    SharedSetting::Sim15 => t!(lang, "lobby-setting-sim15"),
                };
                if yours {
                    t!(lang, "lobby-compat-setting-off-yours", setting = setting)
                } else {
                    t!(lang, "lobby-compat-setting-off-theirs", setting = setting)
                }
            })
            .collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }

    /// The command bar's status / verdict line — the first thing in
    /// reading order, since it answers "can we fight yet". The
    /// in-flight statuses (connecting / waiting / negotiating /
    /// handshake) breathe between muted and primary-tinted so the
    /// line reads as "still working" rather than frozen — the App's
    /// subscription keeps per-frame redraws coming while one of those
    /// is on screen; terminal states (verdicts, failures) stay static.
    fn status_line(&self, status: &Status<'_>) -> Element<'a, Message> {
        let lang = self.lang;
        let pulse = crate::ui::anim::pulse();
        let pulsing_style = move |theme: &iced::Theme| iced::widget::text::Style {
            color: Some(widgets::mix(
                widgets::muted_color(theme),
                theme.palette().primary,
                0.45 * pulse,
            )),
        };
        let in_flight =
            move |label: String| -> Element<'a, Message> { text(label).size(TEXT_BODY).style(pulsing_style).into() };
        match status {
            Status::Failed { error } => {
                // Route the typed netplay error through Fluent so each
                // failure mode carries its own translated copy. The
                // catch-alls fall back to templates that embed the raw
                // error text.
                let label = match error {
                    netplay::Error::PeerDisconnected => t!(lang, "play-status-peer-disconnected"),
                    netplay::Error::SignalingVersionTooOld => t!(lang, "play-status-signaling-version-too-old"),
                    netplay::Error::SignalingVersionTooNew => t!(lang, "play-status-signaling-version-too-new"),
                    netplay::Error::SignalingRejected(e) => {
                        t!(lang, "play-status-signaling-rejected", reason = e.clone())
                    }
                    netplay::Error::SignalingUnreachable(e) => {
                        t!(lang, "play-status-signaling-unreachable", error = e.clone())
                    }
                    netplay::Error::Signaling(e) => t!(lang, "play-status-signaling-failed", error = e.clone()),
                    netplay::Error::PeerConnection(e) => {
                        t!(lang, "play-status-peer-connection-failed", error = e.clone())
                    }
                    netplay::Error::NegotiateExpectedHello => t!(lang, "play-status-negotiate-expected-hello"),
                    netplay::Error::NegotiateVersionTooOld => t!(lang, "play-status-negotiate-version-too-old"),
                    netplay::Error::NegotiateVersionTooNew => t!(lang, "play-status-negotiate-version-too-new"),
                    netplay::Error::Negotiate(e) => t!(lang, "play-status-negotiate-failed", error = e.clone()),
                    e @ (netplay::Error::Channels(_)
                    | netplay::Error::Direct { .. }
                    | netplay::Error::Transport { .. }
                    | netplay::Error::EncodeState { .. }
                    | netplay::Error::CommitmentMismatch
                    | netplay::Error::DecodePeerState { .. }
                    | netplay::Error::DuplicateChunkStart
                    | netplay::Error::RevealOverrun { .. }
                    | netplay::Error::SessionBuild(_)) => t!(lang, "play-status-failed", error = e.to_string()),
                };
                // The lobby is dead at this point but its chrome is
                // still on screen — cue it with an alert icon next to
                // the danger text and a faint red wash on the command
                // bar (see [`Self::command_pane`]). Deliberately
                // gentle: a loud border + oversized text read as more
                // alarming than a failed handshake warrants.
                row![
                    Icon::AlertTriangle
                        .widget()
                        .size(TEXT_BODY)
                        .style(widgets::danger_text_style),
                    text(label).size(TEXT_BODY).style(widgets::danger_text_style),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
            }
            Status::Connecting { direct: true } => in_flight(t!(lang, "play-status-direct-connecting")),
            Status::Connecting { direct: false } => in_flight(t!(lang, "play-status-connecting")),
            Status::WaitingForOpponent => in_flight(t!(lang, "play-status-waiting-opponent")),
            Status::Negotiating => in_flight(t!(lang, "play-status-negotiating")),
            Status::Handshake => in_flight(t!(lang, "lobby-handshake")),
            Status::Verdict(netplay::compat::Verdict::MissingPatch { name, version }) => {
                // The app starts this fetch itself, so the honest thing
                // to show is the fetch: progress while it runs, and the
                // failure with a retry when it doesn't -- not a
                // "downloading…" line that outlives the download.
                let key = (name.clone(), version.clone());
                return match self.downloads.get(&key) {
                    Some(download) if download.is_running() => {
                        let caption = match download.percent() {
                            Some(percent) => t!(lang, "lobby-compat-fetching-patch-progress", percent = percent as i64),
                            None => t!(lang, "lobby-compat-fetching-patch"),
                        };
                        widgets::download_row(caption, download.fraction(), false, None, None)
                    }
                    Some(crate::library::download::Download::Failed) => widgets::download_row(
                        t!(lang, "lobby-compat-patch-failed"),
                        None,
                        true,
                        Some((
                            t!(lang, "patches-retry"),
                            // Same handler a replay's retry uses.
                            Message::Loadout(super::loadout_strip::Message::RetryDownload(key)),
                        )),
                        None,
                    ),
                    // Not started yet: the trigger fires on the next
                    // lobby state change.
                    _ => text(t!(lang, "lobby-compat-fetching-patch"))
                        .size(TEXT_BODY)
                        .style(pulsing_style)
                        .into(),
                };
            }
            Status::Verdict(verdict) => {
                use netplay::compat::Verdict;
                let label = match verdict {
                    Verdict::Compatible => t!(lang, "lobby-compat-ok"),
                    Verdict::MissingGame => t!(lang, "lobby-compat-missing-game"),
                    Verdict::MissingRom => t!(lang, "lobby-compat-missing-rom"),
                    // Handled above -- it reports as a download, not a
                    // verdict, because it is one.
                    Verdict::MissingPatch { .. } => t!(lang, "lobby-compat-fetching-patch"),
                    Verdict::DifferentVersions => t!(lang, "lobby-compat-version-mismatch"),
                    Verdict::SimVersionTooOld => t!(lang, "lobby-compat-sim-too-old"),
                    Verdict::SimVersionTooNew => t!(lang, "lobby-compat-sim-too-new"),
                    Verdict::DifferentMatchTypes => t!(lang, "lobby-compat-match-mismatch"),
                    Verdict::DifferentMods => t!(lang, "lobby-compat-mods-mismatch"),
                    Verdict::DifferentFiles(d) => {
                        let title = crate::library::mods::find(&d.name, &d.version)
                            .map_or_else(|| d.name.clone(), |p| p.manifest.title.clone());
                        let package = format!("{title} {}", d.version);
                        match d.ours_is_listed {
                            Some(true) => t!(lang, "lobby-compat-mods-theirs-not-listed", package = package),
                            Some(false) => t!(lang, "lobby-compat-mods-ours-not-listed", package = package),
                            None => t!(lang, "lobby-compat-mods-different-files", package = package),
                        }
                    }
                };
                let style: fn(&iced::Theme) -> iced::widget::text::Style = if status.compat_ok() {
                    widgets::success_text_style
                } else {
                    widgets::danger_text_style
                };
                text(label).size(TEXT_BODY).style(style).into()
            }
        }
    }

    /// Leave-lobby (Disconnect) button — icon-only with a tooltip,
    /// like the save row's danger Delete, anchored at the command
    /// bar's far-left end so the escape hatch sits as far as possible
    /// from the Ready CTA. Icon-only keeps it quiet next to the
    /// labeled CTA while its content matches Ready's text size, so
    /// the two still land at the same height. Never disabled — not
    /// even during the handoff window while the PvP session is being
    /// built and primed: leaving is the one move the user always
    /// keeps. Disconnecting mid-handoff bumps the netplay attempt id,
    /// which is how the App's PvpSessionBuilt handler knows to wind
    /// the finished build down instead of installing it.
    fn leave_button(&self) -> Element<'a, Message> {
        let msg = Some(Message::Disconnect);
        widgets::icon_button_styled(
            Icon::LogOut,
            t!(self.lang, "play-cancel"),
            msg,
            LEAVE_PAD,
            widgets::danger_button,
        )
    }

    /// The You and Opponent matchup cards. On failure both ready
    /// lights go dark, since the lobby those flags belonged to is
    /// gone — but the opponent card keeps their info ("who just
    /// left" is exactly what you want to read off a dead lobby;
    /// netplay deliberately doesn't wipe it).
    fn matchup_pane(&self, failed: bool) -> Element<'a, Message> {
        let lang = self.lang;
        let local = self.state.local.as_ref().unwrap_or(&self.local_fallback);
        let remote = self.state.remote.as_ref();
        let fills = [local.firmware_color, remote.and_then(|settings| settings.firmware_color)]
            .map(widgets::matchup_player_fill);
        widgets::matchup_pane_with_fills(
            side_card(
                lang,
                t!(lang, "play-you"),
                t!(lang, "lobby-reveal-self-on"),
                Some(local),
                self.ready.local_ready && !failed,
                fills[0].is_some(),
            ),
            side_card(
                lang,
                t!(lang, "play-opponent"),
                t!(lang, "lobby-reveal-peer-on"),
                remote,
                self.ready.remote_ready && !failed,
                fills[1].is_some(),
            ),
            fills.map(|fill| fill.unwrap_or(iced::Color::TRANSPARENT)),
        )
    }

    /// The match settings as labeled columns, stacked by `shape` — a muted
    /// caption over each control, every setting the same shape so the
    /// group reads as one coherent block between the status and the
    /// actions. (These were stacked label/control rows when the lobby
    /// filled a whole tab body; the band wants its height back, and
    /// the caption-over-control shape keeps the settings scannable in
    /// a single horizontal pass.)
    fn settings_cluster(&self, shape: BarShape) -> Element<'a, Message> {
        let lang = self.lang;
        let inert = self.inert();
        // Caption on top, control centered in a fixed-height slot
        // beneath — the slot is what keeps the short controls (the
        // checkbox) on the same horizontal axis as the tall ones (the
        // picker) instead of hugging their captions. The caption line
        // height is absolute so the column's total is exactly
        // COMMAND_BAR_CONTENT — the height the bar holds in every
        // state, failed included.
        let labeled = |label: String, control: Element<'a, Message>| -> Element<'a, Message> {
            column![
                text(label)
                    .size(TEXT_CAPTION)
                    .line_height(iced::widget::text::LineHeight::Absolute(iced::Pixels(
                        SETTING_CAPTION_LINE
                    )))
                    .style(widgets::muted_text_style),
                container(control)
                    .height(Length::Fixed(CONTROL_SLOT))
                    .align_y(iced::alignment::Vertical::Center),
            ]
            .spacing(SETTING_GAP)
            .into()
        };

        let match_col = labeled(t!(lang, "lobby-match-type"), self.match_type_picker());

        // Frame delay slider — 2..=10 frames. Set here before the
        // match; it's this side's local frame delay (how far the
        // display trails the netcode frontier), purely local with no
        // negotiation. Each increment is one GBA frame (~16.7 ms) of
        // added display latency. Deliberately NOT gated on `inert`:
        // it's no part of the commitment, so it stays adjustable
        // through the handoff — the App re-applies the config value
        // to the built session at install, so a drag while the match
        // spins up still lands.
        let slider = iced::widget::slider(
            crate::session::pvp::MIN_FRAME_DELAY..=crate::session::pvp::MAX_FRAME_DELAY,
            self.frame_delay,
            Message::SetFrameDelay,
        )
        .style(widgets::chunky_slider)
        .width(Length::Fixed(DELAY_SLIDER));
        // "Suggest" button (`crate::session::suggest_frame_delay`). Reads the median window rather than the raw `latest()`
        // shown on the connection line, so the recommendation doesn't
        // jump with a single spiky Pong. Live whenever the slider is
        // (local, like the slider), but waits for the first Pong
        // (`latest()` is `Some`) so the counter has a real reading to
        // take the median of.
        let suggest_msg = if self.state.latency_counter.latest().is_none() {
            None
        } else {
            let rtt = self.state.latency_counter.median();
            Some(Message::SetFrameDelay(crate::session::suggest_frame_delay(self.local_game, rtt)))
        };
        let suggest = widgets::icon_button_maybe(
            Icon::Wand,
            t!(lang, "lobby-frame-delay-suggest"),
            suggest_msg,
            STANDARD_PADDING,
        );
        let delay_col = labeled(
            t!(lang, "settings-netplay-frame-delay"),
            row![
                slider,
                text(format!("{}", self.frame_delay))
                    .size(TEXT_BODY)
                    .width(Length::Fixed(DELAY_VALUE)),
                suggest,
            ]
            .spacing(DELAY_SPACING)
            .align_y(Alignment::Center)
            .into(),
        );

        // Reveal-setup checkbox, as the legacy app's
        // `play-details-reveal-setup`: checked shows your setup,
        // unchecked (the default) blinds it. Each side picks
        // independently. This is only YOUR toggle; what each side has
        // picked shows as the green eye on their matchup card (yours
        // appears when you check this, which is what teaches the
        // opponent's),
        // so the cluster carries no peer state to reflow or decode.
        // Part of the committed terms (it crosses the wire and voids
        // commits), so it locks with the picker while `inert`. Unlike
        // the picker, the checkbox does accept a `None` handler, so
        // inert gets the real disabled rendering instead of the
        // `gated` reroute.
        let toggle = if inert {
            None
        } else {
            Some((|reveal: bool| Message::SetBlindSetup(!reveal)) as fn(bool) -> Message)
        };
        let blind_col = labeled(
            t!(lang, "lobby-reveal-mine"),
            iced::widget::checkbox(!self.state.blind_setup)
                .on_toggle_maybe(toggle)
                .size(TEXT_HEADING)
                .style(widgets::chunky_checkbox)
                .into(),
        );

        // The Spectate tab's "Don't allow spectators", here too: open to
        // change while looking for a match (spectator settings go to the
        // peer whenever they change).
        let spectators_col = labeled(
            t!(lang, "spectate-dont-allow"),
            iced::widget::checkbox(self.state.spectators.hidden)
                .on_toggle(Message::SetDontAllowSpectators)
                .size(TEXT_HEADING)
                .style(widgets::chunky_checkbox)
                .into(),
        );

        // All columns are equally tall, so side by side their captions sit
        // on one line; beside a stack they're in the middle of it.
        let stack = |over, under| -> Element<'a, Message> { column![over, under].spacing(SETTINGS_STACK_SPACING).into() };
        let columns = match shape {
            BarShape::OneRow => vec![match_col, delay_col, spectators_col, blind_col],
            BarShape::DelayStacked => vec![stack(match_col, delay_col), spectators_col, blind_col],
            BarShape::AllStacked | BarShape::StatusAbove => {
                vec![stack(match_col, delay_col), stack(spectators_col, blind_col)]
            }
        };
        iced::widget::Row::with_children(columns)
            .spacing(SETTINGS_SPACING)
            .align_y(Alignment::Center)
            .into()
    }

    /// Match-type pick_list — options pulled from the current local
    /// game's Game::match_types() table (mode + subtype counts),
    /// labeled with the per-game Fluent strings via
    /// game::match_type_name. Renders an empty disabled pick_list when
    /// no game is selected (Game::match_types() can't be queried until
    /// we know the game) — gives the row a stable shape so the
    /// surrounding layout doesn't jump once the user picks a game.
    fn match_type_picker(&self) -> Element<'a, Message> {
        let lang = self.lang;
        let options = self.match_type_options();
        if self.local_game.is_none() {
            return widgets::picker(options, None::<MatchTypeOption>, |o: MatchTypeOption| {
                Message::SetMatchType((o.mode, o.subtype))
            })
            .into();
        }
        if options.is_empty() {
            return text(t!(lang, "lobby-no-match-types"))
                .style(widgets::muted_text_style)
                .into();
        }
        let selected = options
            .iter()
            .find(|o| o.mode == self.state.match_type.0 && o.subtype == self.state.match_type.1)
            .cloned();
        let on_change = gated(self.inert(), Message::SetMatchType);
        widgets::picker(options, selected, move |o| on_change((o.mode, o.subtype))).into()
    }

    /// The current game's match types, labeled; none without a game.
    fn match_type_options(&self) -> Vec<MatchTypeOption> {
        let mut options = Vec::new();
        let Some(g) = self.local_game else {
            return options;
        };
        for (mode, subtype_count) in g.family.match_types.iter().enumerate() {
            for sub in 0..*subtype_count {
                options.push(MatchTypeOption {
                    mode: mode as u8,
                    subtype: sub as u8,
                    label: game::match_type_name(self.lang, g.family_and_variant().0, mode as u8, sub as u8),
                });
            }
        }
        options
    }

    /// The longest label the Ready button can show in this language,
    /// measured rather than counted (see [`label_width`]).
    fn widest_ready_label(&self) -> String {
        [
            t!(self.lang, "lobby-ready"),
            t!(self.lang, "lobby-unready"),
            t!(self.lang, "lobby-match-starting"),
        ]
        .into_iter()
        .max_by(|a, b| label_width(a, READY_TEXT).total_cmp(&label_width(b, READY_TEXT)))
        .unwrap_or_default()
    }

    /// Big single toggle: Ready → Unready → Starting…, switching
    /// label, icon, and color on click. Same button, same position;
    /// clicking it always does the obvious next thing (ready up,
    /// unready, or wait for match-start). A touch chunkier than the
    /// regular CTAs in the strip, but not so big that it blows the
    /// lobby layout — the glow shadow does the work of "look at me"
    /// instead.
    fn ready_button(&self, compat_ok: bool) -> Element<'a, Message> {
        let lang = self.lang;
        let (icon, label, msg, palette): (Icon, String, Option<Message>, ReadyPalette) = if self.ready.match_ready {
            // Both committed — match is spinning up. Button is purely
            // a status indicator; no click target until the session
            // actually opens.
            (
                Icon::Play,
                t!(lang, "lobby-match-starting"),
                None,
                ReadyPalette::Starting,
            )
        } else if self.ready.local_ready {
            // Locally committed, waiting on peer. Action = unready.
            // Gray / neutral so it doesn't masquerade as a primary CTA.
            (
                Icon::X,
                t!(lang, "lobby-unready"),
                Some(Message::Unready),
                ReadyPalette::Committed,
            )
        } else {
            // Compat OK + a save loaded → click sends Commit. Either
            // missing → button disabled (the user can see WHY: the
            // verdict text covers compat, and the side card / save
            // selector covers "no save").
            let can_ready = compat_ok && self.has_save;
            (
                Icon::Check,
                t!(lang, "lobby-ready"),
                if can_ready { Some(Message::Ready) } else { None },
                ReadyPalette::Idle,
            )
        };
        // Failed lobby: the only action is to dismiss via Cancel.
        // Force the Ready button off regardless of how the
        // pre-failure state looked.
        let msg = if self.failed() { None } else { msg };
        // The width is pinned by a transparent ghost of the current
        // locale's widest label, so toggling Ready → Unready →
        // Starting… never shifts the bar — and the button is never
        // wider than its longest state actually needs.
        let widest = self.widest_ready_label();
        let ghost_style = |_: &iced::Theme| iced::widget::text::Style {
            color: Some(iced::Color::TRANSPARENT),
        };
        let ghost = row![
            icon.widget().size(READY_TEXT).style(ghost_style),
            text(widest).size(READY_TEXT).style(ghost_style),
        ]
        .spacing(READY_ICON_GAP)
        .align_y(Alignment::Center);
        let label_widget = row![icon.widget().size(READY_TEXT), text(label).size(READY_TEXT)]
            .spacing(READY_ICON_GAP)
            .align_y(Alignment::Center);
        // Stack overlays clamp to the base layer (the ghost), so the
        // live label centers inside the ghost's footprint.
        let content = iced::widget::Stack::new().push(ghost).push(
            container(label_widget)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center),
        );
        let mut btn = button(content)
            .padding(READY_PAD)
            .style(move |theme: &iced::Theme, status| ready_button_style(theme, status, palette));
        if let Some(m) = msg {
            btn = btn.on_press(m);
        }
        btn.into()
    }
}

/// How wide `content` renders at `size`, shaped the way the `text`
/// widget will shape it: same font (the app's default), same shaping
/// strategy, no wrapping.
///
/// Character count is not this width once a locale leaves Latin, which
/// is what the Ready button's ghost used to size itself by: Japanese
/// spells its three labels 準備完了 / 取消 / 開始中…, and a count reads
/// the first and the last as four apiece — but an ellipsis is about
/// half a kanji wide, so the ghost came out on 開始中… three pixels
/// narrower than 準備完了, and the Ready label wrapped inside its own
/// button. Chinese lands the same way (取消准备 against 开始中…).
fn label_width(content: &str, size: f32) -> f32 {
    widgets::text_width(content, size, style::DEFAULT_FONT)
}

/// Where the lobby is in its lifecycle — derived once per frame by
/// [`Lobby::status`] so the status line ([`Lobby::status_line`]) and
/// the Ready gate ([`Status::compat_ok`]) can't drift apart. While the
/// netplay attempt is still pre-Lobby it reports connection progress,
/// so the user has something to read through the handshake; once both
/// sides' settings are on hand it's the compat verdict.
enum Status<'a> {
    /// Terminal: the connection is gone. Carries the typed netplay
    /// error, sticky until the user cancels out via the leave button.
    Failed {
        error: &'a netplay::Error,
    },
    /// Dialing out. `direct` = a `/connect` dial straight at the peer,
    /// as opposed to the matchmaking server.
    Connecting {
        direct: bool,
    },
    /// Connected to matchmaking; the peer hasn't shown up yet.
    WaitingForOpponent,
    Negotiating,
    /// In the lobby, but settings haven't round-tripped both ways yet.
    Handshake,
    /// Both sides' settings on hand — the compat verdict between them.
    Verdict(netplay::compat::Verdict),
}

impl Status<'_> {
    /// Whether compat allows readying up — only a fully-compatible
    /// verdict opens the Ready button.
    fn compat_ok(&self) -> bool {
        matches!(self, Status::Verdict(netplay::compat::Verdict::Compatible))
    }
}

/// Soft-disable helper: when the lobby is inert, reroute a control's
/// message constructor to [`Message::Noop`] so the control renders
/// unchanged but drops input — pick_list doesn't accept a `None`
/// handler in iced 0.14, so swapping the handler is how it goes
/// inert without touching layout.
fn gated<T>(inert: bool, live: fn(T) -> Message) -> fn(T) -> Message {
    if inert {
        |_| Message::Noop
    } else {
        live
    }
}

/// Compact "you / opponent" card — a 2-line waiting placeholder that
/// grows to 3 lines once that side's settings land. `ready` lights the
/// dot and tints the nickname when that side has committed. Settings
/// indicators sit beside the nickname in the same order on both cards.
fn side_card(
    lang: &LanguageIdentifier,
    label: String,
    reveal_tip: String,
    settings: Option<&Settings>,
    ready: bool,
    has_player_fill: bool,
) -> Element<'static, Message> {
    let Some(settings) = settings else {
        return container(
            row![
                ready_dot(false),
                column![
                    text(label).size(TEXT_CAPTION).style(widgets::muted_text_style),
                    text(t!(lang, "lobby-waiting"))
                        .size(TEXT_TITLE)
                        .style(widgets::muted_text_style),
                ]
                .spacing(2),
            ]
            .spacing(10)
            .align_y(Alignment::Start),
        )
        .width(Length::Fill)
        .into();
    };
    // Nickname is the marquee — title-sized, primary tinted when this
    // side is ready so the card lights up visibly as commitment lands.
    // The chosen fills are dark in both themes. Light theme needs light ink on these cards.
    let light_ink = move |theme: &iced::Theme| has_player_fill && !theme.extended_palette().is_dark;
    let muted_style = move |theme: &iced::Theme| {
        if light_ink(theme) {
            iced::widget::text::Style { color: Some(iced::Color::from_rgb8(0xdd, 0xdd, 0xdd)) }
        } else {
            widgets::muted_text_style(theme)
        }
    };
    let readable_tint = move |theme: &iced::Theme, mut style: iced::widget::text::Style| {
        if light_ink(theme) {
            style.color = style.color.map(|color| widgets::mix(color, iced::Color::WHITE, 0.85));
        }
        style
    };
    let nickname_style = move |theme: &iced::Theme| {
        if ready {
            readable_tint(theme, widgets::primary_text_style(theme))
        } else {
            iced::widget::text::Style::default()
        }
    };
    // The title-sized nickname keeps the row height stable.
    let mut name_row = row![text(settings.nickname.clone()).size(TEXT_TITLE).style(nickname_style)]
        .spacing(8)
        .align_y(Alignment::Center);
    let indicator = |icon: Icon, style: fn(&iced::Theme) -> iced::widget::text::Style, tip: String| {
        iced::widget::tooltip(
            icon.widget().size(TEXT_HEADING).style(move |theme| readable_tint(theme, style(theme))),
            widgets::tooltip_bubble(tip),
            iced::widget::tooltip::Position::Top,
        )
        .gap(4)
    };
    if settings.spectators.hidden {
        name_row = name_row.push(indicator(
            Icon::ScreenShareOff,
            widgets::danger_text_style,
            t!(lang, "session-spectate-unlisted"),
        ));
    }
    if !settings.blind_setup {
        name_row = name_row.push(indicator(Icon::Eye, widgets::success_text_style, reveal_tip));
    }
    container(
        row![
            ready_dot(ready),
            column![
                text(label).size(TEXT_CAPTION).style(muted_style),
                name_row,
                text(side_card_subline(lang, settings)).size(TEXT_CAPTION),
            ]
            .push_maybe(side_card_mods(lang, settings, muted_style))
            .spacing(2),
        ]
        .spacing(10)
        .align_y(Alignment::Start),
    )
    .width(Length::Fill)
    .style(move |theme| iced::widget::container::Style {
        text_color: light_ink(theme).then_some(iced::Color::WHITE),
        ..Default::default()
    })
    .into()
}

/// 14 px dot with a soft primary-tinted glow when the side is
/// committed — reads as a "ready light" on a console panel rather than
/// a flat status pip. Padded so the dot lines up with the nickname row
/// of the column to its right — the card row is top-aligned
/// (Alignment::Start) so the dot doesn't drift when the card grows
/// from the 2-line placeholder to the 3-line populated card.
fn ready_dot(ready: bool) -> Element<'static, Message> {
    container(
        container(
            iced::widget::Space::new()
                .width(Length::Fixed(14.0))
                .height(Length::Fixed(14.0)),
        )
        .style(move |theme: &iced::Theme| {
            let bg = if ready {
                theme.palette().primary
            } else {
                // Theme-aware "off" gray — a hardcoded mid-gray
                // disappears against the light theme's parchment.
                widgets::muted_color(theme)
            };
            iced::widget::container::Style {
                background: Some(iced::Background::Color(bg)),
                border: iced::Border {
                    radius: 7.0.into(),
                    ..Default::default()
                },
                shadow: if ready {
                    iced::Shadow {
                        color: iced::Color {
                            a: 0.7,
                            ..theme.palette().primary
                        },
                        offset: iced::Vector::new(0.0, 0.0),
                        blur_radius: 10.0,
                    }
                } else {
                    iced::Shadow::default()
                },
                ..Default::default()
            }
        }),
    )
    .padding(iced::Padding {
        top: 20.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.0,
    })
    .into()
}

/// The side's Sango Mod and Patches: the Mod's name (or "No Mod"), then
/// "n Patches selected", which lists each Patch and its version when
/// hovered. Names come from this side's catalog when it has the
/// package, and stay the package's id when it doesn't.
fn side_card_mods<'a>(
    lang: &LanguageIdentifier,
    settings: &Settings,
    muted_style: impl Fn(&iced::Theme) -> iced::widget::text::Style + Copy + 'a,
) -> Option<Element<'a, Message>> {
    use crate::library::mods::{self, Kind};
    let gi = settings.game_info.as_ref()?;
    let mut mod_label = t!(lang, "lobby-no-mod");
    let mut patches = Vec::new();
    for info in &gi.mods {
        let package = mods::find(&info.name, &info.version);
        let title = package
            .as_ref()
            .map_or_else(|| info.name.clone(), |p| crate::tabs::patches::package_title(lang, &p));
        match package.map(|p| p.manifest.kind) {
            Some(Kind::Mod) => mod_label = format!("{title} v{}", info.version),
            // Not one we have: list it with the patches, where its name
            // and version still show on hover.
            _ => patches.push(format!("{title} v{}", info.version)),
        }
    }
    let patches_label = match patches.len() {
        0 => t!(lang, "play-patches-none-selected"),
        1 => t!(lang, "play-patches-one-selected"),
        n => t!(lang, "play-patches-n-selected", count = n as i64),
    };
    let patches_text = text(patches_label).size(TEXT_CAPTION).style(muted_style);
    let patches_el: Element<'a, Message> = if patches.is_empty() {
        patches_text.into()
    } else {
        iced::widget::tooltip(
            patches_text,
            widgets::tooltip_bubble(patches.join("\n")),
            iced::widget::tooltip::Position::Bottom,
        )
        .gap(4)
        .into()
    };
    Some(
        row![
            text(mod_label).size(TEXT_CAPTION),
            text("·").size(TEXT_CAPTION).style(muted_style),
            patches_el,
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
    )
}

/// The card's caption line: "<game name> · <patch> · <match-type>"
/// packed onto a single row so the card stays compact. Match-type is
/// meaningless without a game (no Game::match_types table to look the
/// name up against), so it's omitted then.
fn side_card_subline(lang: &LanguageIdentifier, settings: &Settings) -> String {
    let mut subline = settings
        .game_info
        .as_ref()
        .map(|gi| {
            // A Mod that reveals the version names it ("...: Red
            // Joker"); otherwise the game alone.
            let reveal = gi
                .mods
                .iter()
                .filter_map(|m| crate::library::mods::find(&m.name, &m.version))
                .any(|p| p.manifest.kind == crate::library::mods::Kind::Mod && p.manifest.reveal_version);
            match game::find_by_family_and_variant(&gi.family_and_variant.0, gi.family_and_variant.1) {
                Some(g) if reveal => game::display_name(lang, g),
                _ => game::family_display_name_or_raw(lang, &gi.family_and_variant.0, gi.family_and_variant.1),
            }
        })
        .unwrap_or_else(|| t!(lang, "lobby-no-game"));
    if let Some(p) = settings.game_info.as_ref().and_then(|gi| gi.patch.as_ref()) {
        subline.push_str(&format!(" · {} v{}", p.name, p.version));
    }
    if let Some(gi) = settings.game_info.as_ref() {
        let mt = game::match_type_name(
            lang,
            gi.family_and_variant.0.as_str(),
            settings.match_type.0,
            settings.match_type.1,
        );
        subline.push_str(&format!(" · {mt}"));
    }
    subline
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct MatchTypeOption {
    mode: u8,
    subtype: u8,
    label: String,
}
impl std::fmt::Display for MatchTypeOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The app's own fonts, in the shaper the measurement reads —
    /// otherwise a headless box measures whatever it happens to have
    /// for kanji, or nothing at all.
    fn load_fonts() {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let mut fonts = iced_graphics::text::font_system().write().unwrap();
            fonts.load_font(std::borrow::Cow::Borrowed(crate::FONT_NOTO_SANS));
            fonts.load_font(std::borrow::Cow::Borrowed(crate::FONT_NOTO_SANS_JP));
        });
    }

    #[test]
    fn the_widest_label_is_not_the_longest_one() {
        load_fonts();
        // The Japanese Ready and Starting… labels: four characters
        // each, and the first is the wider of the two. Sizing the
        // Ready button's ghost by character count picked the other
        // one and wrapped Ready inside its own button.
        let ready = "準備完了";
        let starting = "開始中…";
        assert_eq!(ready.chars().count(), starting.chars().count());
        assert!(label_width(ready, 16.0) > label_width(starting, 16.0));
    }
}
