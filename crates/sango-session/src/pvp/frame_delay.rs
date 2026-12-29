//! Frame Delay's range, default and ping-based suggestion, the Debug
//! tab's switches, and how far a frame may be guessed past the peer's
//! last input.

use super::*;

/// Inclusive bounds for a side's `frame_delay`, which is realized purely as
/// local frame delay (how far the display trails the netcode frontier).
/// Each side picks its own; there's no negotiation. The lobby slider and config
/// clamp to this range. 0 presents the frontier itself — pure rollback, every
/// misprediction visible immediately; [`DEFAULT_FRAME_DELAY`] stays above it,
/// and the ping-based suggestion never lands below the game's floor.
pub const MIN_FRAME_DELAY: u32 = 0;
pub const MAX_FRAME_DELAY: u32 = 10;
/// Local frame delay before the user (or a ping-based suggestion) picks one.
pub const DEFAULT_FRAME_DELAY: u32 = 3;

/// The Frame Delay suggested for a round trip of `rtt`, never under
/// `floor`.
///
/// For a game whose own link takes `peer_input_delay` ticks to bring the
/// other player's press onto the screen
/// ([`sango_match::Backend::peer_input_delay`]), the lowest one that
/// keeps every guessed peer input off the screen: a guess that many
/// ticks deep or less is corrected before it can show, and with
/// [`HOLD_GUESSED`] on, one tick deeper too. The guess runs the one-way
/// trip in ticks plus about half a tick ahead of the peer's last input
/// (netplay logs: 60 ms -> 2, 215 ms -> 7, 326 ms -> 10), minus the
/// Frame Delay.
///
/// Without one (`None`), one-way frames + 1: no guessing at all.
pub fn suggest_frame_delay(rtt: std::time::Duration, peer_input_delay: Option<u32>, floor: u32) -> u32 {
    suggest_frame_delay_with(rtt, peer_input_delay, floor, HOLD_GUESSED.load(Ordering::Relaxed))
}

fn suggest_frame_delay_with(rtt: std::time::Duration, peer_input_delay: Option<u32>, floor: u32, hold: bool) -> u32 {
    let suggested = match peer_input_delay {
        Some(delay) => {
            let hidden = delay + hold as u32;
            let lead = (rtt.as_secs_f64() * DS_TICKS_PER_SECOND / 2.0 + 0.5).round() as i64;
            lead - hidden as i64
        }
        None => (rtt.as_millis() * 60 / 2 / std::time::Duration::from_secs(1).as_millis()) as i64 + 1,
    };
    suggested.clamp(floor.max(MIN_FRAME_DELAY) as i64, MAX_FRAME_DELAY as i64) as u32
}

/// A DS's frame rate (one tick each).
const DS_TICKS_PER_SECOND: f64 = 59.8261;

/// Settings > Netplay: hold back a match's frames that may show a guessed input
/// from the peer ([`sango_match::Match::set_hold_guessed`]). Read by a
/// running match every tick, so it takes effect mid-match.
pub static HOLD_GUESSED: AtomicBool = AtomicBool::new(false);

/// Debug tab: take a spectator snapshot every [`SNAPSHOT_TEST_EVERY`]
/// settled ticks in a match that streams to spectators, whether or not
/// anyone asks, as if viewers kept joining: what that costs the match
/// shows in the logs (the copy and the packing in Sango's log, each
/// snapshot as an event in the netplay log). Off at every launch.
pub static SNAPSHOT_TEST: AtomicBool = AtomicBool::new(false);
/// About 10 s: the relay's fastest ask.
pub const SNAPSHOT_TEST_EVERY: u32 = 600;

/// A stored or user-entered frame delay, clamped into the supported range.
pub fn clamp_frame_delay(frame_delay: u32) -> u32 {
    frame_delay.clamp(MIN_FRAME_DELAY, MAX_FRAME_DELAY)
}

/// The frame delay to start a match at when the user hasn't picked one:
/// suggested from the lobby's median RTT, or `fallback` while no Pong
/// has come back yet. A zero median is "we don't know", not a 0 ms link.
pub fn initial_frame_delay(median_rtt: std::time::Duration, fallback: u32, peer_input_delay: Option<u32>, floor: u32) -> u32 {
    if median_rtt.is_zero() {
        clamp_frame_delay(fallback)
    } else {
        suggest_frame_delay(median_rtt, peer_input_delay, floor)
    }
}

/// The guess-ahead floor: how many ticks past the peer's last input the
/// presented frame may always be guessed. The drive loop never holds below
/// it, and until the peer's normal arrival is known (the first half second
/// of a match, or after a reconnect) it is the whole rule. When the next
/// tick would go further than the rule allows, the drive loop holds instead
/// (sending, receiving and pacing as ever) until the peer's inputs bring it
/// back under; a peer input it can settle is always taken.
///
/// Without a cap the only bound was the dead-link watch, ~3 s of guessing:
/// a one-second hiccup then ended in one tick re-simulating some 60 ticks
/// (about 200 ms on a DS pair) on a pile of 60 snapshots of 12 MB.
pub const GUESS_AHEAD_CAP: u32 = 10;

/// How many ticks later than their normal arrival the peer's inputs may be
/// before the drive loop holds: 15 ticks, 250 ms. Normal arrival is learnt
/// from the ticks the peer's inputs come in ([`arrival`]), so the rule is
/// the same whatever the ping. A run of lost datagrams shorter than this
/// costs no game time: the next datagram that gets through carries the
/// whole unacked window, and the gap becomes one deeper rollback instead of
/// a pause on both PCs. Only an outage holds.
pub const LATE_HOLD_TICKS: u32 = 15;

/// The hard ceiling on how far past the peer's last input a frame is
/// guessed, whatever the normal arrival: the deepest rollback then costs
/// about 12.5 + 3.1 x 23 = 84 ms on the reference machine (once, as a gap
/// ends), and 24 snapshots of 12 MB are held while it lasts. Above about
/// 300 ms of ping this, not [`LATE_HOLD_TICKS`], sets when the loop holds.
pub const GUESS_AHEAD_CEILING: u32 = 24;

#[cfg(test)]
mod frame_delay_tests {
    use super::suggest_frame_delay_with as suggest;
    use std::time::Duration;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn the_suggestion_leaves_guesses_the_game_hides() {
        // Leads seen in netplay logs: 60 ms -> 2, 215 ms -> 7, 326 ms -> 10.
        assert_eq!(suggest(ms(215), Some(2), 0, false), 5);
        assert_eq!(suggest(ms(215), Some(2), 0, true), 4);
        assert_eq!(suggest(ms(326), Some(2), 0, false), 8);
        assert_eq!(suggest(ms(326), Some(2), 0, true), 7);
        assert_eq!(suggest(ms(60), Some(2), 0, false), 0);
        // Never under the floor, nor past the range.
        assert_eq!(suggest(ms(60), Some(2), 2, false), 2);
        assert_eq!(suggest(ms(0), Some(2), 0, true), 0);
        assert_eq!(suggest(ms(2000), Some(2), 0, false), super::MAX_FRAME_DELAY);
    }

    #[test]
    fn without_a_known_delay_the_suggestion_avoids_guessing() {
        assert_eq!(suggest(ms(215), None, 0, false), 7);
        assert_eq!(suggest(ms(215), None, 0, true), 7);
        assert_eq!(suggest(ms(0), None, 0, false), 1);
    }
}
