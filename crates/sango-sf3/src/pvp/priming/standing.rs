//! The other traps a pair keeps: the Wi-Fi battle's Custom Screen timer,
//! the steady DS frame, and the listener's.

use sango_backend_melonds::{Link, Nds};

use super::consts::VSYNC_STORES7;
use super::layouts::Layout;
use super::traps::Trap;

impl Layout {
    /// The Wi-Fi battle's Custom Screen timer in this local wireless
    /// battle: its three Wi-Fi tests skipped as passed (r0 = 1). Both
    /// consoles run it, so both count the same 120 s from the same
    /// opening and press OK at 0 alike. Not merged; callers merge.
    pub(crate) fn wifi_timer_traps(&'static self) -> Vec<Trap> {
        self.code
            .wifi_timer
            .iter()
            .map(|&g| -> Trap {
                (
                    g.site,
                    Box::new(move |nds: &mut Nds| {
                        // Overlay 8 shares the address with others.
                        if g.resident(nds) {
                            nds.set_reg(0, 1);
                            nds.jump_here(g.target);
                        }
                    }),
                )
            })
            .collect()
    }

    /// The ARM7's traps that keep a connected pair's DS frame at 263
    /// lines (sim version 10).
    ///
    /// The wireless library's V-sync on the host console (a VAlarm at
    /// line 0xcb, `0x027e5f8c`) writes VCOUNT with its current value
    /// every 61 frames, repeating a line, and the client's catch-up
    /// alarm (`0x027e5db4`) follows it, up to 7 lines a frame. So once
    /// connected, a DS frame is 263 + 1/61 lines while a tick is 263,
    /// and where each console's battle step falls in the tick slides
    /// all match long, crossing the tick boundary every 268 s, where
    /// the alignment would see the pair a vblank apart; and a client
    /// whose catch-up kicks in slips a whole frame. Both consoles run
    /// the same cycles per tick here, so there is nothing to follow:
    /// skipping both stores keeps each console on a fixed line at every
    /// tick's end, and nothing in the battle depends on them (RE notes
    /// `docs/wireless_netcode.md`). The code is at the same address on
    /// all four builds; each store is checked before it is skipped, at
    /// its address and the main RAM mirror.
    pub(super) fn steady_frame_traps7() -> Vec<Trap> {
        VSYNC_STORES7
            .into_iter()
            .flat_map(|(at, code)| [(at, code), (at & !0x0040_0000, code)])
            .map(|(at, code)| {
                let trap: Trap = (
                    at,
                    Box::new(move |nds: &mut Nds| {
                        let pc = nds.arm7_pc();
                        if !nds.arm7_thumb() && nds.arm7_read32(pc) == code {
                            nds.arm7_jump(pc + 4);
                        }
                    }),
                );
                trap
            })
            .collect()
    }

    /// What every pair runs for its listener, on console `seat`, the
    /// ARM9's and the ARM7's: the sound traps ("No battle music", the
    /// app's or the pair's own choice), a viewer's with what it hides.
    /// Display and sound only, so they change no console's work.
    pub(crate) fn listener_traps(link: &mut Link, seat: usize) -> (Vec<Trap>, Vec<Trap>) {
        let music = link.battle_music_off();
        match link.spectator() {
            Some(hiding) => crate::spectator::traps(link.console(seat), seat, hiding, music),
            None => crate::spectator::sound_traps(link.console(seat), seat, None, music),
        }
    }
}
