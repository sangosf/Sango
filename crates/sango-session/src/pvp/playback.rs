//! Debug tab: a recording's inputs played as this side's own in the
//! matches that start while it is set, for trailer footage. The other
//! side gets them over the network like any input, so its netgraph
//! shows that player's rollbacks for real.

use std::sync::{Arc, Mutex};

/// One player's recorded inputs, one a tick, and when they start.
pub struct InputPlayback {
    /// In order, from the first tick played.
    pub inputs: Vec<sango_match::HostInput>,
    /// The match tick the first goes in at.
    pub start_tick: u32,
}

impl InputPlayback {
    /// The recorded input for match tick `tick`, while they last.
    pub(super) fn at(&self, tick: u32) -> Option<sango_match::HostInput> {
        let i = tick.checked_sub(self.start_tick)?;
        self.inputs.get(i as usize).copied()
    }
}

static PLAYBACK: Mutex<Option<Arc<InputPlayback>>> = Mutex::new(None);

/// What the next matches play (`None`: the pad as always). A match
/// takes it when it starts. Off at every launch.
pub fn set_input_playback(playback: Option<InputPlayback>) {
    *PLAYBACK.lock().unwrap() = playback.map(Arc::new);
}

/// What a match starting now plays.
pub(super) fn input_playback() -> Option<Arc<InputPlayback>> {
    PLAYBACK.lock().unwrap().clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inputs_play_from_their_start_tick_till_they_run_out() {
        let input = |keys| sango_match::HostInput { keys, touch: None };
        let p = InputPlayback { inputs: vec![input(1), input(2)], start_tick: 10 };
        assert_eq!(p.at(9), None);
        assert_eq!(p.at(10), Some(input(1)));
        assert_eq!(p.at(11), Some(input(2)));
        assert_eq!(p.at(12), None);
    }
}
