//! Sounds left out of what the host hears: the sound engine followed
//! from a sound's request to its channels, and its traps.

use super::addrs::{addrs_of, in_ram, Addrs, IN_CUSTOM};
use super::traps::{count, Trap};
use sango_backend_melonds::Nds;
use sango_match::spectator::{self as item, Hiding};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// "No battle music": the consoles still play it, every note, and leave
/// its channels out of what they hand the host to play
/// ([`Nds::set_audio_host_mute`]), so it is this PC's alone and changes
/// no console's work. Read by the sound traps as they fire.
static NO_BATTLE_MUSIC: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Turn "No battle music" on or off, at once (from the next sound driver
/// pass, about 5 ms).
pub fn set_no_battle_music(on: bool) {
    NO_BATTLE_MUSIC.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn no_battle_music() -> bool {
    NO_BATTLE_MUSIC.load(std::sync::atomic::Ordering::Relaxed)
}

/// The Custom Screen opening: both consoles play it as the turn ends,
/// the same for both players, so it tells nothing (seen on a recorded RJ
/// US match: the first sound with battle +0x07 at 2 and the screen's step
/// at 0; the OK is 0x8a).
const SE_CUSTOM_OPEN: u32 = 0x185;

/// The Lock-On sounds: acquired (reticule), and every 10 frames while
/// the type's arrows show.
const SE_LOCK_ON: u32 = 0x178;
const SE_LOCK_ON_TYPE: u32 = 0x177;
/// `Sound_PlaySe`'s return (`pop {r4, pc}`), from its entry.
const PLAY_SE_END: u32 = 0x0c;

/// The sound engine, from a sound's request to its channels (RE notes
/// `docs/sound.md`). The ARM9's addresses are Thumb and the same in all
/// four builds, the ARM7's ARM and the same in all four too (its data is
/// [`Addrs::sound_work`]).
///
/// `Sound_PlaySe` only queues the request. The ARM9's sound thread takes
/// the queue in order, at the next frame's sound update, gives each sound
/// it starts one of 16 sequence players, and has the ARM7 prepare it
/// there; the ARM7 driver plays each note on a channel it takes then, and
/// sets the channel going in hardware at its next pass (about every 5 ms).
pub(super) mod snd {
    /// After the queue took a request: r0 the queue's count, or -1 when
    /// it was full (the request is dropped); r4 the request (+8 the
    /// sound's ID, u16).
    pub const QUEUED: u32 = 0x0200_1332;
    /// The sound thread starting the oldest request: r2 the sound's ID.
    pub const STARTING: u32 = 0x0200_186a;
    /// The engine's call of `SND_PrepareSeq`: r0 the player. A sound's
    /// start returns to [`PREPARE_FOR_SOUND`] (a Thumb return address);
    /// the music's and an unused path elsewhere.
    pub const PREPARE: u32 = 0x0200_1ad0;
    pub const PREPARE_FOR_SOUND: u32 = 0x0200_5a11;
    /// The music start handler's (`0x0200511c`, from `0x02005324`), r4
    /// the slot it took (its song at [`SLOT_SONG`]).
    pub const PREPARE_FOR_MUSIC: u32 = 0x0200_5329;
    /// [`Addrs::sound_manager`](super::Addrs) + this: the song its music
    /// slot 1 was last given, the battle's (u16). Every slot-1 call is
    /// the battle's (ov008: the theme from the battle setup record, the
    /// end cues 0x26/0x27/0x2a; ov044 one battle scene); the rest of the
    /// game plays slot 0. Seen on a recorded match: the
    /// themes 0x2e/0x2c/0x24 and the cues 0x26/0x2a, each prepared with
    /// its slot's song equal to this.
    pub const BATTLE_SONG: u32 = 0x180e;
    /// The ARM7 driver's command loop preparing a player for the ARM9
    /// (command 2): r0 the player. Commands run in the order sent.
    pub const ARM7_PREPARE: u32 = 0x0380_2018;
    /// `SND_UpdateExChannel`, the driver's pass's first step: where the
    /// channels the sequencer started at the last pass are set going in
    /// hardware, the ones with flag 0x08 in byte +3.
    pub const ARM7_UPDATE: u32 = 0x037f_f1c0;
    /// The ARM9 setting its own channels going (command 0x0c, streams):
    /// r5 the channels.
    pub const ARM7_START_TIMER: u32 = 0x0380_20f4;
    /// A sequencer's note channel: +0x48 this callback, +0x4c its track.
    pub const ARM7_SEQ_CALLBACK: u32 = 0x0380_0b38;
    pub const CHANNEL_SIZE: u32 = 0x54;
    pub const CHANNEL_FLAGS: u32 = 0x03;
    pub const CHANNEL_STARTING: u8 = 0x08;
    pub const CHANNEL_CALLBACK: u32 = 0x48;
    pub const CHANNEL_TRACK: u32 = 0x4c;
    /// Players: byte +0 bit 0 in use, +0x08 its 16 tracks' numbers (0xff
    /// none).
    pub const PLAYERS: u32 = 0x540;
    pub const PLAYER_SIZE: u32 = 0x24;
    pub const PLAYER_TRACKS: u32 = 0x08;
    pub const TRACKS: u32 = 0x780;
    pub const TRACK_SIZE: u32 = 0x40;
    pub const TRACK_COUNT: u32 = 32;

    /// The ARM9 engine's own records, read to take up from wherever a
    /// load put the console ([`super::Sounds::sync`]).
    ///
    /// The request queue: [`Addrs::sound_engine`](super::Addrs) − this
    /// points to it, +0 the requests waiting, newest first, each linked
    /// at +0x20 to the one before it; a request's +0 its command, +4
    /// group << 16 | sound ID. At most 32.
    pub const QUEUE_HEADER: u32 = 0x0c;
    pub const QUEUE_NODES: usize = 32;
    pub const REQUEST_NEXT: u32 = 0x20;
    pub const REQUEST_COMMAND: u32 = 0x00;
    pub const REQUEST_SOUND: u32 = 0x04;
    /// The command of a sound's start, the requests [`QUEUED`] and
    /// [`STARTING`] see.
    pub const START_SOUND: u32 = 0x18;
    /// The work area at [`Addrs::sound_engine`](super::Addrs) +8: its 16
    /// slots of 0x4c from +0x14f4, +2 the sound's ID (u16), +4 the kind
    /// (u32, 1 a sound, 0 music, 3 free), +0x30 the slot's player (u8).
    pub const ENGINE_WORK: u32 = 0x08;
    pub const SLOTS: u32 = 0x14f4;
    pub const SLOT_SIZE: u32 = 0x4c;
    pub const SLOT_SOUND: u32 = 0x02;
    pub const SLOT_KIND: u32 = 0x04;
    pub const SLOT_KIND_SOUND: u32 = 1;
    pub const SLOT_KIND_MUSIC: u32 = 0;
    /// A music slot's song (u16; a sound's slot has its ID at +2).
    pub const SLOT_SONG: u32 = 0x00;
    pub const SLOT_PLAYER: u32 = 0x30;
}

/// Which sounds console `seat` leaves out of what the host hears: for a
/// live match's viewer (`hiding`), the Custom Screen's while it is open
/// (but its opening) and the Lock-On's; and with "No battle music" on,
/// the battle's music.
struct SoundRule {
    seat: usize,
    a: &'static Addrs,
    hiding: Option<Arc<Hiding>>,
    /// The pair's own battle music choice, over the app's setting
    /// ([`sango_backend_melonds::Link::set_battle_music_off`]).
    music: Option<bool>,
}

impl SoundRule {
    fn music_off(&self) -> bool {
        self.music.unwrap_or_else(no_battle_music)
    }

    fn hides(&self, nds: &mut Nds, se: u32) -> bool {
        let Some(h) = &self.hiding else { return false };
        (h.hides(self.seat, item::CUSTOM_SCREEN) && nds.read8(self.a.battle + 0x07) == IN_CUSTOM && se != SE_CUSTOM_OPEN)
            || (h.hides(self.seat, item::LOCK_ON) && se == SE_LOCK_ON)
            || (h.hides(self.seat, item::LOCK_ON_TYPE) && se == SE_LOCK_ON_TYPE)
    }

    /// Whether the song `song` is hidden: "No battle music" is on and it
    /// is the battle's (the music manager's slot 1 song: the battle's
    /// theme and its end cues, whatever a Mod makes them).
    fn hides_music(&self, nds: &mut Nds, song: u16) -> bool {
        self.music_off() && song != 0xffff && song == nds.read16(self.a.sound_manager + snd::BATTLE_SONG)
    }
}

/// What a console's sound traps know, host-side (see [`snd`]): which
/// requests, players and channels are a hidden sound's.
struct Sounds {
    rule: SoundRule,
    /// The console's loads when this was last right ([`Nds::loads`]).
    loads: Option<u64>,
    /// The `Sound_PlaySe` under way: its sound's ID, hidden or not.
    asking: Option<(u16, bool)>,
    /// The requests queued, oldest first: sound ID, hidden or not.
    queued: VecDeque<(u16, bool)>,
    /// Whether the request the sound thread is starting is hidden.
    starting: Option<bool>,
    /// Players the ARM9 prepared and the ARM7 has not yet, in order:
    /// player, hidden or not.
    prepared: VecDeque<(u8, bool)>,
    /// The players playing a hidden sound (bit n = player n).
    players: u16,
    /// The channels muted (bit n = channel n).
    channels: u16,
    /// ARM7 passes left in which what a load left half done (a request
    /// on its way into the queue, one the sound thread had taken, a
    /// player the ARM7 had still to prepare) is judged from the engine's
    /// records.
    unsure: u8,
    /// The newest request waiting when the queue was last read
    /// ([`Sounds::sync`]).
    head_at_sync: Option<u32>,
    /// "No battle music" as last seen: a change takes everything up
    /// again from the engine's records ([`Sounds::sync`]), so a song
    /// already playing goes quiet (or comes back) at once.
    music_off: bool,
}

/// More than any frame queues; past it the oldest go (they were dropped).
const SOUNDS_QUEUE_CAP: usize = 64;
/// More than a frame's (a pass about every 5.2 ms): the commands a load
/// leaves on their way to the ARM7 are taken by then.
const UNSURE_PASSES: u8 = 8;

impl Sounds {
    fn new(rule: SoundRule) -> Self {
        let music_off = rule.music_off();
        Self {
            rule,
            loads: None,
            asking: None,
            queued: VecDeque::new(),
            starting: None,
            prepared: VecDeque::new(),
            players: 0,
            channels: 0,
            unsure: 0,
            head_at_sync: None,
            music_off,
        }
    }

    /// A load put the console somewhere else (or the traps are new):
    /// take up from what the engine's records say, judged as of now.
    fn sync(&mut self, nds: &mut Nds) {
        let loads = nds.loads();
        let music_off = self.rule.music_off();
        if self.loads == Some(loads) && self.music_off == music_off {
            return;
        }
        self.music_off = music_off;
        self.loads = Some(loads);
        self.asking = None;
        self.starting = None;
        self.prepared.clear();
        self.unsure = UNSURE_PASSES;
        self.queued = self.waiting(nds);
        self.head_at_sync = self.queue_head(nds);
        self.players = 0;
        for player in 0..16 {
            if self.slot_hidden(nds, player) {
                self.players |= 1 << player;
            }
        }
        let work = self.rule.a.sound_work;
        let mut channels = 0;
        for chan in 0..16 {
            if self.hidden_note(nds, work, work + chan * snd::CHANNEL_SIZE) {
                channels |= 1 << chan;
            }
        }
        self.channels = channels;
        nds.set_audio_host_mute(channels);
    }

    /// The newest request waiting in the engine's queue, if any.
    fn queue_head(&self, nds: &mut Nds) -> Option<u32> {
        let queue = nds.read32(self.rule.a.sound_engine - snd::QUEUE_HEADER);
        Some(nds.read32(queue)).filter(|&node| in_ram(queue) && in_ram(node))
    }

    /// The sounds' starts waiting in the engine's queue, oldest first.
    fn waiting(&self, nds: &mut Nds) -> VecDeque<(u16, bool)> {
        let mut waiting = VecDeque::new();
        let Some(mut node) = self.queue_head(nds) else { return waiting };
        for _ in 0..snd::QUEUE_NODES {
            if !in_ram(node) {
                break;
            }
            if nds.read32(node + snd::REQUEST_COMMAND) == snd::START_SOUND {
                let se = nds.read16(node + snd::REQUEST_SOUND);
                waiting.push_front((se, self.rule.hides(nds, se as u32)));
            }
            node = nds.read32(node + snd::REQUEST_NEXT);
        }
        waiting
    }

    /// Whether the engine's slot for `player` holds a hidden sound (or
    /// hidden music).
    fn slot_hidden(&self, nds: &mut Nds, player: u8) -> bool {
        let work = nds.read32(self.rule.a.sound_engine + snd::ENGINE_WORK);
        if !in_ram(work) {
            return false;
        }
        (0..16).map(|i| work + snd::SLOTS + i * snd::SLOT_SIZE).any(|slot| {
            nds.read8(slot + snd::SLOT_PLAYER) == player
                && match nds.read32(slot + snd::SLOT_KIND) {
                    snd::SLOT_KIND_SOUND => {
                        let se = nds.read16(slot + snd::SLOT_SOUND) as u32;
                        self.rule.hides(nds, se)
                    }
                    snd::SLOT_KIND_MUSIC => {
                        let song = nds.read16(slot + snd::SLOT_SONG);
                        self.rule.hides_music(nds, song)
                    }
                    _ => false,
                }
        })
    }

    fn mute(&mut self, nds: &mut Nds, channels: u16) {
        if channels != self.channels {
            self.channels = channels;
            nds.set_audio_host_mute(channels);
        }
    }

    /// Whether the channel at `ch` plays a note of a hidden player's
    /// sequence (its track one of the player's).
    fn hidden_note(&self, nds: &mut Nds, work: u32, ch: u32) -> bool {
        if self.players == 0 || nds.arm7_read32(ch + snd::CHANNEL_CALLBACK) != snd::ARM7_SEQ_CALLBACK {
            return false;
        }
        let tracks = work + snd::TRACKS;
        let track = nds.arm7_read32(ch + snd::CHANNEL_TRACK).wrapping_sub(tracks);
        if track % snd::TRACK_SIZE != 0 || track / snd::TRACK_SIZE >= snd::TRACK_COUNT {
            return false;
        }
        let track = (track / snd::TRACK_SIZE) as u8;
        (0..16).filter(|p| self.players & 1 << p != 0).any(|p| {
            let player = work + snd::PLAYERS + p * snd::PLAYER_SIZE;
            nds.arm7_read8(player) & 1 != 0
                && (0..16).any(|t| nds.arm7_read8(player + snd::PLAYER_TRACKS + t) == track)
        })
    }
}

/// The sound traps on console `seat`, the ARM9's and the ARM7's, for
/// every pair a walk leaves (match, training, replay, viewer): what this
/// PC hears of its consoles, sound by sound. `hiding` is a viewer's;
/// "No battle music" is every pair's ([`set_no_battle_music`]), or the
/// pair's own choice in `music` (a replay export's). Installed
/// whatever the settings, so every pair runs the same traps, and each
/// checks the settings as it fires.
pub fn sound_traps(nds: &mut Nds, seat: usize, hiding: Option<Arc<Hiding>>, music: Option<bool>) -> (Vec<Trap>, Vec<Trap>) {
    let Some(a) = addrs_of(nds) else { return (Vec::new(), Vec::new()) };
    // The card class is covered on screen alone ([`Filter`]): giving
    // every class square Standard's frame changed their animation's work.

    // Sounds: the Custom Screen's while it is open (but its opening),
    // and the Lock-On's. Played as they are, every one: the console only
    // leaves a hidden sound's channels out of what it lets the viewer
    // hear ([`Nds::set_audio_host_mute`]), so it does the same work for
    // it. The traps follow each request through the engine to the
    // channels that play it ([`snd`]).
    let sounds = Arc::new(Mutex::new(Sounds::new(SoundRule { seat, a, hiding, music })));
    let traps: Vec<Trap> = vec![
        play_se_trap(a, sounds.clone()),
        play_se_end_trap(a, sounds.clone()),
        queued_trap(sounds.clone()),
        starting_trap(sounds.clone()),
        prepare_trap(sounds.clone()),
    ];
    let traps7: Vec<Trap> = vec![
        arm7_prepare_trap(sounds.clone()),
        arm7_update_trap(a.sound_work, sounds.clone()),
        arm7_start_timer_trap(sounds),
    ];
    (traps, traps7)
}

/// `Sound_PlaySe`'s entry: the sound asked for, hidden or not.
fn play_se_trap(a: &'static Addrs, s: Arc<Mutex<Sounds>>) -> Trap {
    (
        a.sound_play_se,
        Box::new(move |nds: &mut Nds| {
            // r0 is the sound object, r1 the sound's ID, r3 its volume
            // (0x7f from nearly every caller).
            let se = nds.reg(1);
            let mut s = s.lock().unwrap();
            s.sync(nds);
            let hidden = s.rule.hides(nds, se);
            if hidden {
                count(2);
            }
            s.asking = Some((se as u16, hidden));
        }),
    )
}

/// `Sound_PlaySe`'s return: the request asked for is done with.
///
/// A request the queue never takes (the same sound twice in a frame,
/// a full queue) leaves nothing behind.
fn play_se_end_trap(a: &'static Addrs, s: Arc<Mutex<Sounds>>) -> Trap {
    (
        a.sound_play_se + PLAY_SE_END,
        Box::new(move |_: &mut Nds| s.lock().unwrap().asking = None),
    )
}

/// The queue taking a request ([`snd::QUEUED`]): queued, hidden or not.
fn queued_trap(s: Arc<Mutex<Sounds>>) -> Trap {
    (
        snd::QUEUED,
        Box::new(move |nds: &mut Nds| {
            let mut s = s.lock().unwrap();
            s.sync(nds);
            let asking = s.asking.take();
            if nds.reg(0) != u32::MAX {
                let request = nds.reg(4);
                let se = nds.read16(request + 8);
                let hidden = match asking {
                    Some(asking) => asking == (se, true),
                    // A load inside `Sound_PlaySe` (or the traps new
                    // there): judged now, unless the queue as read then
                    // held this request already.
                    None if s.unsure > 0 => {
                        if s.head_at_sync.is_some() && s.head_at_sync == s.queue_head(nds) {
                            return;
                        }
                        s.rule.hides(nds, se as u32)
                    }
                    None => false,
                };
                s.queued.push_back((se, hidden));
                if s.queued.len() > SOUNDS_QUEUE_CAP {
                    s.queued.pop_front();
                }
            }
        }),
    )
}

/// The sound thread starting the oldest request ([`snd::STARTING`]).
fn starting_trap(s: Arc<Mutex<Sounds>>) -> Trap {
    (
        snd::STARTING,
        Box::new(move |nds: &mut Nds| {
            let mut s = s.lock().unwrap();
            let s = &mut *s;
            s.sync(nds);
            // The queue goes in order; requests it dropped since (a
            // stop clears some) are passed over.
            let se = nds.reg(2) as u16;
            s.starting = Some(match s.queued.iter().position(|&(x, _)| x == se) {
                Some(i) => s.queued.drain(..=i).last().is_some_and(|(_, hidden)| hidden),
                None => s.unsure > 0 && s.rule.hides(nds, se as u32),
            });
        }),
    )
}

/// The ARM9 preparing a player ([`snd::PREPARE`]), for a sound or the
/// music.
fn prepare_trap(s: Arc<Mutex<Sounds>>) -> Trap {
    (
        snd::PREPARE,
        Box::new(move |nds: &mut Nds| {
            let mut s = s.lock().unwrap();
            s.sync(nds);
            let player = (nds.reg(0) & 0x0f) as u8;
            let hidden = match nds.reg(14) {
                snd::PREPARE_FOR_SOUND => match s.starting.take() {
                    Some(hidden) => hidden,
                    None => s.unsure > 0 && s.slot_hidden(nds, player),
                },
                // The music's start: r4 its slot, the song at +0, given
                // it before this; the song judged from RAM alone.
                snd::PREPARE_FOR_MUSIC => {
                    let slot = nds.reg(4);
                    let song = nds.read16(slot + snd::SLOT_SONG);
                    s.rule.hides_music(nds, song)
                }
                _ => false,
            };
            s.prepared.push_back((player, hidden));
            if s.prepared.len() > SOUNDS_QUEUE_CAP {
                s.prepared.pop_front();
            }
        }),
    )
}

/// The ARM7 driver preparing a player ([`snd::ARM7_PREPARE`]): the
/// player hidden or not.
fn arm7_prepare_trap(s: Arc<Mutex<Sounds>>) -> Trap {
    (
        snd::ARM7_PREPARE,
        Box::new(move |nds: &mut Nds| {
            let mut s = s.lock().unwrap();
            let s = &mut *s;
            s.sync(nds);
            let player = (nds.arm7_reg(0) & 0x0f) as u8;
            // A player prepared before a load is judged from its slot.
            let hidden = match s.prepared.iter().position(|&(p, _)| p == player) {
                Some(i) => s.prepared.drain(..=i).last().is_some_and(|(_, hidden)| hidden),
                None => s.unsure > 0 && s.slot_hidden(nds, player),
            };
            if hidden {
                s.players |= 1 << player;
            } else {
                s.players &= !(1 << player);
            }
        }),
    )
}

/// The ARM7 driver's pass ([`snd::ARM7_UPDATE`]), its channels at
/// `work`: the channels set going muted or not.
///
/// A channel is its sound's from its start to its next one, release
/// included (a stopped sequence's notes fade on with no owner).
fn arm7_update_trap(work: u32, s: Arc<Mutex<Sounds>>) -> Trap {
    (
        snd::ARM7_UPDATE,
        Box::new(move |nds: &mut Nds| {
            let mut s = s.lock().unwrap();
            s.sync(nds);
            s.unsure = s.unsure.saturating_sub(1);
            let mut channels = s.channels;
            for chan in 0..16 {
                let ch = work + chan * snd::CHANNEL_SIZE;
                if nds.arm7_read8(ch + snd::CHANNEL_FLAGS) & snd::CHANNEL_STARTING != 0 {
                    if s.hidden_note(nds, work, ch) {
                        channels |= 1 << chan;
                    } else {
                        channels &= !(1 << chan);
                    }
                }
            }
            s.mute(nds, channels);
        }),
    )
}

/// The ARM9 setting its own channels going ([`snd::ARM7_START_TIMER`]):
/// those unmuted.
fn arm7_start_timer_trap(s: Arc<Mutex<Sounds>>) -> Trap {
    (
        snd::ARM7_START_TIMER,
        Box::new(move |nds: &mut Nds| {
            let mut s = s.lock().unwrap();
            s.sync(nds);
            let channels = s.channels & !(nds.arm7_reg(5) as u16);
            s.mute(nds, channels);
        }),
    )
}
