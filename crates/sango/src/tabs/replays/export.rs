//! Replay video export: the per-replay render job + its settings, the
//! setting rows the Export page ([`super::page`]) lays out, and the
//! message handling that drives them. Split out of the replays tab so the
//! list/detail browsing code in `mod.rs` isn't carrying the whole
//! encode pipeline's UI state.
//!
//! The export *effects* (open the Save-As dialog, spawn the encode
//! task) still flow back to the App through [`super::Effect`] — only
//! the tab-local state machine lives here.

use super::*;
// Explicit so the macros win over iced's prelude `column!`/`row!` (see mod.rs).
use sweeten::widget::{column, row};

/// Export-panel messages, folded under [`super::Message::Export`] so
/// the whole render subsystem routes through one arm of the tab's
/// dispatch ([`ReplaysState::update_export`]).
#[derive(Debug, Clone)]
pub enum ExportMessage {
    /// User clicked Save As. App opens an async file dialog and, on
    /// result, dispatches [`Start`](Self::Start).
    SaveAs(std::path::PathBuf),
    /// Internal: file dialog returned. Carries the source replay path,
    /// the user-picked output path, and the form as it was when Save As
    /// was clicked: the dialog's file type was picked from it, so a
    /// change made while the dialog is open can't write an MP4 into a
    /// `.mkv`. App spawns the actual export task in this handler.
    Start {
        replay: std::path::PathBuf,
        output: std::path::PathBuf,
        settings: ExportSettings,
    },
    /// The running export got past its startup and its frames start
    /// now: whether it fell back from OpenGL to Software, and the
    /// console's frame clock (ticks per second) its progress is
    /// measured against.
    Started {
        replay: std::path::PathBuf,
        software_fallback: bool,
        tps: f64,
    },
    /// Progress tick from the running export task: (completed, total)
    /// frame pairs. Includes the source replay path so the detail view
    /// can decide whether to render its status line.
    Progress {
        replay: std::path::PathBuf,
        completed: usize,
        total: usize,
    },
    /// Export task completed. Carries the output path on success or an
    /// error description on failure. Same replay-scoping as
    /// [`Progress`](Self::Progress). Only a success has written the
    /// picked file; a failure leaves it as it was.
    Finished {
        replay: std::path::PathBuf,
        result: Result<std::path::PathBuf, ExportError>,
    },
    /// Every frame of the running export is in; the encoders are
    /// finishing and the file is being closed.
    Finalizing(std::path::PathBuf),
    /// Dismiss a finished (or failed) export job from the per-replay
    /// job map. Path identifies which job to drop so the detail panel
    /// can offer a per-replay close button.
    Dismiss(std::path::PathBuf),
    /// User clicked Cancel while an export is in flight. Calls `kill()`
    /// on the job's canceller; the export thread sees it next tick (or
    /// via its in-flight ffmpeg pipe failing) and returns, deleting the
    /// unfinished `.part` file it was writing (see
    /// [`crate::replay_render`]). The picked file is left as it was.
    Cancel(std::path::PathBuf),
    /// Open the rendered video with the OS's default handler.
    OpenFile(std::path::PathBuf),
    /// Export settings widgets. `scale = 0` is the raw-output stop.
    SetScale(u8),
    /// The MP4's quality, encode speed and colour.
    SetEncoding(crate::replay_render::Encoding),
    /// The video's size and screen arrangement.
    SetLayout(crate::config::ReplayExportLayout),
    /// Take the replay viewer's opponent view and screen settings
    /// (Settings → Graphics), as far as a video can draw them.
    MatchViewer,
    /// Open or close one of the Export page's setting sections.
    ToggleSection(ExportSection),
    /// The input display's pick: `None` leaves it out of the video,
    /// `Some` draws it with those players' pads, by player number.
    SetInputs(Option<[bool; 2]>),
    /// Play open custom screens at 2x in the video.
    SetCustomSpeedup(bool),
    SetNoBattleMusic(bool),
    /// "Advanced mode": every setting, or only the few most changed.
    SetAdvanced(bool),
    /// Draw the POV indicator into the video.
    SetPov(bool),
    /// An overlay dragged in the Export page's preview: the input
    /// display's pad (slot 0 the shown player's, 1 the other's) or the
    /// An overlay double-clicked in the preview: its default place.
    ResetOverlayPlace(usize),
    /// "Reset to defaults": every export setting back to its default.
    ResetSettings,
    /// POV indicator ([`POV_SLOT`]), at its new place.
    SetOverlayPlace(usize, crate::config::PadPlace),
    /// The sound of a video showing both consoles.
    SetAudio(crate::replay_render::ExportAudio),
    /// Whose side this replay's whole-replay render is from: `true` is
    /// the opponent of the player who recorded it.
    SetPerspective(std::path::PathBuf, bool),
    /// "Custom" picked (or left) as the video size.
    SetCustomSize(bool),
    /// A preset picked as the output resolution, which also leaves
    /// Custom.
    SetSize(Option<(u32, u32)>),
    /// "Fit to screens": the output resolution cut down to just hold the
    /// screens as they are laid out now.
    FitSize,
    /// "Skip Custom Screen" ticked or not.
    SetSkipCustom(bool),
    /// One of its time fields ([`SKIP_DELAY`], [`SKIP_LEAD`],
    /// [`SKIP_FIRST_DELAY`]), as typed (seconds).
    SkipTimeInput(usize, String),
    /// Its "Wait for "OK" sound" ticked or not.
    SetSkipWaitOk(bool),
    /// The custom video size's width (`false`) or height (`true`) field.
    CustomSizeInput(bool, String),
    /// The export's 3D renderer and its options.
    SetRendering(crate::config::DsRendering),
    /// Toggle the Nth round in the per-replay round mask.
    ToggleRound(usize, bool),
    /// Open the Export page for this replay (the detail's Render
    /// button). Distinct from [`SaveAs`](Self::SaveAs), which actually
    /// starts a render.
    OpenPage(std::path::PathBuf),
    /// Leave the Export page for the replay detail (its Back button, or
    /// Esc). The settings stay as they are, and a running render goes on.
    Back,
    /// The player's Export-clip flow landed a save path: start a clip
    /// export ([`crate::replay_render::Clip`] — the marked span, the
    /// jump-start snapshot, and the session's round marks were all
    /// captured when the scissors chip was pressed).
    StartClip {
        replay: std::path::PathBuf,
        output: std::path::PathBuf,
        /// The form as it was when the save dialog opened, as for
        /// [`Start`](Self::Start).
        settings: ExportSettings,
        clip: crate::replay_render::Clip,
        /// The player's perspective-swap toggle at capture time — a
        /// swapped viewer exports the perspective it was showing.
        swap_sides: bool,
    },
}

/// The Export page's setting sections, each folded away by its header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExportSection {
    Video,
    Screens,
    Overlays,
    Audio,
    Quality,
    Rendering,
}

/// The POV indicator's slot in [`ExportMessage::SetOverlayPlace`],
/// after the two pads.
pub const POV_SLOT: usize = 2;

impl ExportSettings {
    /// Where the video puts the pads: its own places (dragged in its
    /// preview, or copied by "Match the replay viewer"), else the
    /// defaults.
    pub fn pad_places(&self) -> [Option<crate::config::PadPlace>; 2] {
        self.pads
    }

    /// Where the video puts the POV indicator: its own place, else the
    /// default.
    pub fn pov_place(&self) -> Option<crate::config::PadPlace> {
        self.pov_place
    }
}

impl ReplaysState {
    /// Apply an export-panel message. Mirrors the tab's main
    /// [`update`](ReplaysState::update): pure per-replay state mutates
    /// in place; anything needing the App (file dialog, encode task,
    /// OS open) bubbles up as an [`Effect`].
    pub(super) fn update_export(&mut self, msg: ExportMessage, config: &crate::config::Config) -> Option<Effect> {
        match msg {
            ExportMessage::SaveAs(replay_path) => Some(Effect::OpenExportSaveDialog {
                replay: replay_path,
                settings: self.export_settings,
            }),
            ExportMessage::Start {
                replay,
                output,
                settings,
            } => {
                // The form comes from when Save As was clicked; the
                // round mask is taken as the user has it right now. Changes
                // made on the Export page while it runs are for the next
                // render.
                // Where the chapters get cut. Empty until this replay's
                // analysis has finished, in which case the render is one
                // chapter covering the match — the same answer the mask
                // below gives.
                let round_marks = self.hp_charts.get(&replay).map(|c| c.marks.clone()).unwrap_or_default();
                let has_setup = self.hp_charts.get(&replay).is_some_and(|c| c.has_setup);
                let entry = self.per.entry(replay.clone()).or_default();
                let swap_sides = entry.swap_sides;
                let mut rounds = entry.rounds.clone();
                if rounds.is_empty() {
                    // No analysis yet (or a single-round match, which
                    // shows no selector): the whole recording is the one
                    // round on offer.
                    rounds = vec![true];
                }
                let job = ExportJob::new(output.clone());
                let canceller = job.canceller.clone();
                entry.job = Some(job);
                Some(Effect::StartExport {
                    replay,
                    output,
                    settings,
                    rounds,
                    round_marks,
                    has_setup,
                    clip: None,
                    swap_sides,
                    canceller,
                })
            }
            ExportMessage::StartClip {
                replay,
                output,
                settings,
                clip,
                swap_sides,
            } => {
                // The player's clip export rides the same per-replay
                // job machinery as the Export page's — the tab shows its
                // progress (in the replay's detail and on its Export
                // page) and owns its canceller. The round mask doesn't
                // apply (the span is the gate), so the page's round
                // picks are left untouched.
                // The clip's marks were captured from the live session,
                // which can't say whether the first interval is a setup
                // section — the chart's analysis can.
                let has_setup = self.hp_charts.get(&replay).is_some_and(|c| c.has_setup);
                let entry = self.per.entry(replay.clone()).or_default();
                let job = ExportJob::new(output.clone());
                let canceller = job.canceller.clone();
                entry.job = Some(job);
                Some(Effect::StartExport {
                    replay,
                    output,
                    settings,
                    rounds: vec![],
                    // The clip carries its own marks, captured from the
                    // live session when the scissors chip was pressed.
                    round_marks: vec![],
                    has_setup,
                    clip: Some(clip),
                    swap_sides,
                    canceller,
                })
            }
            ExportMessage::Started {
                replay,
                software_fallback,
                tps,
            } => {
                if let Some(job) = self.per.get_mut(&replay).and_then(|e| e.job.as_mut()) {
                    if job.result.is_none() {
                        job.started = Some(std::time::Instant::now());
                        job.tps = tps;
                        job.software_fallback = software_fallback;
                    }
                }
                None
            }
            ExportMessage::Progress {
                replay,
                completed,
                total,
            } => {
                if let Some(job) = self.per.get_mut(&replay).and_then(|e| e.job.as_mut()) {
                    if job.result.is_none() {
                        job.completed = completed;
                        job.total = total;
                        job.rate = job
                            .started
                            .and_then(|t| ExportRate::measure(t.elapsed(), completed, total, job.tps));
                    }
                }
                None
            }
            ExportMessage::Finalizing(replay) => {
                if let Some(job) = self.per.get_mut(&replay).and_then(|e| e.job.as_mut()) {
                    if job.result.is_none() {
                        job.finalizing = true;
                    }
                }
                None
            }
            ExportMessage::Finished { replay, result } => {
                let entry = self.per.entry(replay).or_default();
                let was_cancelled = entry.job.as_ref().is_some_and(|j| j.canceller.is_cancelled());
                if was_cancelled {
                    entry.job = None;
                } else {
                    entry
                        .job
                        .get_or_insert_with(|| ExportJob::new(std::path::PathBuf::new()))
                        .result = Some(result);
                }
                None
            }
            ExportMessage::Cancel(p) => {
                // Flip the canceller. The export thread sees it via
                // either (a) its per-iteration `is_cancelled()` check
                // or (b) `BrokenPipe` on its next ffmpeg pipe write,
                // and returns Err. The canceller's own `is_cancelled`
                // is what the UI reads for "Cancelling…" chrome and
                // for `Finished` to tell user-cancel apart from a real
                // failure.
                if let Some(job) = self.per.get(&p).and_then(|e| e.job.as_ref()) {
                    job.canceller.kill();
                }
                None
            }
            ExportMessage::Dismiss(p) => {
                // Clears the finished/errored job, so the replay's detail
                // drops its status line and the Export page's bar gets
                // its Render button back.
                if let Some(entry) = self.per.get_mut(&p) {
                    entry.job = None;
                }
                None
            }
            ExportMessage::OpenFile(p) => Some(Effect::OpenPath(p)),
            ExportMessage::SetScale(s) => {
                self.export_settings.scale = s.clamp(0, 10);
                Some(Effect::PersistExportScale(self.export_settings.scale))
            }
            ExportMessage::SetEncoding(e) => {
                self.export_settings.encoding = e;
                Some(Effect::PersistExportEncoding(e))
            }
            ExportMessage::SetLayout(l) => {
                self.export_settings.layout = l;
                // What the last match left out no longer describes it.
                self.export_viewer_gaps.clear();
                Some(Effect::PersistExportLayout(l))
            }
            ExportMessage::MatchViewer => {
                use crate::config::{DsLayoutContext, DsLayoutKey, OpponentView};
                // The picture-in-picture's size is measured against the
                // area the screens editor shows it in.
                let one = DsLayoutKey::one(DsLayoutContext::Replays);
                let (area, _) =
                    crate::ui::layout_editor::area_for(one, config.display(one), OpponentView::PictureInPicture);
                let s = &mut self.export_settings;
                // The viewer's settings for the export's own opponent view.
                let view = s.layout.opponent;
                self.export_viewer_gaps = s.layout.match_viewer(config, area, view);
                // The overlays where the viewer has them too.
                s.pads = config.replay_input_pads;
                s.pov_place = config.replay_pov_place;
                Some(Effect::PersistExportFit(s.layout, s.pads, s.pov_place))
            }
            ExportMessage::SetInputs(pick) => {
                let s = &mut self.export_settings;
                s.input_display = pick.is_some();
                // Off keeps the players, for when it comes back on.
                if let Some(players) = pick {
                    s.input_players = players;
                }
                Some(Effect::PersistExportInputs(s.input_display, s.input_players))
            }
            ExportMessage::SetCustomSpeedup(on) => {
                self.export_settings.custom_screen_speedup = on;
                Some(Effect::PersistExportCustomSpeedup(on))
            }
            ExportMessage::SetAdvanced(on) => {
                self.export_settings.advanced = on;
                Some(Effect::PersistExportAdvanced(on))
            }
            ExportMessage::SetNoBattleMusic(on) => {
                self.export_settings.no_battle_music = on;
                Some(Effect::PersistExportNoBattleMusic(on))
            }
            ExportMessage::SetPov(on) => {
                self.export_settings.pov = on;
                Some(Effect::PersistExportPov(on))
            }
            ExportMessage::ResetOverlayPlace(slot) => {
                let s = &mut self.export_settings;
                match slot {
                    0 | 1 => s.pads[slot] = None,
                    _ => s.pov_place = None,
                }
                Some(Effect::PersistExportOverlay(s.pads, s.pov_place))
            }
            ExportMessage::ResetSettings => {
                // Every setting back to its default; Advanced mode stays
                // as picked.
                let advanced = self.export_settings.advanced;
                let mut s = ExportSettings::default();
                s.advanced = advanced;
                s.layout.size = Some(default_size());
                // The screens and overlays as the replay viewer has them
                // for one console: the video shows the other one off.
                use crate::config::{DsLayoutContext, DsLayoutKey, OpponentView};
                let one = DsLayoutKey::one(DsLayoutContext::Replays);
                let (area, _) =
                    crate::ui::layout_editor::area_for(one, config.display(one), OpponentView::PictureInPicture);
                let gaps = s.layout.match_viewer(config, area, OpponentView::Off);
                s.pads = config.replay_input_pads;
                s.pov_place = config.replay_pov_place;
                self.export_settings = s;
                self.export_custom_size = (!VIDEO_SIZES.contains(&default_size())).then(|| {
                    let (w, h) = default_size();
                    (w.to_string(), h.to_string())
                });
                self.export_skip_fields = None;
                // What the viewer's settings couldn't carry over, said as
                // Match the replay viewer says it.
                self.export_viewer_gaps = gaps;
                Some(Effect::PersistExportAll(s))
            }
            ExportMessage::SetOverlayPlace(slot, place) => {
                let s = &mut self.export_settings;
                match slot {
                    0 | 1 => s.pads[slot] = Some(place),
                    _ => s.pov_place = Some(place),
                }
                Some(Effect::PersistExportOverlay(s.pads, s.pov_place))
            }
            ExportMessage::SetAudio(audio) => {
                self.export_settings.audio = audio;
                Some(Effect::PersistExportAudio(audio))
            }
            ExportMessage::SetPerspective(p, swap) => {
                // Per replay, like the round mask: whose side a match is
                // best seen from is that match's question, not a setting.
                self.per.entry(p).or_default().swap_sides = swap;
                None
            }
            ExportMessage::ToggleSection(section) => {
                if !self.export_closed.remove(&section) {
                    self.export_closed.insert(section);
                }
                None
            }
            ExportMessage::SetCustomSize(on) => {
                if !on {
                    self.export_custom_size = None;
                    return None;
                }
                // Start from the size in use, or 1080p.
                let (w, h) = self.export_settings.layout.size.unwrap_or((1920, 1080));
                self.export_custom_size = Some((w.to_string(), h.to_string()));
                self.export_settings.layout.size = Some((w, h));
                Some(Effect::PersistExportLayout(self.export_settings.layout))
            }
            ExportMessage::SetSize(size) => {
                self.export_custom_size = None;
                self.export_settings.layout.size = size;
                Some(Effect::PersistExportLayout(self.export_settings.layout))
            }
            ExportMessage::FitSize => {
                let s = &mut self.export_settings;
                let before = super::canvas::canvas(&s.layout, s.fit_scale());
                let (layout, shift) = super::canvas::fitted(&s.layout, s.fit_scale())?;
                let (w, h) = layout.size?;
                // The overlays stay where they were over their player's
                // screens (kept inside the video where it is drawn),
                // the video's own places from now on.
                let moved = |p: crate::config::PadPlace, (dx, dy): (f32, f32)| crate::config::PadPlace {
                    x: ((p.x * before.width as f32 - dx) / w as f32).clamp(0.0, 1.0),
                    y: ((p.y * before.height as f32 - dy) / h as f32).clamp(0.0, 1.0),
                    scale: p.scale,
                };
                let pads = s.pad_places();
                s.pads = [0, 1].map(|i| pads[i].map(|p| moved(p, shift[i])));
                s.pov_place = s.pov_place().map(|p| moved(p, shift[0]));
                s.layout = layout;
                self.export_custom_size =
                    (!VIDEO_SIZES.contains(&(w, h))).then(|| (w.to_string(), h.to_string()));
                Some(Effect::PersistExportFit(s.layout, s.pads, s.pov_place))
            }
            ExportMessage::SetSkipCustom(on) => {
                self.export_settings.skip_custom.on = on;
                Some(Effect::PersistExportSkipCustom(self.export_settings.skip_custom))
            }
            ExportMessage::SetSkipWaitOk(on) => {
                self.export_settings.skip_custom.wait_ok = on;
                Some(Effect::PersistExportSkipCustom(self.export_settings.skip_custom))
            }
            ExportMessage::SkipTimeInput(field, typed) => {
                // Digits and one decimal point; a comma is taken as one.
                let mut point = false;
                let typed: String = typed
                    .chars()
                    .map(|c| if c == ',' { '.' } else { c })
                    .filter(|&c| c.is_ascii_digit() || (c == '.' && !std::mem::replace(&mut point, true)))
                    .take(6)
                    .collect();
                let fields = self.export_skip_fields.get_or_insert_with(|| skip_fields(self.export_settings.skip_custom));
                if let Some(f) = fields.get_mut(field) {
                    *f = typed.clone();
                }
                // Applied once it is a usable number of seconds.
                let seconds = typed.parse::<f32>().ok().filter(|v| (0.0..=crate::config::SkipCustomScreen::MAX_SECONDS).contains(v))?;
                let skip = &mut self.export_settings.skip_custom;
                match field {
                    SKIP_DELAY => skip.delay = seconds,
                    SKIP_LEAD => skip.lead = seconds,
                    _ => skip.first_delay = seconds,
                }
                Some(Effect::PersistExportSkipCustom(*skip))
            }
            ExportMessage::CustomSizeInput(height, s) => {
                let mut s: String = s.chars().filter(char::is_ascii_digit).take(5).collect();
                // Past the largest side, the field becomes that side. A
                // number under the smallest stays as typed, since it may
                // be on its way to a bigger one (the 8 of 800).
                if s.parse::<u32>().is_ok_and(|v| v > *CUSTOM_SIDE.end()) {
                    s = CUSTOM_SIDE.end().to_string();
                }
                let (w, h) = self.export_custom_size.get_or_insert_with(Default::default);
                if height {
                    *h = s;
                } else {
                    *w = s;
                }
                // Applied once both fields hold a usable number.
                let (Some(w), Some(h)) = (parse_custom_side(w), parse_custom_side(h)) else {
                    return None;
                };
                self.export_settings.layout.size = Some((w, h));
                Some(Effect::PersistExportLayout(self.export_settings.layout))
            }
            ExportMessage::SetRendering(r) => {
                self.export_settings.rendering = r;
                Some(Effect::PersistExportRendering(r))
            }
            ExportMessage::ToggleRound(idx, picked) => {
                if let Some(entry) = self.selected.as_ref().and_then(|p| self.per.get_mut(p)) {
                    if let Some(slot) = entry.rounds.get_mut(idx) {
                        *slot = picked;
                    }
                }
                None
            }
            ExportMessage::OpenPage(p) => {
                self.per.entry(p.clone()).or_default();
                self.export_page = Some(p);
                None
            }
            ExportMessage::Back => {
                self.export_page = None;
                None
            }
        }
    }
}

/// Why an export produced no file. Behind `Arc`s because messages
/// clone.
#[derive(Debug, Clone)]
pub enum ExportError {
    /// The recording couldn't be read, or its games and patches resolved.
    Prepare(std::sync::Arc<anyhow::Error>),
    /// A whole-replay export whose round mask selects nothing.
    NoRoundsSelected,
    /// Netplay started between asking for the file and starting the
    /// render (see [`netplay_blocks_export`]).
    Netplay,
    /// "Skip Custom Screen" ticked before the replay's match analysis
    /// (which finds the Custom Screens) finished.
    NoAnalysis,
    /// The render failed, or was cancelled.
    Render(std::sync::Arc<crate::replay_render::RenderError>),
}

impl ExportError {
    /// The failure as the export panel shows it. The prepare and render
    /// errors come from the library and the encoder, which describe
    /// themselves.
    pub fn describe(&self, lang: &LanguageIdentifier) -> String {
        match self {
            Self::Prepare(e) => format!("{e}"),
            Self::NoRoundsSelected => t!(lang, "replays-export-no-rounds"),
            Self::Netplay => t!(lang, "replays-export-netplay"),
            Self::NoAnalysis => t!(lang, "replays-export-skip-no-analysis"),
            Self::Render(e) => format!("{e}"),
        }
    }
}

/// Whether netplay holds back starting a render (the Export page's
/// Render button and the player's Export clip): from connecting, through
/// the lobby, to the match itself (`match_running`, a PvP session). A
/// render is long, heavy work that would compete with the match for the
/// CPU. A failed attempt isn't netplay any more, so unlike Watch it
/// doesn't block. A render already running when a match starts is left
/// to finish, at the lowered priority its thread runs at.
pub fn netplay_blocks_export(phase: &crate::netplay::Phase, match_running: bool) -> bool {
    use crate::netplay::Phase;
    match_running
        || match phase {
            Phase::Connecting { .. } | Phase::Negotiating { .. } | Phase::Lobby { .. } => true,
            Phase::Idle | Phase::Failed { .. } => false,
        }
}

/// Export status for a single replay. `result` flips to `Some`
/// when the export task finishes; until the user dismisses it,
/// the job stays in its `PerReplay` slot so the detail panel can
/// show the success/failure line.
#[derive(Debug, Clone)]
pub struct ExportJob {
    pub completed: usize,
    pub total: usize,
    pub result: Option<Result<std::path::PathBuf, ExportError>>,
    /// Where the encoder is writing to. Surfaced under the in-flight
    /// caption so the user can see which file the render is going to.
    /// Empty for jobs created in an error state before a path was
    /// known (e.g. ROM lookup failure).
    pub output: std::path::PathBuf,
    /// Push-cancel handle for the export thread. `kill()` flips the
    /// canceller's internal flag (which the export checks every loop
    /// iteration + at each ffmpeg-free boundary) AND terminates the
    /// in-flight ffmpeg subprocesses. Same handle doubles as the UI's
    /// "cancel was clicked" check via `is_cancelled()` — drives panel
    /// chrome (button greys out, caption flips to "Cancelling…") and
    /// lets `Message::ExportFinished` distinguish a user-cancelled
    /// run from a real failure.
    pub canceller: crate::replay_render::Canceller,
    /// When the render's frames started ([`ExportMessage::Started`]):
    /// its speed is measured from there, leaving out the startup.
    pub started: Option<std::time::Instant>,
    /// The console's frame clock, ticks per second.
    pub tps: f64,
    /// How fast it's going and how long is left, once that can be told.
    pub rate: Option<ExportRate>,
    /// Every frame is in and the encoders are finishing.
    pub finalizing: bool,
    /// OpenGL was picked but couldn't start, so the video is drawn in
    /// Software: the finished render's status says so.
    pub software_fallback: bool,
}

impl ExportJob {
    pub fn new(output: std::path::PathBuf) -> Self {
        Self {
            completed: 0,
            total: 0,
            result: None,
            output,
            canceller: crate::replay_render::Canceller::new(),
            started: None,
            tps: 60.0,
            rate: None,
            finalizing: false,
            software_fallback: false,
        }
    }

    /// The bar's fill, 0 to 1.
    pub fn fraction(&self) -> f32 {
        if self.finalizing {
            1.0
        } else if self.total > 0 {
            (self.completed as f32 / self.total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// See [`progress_caption`].
    pub fn caption(&self, lang: &LanguageIdentifier) -> String {
        progress_caption(lang, self.canceller.is_cancelled(), self.finalizing)
    }

    /// See [`progress_text`].
    pub fn progress_text(&self, lang: &LanguageIdentifier) -> String {
        progress_text(lang, self.fraction(), self.finalizing, self.rate)
    }
}

/// What a running export says about itself: "Rendering…", or
/// "Finalizing…" once every frame is in, or "Cancelling…". The Export
/// page, the replay's detail and the clip strip all say it.
pub fn progress_caption(lang: &LanguageIdentifier, cancelling: bool, finalizing: bool) -> String {
    if cancelling {
        t!(lang, "replays-export-cancelling")
    } else if finalizing {
        t!(lang, "replays-export-finalizing")
    } else {
        t!(lang, "replays-export-progress")
    }
}

/// A running export's percentage (`fraction` of 1), then its speed and
/// time left once they can be told: "45% · 2.3× real time · 1:05 left".
/// Empty while finalizing, which has no measure of its own.
pub fn progress_text(lang: &LanguageIdentifier, fraction: f32, finalizing: bool, rate: Option<ExportRate>) -> String {
    if finalizing {
        return String::new();
    }
    let pct = format!("{}%", (fraction * 100.0).round() as u32);
    match rate {
        Some(rate) => format!("{pct} · {}", rate.text(lang)),
        None => pct,
    }
}

/// How fast a running export goes against the replay's own time, and
/// how long it has left at that pace.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExportRate {
    /// Seconds of the replay rendered per second (2.3 = 2.3× real time).
    pub speed: f64,
    /// Seconds left.
    pub left: f64,
}

impl ExportRate {
    /// The rate after `elapsed` of rendering `done` of `total` ticks at
    /// `tps` ticks per second. `None` in the first second (too little to
    /// go on: the first frames include the display renderer warming up)
    /// and before any tick.
    pub fn measure(elapsed: std::time::Duration, done: usize, total: usize, tps: f64) -> Option<Self> {
        let secs = elapsed.as_secs_f64();
        if secs < 1.0 || done == 0 || tps <= 0.0 {
            return None;
        }
        let per_sec = done as f64 / secs;
        Some(Self {
            speed: per_sec / tps,
            left: total.saturating_sub(done) as f64 / per_sec,
        })
    }

    /// "2.3× real time · 1:05 left".
    pub fn text(&self, lang: &LanguageIdentifier) -> String {
        format!(
            "{} · {}",
            t!(lang, "replays-export-rate", speed = format!("{:.1}", self.speed)),
            t!(lang, "replays-export-time-left", time = format_secs(self.left)),
        )
    }
}

/// Seconds as "m:ss", or "h:mm:ss" past the hour, rounded up so the
/// last second reads 0:01 rather than 0:00.
fn format_secs(secs: f64) -> String {
    let s = secs.max(0.0).ceil() as u64;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// A clip's span as its suggested file name carries it, `start` to
/// `end` in playhead ticks, read the way the clip strip's stamps read
/// them: "1m02-1m40" (and "1h02m03" past the hour), with nothing a
/// file name can't hold.
pub fn clip_span_label(start: u32, end: u32) -> String {
    let at = |tick: u32| {
        let s = tick / 60;
        let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
        if h > 0 {
            format!("{h}h{m:02}m{s:02}")
        } else {
            format!("{m}m{s:02}")
        }
    };
    format!("{}-{}", at(start), at(end))
}

/// The export settings a clip takes from the Export page, as the
/// clip strip sums them up in one line: the video's size, whether both
/// consoles are in it, the input display, and the file type.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExportSummary {
    pub size: (u32, u32),
    pub both_consoles: bool,
    pub inputs: bool,
    pub raw: bool,
}

impl ExportSummary {
    /// "1920×1080 · Both consoles · Inputs · MP4".
    pub fn text(&self, lang: &LanguageIdentifier) -> String {
        let (w, h) = self.size;
        let mut parts = vec![
            format!("{w}×{h}"),
            if self.both_consoles {
                t!(lang, "replays-export-summary-both-consoles")
            } else {
                t!(lang, "replays-export-summary-one-console")
            },
        ];
        if self.inputs {
            parts.push(t!(lang, "replays-export-summary-inputs"));
        }
        parts.push(crate::replay_render::container(self.raw).extension().to_uppercase());
        parts.join(" · ")
    }
}

/// Every piece of UI state that's specific to one replay path,
/// bundled into one record so the parent state holds a single
/// `HashMap<PathBuf, PerReplay>` instead of three sibling
/// collections. The view function reads one entry; messages
/// mutate one entry. iced has no widget-local state for user
/// data, so this is the per-replay "instance" — owned by the
/// parent, looked up by path.
#[derive(Debug, Default, Clone)]
pub struct PerReplay {
    /// Active or finished export job for this replay.
    pub job: Option<ExportJob>,
    /// Per-round include mask. Empty until this replay's telemetry
    /// analysis finishes and [`ReplaysState::adopt_stats`] sizes it —
    /// nothing else knows how many rounds the recording has.
    pub rounds: Vec<bool>,
    /// The Export page's Perspective pick: render the whole replay from the
    /// side of the recorder's opponent. Off (the recorder's side) until
    /// picked; a clip follows the viewer's swap instead.
    pub swap_sides: bool,
}

/// User-tunable settings the export form passes to
/// [`crate::replay_render::spawn`]. Defaults match the
/// legacy replay-dump window.
#[derive(Clone, Copy, Debug)]
pub struct ExportSettings {
    /// 0 = raw output (RGB24 + PCM, no upscale). 1..=10 = lossy
    /// `scale`× nearest-neighbor upscale. The form surfaces this as a
    /// single 0..=10 picker with "raw" as the first stop, or, with a
    /// set video size, as the Format picker. Kept in the config
    /// ([`crate::config::Config::replay_export_scale`]).
    pub scale: u8,
    /// The MP4's quality, encode speed and colour; a raw render ignores
    /// them ([`crate::config::Config::replay_export_encoding`]).
    pub encoding: crate::replay_render::Encoding,
    /// The video's size, how the screens are arranged in it and whether
    /// the other player's are there too, kept in the config
    /// ([`crate::config::Config::replay_export_layout`]).
    pub layout: crate::config::ReplayExportLayout,
    /// Draw the input display into the video
    /// ([`crate::config::Config::replay_export_inputs`]).
    pub input_display: bool,
    /// Whose pads it shows, by player number
    /// ([`crate::config::Config::replay_export_input_players`]).
    pub input_players: [bool; 2],
    /// Play open custom screens at 2x
    /// ([`crate::config::Config::replay_export_custom_speedup`]).
    pub custom_screen_speedup: bool,
    /// Leave the battle music out
    /// ([`crate::config::Config::replay_export_no_battle_music`]).
    pub no_battle_music: bool,
    /// Every setting shown ([`crate::config::Config::replay_export_advanced`]).
    pub advanced: bool,
    /// Draw the POV indicator
    /// ([`crate::config::Config::replay_export_pov`]).
    pub pov: bool,
    /// "Skip Custom Screen" and its two times.
    pub skip_custom: crate::config::SkipCustomScreen,
    /// The video's own pad and POV indicator places
    /// ([`crate::config::Config::replay_export_pads`]); `None` follows
    /// the viewer's.
    pub pads: [Option<crate::config::PadPlace>; 2],
    pub pov_place: Option<crate::config::PadPlace>,
    /// The sound of a video showing both consoles
    /// ([`crate::config::Config::replay_export_audio`]).
    pub audio: crate::replay_render::ExportAudio,
    /// The 3D renderer the picture is drawn with, kept in the config
    /// ([`crate::config::Config::replay_export_rendering`]).
    pub rendering: crate::config::DsRendering,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            scale: crate::config::default_replay_export_scale(),
            encoding: Default::default(),
            layout: Default::default(),
            input_display: false,
            input_players: [true; 2],
            custom_screen_speedup: false,
            no_battle_music: false,
            advanced: false,
            pov: false,
            skip_custom: Default::default(),
            pads: [None; 2],
            pov_place: None,
            audio: Default::default(),
            rendering: Default::default(),
        }
    }
}

impl ExportSettings {
    /// The scale a video that fits its screens is drawn at: the output
    /// resolution, but raw output keeps an OpenGL renderer's internal
    /// one, as it was drawn, as before there was a layout.
    pub fn fit_scale(&self) -> u8 {
        match self.scale {
            0 if self.rendering.renderer != crate::config::DsRenderer3d::Software => self.rendering.scale.clamp(1, 16),
            s => s,
        }
    }

    /// An OpenGL renderer is picked, and the video draws its screens at
    /// other than a whole multiple of its internal resolution (or
    /// smaller): their pixels come out uneven. Only a warning; the
    /// render still goes ahead.
    pub fn uneven_pixels(&self) -> bool {
        self.rendering.renderer != crate::config::DsRenderer3d::Software
            && super::canvas::uneven_pixels(&self.layout, self.fit_scale(), self.rendering.scale)
    }

    /// What the scale picker shows. With a set video size the scale
    /// sizes nothing (the screens are laid out in the size picked), so
    /// the picker only offers raw or MP4 then.
    pub fn scale_pick(&self) -> widgets::ExportScale {
        widgets::ExportScale {
            scale: self.scale,
            format_only: self.layout.size.is_some(),
        }
    }

    /// The video's size as laid out: the canvas the render draws (see
    /// `spawn_replay_render`), before "Sharp colors" doubles it.
    pub fn laid_out_size(&self) -> (u32, u32) {
        let canvas = super::canvas::canvas(&self.layout, self.fit_scale());
        (canvas.width, canvas.height)
    }

    /// The video's size once "Sharp colors" has doubled it, when it does.
    pub fn doubled_size(&self) -> Option<(u32, u32)> {
        let (w, h) = self.laid_out_size();
        (self.scale != 0 && self.encoding.doubles(w, h)).then_some((w * 2, h * 2))
    }

    /// What a video rendered with these settings comes out as, for the
    /// clip strip's one-line summary.
    pub fn summary(&self) -> ExportSummary {
        ExportSummary {
            size: self.doubled_size().unwrap_or_else(|| self.laid_out_size()),
            both_consoles: self.layout.opponent != crate::config::OpponentView::Off,
            inputs: self.input_display && self.input_players.iter().any(|&p| p),
            raw: self.scale == 0,
        }
    }
}

impl ReplaysState {
    /// The tab's starting state, with the export's remembered settings.
    pub fn with_export_settings(config: &crate::config::Config) -> Self {
        let mut state = Self::default();
        let s = &mut state.export_settings;
        s.scale = config.replay_export_scale.min(10);
        s.encoding = config.replay_export_encoding;
        s.rendering = config.replay_export_rendering;
        s.layout = config.replay_export_layout;
        s.input_display = config.replay_export_inputs;
        s.input_players = config.replay_export_input_players;
        s.custom_screen_speedup = config.replay_export_custom_speedup;
        s.no_battle_music = config.replay_export_no_battle_music;
        s.advanced = config.replay_export_advanced;
        s.pov = config.replay_export_pov;
        s.skip_custom = config.replay_export_skip_custom;
        s.pads = config.replay_export_pads;
        s.pov_place = config.replay_export_pov_place;
        s.audio = config.replay_export_audio;
        // No size picked yet (or "Fit the screens" from before it was a
        // button): the display's own resolution.
        if s.layout.size.is_none() {
            s.layout.size = Some(default_size());
        }
        // A remembered size that isn't one of the presets is a custom one.
        if let Some((w, h)) = s.layout.size.filter(|s| !VIDEO_SIZES.contains(s)) {
            state.export_custom_size = Some((w.to_string(), h.to_string()));
        }
        state
    }
}

impl ReplaysState {
    /// Drop per-replay entries that hold no in-flight render — i.e.
    /// just stale round picks / Done-state UI. Called on navigation so
    /// a finished render's status goes once the user moves on, while
    /// in-progress renders keep their state pinned. The
    /// currently-selected replay is also exempt so navigating to a
    /// fresh replay doesn't immediately blow away the entry we just
    /// created for it (rounds defaults, etc.).
    pub(super) fn sweep_idle_entries(&mut self) {
        let keep = self.selected.clone();
        self.per
            .retain(|p, e| Some(p) == keep.as_ref() || e.job.as_ref().is_some_and(|j| j.result.is_none()));
    }

    /// Job lookup for the sidebar's per-row render badge.
    pub fn job(&self, path: &std::path::Path) -> Option<&ExportJob> {
        self.per.get(path).and_then(|e| e.job.as_ref())
    }

    /// Whether `path`'s whole-replay render is from the recorder's
    /// opponent's side (the Export page's Perspective pick).
    pub fn swap_sides_for(&self, path: &std::path::Path) -> bool {
        self.per.get(path).is_some_and(|e| e.swap_sides)
    }

    /// Round mask for the currently-selected replay, or `&[]` if
    /// nothing's loaded yet. Always returns the live slice — the
    /// caller can pass it straight to the export form view.
    pub fn rounds_for(&self, path: &std::path::Path) -> &[bool] {
        self.per.get(path).map(|e| e.rounds.as_slice()).unwrap_or(&[])
    }
}

/// The export's 3D renderer: which one, and while an OpenGL one is
/// picked, its internal resolution and its one option. The output
/// resolution is the scale picker's; the two are independent.
/// `warning`: the uneven-pixels warning, shown right under the
/// internal resolution that sets it off.
pub(super) fn rendering_rows<'a>(
    lang: &'a LanguageIdentifier,
    r: crate::config::DsRendering,
    warning: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    use crate::config::DsRenderer3d as R;
    let set = move |r: crate::config::DsRendering| Message::Export(ExportMessage::SetRendering(r));
    let renderers = vec![
        widgets::Choice::new(R::Software, t!(lang, "settings-ds-renderer-software")),
        widgets::Choice::new(R::OpenGl, t!(lang, "settings-ds-renderer-opengl")),
        widgets::Choice::new(R::OpenGlCompute, t!(lang, "settings-ds-renderer-opengl-compute")),
    ];
    let selected = renderers.iter().find(|c| c.value == r.renderer).cloned();
    let renderer_pick = widgets::picker(renderers, selected, move |c: widgets::Choice<R>| {
        let mut r = r;
        r.renderer = c.value;
        set(r)
    })
    .text_size(TEXT_CAPTION)
    .width(Fill);
    let mut col = column![form_row(t!(lang, "settings-ds-renderer"), renderer_pick)].spacing(8);
    if r.renderer != R::Software {
        let scales: Vec<widgets::Choice<u8>> = (1..=16u8)
            .map(|s| widgets::Choice::new(s, format!("{s}× ({}×{})", 256 * s as u32, 192 * s as u32)))
            .collect();
        let selected = scales.iter().find(|c| c.value == r.scale.clamp(1, 16)).cloned();
        let scale_pick = widgets::picker(scales, selected, move |c: widgets::Choice<u8>| {
            let mut r = r;
            r.scale = c.value;
            set(r)
        })
        .text_size(TEXT_CAPTION)
        .width(Fill);
        let (key, on) = if r.renderer == R::OpenGl {
            (t!(lang, "settings-ds-better-polygons"), r.better_polygons)
        } else {
            (t!(lang, "settings-ds-hires-coordinates"), r.hires_coordinates)
        };
        let option = iced::widget::checkbox(on)
            .label(key)
            .text_size(TEXT_CAPTION)
            .style(widgets::chunky_checkbox)
            .on_toggle(move |v| {
                let mut r = r;
                if r.renderer == R::OpenGl {
                    r.better_polygons = v;
                } else {
                    r.hires_coordinates = v;
                }
                set(r)
            });
        col = col
            .push(form_row(t!(lang, "settings-ds-internal-resolution"), scale_pick))
            .push(warning)
            .push(option);
    }
    col.into()
}

/// The MP4 encoder's choices: quality, encode speed, and colour (which a
/// lossless render, kept as RGB, has no use for). `size` is the video's
/// as laid out.
pub(super) fn encoding_rows<'a>(
    lang: &'a LanguageIdentifier,
    e: crate::replay_render::Encoding,
    size: (u32, u32),
) -> Element<'a, Message> {
    use crate::replay_render::{ColorMode as C, Quality as Q, Speed as S};
    /// A caption-size picker over `options` that sends the encoding with
    /// the pick applied.
    fn pick<'a, T: Copy + PartialEq + std::fmt::Debug + 'static>(
        e: crate::replay_render::Encoding,
        current: T,
        options: Vec<(T, String)>,
        set: fn(&mut crate::replay_render::Encoding, T),
    ) -> Element<'a, Message> {
        let options: Vec<widgets::Choice<T>> = options
            .into_iter()
            .map(|(v, label)| widgets::Choice::new(v, label))
            .collect();
        let selected = options.iter().find(|c| c.value == current).cloned();
        widgets::picker(options, selected, move |c: widgets::Choice<T>| {
            let mut e = e;
            set(&mut e, c.value);
            Message::Export(ExportMessage::SetEncoding(e))
        })
        .text_size(TEXT_CAPTION)
        .width(Fill)
        .into()
    }
    let quality = pick(
        e,
        e.quality,
        vec![
            (Q::Small, t!(lang, "replays-export-quality-small")),
            (Q::Standard, t!(lang, "replays-export-quality-standard")),
            (Q::High, t!(lang, "replays-export-quality-high")),
            (Q::Lossless, t!(lang, "replays-export-quality-lossless")),
        ],
        |e, v| e.quality = v,
    );
    let speed = pick(
        e,
        e.speed,
        vec![
            (S::Faster, t!(lang, "replays-export-speed-faster")),
            (S::Balanced, t!(lang, "replays-export-speed-balanced")),
            (S::SmallerFile, t!(lang, "replays-export-speed-smaller")),
        ],
        |e, v| e.speed = v,
    );
    let mut col = column![
        form_row(t!(lang, "replays-export-quality"), quality),
        form_row(t!(lang, "replays-export-speed"), speed),
    ]
    .spacing(8);
    if e.quality != Q::Lossless {
        let color = pick(
            e,
            e.color,
            vec![
                (C::ShareSafe, t!(lang, "replays-export-color-share")),
                (C::Editing, t!(lang, "replays-export-color-editing")),
                (C::FullDetail, t!(lang, "replays-export-color-full")),
            ],
            |e, v| e.color = v,
        );
        // What the two mean, under the pick: the names alone don't say.
        let hint = match e.color {
            C::ShareSafe => t!(lang, "replays-export-color-share-hint"),
            C::Editing => t!(lang, "replays-export-color-editing-hint"),
            C::FullDetail => t!(lang, "replays-export-color-full-hint"),
        };
        col = col
            .push(form_row(t!(lang, "replays-export-color"), color))
            .push(text(hint).size(TEXT_CAPTION).style(widgets::muted_text_style));
        // Full color detail has what the tick is for already.
        if e.color != C::FullDetail {
            let sharp = if e.sharp_colors && !e.doubles(size.0, size.1) {
                t!(lang, "replays-export-sharp-colors-too-large")
            } else {
                t!(
                    lang,
                    "replays-export-sharp-colors-hint",
                    size = format!("{}×{}", size.0 * 2, size.1 * 2)
                )
            };
            col = col
                .push(
                    iced::widget::checkbox(e.sharp_colors)
                        .label(t!(lang, "replays-export-sharp-colors"))
                        .on_toggle(move |on| {
                            Message::Export(ExportMessage::SetEncoding(crate::replay_render::Encoding {
                                sharp_colors: on,
                                ..e
                            }))
                        })
                        .text_size(TEXT_CAPTION)
                        .style(widgets::chunky_checkbox),
                )
                .push(text(sharp).size(TEXT_CAPTION).style(widgets::muted_text_style));
        }
    }
    col.into()
}

/// The fixed video sizes on offer besides "Fit the screens" and a
/// custom one: the usual landscape ones, then a vertical one for
/// phone-shaped clips and a square one.
const VIDEO_SIZES: [(u32, u32); 6] = [
    (1280, 720),
    (1920, 1080),
    (2560, 1440),
    (3840, 2160),
    (1080, 1920),
    (1080, 1080),
];

/// The theme's warning color, for a choice that still renders but
/// comes out worse than it could.
pub(super) fn warning_text_style(theme: &iced::Theme) -> iced::widget::text::Style {
    iced::widget::text::Style {
        color: Some(theme.palette().warning),
    }
}

/// A muted caption-size form label.
pub(super) fn form_label<'a>(s: String) -> iced::widget::Text<'a> {
    text(s).size(TEXT_CAPTION).style(widgets::muted_text_style)
}

/// One form row: the label, then the control under it across the whole
/// settings column, as the screen layout editor sets its pickers out.
/// Side by side, the narrow column left a picker too little room for
/// its longer choices (a player's number, nickname and "(recorder)", or
/// most choices in Russian), which then ran under its chevron.
pub(super) fn form_row<'a>(label: String, control: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    column![form_label(label), control.into()].spacing(3).into()
}

/// A caption-size picker over `options` that sends the layout with the
/// pick applied.
fn layout_picker<'a, T: Copy + PartialEq + std::fmt::Debug + 'static>(
    l: crate::config::ReplayExportLayout,
    current: T,
    options: Vec<(T, String)>,
    set: fn(&mut crate::config::ReplayExportLayout, T),
) -> Element<'a, Message> {
    let options: Vec<widgets::Choice<T>> = options
        .into_iter()
        .map(|(v, label)| widgets::Choice::new(v, label))
        .collect();
    let selected = options.iter().find(|c| c.value == current).cloned();
    widgets::picker(options, selected, move |c: widgets::Choice<T>| {
        let mut l = l;
        set(&mut l, c.value);
        Message::Export(ExportMessage::SetLayout(l))
    })
    .text_size(TEXT_CAPTION)
    .width(Fill)
    .into()
}

/// A form checkbox that sends the layout with the flag applied.
fn layout_check<'a>(
    l: crate::config::ReplayExportLayout,
    label: String,
    on: bool,
    set: fn(&mut crate::config::ReplayExportLayout, bool),
) -> Element<'a, Message> {
    iced::widget::checkbox(on)
        .label(label)
        .text_size(TEXT_CAPTION)
        .style(widgets::chunky_checkbox)
        .on_toggle(move |v| {
            let mut l = l;
            set(&mut l, v);
            Message::Export(ExportMessage::SetLayout(l))
        })
        .into()
}

/// A player as the input display pickers name them: number, nickname
/// when the replay has one, and whether they recorded it.
pub(crate) fn player_label(lang: &LanguageIdentifier, player: usize, nickname: Option<&str>, recorder: bool) -> String {
    let mut label = t!(lang, "playback-input-display-player", number = (player + 1) as i64);
    if let Some(name) = nickname.filter(|n| !n.is_empty()) {
        label = format!("{label} · {name}");
    }
    if recorder {
        label = format!("{label} ({})", t!(lang, "playback-input-display-recorder"));
    }
    label
}

/// The input display in the video: off, or whose pads it shows, by
/// player number (both, or either one).
pub(super) fn input_players_row<'a>(
    lang: &'a LanguageIdentifier,
    on: bool,
    players: [bool; 2],
    [first, second]: [String; 2],
) -> Element<'a, Message> {
    let options: Vec<widgets::Choice<Option<[bool; 2]>>> = [
        (None, t!(lang, "replays-export-input-display-off")),
        (Some([true, true]), t!(lang, "replays-export-input-players-both")),
        (Some([true, false]), first),
        (Some([false, true]), second),
    ]
    .into_iter()
    .map(|(v, label)| widgets::Choice::new(v, label))
    .collect();
    let current = on.then_some(players);
    let selected = options.iter().find(|c| c.value == current).cloned();
    let pick = widgets::picker(options, selected, |c: widgets::Choice<Option<[bool; 2]>>| {
        Message::Export(ExportMessage::SetInputs(c.value))
    })
    .text_size(TEXT_CAPTION)
    .width(Fill);
    form_row(t!(lang, "replays-export-input-display"), pick)
}

/// Whose side the whole-replay video is from, by the players' names:
/// the recorder's (`swap` off) or their opponent's.
pub(super) fn perspective_row<'a>(
    lang: &'a LanguageIdentifier,
    replay_path: &std::path::Path,
    swap: bool,
    // The replay's players by player number, and which one recorded it.
    player_labels: &[String; 2],
    recorder: usize,
) -> Element<'a, Message> {
    let options: Vec<widgets::Choice<bool>> = [0usize, 1]
        .into_iter()
        .map(|player| widgets::Choice::new(player != recorder, player_labels[player].clone()))
        .collect();
    let selected = options.iter().find(|c| c.value == swap).cloned();
    let path = replay_path.to_path_buf();
    let pick = widgets::picker(options, selected, move |c: widgets::Choice<bool>| {
        Message::Export(ExportMessage::SetPerspective(path.clone(), c.value))
    })
    .text_size(TEXT_CAPTION)
    .width(Fill);
    form_row(t!(lang, "replays-export-perspective"), pick)
}

/// The sound of a video showing both consoles. A one-console video has
/// that console's alone, so the row only shows with two.
pub(super) fn audio_row<'a>(
    lang: &'a LanguageIdentifier,
    audio: crate::replay_render::ExportAudio,
) -> Element<'a, Message> {
    use crate::replay_render::ExportAudio as A;
    let options: Vec<widgets::Choice<A>> = [
        (A::ShownPlayer, t!(lang, "replays-export-audio-shown")),
        (A::BothMixed, t!(lang, "replays-export-audio-mixed")),
        (A::SeparateTracks, t!(lang, "replays-export-audio-separate")),
    ]
    .into_iter()
    .map(|(v, label)| widgets::Choice::new(v, label))
    .collect();
    let selected = options.iter().find(|c| c.value == audio).cloned();
    let pick = widgets::picker(options, selected, |c: widgets::Choice<A>| {
        Message::Export(ExportMessage::SetAudio(c.value))
    })
    .text_size(TEXT_CAPTION)
    .width(Fill);
    form_row(t!(lang, "replays-export-audio"), pick)
}

/// The "Skip Custom Screen" times as their fields show them.
/// The video size picked until one is.
fn default_size() -> (u32, u32) {
    size_for_display(crate::platform::primary_monitor_size())
}

/// The display's own size, made even, or 1920 x 1080 on one too large
/// for "Sharp colors" to double.
fn size_for_display(display: Option<(u32, u32)>) -> (u32, u32) {
    let even = |v: u32| v.saturating_add(v & 1).clamp(*CUSTOM_SIDE.start(), *CUSTOM_SIDE.end());
    display
        .map(|(w, h)| (even(w), even(h)))
        .filter(|&(w, h)| crate::replay_render::Encoding::default().doubles(w, h))
        .unwrap_or((1920, 1080))
}

/// The "Skip Custom Screen" time fields, by index.
pub const SKIP_DELAY: usize = 0;
pub const SKIP_LEAD: usize = 1;
pub const SKIP_FIRST_DELAY: usize = 2;

pub(super) fn skip_fields(skip: crate::config::SkipCustomScreen) -> [String; 3] {
    [skip.delay, skip.lead, skip.first_delay].map(|v| format!("{}", (v * 100.0).round() / 100.0))
}

/// "Skip Custom Screen", and under it while it is ticked its two times.
pub(super) fn skip_custom_rows<'a>(
    lang: &'a LanguageIdentifier,
    skip: crate::config::SkipCustomScreen,
    typed: Option<&'a [String; 3]>,
) -> Element<'a, Message> {
    let mut col = column![iced::widget::checkbox(skip.on)
        .label(t!(lang, "replays-export-skip-custom"))
        .text_size(TEXT_CAPTION)
        .style(widgets::chunky_checkbox)
        .on_toggle(|b| Message::Export(ExportMessage::SetSkipCustom(b)))]
    .spacing(6);
    if !skip.on {
        return col.into();
    }
    let shown = typed.cloned().unwrap_or_else(|| skip_fields(skip));
    for (field, label) in [
        (SKIP_FIRST_DELAY, t!(lang, "replays-export-skip-first-delay")),
        (SKIP_DELAY, t!(lang, "replays-export-skip-delay")),
        (SKIP_LEAD, t!(lang, "replays-export-skip-lead")),
    ] {
        let value = shown[field].clone();
        let bad = value.parse::<f32>().ok().filter(|v| (0.0..=crate::config::SkipCustomScreen::MAX_SECONDS).contains(v)).is_none();
        let field = text_input("", &value)
            .size(TEXT_CAPTION)
            .width(Length::Fixed(64.0))
            .on_input(move |s| Message::Export(ExportMessage::SkipTimeInput(field, s)));
        col = col.push(form_row(
            label,
            row![field, form_label(t!(lang, "replays-export-seconds"))]
                .spacing(6)
                .align_y(Alignment::Center),
        ));
        if bad {
            col = col.push(
                text(t!(
                    lang,
                    "replays-export-skip-range",
                    max = (crate::config::SkipCustomScreen::MAX_SECONDS as u32).to_string()
                ))
                .size(TEXT_CAPTION)
                .style(widgets::danger_text_style),
            );
        }
    }
    col = col.push(
        iced::widget::checkbox(skip.wait_ok)
            .label(t!(lang, "replays-export-skip-wait-ok"))
            .text_size(TEXT_CAPTION)
            .style(widgets::chunky_checkbox)
            .on_toggle(|b| Message::Export(ExportMessage::SetSkipWaitOk(b))),
    );
    let hint = if skip.wait_ok {
        t!(lang, "replays-export-skip-hint-ok")
    } else {
        t!(lang, "replays-export-skip-hint")
    };
    col.push(text(hint).size(TEXT_CAPTION).style(widgets::muted_text_style)).into()
}

/// The sides a custom video size may have: x264's own ceiling for a
/// frame side at its highest level (8192), which is also as far as
/// players go.
const CUSTOM_SIDE: std::ops::RangeInclusive<u32> = 64..=8192;

/// One custom size field's value, when it is a usable side.
fn parse_custom_side(s: &str) -> Option<u32> {
    s.parse::<u32>().ok().filter(|v| CUSTOM_SIDE.contains(v))
}

/// The video's size: fit, a preset, or custom with its two fields
/// under the picker, then the size "Sharp colors" makes of it.
pub(super) fn size_rows<'a>(
    lang: &'a LanguageIdentifier,
    l: crate::config::ReplayExportLayout,
    custom_size: Option<&'a (String, String)>,
    doubled: Option<(u32, u32)>,
) -> Element<'a, Message> {
    /// An output resolution choice: a preset, or custom.
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Size {
        Fixed(u32, u32),
        Custom,
    }
    let mut sizes = Vec::new();
    sizes.extend(
        VIDEO_SIZES
            .iter()
            .map(|&(w, h)| widgets::Choice::new(Size::Fixed(w, h), format!("{w}×{h}"))),
    );
    sizes.push(widgets::Choice::new(
        Size::Custom,
        t!(lang, "replays-export-size-custom"),
    ));
    let current = match (custom_size, l.size) {
        (None, Some((w, h))) if VIDEO_SIZES.contains(&(w, h)) => Size::Fixed(w, h),
        _ => Size::Custom,
    };
    let selected = sizes.iter().find(|c| c.value == current).cloned();
    let size_pick = widgets::picker(sizes, selected, move |c: widgets::Choice<Size>| match c.value {
        Size::Custom => Message::Export(ExportMessage::SetCustomSize(true)),
        Size::Fixed(w, h) => Message::Export(ExportMessage::SetSize(Some((w, h)))),
    })
    .text_size(TEXT_CAPTION)
    .width(Fill);
    // Worked out once on a press: following the screens as they are
    // dragged would resize the preview under the drag.
    let fit = widgets::labeled_icon_button(
        Icon::Shrink,
        t!(lang, "replays-export-size-fit"),
        Message::Export(ExportMessage::FitSize),
        STANDARD_PADDING,
        widgets::neutral,
    );
    let mut col = column![form_row(t!(lang, "replays-export-size"), size_pick)].spacing(6);
    // The file isn't the size picked: said here, as "Sharp colors" itself
    // is only shown in Advanced mode.
    if let Some((w, h)) = doubled {
        col = col.push(
            text(t!(lang, "replays-export-size-doubled", size = format!("{w}×{h}")))
                .size(TEXT_CAPTION)
                .style(widgets::muted_text_style),
        );
    }
    col = col.push(fit);
    if let Some((w, h)) = custom_size {
        let field = |value: &'a str, height: bool| {
            text_input("", value)
                .size(TEXT_CAPTION)
                .width(Fill)
                .on_input(move |s| Message::Export(ExportMessage::CustomSizeInput(height, s)))
        };
        col = col.push(
            row![field(w, false), form_label("×".into()), field(h, true)]
                .spacing(8)
                .align_y(Alignment::Center),
        );
        // A side under the smallest isn't applied: the render keeps the last
        // usable size, so say so instead of leaving the old one silently
        // in force.
        if parse_custom_side(w).is_none() || parse_custom_side(h).is_none() {
            col = col.push(
                text(t!(
                    lang,
                    "replays-export-size-range",
                    min = CUSTOM_SIDE.start().to_string(),
                    max = CUSTOM_SIDE.end().to_string()
                ))
                .size(TEXT_CAPTION)
                .style(widgets::danger_text_style),
            );
        }
    }
    col.into()
}

/// The screens' few settings shown without "Advanced mode": the
/// replay viewer's look in one press, the layout and the other console.
pub(super) fn simple_screen_rows<'a>(
    lang: &'a LanguageIdentifier,
    l: crate::config::ReplayExportLayout,
) -> Element<'a, Message> {
    use crate::config::OpponentView as V;
    use crate::platform::video::ds_layout::LayoutType;
    let mut layouts = vec![
        (LayoutType::Natural, t!(lang, "settings-ds-layout-natural")),
        (LayoutType::Vertical, t!(lang, "settings-ds-layout-vertical")),
        (LayoutType::Horizontal, t!(lang, "settings-ds-layout-horizontal")),
    ];
    // One set in Advanced mode stays pickable.
    if !layouts.iter().any(|(t, _)| *t == l.display.layout) {
        let name = match l.display.layout {
            LayoutType::Hybrid => t!(lang, "settings-ds-layout-hybrid"),
            _ => t!(lang, "settings-ds-layout-custom"),
        };
        layouts.push((l.display.layout, name));
    }
    column![
        widgets::labeled_icon_button(
            Icon::Import,
            t!(lang, "replays-export-match-viewer"),
            Message::Export(ExportMessage::MatchViewer),
            [4.0, 10.0],
            widgets::neutral,
        ),
        form_row(
            t!(lang, "settings-ds-layout"),
            layout_picker(l, l.display.layout, layouts, |l, v| l.display.layout = v),
        ),
        form_row(
            t!(lang, "playback-opponent-view"),
            layout_picker(
                l,
                l.opponent,
                V::ORDER
                    .into_iter()
                    .map(|v| (v, crate::session::view::opponent_view_label(lang, v)))
                    .collect(),
                |l, v| l.opponent = v,
            ),
        ),
    ]
    .spacing(8)
    .into()
}

/// The export's screen arrangement: "Match the replay viewer", then the
/// Settings → Graphics set (the export's own copy) with whose screens
/// are in the video among them.
pub(super) fn screen_rows<'a>(
    lang: &'a LanguageIdentifier,
    l: crate::config::ReplayExportLayout,
    viewer_gaps: &'a [crate::config::ViewerGap],
) -> Element<'a, Message> {
    use crate::config::OpponentView as V;
    use crate::platform::video::ds_layout::{Aspect, LayoutType, Rotation, Sizing};
    let mut col = column![widgets::labeled_icon_button(
        Icon::Import,
        t!(lang, "replays-export-match-viewer"),
        Message::Export(ExportMessage::MatchViewer),
        [4.0, 10.0],
        widgets::neutral,
    )]
    .spacing(8);
    // What the last "Match the replay viewer" couldn't carry over.
    for gap in viewer_gaps {
        let note = match gap {
            crate::config::ViewerGap::FourScreens => t!(lang, "replays-export-match-viewer-four-screens"),
            crate::config::ViewerGap::Effect => t!(lang, "replays-export-match-viewer-effect"),
        };
        col = col.push(form_label(note));
    }
    let aspects = || {
        vec![
            (Aspect::Native, t!(lang, "settings-ds-aspect-native")),
            (Aspect::Ds3, t!(lang, "settings-ds-aspect-3ds")),
            (Aspect::Wide16x9, "16:9".to_string()),
            (Aspect::Wide21x9, "21:9".to_string()),
            (Aspect::Window, t!(lang, "settings-ds-aspect-window")),
        ]
    };
    let d = l.display;
    col.push(form_row(
        t!(lang, "settings-ds-layout"),
        layout_picker(
            l,
            d.layout,
            vec![
                (LayoutType::Natural, t!(lang, "settings-ds-layout-natural")),
                (LayoutType::Vertical, t!(lang, "settings-ds-layout-vertical")),
                (LayoutType::Horizontal, t!(lang, "settings-ds-layout-horizontal")),
                (LayoutType::Hybrid, t!(lang, "settings-ds-layout-hybrid")),
                // Placed by hand: drag the screens in the preview.
                (LayoutType::Custom, t!(lang, "settings-ds-layout-custom")),
            ],
            |l, v| l.display.layout = v,
        ),
    ))
    .push(form_row(
        t!(lang, "settings-ds-rotation"),
        layout_picker(
            l,
            d.rotation,
            vec![
                (Rotation::Deg0, "0°".to_string()),
                (Rotation::Deg90, "90°".to_string()),
                (Rotation::Deg180, "180°".to_string()),
                (Rotation::Deg270, "270°".to_string()),
            ],
            |l, v| l.display.rotation = v,
        ),
    ))
    .push(form_row(
        t!(lang, "settings-ds-sizing"),
        layout_picker(
            l,
            d.sizing,
            vec![
                (Sizing::Even, t!(lang, "settings-ds-sizing-even")),
                (Sizing::EmphasizeTop, t!(lang, "settings-ds-sizing-emphasize-top")),
                (Sizing::EmphasizeBottom, t!(lang, "settings-ds-sizing-emphasize-bottom")),
                (Sizing::Auto, t!(lang, "settings-ds-sizing-auto")),
                (Sizing::TopOnly, t!(lang, "settings-ds-sizing-top-only")),
                (Sizing::BottomOnly, t!(lang, "settings-ds-sizing-bottom-only")),
                // The sizes a screen resized in the preview set.
                (Sizing::Custom, t!(lang, "settings-ds-sizing-custom")),
            ],
            |l, v| l.display.sizing = v,
        ),
    ))
    .push(form_row(
        t!(lang, "settings-ds-gap"),
        widgets::screen_gap_field(d.gap, move |g| {
            let mut l = l;
            l.display.gap = g;
            Message::Export(ExportMessage::SetLayout(l))
        }),
    ))
    .push(form_row(
        t!(lang, "settings-ds-aspect-top"),
        layout_picker(l, d.aspect_top, aspects(), |l, v| l.display.aspect_top = v),
    ))
    .push(form_row(
        t!(lang, "settings-ds-aspect-bottom"),
        layout_picker(l, d.aspect_bottom, aspects(), |l, v| l.display.aspect_bottom = v),
    ))
    .push(form_row(
        t!(lang, "playback-opponent-view"),
        layout_picker(
            l,
            l.opponent,
            V::ORDER
                .into_iter()
                .map(|v| (v, crate::session::view::opponent_view_label(lang, v)))
                .collect(),
            |l, v| l.opponent = v,
        ),
    ))
    .push(layout_check(l, t!(lang, "settings-ds-swap"), d.swap, |l, v| {
        l.display.swap = v
    }))
    .push(layout_check(
        l,
        t!(lang, "settings-ds-swap-emphasis"),
        d.swap_emphasis,
        |l, v| l.display.swap_emphasis = v,
    ))
    .push(layout_check(l, t!(lang, "settings-ds-filter"), d.filter, |l, v| {
        l.display.filter = v
    }))
    .push(layout_check(
        l,
        t!(lang, "settings-fractional-scaling"),
        !l.integer,
        |l, v| l.integer = !v,
    ))
    .into()
}

/// The warning that the screens' pixels come out uneven (see
/// [`ExportSettings::uneven_pixels`]), when they do.
pub(super) fn uneven_pixels_warning<'a>(
    lang: &'a LanguageIdentifier,
    settings: &ExportSettings,
) -> Option<Element<'a, Message>> {
    if !settings.uneven_pixels() {
        return None;
    }
    // What clears it: with a set size the output resolution sizes
    // nothing, the video size, the scaling and the internal resolution
    // do.
    let warning = match settings.layout.size {
        None => t!(lang, "replays-export-uneven-pixels"),
        Some(_) => t!(
            lang,
            "replays-export-uneven-pixels-sized",
            fractional = if settings.layout.integer { "no" } else { "yes" }
        ),
    };
    Some(
        row![
            Icon::TriangleAlert.widget().size(14.0).style(warning_text_style),
            text(warning).size(TEXT_CAPTION).style(warning_text_style),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netplay::{LinkIdent, Phase};

    /// Picking a preset or "Fit the screens" after Custom leaves Custom,
    /// so the form shows the size the render will use.
    #[test]
    fn a_preset_size_leaves_custom() {
        let config = crate::config::Config::default();
        let mut state = ReplaysState::default();
        state.update_export(ExportMessage::SetCustomSize(true), &config);
        assert!(state.export_custom_size.is_some());
        state.update_export(ExportMessage::SetSize(Some((1080, 1920))), &config);
        assert_eq!(state.export_custom_size, None);
        assert_eq!(state.export_settings.layout.size, Some((1080, 1920)));
        state.update_export(ExportMessage::SetCustomSize(true), &config);
        state.update_export(ExportMessage::SetSize(None), &config);
        assert_eq!(state.export_custom_size, None);
        assert_eq!(state.export_settings.layout.size, None);
    }

    /// The scale is remembered, and the form Save As was clicked with is
    /// the one the dialog's file type and the render both use.
    #[test]
    fn the_scale_is_kept_and_save_as_carries_the_form() {
        let mut config = crate::config::Config::default();
        assert_eq!(ReplaysState::with_export_settings(&config).export_settings.scale, 4);
        config.replay_export_scale = 0;
        let mut state = ReplaysState::with_export_settings(&config);
        assert_eq!(state.export_settings.scale, 0);
        let replay = std::path::PathBuf::from("a.sangoreplay");
        let Some(Effect::OpenExportSaveDialog { settings, .. }) =
            state.update_export(ExportMessage::SaveAs(replay.clone()), &config)
        else {
            panic!("Save As opens the dialog");
        };
        assert!(matches!(
            state.update_export(ExportMessage::SetScale(3), &config),
            Some(Effect::PersistExportScale(3))
        ));
        let Some(Effect::StartExport { settings: used, .. }) = state.update_export(
            ExportMessage::Start {
                replay,
                output: "a.mkv".into(),
                settings,
            },
            &config,
        ) else {
            panic!("Start starts the render");
        };
        assert_eq!(used.scale, 0);
    }

    /// The encoder choices are remembered, persisted when picked, and the
    /// form Save As was clicked with carries them to the render.
    #[test]
    fn the_encoding_is_kept_and_save_as_carries_it() {
        use crate::replay_render::{ColorMode, Encoding, Quality, Speed};
        let mut config = crate::config::Config::default();
        let picked = Encoding {
            quality: Quality::High,
            speed: Speed::Faster,
            color: ColorMode::Editing,
            sharp_colors: false,
        };
        config.replay_export_encoding = picked;
        let mut state = ReplaysState::with_export_settings(&config);
        assert_eq!(state.export_settings.encoding, picked);
        let replay = std::path::PathBuf::from("a.sangoreplay");
        let Some(Effect::OpenExportSaveDialog { settings, .. }) =
            state.update_export(ExportMessage::SaveAs(replay.clone()), &config)
        else {
            panic!("Save As opens the dialog");
        };
        let changed = Encoding {
            quality: Quality::Small,
            ..picked
        };
        assert!(matches!(
            state.update_export(ExportMessage::SetEncoding(changed), &config),
            Some(Effect::PersistExportEncoding(e)) if e == changed
        ));
        let Some(Effect::StartExport { settings: used, .. }) = state.update_export(
            ExportMessage::Start {
                replay,
                output: "a.mp4".into(),
                settings,
            },
            &config,
        ) else {
            panic!("Start starts the render");
        };
        assert_eq!(used.encoding, picked);
    }

    /// A whole-replay render is from the recorder's side until the
    /// Perspective pick says otherwise, and that pick is this replay's
    /// alone: another replay still starts from its recorder's side.
    #[test]
    fn the_perspective_pick_is_per_replay_and_reaches_the_render() {
        let config = crate::config::Config::default();
        let mut state = ReplaysState::default();
        let a = std::path::PathBuf::from("a.sangoreplay");
        let b = std::path::PathBuf::from("b.sangoreplay");
        let start = |state: &mut ReplaysState, replay: &std::path::PathBuf| {
            let Some(Effect::StartExport { swap_sides, .. }) = state.update_export(
                ExportMessage::Start {
                    replay: replay.clone(),
                    output: "a.mp4".into(),
                    settings: ExportSettings::default(),
                },
                &config,
            ) else {
                panic!("Start starts the render");
            };
            swap_sides
        };
        assert!(!start(&mut state, &a));
        assert!(state
            .update_export(ExportMessage::SetPerspective(a.clone(), true), &config)
            .is_none());
        assert!(state.swap_sides_for(&a));
        assert!(start(&mut state, &a));
        assert!(!state.swap_sides_for(&b));
        assert!(!start(&mut state, &b));
    }

    /// The two-console sound is remembered and persisted when picked.
    #[test]
    fn the_audio_pick_is_kept() {
        use crate::replay_render::ExportAudio;
        let mut config = crate::config::Config::default();
        config.replay_export_audio = ExportAudio::BothMixed;
        let mut state = ReplaysState::with_export_settings(&config);
        assert_eq!(state.export_settings.audio, ExportAudio::BothMixed);
        assert!(matches!(
            state.update_export(ExportMessage::SetAudio(ExportAudio::SeparateTracks), &config),
            Some(Effect::PersistExportAudio(ExportAudio::SeparateTracks))
        ));
        assert_eq!(state.export_settings.audio, ExportAudio::SeparateTracks);
    }

    /// The speed is the replay's time rendered per second of rendering,
    /// and the time left is the rest at that pace; nothing is told in
    /// the first second or before a tick.
    #[test]
    fn the_export_rate_is_measured_against_real_time() {
        use std::time::Duration;
        // 10 s of a 60 tps replay (600 ticks) in 4 s: 2.5× real time,
        // and 1200 more ticks take 8 s.
        let rate = ExportRate::measure(Duration::from_secs(4), 600, 1800, 60.0).unwrap();
        assert!((rate.speed - 2.5).abs() < 1e-9);
        assert!((rate.left - 8.0).abs() < 1e-9);
        assert_eq!(ExportRate::measure(Duration::from_millis(500), 600, 1800, 60.0), None);
        assert_eq!(ExportRate::measure(Duration::from_secs(4), 0, 1800, 60.0), None);
        // Past the total (the last slice can overshoot): nothing left.
        let past = ExportRate::measure(Duration::from_secs(4), 2000, 1800, 60.0).unwrap();
        assert_eq!(past.left, 0.0);
        assert_eq!(format_secs(0.2), "0:01");
        assert_eq!(format_secs(65.0), "1:05");
        assert_eq!(format_secs(3_725.0), "1:02:05");
    }

    /// A running job takes its start, its fallback note and then
    /// "Finalizing" from the render, and its bar fills when finalizing.
    #[test]
    fn a_running_job_takes_its_start_rate_and_finalizing() {
        let config = crate::config::Config::default();
        let mut state = ReplaysState::default();
        let replay = std::path::PathBuf::from("a.sangoreplay");
        state.update_export(
            ExportMessage::Start {
                replay: replay.clone(),
                output: "a.mp4".into(),
                settings: ExportSettings::default(),
            },
            &config,
        );
        state.update_export(
            ExportMessage::Started {
                replay: replay.clone(),
                software_fallback: true,
                tps: 60.0,
            },
            &config,
        );
        let job = state.job(&replay).unwrap();
        assert!(job.started.is_some() && job.software_fallback && !job.finalizing);
        state.update_export(
            ExportMessage::Progress {
                replay: replay.clone(),
                completed: 50,
                total: 100,
            },
            &config,
        );
        // Under a second in: the percentage alone.
        let job = state.job(&replay).unwrap();
        assert_eq!(job.fraction(), 0.5);
        assert_eq!(job.rate, None);
        state.update_export(ExportMessage::Finalizing(replay.clone()), &config);
        let job = state.job(&replay).unwrap();
        assert!(job.finalizing);
        assert_eq!(job.fraction(), 1.0);
        let lang: LanguageIdentifier = "en-US".parse().unwrap();
        assert_eq!(job.progress_text(&lang), "");
    }

    /// A clip's suggested name carries its span the way the stamps read
    /// it, with nothing a file name can't hold.
    #[test]
    fn a_clips_name_carries_its_span() {
        assert_eq!(clip_span_label(62 * 60, 100 * 60), "1m02-1m40");
        assert_eq!(clip_span_label(0, 5 * 60 + 59), "0m00-0m05");
        assert_eq!(clip_span_label(3_723 * 60, 3_800 * 60), "1h02m03-1h03m20");
        assert!(!clip_span_label(3_723 * 60, 3_800 * 60).contains([':', '/', '\\']));
    }

    /// The clip strip's summary says the video's size as the render
    /// draws it, whose consoles are in it, the input display and the
    /// file type.
    #[test]
    fn the_export_summary_follows_the_settings() {
        let mut settings = ExportSettings::default();
        settings.layout.size = Some((1920, 1080));
        settings.layout.opponent = crate::config::OpponentView::StackHorizontally;
        settings.input_display = true;
        settings.scale = 4;
        let summary = settings.summary();
        assert_eq!(
            summary,
            ExportSummary {
                size: (3840, 2160),
                both_consoles: true,
                inputs: true,
                raw: false,
            }
        );
        let lang: LanguageIdentifier = "en-US".parse().unwrap();
        assert_eq!(summary.text(&lang), "3840×2160 · Both consoles · Inputs · MP4");
        // The size it was laid out at, without "Sharp colors" or past 4K.
        settings.encoding.sharp_colors = false;
        assert_eq!(settings.summary().size, (1920, 1080));
        settings.encoding.sharp_colors = true;
        settings.encoding.color = crate::replay_render::ColorMode::FullDetail;
        assert_eq!(settings.summary().size, (1920, 1080));
        settings.encoding.color = Default::default();
        settings.layout.size = Some((2560, 1440));
        assert_eq!(settings.summary().size, (2560, 1440));
        // A video that fits its screens is sized from them.
        settings.layout.size = None;
        settings.layout.opponent = crate::config::OpponentView::Off;
        settings.input_display = false;
        settings.scale = 0;
        let fit = settings.summary();
        let canvas = super::super::canvas::canvas(&settings.layout, settings.fit_scale());
        assert_eq!(fit.size, (canvas.width, canvas.height));
        let (w, h) = (canvas.width, canvas.height);
        assert_eq!(fit.text(&lang), format!("{w}×{h} · One console · MKV"));
    }

    /// A new setup's videos are the display's size when "Sharp colors"
    /// can double that, else 1920 x 1080.
    #[test]
    fn the_first_video_size_can_be_doubled() {
        assert_eq!(size_for_display(Some((1920, 1080))), (1920, 1080));
        assert_eq!(size_for_display(Some((1919, 1199))), (1920, 1200));
        assert_eq!(size_for_display(Some((2560, 1440))), (1920, 1080));
        assert_eq!(size_for_display(Some((3840, 2160))), (1920, 1080));
        assert_eq!(size_for_display(None), (1920, 1080));
    }

    /// The Format picker's MP4 keeps the scale in use, or starts from the
    /// default one coming from raw.
    #[test]
    fn format_mp4_keeps_or_defaults_the_scale() {
        let pick = |scale| widgets::ExportScale {
            scale,
            format_only: true,
        };
        assert_eq!(pick(0).mp4(), 4);
        assert_eq!(pick(3).mp4(), 3);
    }

    /// Connecting, the lobby and a running match all hold renders back;
    /// no netplay, or a failed attempt, doesn't.
    #[test]
    fn netplay_blocks_export_from_connecting_to_the_match() {
        let ident = || LinkIdent::Matchmaking("code".into());
        assert!(!netplay_blocks_export(&Phase::Idle, false));
        assert!(!netplay_blocks_export(
            &Phase::Failed {
                error: crate::netplay::Error::PeerDisconnected
            },
            false
        ));
        assert!(netplay_blocks_export(
            &Phase::Connecting {
                ident: ident(),
                waiting_for_opponent: true
            },
            false
        ));
        assert!(netplay_blocks_export(&Phase::Negotiating { ident: ident() }, false));
        assert!(netplay_blocks_export(&Phase::Lobby { ident: ident() }, false));
        // The lobby goes back to Idle once the match is handed over.
        assert!(netplay_blocks_export(&Phase::Idle, true));
    }
}
