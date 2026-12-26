//! Replay export settings: the output scale, the Custom Screen cuts,
//! where the pads sit, and the video's screen arrangement.

use super::{Config, DsDisplay, DsLayoutContext, DsLayoutKey, OpponentView};
use crate::platform::video::ds_layout;
use serde::{Deserialize, Serialize};

/// A new install's replay export scale: 4x, an even upscale, since the
/// encoder's 4:2:0 colour is stored per 2x2 block of pixels, and an odd
/// scale lets each DS pixel's colour bleed into its neighbour's block.
pub fn default_replay_export_scale() -> u8 {
    4
}

/// "Skip Custom Screen" in exported videos: each Custom Screen is cut
/// from `delay` seconds after it opens to `lead` seconds before the
/// next turn starts (the Custom Screen closing), so the video still
/// shows it open and the turn coming. A stretch shorter than the two
/// together is left whole.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct SkipCustomScreen {
    pub on: bool,
    /// "Delay before cut", in seconds.
    pub delay: f32,
    /// "Time left before Round start", in seconds.
    pub lead: f32,
    /// "Delay before first cut": the same for a round's first Custom
    /// Screen, which opens while the white transition into the round
    /// may still be playing.
    pub first_delay: f32,
    /// "Wait for "OK" sound": the cut ends when the shown player presses
    /// OK, keeps the OK sound, and cuts again (if there is still time) to
    /// `lead` before the turn starts.
    pub wait_ok: bool,
}

impl Default for SkipCustomScreen {
    fn default() -> Self {
        Self {
            on: false,
            delay: 1.0,
            lead: 1.0,
            first_delay: 2.0,
            wait_ok: false,
        }
    }
}

impl SkipCustomScreen {
    /// The longest either time may be, in seconds.
    pub const MAX_SECONDS: f32 = 30.0;

    /// How long the OK sound is kept after the shown player presses OK
    /// ("Wait for "OK" sound"), in ticks: the sound effect's length, and
    /// the frame it starts after the press.
    pub const OK_SOUND_TICKS: u32 = 48;

    /// The spans to cut out of a recording whose Custom Screens stood
    /// open over `custom` (`[start, end)` ticks) and whose rounds start
    /// at `round_starts`, at the DS's frame rate: each Custom Screen's
    /// `(start, from, to)`, cut over `[from, to)` (from its delay, a
    /// round's first one from the first delay); none with the option
    /// off.
    pub fn cuts(&self, custom: &[(u32, u32)], round_starts: &[u32]) -> Vec<(u32, u32, u32)> {
        if !self.on {
            return Vec::new();
        }
        const DS_FPS: f32 = 59.8261;
        let ticks = |s: f32| (s.clamp(0.0, Self::MAX_SECONDS) * DS_FPS).round() as u32;
        let (delay, first_delay, lead) = (ticks(self.delay), ticks(self.first_delay), ticks(self.lead));
        let mut previous: Option<u32> = None;
        custom
            .iter()
            .filter_map(|&(start, end)| {
                // A round's first: no Custom Screen since the round began.
                let first = previous.is_none_or(|p| round_starts.iter().any(|&r| p < r && r <= start));
                previous = Some(start);
                let delay = if first { first_delay } else { delay };
                let (from, to) = (start.saturating_add(delay), end.saturating_sub(lead));
                (from < to).then_some((start, from, to))
            })
            .collect()
    }
}

/// Where a replay input display pad sits and how big it is, set by
/// dragging it in the replay viewer: the same place in the viewer and in
/// an exported video.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct PadPlace {
    /// The pad's top-left corner as a share of the viewer's pane / the
    /// video (0..1 across, 0..1 down).
    pub x: f32,
    pub y: f32,
    /// Times its normal size.
    pub scale: f32,
}

/// How a replay's screens are arranged in an exported video: the
/// export's own copy of the display settings, apart from the ones the
/// program's window uses.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct ReplayExportLayout {
    /// The video's size in pixels. `None` fits the video to the screens
    /// at the export's output resolution, with nothing around them; a
    /// size lays them out in it as the program's window would, on black.
    pub size: Option<(u32, u32)>,
    pub display: DsDisplay,
    /// Draw the screens at a whole multiple of their size (in a video
    /// of a set size).
    pub integer: bool,
    /// Whether and how the other player's screens are in the video.
    pub opponent: OpponentView,
    /// The replay viewer's game area (physical pixels) when its
    /// picture-in-picture place ([`DsDisplay::pip`]) was copied: that
    /// place's size is in the viewer's pixels, so the video grows or
    /// shrinks it by what the video is of this area. `None` keeps only
    /// where it sits, at the default size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pip_made_in: Option<(f32, f32)>,
}

impl Default for ReplayExportLayout {
    fn default() -> Self {
        Self {
            size: None,
            display: DsDisplay::default(),
            integer: true,
            opponent: OpponentView::Off,
            pip_made_in: None,
        }
    }
}

/// What "Match the replay viewer" couldn't carry into the export's
/// layout, to say so under the button.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewerGap {
    /// The viewer places both consoles' four screens over the whole
    /// game area (a Custom layout made for both consoles); a video lays
    /// each console out in its own share, with the one-console places.
    FourScreens,
    /// The upscale algorithm (hq2x and the like) is only drawn in the
    /// window.
    Effect,
}

impl ReplayExportLayout {
    /// Takes the replay viewer's screen settings (Settings → Graphics)
    /// for the opponent view `view` (the export's own, or the viewer's
    /// for its defaults): the "Replays, both consoles" ones with both
    /// consoles one beside or over the other, else the one-console
    /// "Replays" ones, whose picture-in-picture place comes along. The
    /// video takes `view`; its size stays its own. `viewer_area` is the viewer's game area
    /// (as the screens editor measures it), which the picture-in-
    /// picture's size is measured against. Returns what couldn't be
    /// carried over.
    pub fn match_viewer(&mut self, config: &Config, viewer_area: (f32, f32), view: OpponentView) -> Vec<ViewerGap> {
        let mut gaps = Vec::new();
        let one = DsLayoutKey::one(DsLayoutContext::Replays);
        let key = DsLayoutKey::new(
            DsLayoutContext::Replays,
            matches!(view, OpponentView::StackHorizontally | OpponentView::StackVertically),
        );
        let one_display = config.display(one);
        let mut d = config.display(key);
        if key.both {
            // The viewer's split panes take the one-console layout's
            // places, unless it has four-screen ones, which a video
            // (each console in its own share) can't draw.
            if d.layout == ds_layout::LayoutType::Custom && d.placements_of(key).is_some() {
                gaps.push(ViewerGap::FourScreens);
            }
            let drawn = one_display.placement(one, 0);
            d.set_placements(one, drawn.as_ref().map(std::slice::from_ref));
        }
        // Hybrid mode is the export's own Hybrid layout.
        if d.hybrid && d.layout != ds_layout::LayoutType::Custom {
            d.layout = ds_layout::LayoutType::Hybrid;
            d.hybrid = false;
        }
        d.pip = one_display.pip;
        self.pip_made_in = d.pip.map(|_| viewer_area);
        self.display = d;
        self.integer = !config.fractional_scaling;
        self.opponent = view;
        if !config.video_filter.is_empty() {
            gaps.push(ViewerGap::Effect);
        }
        gaps
    }
}
