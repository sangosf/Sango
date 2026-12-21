//! Small readouts the session screens and the tabs share: the ping-based
//! Frame Delay suggestion, the tick clock and the FPS meter.

use super::*;

/// The Frame Delay suggestion (the lobby's and the match's "Suggest
/// based on ping" wand): always [`pvp::DEFAULT_FRAME_DELAY`] (3), whatever
/// the game or the round trip. Sango's netplay has no variable Frame
/// Delay, and 3 is the best one at every ping a match should be played
/// at (owner's call, 2026-12-21). The ping-based formula is still there
/// as [`pvp::suggest_frame_delay`], unused by the button.
pub fn suggest_frame_delay(_game: Option<sango_library::rom::GameRef>, _rtt: std::time::Duration) -> u32 {
    pvp::DEFAULT_FRAME_DELAY
}

/// Convert a tick count (60 Hz GBA frames) into `m:ss` (or `h:mm:ss`
/// past an hour): the scrub bar's wallclock labels and a replay's
/// length in the replays tab.
pub fn format_tick(tick: u32) -> String {
    let total_s = tick / 60;
    let h = total_s / 3600;
    let m = (total_s % 3600) / 60;
    let s = total_s % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// New frames per second on the game screen: the arrival times of the
/// last second's frames.
#[derive(Default)]
pub struct FpsMeter(std::collections::VecDeque<std::time::Instant>);

impl FpsMeter {
    const SPAN: std::time::Duration = std::time::Duration::from_secs(1);

    /// A new frame arrived now.
    pub fn mark(&mut self) {
        let now = std::time::Instant::now();
        self.0.push_back(now);
        while self.0.front().is_some_and(|&t| now - t > Self::SPAN) {
            self.0.pop_front();
        }
    }

    /// Frames in the last second, as of now.
    pub fn per_second(&self) -> usize {
        let now = std::time::Instant::now();
        self.0.iter().filter(|&&t| now - t <= Self::SPAN).count()
    }
}
