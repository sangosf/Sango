//! The walk: both consoles from power-on to the first round's start.

use sango_backend_melonds::{Link, Nds};
use sango_match::{HostInput, Link as _};

use super::consts::*;
use super::layouts::{layout_of, Gate, Layout};
use super::traps::{merge, Trap};
use super::Rules;

/// One console's two RNG streams off the match seed: four words per
/// stream, distinct between the consoles and the streams. A
/// xorshift128 state may not be all zero.
fn console_rng_seeds(rng_seed: &[u8; 16], console: usize) -> [[u32; 4]; 2] {
    std::array::from_fn(|stream| {
        let mut words: [u32; 4] = std::array::from_fn(|i| {
            let lane = (console * 8 + stream * 4 + i) as u32;
            let at = (lane as usize * 4) % rng_seed.len();
            u32::from_le_bytes(rng_seed[at..at + 4].try_into().unwrap()) ^ 0x9e37_79b9u32.wrapping_mul(lane + 1)
        });
        if words == [0; 4] {
            words[0] = 1;
        }
        words
    })
}

/// What the walk holds on a console whose game hasn't started: the
/// buttons its packages ask for (`keys`, none for most carts), in taps.
fn startup_tap(keys: u32, frames: u32) -> u32 {
    if frames % STARTUP_TAP_EVERY < STARTUP_TAP {
        keys
    } else {
        0
    }
}

impl Layout {
    /// One console's walk. `row` is the WaveBattle menu row both
    /// consoles pick (mode * 2 + subtype).
    fn traps(&'static self, host: bool, row: u16, seeds: [[u32; 4]; 2]) -> Vec<Trap> {
        let code = &self.code;
        let ram = &self.ram;
        let scenes = &self.scenes;

        // A plain gate: when resident, write what the branch reads,
        // then jump.
        fn gate(g: Gate, mut before: impl FnMut(&mut Nds) + 'static) -> Trap {
            (
                g.site,
                Box::new(move |nds: &mut Nds| {
                    if g.resident(nds) {
                        before(nds);
                        nds.jump_here(g.target);
                    }
                }),
            )
        }

        // A comm screen's gate: once per visit, on its own screen and
        // step only. `obj_reg` is the register holding the comm
        // screen object at the site.
        fn comm_gate(g: Gate, obj_reg: u32, screen: u8, step: u8, cursor: u16) -> Trap {
            let mut spent = false;
            (
                g.site,
                Box::new(move |nds: &mut Nds| {
                    if !g.resident(nds) {
                        return;
                    }
                    let obj = nds.reg(obj_reg);
                    let here = nds.read8(obj + COMM_SCREEN) == screen && nds.read8(obj + COMM_STEP) == step;
                    if !here {
                        spent = false;
                        return;
                    }
                    if std::mem::replace(&mut spent, true) {
                        return;
                    }
                    nds.write16(obj + COMM_CURSOR, cursor);
                    nds.jump_here(g.target);
                }),
            )
        }

        let mut traps: Vec<Trap> = vec![
            // ----- boot -----
            gate(code.movie_skip, |_| {}),
            gate(code.title_start, |_| {}),
            gate(code.file_select, |nds| {
                let obj = nds.reg(5);
                nds.write8(obj + FILE_ROW_FIELD, FILE_ROW);
            }),
            gate(code.continue_, |nds| {
                let obj = nds.reg(5);
                nds.write8(obj + CONTINUE_FIELD, CONTINUE_ROW as u8);
                nds.set_reg(4, CONTINUE_ROW);
            }),
            // ----- field -----
            // The Menu button. The field-entry code has just reseeded
            // both RNG streams from the frame counter, which a walk
            // reaches on the same frame every match; the match's own
            // seeds go in here, before anything comm-related draws.
            gate(code.field_menu_button, move |nds| {
                for (stream, words) in ram.rngs.iter().zip(seeds) {
                    for (i, word) in words.into_iter().enumerate() {
                        nds.write32(stream + 4 * i as u32, word);
                    }
                }
                nds.set_reg(1, MENU_BUTTON_CODE);
            }),
            gate(code.field_menu_network, |nds| {
                let obj = nds.reg(4);
                nds.write32(obj + MENU_CURSOR_FIELD, MENU_NETWORK);
            }),
            // ----- the pad refresh: speed-ups and the confirm -----
            {
                (
                    code.pad_refresh_ret,
                    Box::new(move |nds: &mut Nds| {
                        let scene = nds.read32(ram.scene);
                        if scene == scenes.logo {
                            nds.write16(ram.logo_delay, 0);
                        } else if scene == scenes.title {
                            nds.write16(ram.title_delay, 0);
                        }
                        if scene != scenes.battle {
                            for addr in ram.fade_durations {
                                nds.write16(addr, 0);
                            }
                            if nds.read8(ram.printer_flags) & PRINTER_WANTS_CONFIRM != 0 {
                                let pressed = nds.read16(ram.pressed);
                                nds.write16(ram.pressed, pressed | CONFIRM);
                            }
                        }
                    }),
                )
            },
            // ----- whole message boxes per frame -----
            (
                code.runner_after_call,
                Box::new(move |nds: &mut Nds| {
                    if nds.read32(ram.printer_state) == code.printer_typing {
                        nds.write16(ram.printer_delay, 0);
                    }
                }),
            ),
            // ----- the comm module -----
            comm_gate(code.net_top, 5, 0, 1, 0),
            comm_gate(code.ds_wireless, 4, 1, 1, 0),
            comm_gate(code.host_client, 5, 2, 0, if host { 0 } else { 1 }),
            comm_gate(code.modes, 4, 5, 1, row),
        ];
        if !host {
            // The client's pick of the host, once its list holds it,
            // retried after a cooldown in case a scan's answer never
            // landed (the screen stays on the list then).
            let g = code.client_list;
            let mut cooldown = 0u32;
            traps.push((
                g.site,
                Box::new(move |nds: &mut Nds| {
                    if !g.resident(nds) {
                        return;
                    }
                    cooldown = cooldown.saturating_sub(1);
                    let obj = nds.reg(5);
                    let ready = nds.read8(obj + COMM_SCREEN) == 4
                        && nds.read8(obj + COMM_STEP) == 1
                        && nds.read8(obj + COMM_HOSTS) == 1;
                    if ready && cooldown == 0 {
                        cooldown = RETRY_COOLDOWN;
                        nds.write16(obj + COMM_CURSOR, 0);
                        nds.jump_here(g.target);
                    }
                }),
            ));
        }
        traps
    }

    /// The ARM7's trap: the backup server's flash wait, capped.
    fn traps7() -> Vec<Trap> {
        vec![(
            ARM7_FLASH_WAIT,
            Box::new(|nds: &mut Nds| {
                let delay = nds.arm7_reg(0);
                nds.arm7_set_reg(0, delay.min(FLASH_DELAY_CAP))
            }),
        )]
    }

    /// Each console's layout, by the cart it runs; this one for a
    /// cart none is known for.
    pub(crate) fn pair(&'static self, link: &mut Link) -> [&'static Layout; 2] {
        [0, 1].map(|seat| layout_of(link.console(seat)).unwrap_or(self))
    }

    /// Run both consoles from power-on to the first round's start, with
    /// the feed, the timer and the steady frame by the sim's `rules`.
    pub(crate) fn walk(
        &'static self,
        link: &mut Link,
        match_type: (u8, u8),
        rng_seed: [u8; 16],
        events: &sango_match::telemetry::EventSink,
        cancel: Option<&std::sync::atomic::AtomicBool>,
        rules: Rules,
    ) -> Result<(), sango_match::Error> {
        // Each console walks its own cart's addresses: the pair may
        // be Red Joker and Black Ace.
        let lays = self.pair(link);
        let row = (match_type.0 as u16) * 2 + match_type.1 as u16;
        let fired = [
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        ];
        for seat in 0..2 {
            let host = seat == 0;
            let mut traps = lays[seat].traps(host, row, console_rng_seeds(&rng_seed, seat));
            traps.extend(lays[seat].lifecycle_traps(host, events, fired[seat].clone()));
            let traps = Self::with_feed(lays, seat, traps, events, rules);
            link.console(seat).set_traps(traps);
            link.console(seat).set_traps7(Self::traps7());
        }

        let mut frames = 0;
        // What each console's packages ask for before its game starts,
        // and the frame it set its first scene on, which ends it.
        let startup = link.startup_keys();
        let mut started = [None; 2];
        let both = || fired.iter().all(|f| f.load(std::sync::atomic::Ordering::Relaxed));
        while !both() {
            if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed)) {
                return Err(sango_match::Error::Cancelled);
            }
            if frames >= BUDGET {
                log::warn!(
                    "{:?} priming: no round start after {frames} frames (connected={}, scenes {:#010x}/{:#010x}, \
                     comm screens {:#04x}.{:#04x}/{:#04x}.{:#04x}, link {:#04x}.{:#04x}/{:#04x}.{:#04x})",
                    lays.map(|l| l.tag),
                    link.connected(),
                    link.console(0).read32(lays[0].ram.scene),
                    link.console(1).read32(lays[1].ram.scene),
                    comm_word(link.console(0), lays[0].ram.comm_object, COMM_SCREEN),
                    comm_word(link.console(0), lays[0].ram.comm_object, COMM_STEP),
                    comm_word(link.console(1), lays[1].ram.comm_object, COMM_SCREEN),
                    comm_word(link.console(1), lays[1].ram.comm_object, COMM_STEP),
                    link.console(0).read8(lays[0].ram.link_state),
                    link.console(0).read8(lays[0].ram.link_step),
                    link.console(1).read8(lays[1].ram.link_state),
                    link.console(1).read8(lays[1].ram.link_step),
                );
                return Err(sango_match::Error::PrimeTimeout(frames));
            }
            let inputs = [0, 1].map(|seat| {
                if started[seat].is_none() && link.console(seat).read32(lays[seat].ram.scene) != 0 {
                    started[seat] = Some(frames);
                }
                match started[seat] {
                    Some(_) => HostInput::default(),
                    None => HostInput::keys(startup_tap(startup[seat], frames)),
                }
            });
            link.tick(inputs);
            frames += 1;
        }
        let connected = [0, 1].map(|seat| link.console(seat).read8(lays[seat].ram.link_state) == LINK_CONNECTED);
        // Retire the walk, keeping the lifecycle set: ov8 now sits on
        // the title's, field's and comm module's addresses.
        self.stand(link, events, rules);
        log::info!(
            "{:?} priming: match type {match_type:?} (row {row}), round 1 after {frames} frames, first scene after \
             {started:?}, link {connected:?}",
            lays.map(|l| l.tag)
        );
        Ok(())
    }

    /// The traps a pair in a match keeps for good: the lifecycle set,
    /// reporting into `events`, the feed's, the timer's and the
    /// listener's (a live match viewer's pair also takes what hides a
    /// player's secrets: display and sound only, see
    /// `crate::spectator`). What the walk leaves, and what a pair that
    /// lands on a walked one's state has to install itself: a state
    /// carries no traps, and without these it reports no card use, no
    /// winner and no later round.
    pub(crate) fn stand(&'static self, link: &mut Link, events: &sango_match::telemetry::EventSink, rules: Rules) {
        let lays = self.pair(link);
        for seat in 0..2 {
            // The latch is the walk's; nothing waits on it any more.
            let mut traps = lays[seat].lifecycle_traps(seat == 0, events, Default::default());
            let (listen, mut traps7) = Self::listener_traps(link, seat);
            traps.extend(listen);
            if rules.aligned {
                traps7.extend(Self::steady_frame_traps7());
            }
            let traps = Self::with_feed(lays, seat, traps, events, rules);
            link.console(seat).set_traps(traps);
            link.console(seat).set_traps7(traps7);
        }
    }

    /// `traps` with the direct feed's and the timer's, merged: they ride
    /// along in every set, since a set replaces whatever stood before.
    fn with_feed(
        lays: [&'static Layout; 2],
        seat: usize,
        mut traps: Vec<Trap>,
        events: &sango_match::telemetry::EventSink,
        rules: Rules,
    ) -> Vec<Trap> {
        if rules.direct {
            let whole = Layout::whole_pair(lays, rules.whole_all);
            traps.extend(lays[seat].feed_traps(whole, rules));
            // The consoles' views of the fight, for checking the
            // pair's two consoles against each other: on the
            // whole pair's slot fill, a site already trapped, so
            // the check adds no trap address.
            if whole {
                traps.push(lays[seat].step_view_trap(seat, events.clone()));
            }
        }
        if rules.wifi_timer {
            traps.extend(lays[seat].wifi_timer_traps());
        }
        merge(traps)
    }
}

/// A comm screen object field, for the stall log
/// (`RAMOffsets::comm_object`).
fn comm_word(nds: &mut Nds, object: u32, field: u32) -> u8 {
    nds.read8(object + field)
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_what_a_package_asks_for_is_tapped() {
        use sango_match::keys::A;
        assert!((0..100).all(|f| super::startup_tap(0, f) == 0));
        assert_eq!([0, 1, 2, 15, 16].map(|f| super::startup_tap(A, f)), [A, A, 0, 0, A]);
    }

    /// What `sango_mods` notes in an image, as the boot reads it: the
    /// place, the opening and the button order are written down twice.
    #[test]
    fn the_startup_note_reads_back() {
        use sango_mods::{apply, Button};
        let mut rom = vec![0; 0x4000];
        assert_eq!(sango_match::startup::keys(&rom), 0);
        rom[apply::STARTUP_NOTE..][..8].copy_from_slice(apply::STARTUP_MAGIC);
        for (button, key) in [
            (Button::A, sango_match::keys::A),
            (Button::B, sango_match::keys::B),
            (Button::Select, sango_match::keys::SELECT),
            (Button::Start, sango_match::keys::START),
            (Button::Right, sango_match::keys::RIGHT),
            (Button::Left, sango_match::keys::LEFT),
            (Button::Up, sango_match::keys::UP),
            (Button::Down, sango_match::keys::DOWN),
            (Button::R, sango_match::keys::R),
            (Button::L, sango_match::keys::L),
            (Button::X, sango_match::keys::X),
            (Button::Y, sango_match::keys::Y),
        ] {
            rom[apply::STARTUP_NOTE + 8..][..2].copy_from_slice(&button.bit().to_le_bytes());
            assert_eq!(sango_match::startup::keys(&rom), key, "{button:?}");
        }
    }

    #[test]
    fn seeds_differ_between_consoles_and_streams_and_are_never_zero() {
        let a = super::console_rng_seeds(&[0; 16], 0);
        let b = super::console_rng_seeds(&[0; 16], 1);
        assert_ne!(a, b);
        assert_ne!(a[0], a[1]);
        for s in a.iter().chain(b.iter()) {
            assert_ne!(*s, [0; 4]);
        }
    }
}
