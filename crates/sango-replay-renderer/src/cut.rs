//! "Skip Custom Screen" cuts, and "Wait for "OK" sound" inside them.

use crate::{Render, Writer};

/// What a render knows of one Custom Screen's shown player's OK.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct OkSeen {
    /// Seen still choosing: a done seen after it is the OK itself.
    choosing: bool,
    /// The tick of the OK (its sound asked for on it); one before the
    /// render first looked, for a clip that starts after it.
    pub(super) at: Option<u32>,
}

impl OkSeen {
    /// What is known after a tick on which the shown player is `done`
    /// (or not), keeping `hold` ticks of the OK.
    pub(super) fn next(self, done: bool, tick: u32, hold: u32) -> Self {
        match (self.at, done) {
            (Some(_), _) => self,
            (None, false) => Self { choosing: true, ..self },
            (None, true) if self.choosing => Self { at: Some(tick), ..self },
            (None, true) => Self {
                at: Some(tick.saturating_sub(hold.saturating_add(1))),
                ..self
            },
        }
    }
}

impl Cut {
    /// Whether `tick` (inside this Custom Screen) is left out, with what
    /// is known of the shown player's OK and the OK's `hold`, if kept.
    pub(super) fn cuts(self, tick: u32, seen: OkSeen, hold: Option<u32>) -> bool {
        if tick < self.from || tick >= self.to {
            return false;
        }
        match (hold, seen.at) {
            (None, _) => true,
            // Still choosing: cut until the OK.
            (Some(_), None) => true,
            (Some(hold), Some(ok)) => {
                let back = ok.saturating_add(hold);
                tick < ok || (tick >= back && self.to.saturating_sub(back.max(self.from)) >= MIN_TAIL_CUT)
            }
        }
    }
}

/// The shortest cut worth making after a kept OK: a few frames left
/// out jump for nothing (0.25 s).
const MIN_TAIL_CUT: u32 = 15;

/// One Custom Screen's cut: `[from, to)`, the Custom Screen having
/// opened at `open` (from when the shown player's OK counts).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Cut {
    pub open: u32,
    pub from: u32,
    pub to: u32,
}

impl<W: Writer> Render<W> {
    /// The Custom Screen `tick` falls in (from its opening to its cut's
    /// end), if any.
    fn cut_of(&self, tick: u32) -> Option<usize> {
        let i = self.cuts.partition_point(|(c, _)| c.to <= tick);
        self.cuts.get(i).is_some_and(|(c, _)| c.open <= tick).then_some(i)
    }

    /// With "Wait for "OK" sound": the tick the shown player presses OK
    /// on the Custom Screen `tick` falls in. Done is a state that lasts
    /// until the screen closes, so only a done after a seen choosing is
    /// the OK; one already done when first looked at (a clip starting
    /// after it) is taken as long past.
    pub(super) fn note_ok(&mut self, tick: u32) {
        let Some(i) = self.cut_of(tick) else { return };
        if self.cuts[i].1.at.is_some() {
            return;
        }
        let done = self.playback.players_done_with_custom_screen()[self.first_seat];
        self.cuts[i].1 = self.cuts[i].1.next(done, tick, self.ok_hold.unwrap_or(0));
    }

    /// Whether `tick` is in the kept stretch of a shown player's OK.
    pub(super) fn in_ok_hold(&self, tick: u32) -> bool {
        let (Some(hold), Some(i)) = (self.ok_hold, self.cut_of(tick)) else { return false };
        self.cuts[i].1.at.is_some_and(|ok| ok <= tick && tick < ok.saturating_add(hold))
    }

    /// Whether `tick` is cut: inside a cut, and with "Wait for "OK"
    /// sound" not from the shown player's OK through its sound, nor in
    /// a cut after it too short to be worth one.
    pub(super) fn cut_at(&self, tick: u32) -> bool {
        let Some(i) = self.cut_of(tick) else { return false };
        let (c, seen) = self.cuts[i];
        c.cuts(tick, seen, self.ok_hold)
    }

    /// A cut ("Skip Custom Screen"): the round goes on, nothing of it
    /// is written. Whether the tick is still written, and whether its
    /// sound fades in.
    pub(super) fn gate_cut(&mut self, tick: u32, should_write: bool) -> (bool, bool) {
        if self.ok_hold.is_some() {
            self.note_ok(tick);
        }
        let cut = should_write && self.cut_at(tick);
        // In after a cut, or after a tick faded out for a cut that turned
        // out not to come (the OK seen on the tick it would have begun).
        let fade_in = (std::mem::replace(&mut self.in_cut, cut) || self.faded_out) && !cut;
        let should_write = should_write && !cut;
        (should_write, fade_in)
    }
}
