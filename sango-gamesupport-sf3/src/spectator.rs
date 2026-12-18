//! Hiding a player's secrets from live spectators, on the viewer's pair
//! only: what [`sango_match::spectator::Hiding`] keeps from viewers.
//!
//! From RE notes `docs/spectator_hiding.md` and `docs/sound.md` (all four
//! builds). Every piece is display or sound alone, because the viewer's
//! emulation must stay the match's, and that takes the same work as well
//! as the same data: the consoles must spend the same cycles as the
//! players' do. A frame that ends sooner can end a tick sooner, and the
//! console then reads its buttons a tick early. Skipping the Lock-On
//! sound did that once on a card's use (a 2026-12-06 match: one battle
//! frame a tick early, a different press read, a different battle for the
//! rest of the match), and a Custom Screen timer kept counting did it on
//! another. So every piece leaves the console's work exactly as it was,
//! checked with each console's cycle count at every battle frame's pad
//! read and at its end, the viewer's pair against a plain one over whole
//! recorded matches with everything hidden:
//! - edits of the frames the viewer is shown ([`Filter`]): the Custom
//!   Screen blanked, the top screen's banner kept blinking and the
//!   timer's digits shown once its player is done with the Custom Screen
//!   (the banner in video memory and the game's map copy, which only
//!   drawing reads; the digits painted from the other console's), the
//!   card bar, the class squares and the Noise number covered.
//! - what the emulator leaves out of what the viewer gets, and of nothing
//!   else: a hidden sound's channels, muted in the audio alone
//!   ([`Nds::set_audio_host_mute`], from traps that follow each request
//!   to its channels), and a Lock-On marker's polygons, left out of the
//!   picture alone ([`Nds::set_hidden_gx_host_tags`]).
//!
//! Not exact, and so not used: a sound played at volume 0 or 1 (the sound
//! driver's work follows the volume), a marker's draw sent no geometry, a
//! frame of a class square's animation, any skipped call, a whole HUD
//! function (some call the battle's second RNG, whose output goes into
//! the link record), a sprite's "show" (hiding the Noise number's digits
//! that way changed the second RNG's draws).
//!
//! Each console draws only its own player's Custom Screen, hand, Noise
//! number and Lock-On, so console `n` is player `n`'s and follows
//! player `n`'s setting.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use sango_backend_melonds::{Link, Nds};
use sango_match::spectator::{self as item, Hiding};

pub type Trap = (u32, Box<dyn FnMut(&mut Nds)>);

/// How often each trap has hidden something, for checks and diagnostics:
/// Lock-On reticule draws, Lock-On arrow draws, sounds, and the frames
/// whose class squares were covered.
static HIDDEN: [std::sync::atomic::AtomicU32; 4] = [const { std::sync::atomic::AtomicU32::new(0) }; 4];

/// See [`HIDDEN`]: (reticule draws, arrow draws, sounds, class frames).
pub fn hidden_counts() -> [u32; 4] {
    HIDDEN.each_ref().map(|c| c.load(std::sync::atomic::Ordering::Relaxed))
}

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

fn count(i: usize) {
    HIDDEN[i].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// One build's addresses (`docs/spectator_hiding.md`'s table).
struct Addrs {
    /// Battle object: +0x00 1 while fighting, +0x07 2 while this
    /// console's Custom Screen is open, +0x0a this console's side.
    battle: u32,
    /// Custom Screen object: +0x04 == 2 && +0x05 == 2 once OK is pressed.
    custom: u32,
    sound_play_se: u32,
    /// The ARM7 sound driver's work area (`SNDi_Work`, in ARM7 memory):
    /// 16 channels of 0x54 bytes, then 16 players of 0x24 from +0x540,
    /// then 32 tracks of 0x40 from +0x780. The same for both carts of a
    /// region; US's 0x1c8 further on.
    sound_work: u32,
    /// The ARM9 sound engine's globals: +8 its work area, which holds the
    /// 16 sound slots ([`snd::SLOTS`]); the request queue's header just
    /// before ([`snd::QUEUE_HEADER`]).
    sound_engine: u32,
    /// `gSoundManager`, the game's music manager: +0x180c + 2 n the song
    /// its music slot n was last given (u16, 0xffff none), written before
    /// the song's request is queued. Battles play theirs in slot 1
    /// ([`snd::BATTLE_SONG`]).
    sound_manager: u32,
    /// The Lock-On markers' class vtable.
    marker_vtable: u32,
    /// Object handle table: handle * 8 -> object.
    handles: u32,
    /// The ov157 NNS model draw (ARM): r1 = render object = model +0x7c.
    /// Every model is drawn through it, the Lock-On markers included.
    model_draw: u32,
    /// Player objects, by slot (pointers).
    players: u32,
    /// HUD object: the current card's ID at +0x798 (u16).
    hud: u32,
    /// `gBattleCards`: 16 bytes per card from ID 1, class in byte 0's
    /// low 2 bits (0/1 Standard, 2 Mega, 3 Giga).
    cards: u32,
    /// The card bar's name font's header (static ARM9 data): u8 width,
    /// u8 height, u16 glyph count, u32 glyph table (8 bytes a glyph: u16
    /// code, u8 width, u8 0, u32 4bpp bitmap, sorted by code).
    font: u32,
    /// Where the game keeps background 3's map in main memory, copied to
    /// video memory every battle step: RJ US's and BA JP's seen, RJ JP's
    /// and BA US's by the same shift as between the other builds' (unseen,
    /// so checked against video memory before use, and looked for near
    /// there, [`find_shadow`]).
    bg3_shadow: u32,
    bg3_shadow_seen: bool,
}

const US_RJ: Addrs = Addrs {
    battle: 0x021897ac,
    custom: 0x02192a44,
    sound_play_se: 0x0201add0,
    sound_work: 0x0380_7ee0,
    sound_engine: 0x020e_8f34,
    sound_manager: 0x0210_691c,
    marker_vtable: 0x02183900,
    handles: 0x0219604c,
    model_draw: 0x01ffa81c,
    players: 0x0219_5ef4,
    hud: 0x021909d0,
    cards: 0x020d18e4,
    font: 0x020e27f4,
    bg3_shadow: 0x020f136c,
    bg3_shadow_seen: true,
};
const US_BA: Addrs = Addrs {
    battle: 0x0218978c,
    custom: 0x02192a24,
    sound_play_se: 0x0201add0,
    sound_work: 0x0380_7ee0,
    sound_engine: 0x020e_8f14,
    sound_manager: 0x0210_68fc,
    marker_vtable: 0x021838e0,
    handles: 0x0219602c,
    model_draw: 0x01ffa81c,
    players: 0x0219_5ed4,
    hud: 0x021909b0,
    cards: 0x020d18cc,
    font: 0x020e27d4,
    bg3_shadow: 0x020f134c,
    bg3_shadow_seen: false,
};
const JP_RJ: Addrs = Addrs {
    battle: 0x021832cc,
    custom: 0x0218c35c,
    sound_play_se: 0x0201ad94,
    sound_work: 0x0380_7d18,
    sound_engine: 0x020e_2f74,
    sound_manager: 0x0210_08dc,
    marker_vtable: 0x0217d41c,
    handles: 0x0218f93c,
    model_draw: 0x01ffa7dc,
    players: 0x0218_f7e4,
    hud: 0x0218a2e8,
    cards: 0x020ca93c,
    font: 0x020db870,
    bg3_shadow: 0x020eb3ac,
    bg3_shadow_seen: false,
};
const JP_BA: Addrs = Addrs {
    battle: 0x0218328c,
    custom: 0x0218c31c,
    sound_play_se: 0x0201ad94,
    sound_work: 0x0380_7d18,
    sound_engine: 0x020e_2f54,
    sound_manager: 0x0210_08bc,
    marker_vtable: 0x0217d3dc,
    handles: 0x0218f8fc,
    model_draw: 0x01ffa7dc,
    players: 0x0218_f7a4,
    hud: 0x0218a2a8,
    cards: 0x020ca924,
    font: 0x020db850,
    bg3_shadow: 0x020eb38c,
    bg3_shadow_seen: true,
};

const HEADER_GAME_CODE: u32 = 0x027f_fe0c;

fn addrs_of(nds: &mut Nds) -> Option<&'static Addrs> {
    match &nds.read32(HEADER_GAME_CODE).to_le_bytes() {
        b"CRRE" => Some(&US_RJ),
        b"CRBE" => Some(&US_BA),
        b"CRRJ" => Some(&JP_RJ),
        b"CRBJ" => Some(&JP_BA),
        _ => None,
    }
}

/// This console's player has pressed OK on the Custom Screen: the
/// Custom Screen object's step 2 with sub-step 2 for a moment, then 7
/// until it closes. Only meaningful while the Custom Screen is open.
pub(crate) fn custom_ok_pressed(nds: &mut Nds) -> bool {
    let Some(a) = addrs_of(nds) else { return false };
    let step = nds.read8(a.custom + 0x04);
    step == 7 || (step == 2 && nds.read8(a.custom + 0x05) == 2)
}

const FIGHTING: u8 = 1;
/// The battle over (a player deleted): both consoles keep the battle's
/// screens up for about 220 ticks, until the results, the touch screen's
/// Custom Screen with the next cards and the top screen's Noise number
/// (and the bar, its first few frames) included (battle +0x00, seen on
/// a recorded match).
const BATTLE_OVER: u8 = 2;
const IN_CUSTOM: u8 = 2;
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
mod snd {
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

/// Player object -> its hand object; hand +0x0a the reticule's handle,
/// +0x0b the arrows'; object +0xa0 its model instance.
const PLAYER_HAND: u32 = 0x15c;
const HAND_RETICULE: u32 = 0x0a;
const HAND_ARROWS: u32 = 0x0b;
const OBJ_MODEL: u32 = 0xa0;
const RENDER_OBJ: u32 = 0x7c;
/// The model draw's one return (`pop {r4, r5, r6, pc}`), from its entry,
/// in all four builds: every geometry command a model sends goes
/// straight into the geometry FIFO between the two (no command buffer in
/// battle, seen on recorded JP matches).
const MODEL_DRAW_END: u32 = 0x1bc;
/// The emulator's host tags on a Lock-On marker's geometry commands and
/// so its polygons ([`Nds::set_gx_host_tag`]), one per marker.
const TAG_RETICULE: u8 = 1;
const TAG_ARROWS: u8 = 2;
/// The geometry a viewer's jump brought, which never had the host's tags
/// (the players' consoles draw the markers): [`Filter::restored`].
const TAG_LOADED: u8 = 4;

/// The tags console `seat` leaves out of the picture: a hidden marker's,
/// and while either is hidden what a jump brought ([`TAG_LOADED`]).
fn hidden_tags(hiding: &Hiding, seat: usize) -> u8 {
    let reticule = hiding.hides(seat, item::LOCK_ON);
    let arrows = hiding.hides(seat, item::LOCK_ON_TYPE);
    (if reticule { TAG_RETICULE } else { 0 })
        | (if arrows { TAG_ARROWS } else { 0 })
        | (if reticule || arrows { TAG_LOADED } else { 0 })
}

fn in_ram(p: u32) -> bool {
    (0x0200_0000..0x0240_0000).contains(&p)
}

/// The local player's object on this console (its side is battle +0x0a).
fn local_player(nds: &mut Nds, a: &Addrs) -> Option<u32> {
    let side = nds.read8(a.battle + 0x0a) & 1;
    for slot in 0..2 {
        let obj = nds.read32(a.players + 4 * slot);
        if in_ram(obj) && nds.read8(obj + 0x28) & 1 == side {
            return Some(obj);
        }
    }
    None
}

/// Whether `model` is the Lock-On marker at `field` of the local
/// player's hand.
fn is_marker(nds: &mut Nds, a: &Addrs, field: u32, model: u32) -> bool {
    // Only +0xa0: +0x1e4 often holds the other marker's model, so
    // matching it would hide the arrows with the reticule (or back).
    marker_obj(nds, a, field).is_some_and(|obj| nds.read32(obj + OBJ_MODEL) == model)
}

/// The Lock-On marker object at `field` of the local player's hand, if
/// one stands.
fn marker_obj(nds: &mut Nds, a: &Addrs, field: u32) -> Option<u32> {
    let player = local_player(nds, a)?;
    let hand = nds.read32(player + PLAYER_HAND);
    if !in_ram(hand) {
        return None;
    }
    let handle = nds.read8(hand + field) as u32;
    if handle == 0 || handle == 0xff {
        return None;
    }
    let obj = nds.read32(a.handles + handle * 8);
    if !in_ram(obj) || nds.read32(obj) != a.marker_vtable {
        return None;
    }
    Some(obj)
}

/// The viewer pair's traps on console `seat` (player `seat`), the ARM9's
/// and the ARM7's, to join the standing sets the walk leaves. Each checks
/// `hiding` as it fires, so a changed setting takes effect at once (on
/// sounds from their next start).
pub fn traps(nds: &mut Nds, seat: usize, hiding: Arc<Hiding>, music: Option<bool>) -> (Vec<Trap>, Vec<Trap>) {
    let Some(a) = addrs_of(nds) else { return (Vec::new(), Vec::new()) };
    let (mut traps, traps7) = sound_traps(nds, seat, Some(hiding.clone()), music);
    traps.extend(marker_traps(a, seat, hiding));
    (traps, traps7)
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
    let mut traps: Vec<Trap> = Vec::new();

    // The card class is covered on screen alone ([`Filter`]): giving
    // every class square Standard's frame changed their animation's work.

    // Sounds: the Custom Screen's while it is open (but its opening),
    // and the Lock-On's. Played as they are, every one: the console only
    // leaves a hidden sound's channels out of what it lets the viewer
    // hear ([`Nds::set_audio_host_mute`]), so it does the same work for
    // it. The traps follow each request through the engine to the
    // channels that play it ([`snd`]).
    let sounds = Arc::new(Mutex::new(Sounds::new(SoundRule { seat, a, hiding, music })));
    let s = sounds.clone();
    traps.push((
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
    ));
    // A request the queue never takes (the same sound twice in a frame,
    // a full queue) leaves nothing behind.
    let s = sounds.clone();
    traps.push((
        a.sound_play_se + PLAY_SE_END,
        Box::new(move |_: &mut Nds| s.lock().unwrap().asking = None),
    ));
    let s = sounds.clone();
    traps.push((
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
    ));
    let s = sounds.clone();
    traps.push((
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
    ));
    let s = sounds.clone();
    traps.push((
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
    ));

    let mut traps7: Vec<Trap> = Vec::new();
    let s = sounds.clone();
    traps7.push((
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
    ));
    // A channel is its sound's from its start to its next one, release
    // included (a stopped sequence's notes fade on with no owner).
    let work = a.sound_work;
    let s = sounds.clone();
    traps7.push((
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
    ));
    let s = sounds;
    traps7.push((
        snd::ARM7_START_TIMER,
        Box::new(move |nds: &mut Nds| {
            let mut s = s.lock().unwrap();
            s.sync(nds);
            let channels = s.channels & !(nds.arm7_reg(5) as u16);
            s.mute(nds, channels);
        }),
    ));
    (traps, traps7)
}

/// A viewer's Lock-On marker traps on console `seat`.
fn marker_traps(a: &'static Addrs, seat: usize, hiding: Arc<Hiding>) -> Vec<Trap> {
    let mut traps: Vec<Trap> = Vec::new();

    // The Lock-On markers (3D models), drawn as the game draws them, all
    // their work done and every command sent: the emulator tags what each
    // marker's draw sends and leaves those polygons out of the picture
    // alone ([`Nds::set_hidden_gx_host_tags`]). They only stand on the
    // console of the player locking on, so they are that player's. The
    // BREAK effect is another object and still draws.
    let h = hiding;
    traps.push((
        a.model_draw,
        Box::new(move |nds: &mut Nds| {
            let hidden = hidden_tags(&h, seat);
            nds.set_hidden_gx_host_tags(hidden);
            let hide_reticule = hidden & TAG_RETICULE != 0;
            let hide_arrows = hidden & TAG_ARROWS != 0;
            let drawing = nds.reg(1).wrapping_sub(RENDER_OBJ);
            let tag = if !in_ram(drawing) {
                0
            } else if is_marker(nds, a, HAND_RETICULE, drawing) {
                if hide_reticule {
                    count(0);
                }
                TAG_RETICULE
            } else if is_marker(nds, a, HAND_ARROWS, drawing) {
                if hide_arrows {
                    count(1);
                }
                TAG_ARROWS
            } else {
                0
            };
            nds.set_gx_host_tag(tag);
        }),
    ));
    traps.push((
        a.model_draw + MODEL_DRAW_END,
        Box::new(|nds: &mut Nds| nds.set_gx_host_tag(0)),
    ));
    traps
}

/// Native screen size.
const W: usize = 256;
const H: usize = 192;
/// The top screen's "MORE n TURN" banner: background 3's map, rows 0-1,
/// columns 9-22 (its tiles from 0x60, palette 14; a done player's
/// "CUSTOMIZING" takes the same tile slots with its own graphics, in
/// palette 5, and its plate). Unlit, those entries are 0.
const BANNER_MAP_COLS: std::ops::Range<u32> = 9..23;
const BANNER_MAP_ROWS: u32 = 2;
/// The banner on screen, "CUSTOMIZING"'s plate included (x 81..175,
/// y 3..14).
const BANNER_RECT: Rect = Rect { x: 81, y: 3, w: 95, h: 12 };
/// The banner and the rows the game's letters spill into when they
/// land under a lit cover (x 72..183, y 0..15; the timer starts at y 16).
const BANNER_PASTE_RECT: Rect = Rect { x: 72, y: 0, w: 112, h: 16 };
/// The Custom Screen object's counter, +1 every battle step (30 a
/// second): "MORE n TURN" (and "CUSTOMIZING") is lit while bit 4 is set,
/// on screen 3 ticks after the counter (checked on every tick of a
/// recorded match). At OK it holds, then counts on 57 ticks behind where
/// it was going (all 10 OKs in 6 recorded matches): 28 counts behind on
/// the ticks it counts, 29 on the others.
const CUSTOM_COUNTER: u32 = 0x30;
const OK_HOLD_COUNTS: u8 = 28;
const COUNTER_TO_SCREEN_TICKS: usize = 3;
/// The inside of the "BATTLECARD" bar at the top screen's bottom, one
/// flat colour when the hand is empty: per row, its first and last x.
/// Rows 172..183 are the bar, 184..189 the tab above the label. The
/// class squares, the card's picture, name and damage are drawn only
/// over it (x 47..215, and the picture down to 187 in the tab; squares
/// further left while cards are being picked).
const BAR_INSIDE: [(usize, usize, usize); 18] = [
    (172, 10, 249),
    (173, 9, 249),
    (174, 8, 249),
    (175, 7, 249),
    (176, 6, 249),
    (177, 5, 249),
    (178, 5, 249),
    (179, 5, 249),
    (180, 5, 248),
    (181, 5, 247),
    (182, 5, 246),
    (183, 5, 245),
    (184, 67, 112),
    (185, 68, 111),
    (186, 69, 110),
    (187, 70, 109),
    (188, 71, 108),
    (189, 72, 107),
];
/// The bar's top border rows (168..171), each one colour across: a
/// name's marks above its letters (a JP name's dakuten) reach into them.
const BAR_BORDER_ROWS: std::ops::Range<usize> = 168..172;
const BAR_BORDER_FROM_X: usize = 10;
const BAR_BORDER_TO_X: usize = 248;
/// Where each border row's colour is read: never drawn over.
const BAR_BORDER_SAMPLE_X: usize = 12;
/// Where the inside's colour is read: never drawn over.
const BAR_SAMPLE: (usize, usize) = (5, 179);
/// The bar is on screen when the inside's colour is also at its right
/// end and at the tab, and the border left of it differs.
const BAR_CHECKS: [(usize, usize); 2] = [(249, 172), (90, 189)];
const BAR_BORDER: (usize, usize) = (4, 179);
/// The class squares' part of the bar ends here; the card's picture,
/// name and damage start right of it (x 81).
const SQUARES_END_X: usize = 77;
/// The bar's rows, all of them.
const BAR_ROWS: std::ops::Range<usize> = 168..192;
/// The current card's picture (20x15). The class squares count the
/// cards behind it, so with only the count shown it stands as a blank
/// card of its class (white while the class is hidden): the project
/// owner's own art, in the class squares' colours.
const PICTURE: Rect = Rect { x: 81, y: 173, w: 20, h: 15 };
const BLANK_CARDS: [&[u8]; 4] = [
    include_bytes!("../assets/blank_card_standard.png"),
    include_bytes!("../assets/blank_card_mega.png"),
    include_bytes!("../assets/blank_card_giga.png"),
    include_bytes!("../assets/blank_card_white.png"),
];
const WHITE: usize = 3;
/// A class square while the class is hidden (the game has no white
/// one): the project owner's art, over each square shown.
const WHITE_SQUARE: &[u8] = include_bytes!("../assets/class_square_white.png");
/// The class squares, 13x11, right to left from x 60 (13 apart) at
/// y 172, one per card behind the current one.
const SQUARE_W: usize = 13;
const SQUARE_H: usize = 11;
const SQUARES_RIGHT_X: usize = 60;
const SQUARES_Y: usize = 172;
const MAX_SQUARES: usize = 5;
/// The bar's inside colour on an ordinary frame; a screen flash or fade
/// moves it, and the blank card is moved the same way.
const BAR_COLOUR: [u8; 3] = [56, 56, 89];
const HUD_CURRENT_CARD: u32 = 0x798;
/// What stands where the card's name would with the cards hidden, in
/// the game's own name font and colours, read from the cart as it runs:
/// the label the player's packages pick (`sango_library::mods::
/// hidden_label`: かくれた, Ｈｉｄｄｅｎ in the JP carts' full-width
/// letters, or Hidden in the US carts' own), else by the cart: a US
/// cart's Hidden, a JP cart's かくれた, or Ｈｉｄｄｅｎ with an English
/// translation's font ([`TRANSLATION_FONT`]).
fn default_label(japanese: bool, translated: bool) -> &'static str {
    match (japanese, translated) {
        (false, _) => "Hidden",
        (true, true) => "Ｈｉｄｄｅｎ",
        (true, false) => "かくれた",
    }
}

/// An English translation's bold name font (the JP carts' Chinese English
/// translation adds it): u32 count, u32 bitmaps' offset, then per glyph
/// u16 code and u16 width, then 64-byte bitmaps as the game's own. The
/// game loads its glyphs as names need them, so the cart's file, not
/// the game's memory, has every letter.
const TRANSLATION_FONT: &str = "/datbin/jpn/font8_16_bold.bin";

/// One console's "Hidden": its codes and, from a translation's font
/// file, their glyphs (else read from the game's memory as it runs).
#[derive(Clone, Default)]
pub struct NameSource {
    codes: Vec<u32>,
    glyphs: Option<Vec<[u8; GLYPH_BYTES]>>,
}

impl NameSource {
    /// From the console's cart: `label`, or the cart's default.
    pub fn from_rom(rom: &[u8], label: Option<&str>) -> Self {
        let japanese = rom.get(0xf) == Some(&b'J');
        let cart = sango_gamesupport_common_dataview::nds::Cart::new(rom.to_vec());
        let font = cart.file(TRANSLATION_FONT);
        let translated = font.len() >= 8;
        let codes: Vec<u32> = label.unwrap_or(default_label(japanese, translated)).chars().map(|c| c as u32).collect();
        let glyphs = if translated { font_file_glyphs(font, &codes) } else { None };
        Self { codes, glyphs }
    }
}

/// `codes`' glyphs from a translation's font file; `None` if one is
/// missing.
fn font_file_glyphs(font: &[u8], codes: &[u32]) -> Option<Vec<[u8; GLYPH_BYTES]>> {
    let u32_at = |at: usize| font.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let (count, bitmaps) = (u32_at(0)?, u32_at(4)?);
    codes
        .iter()
        .map(|&code| {
            let g = (0..count).find(|&g| font.get(8 + 4 * g..10 + 4 * g) == Some(&(code as u16).to_le_bytes()[..]))?;
            font.get(bitmaps + GLYPH_BYTES * g..bitmaps + GLYPH_BYTES * (g + 1)).map(|b| b.try_into().unwrap())
        })
        .collect()
}

/// The name: 8x16 cells from (112, 168), 8 px apart.
const NAME_X: usize = 112;
const NAME_Y: usize = 168;
const GLYPH_W: usize = 8;
const GLYPH_H: usize = 16;
/// A glyph's 4bpp bitmap (low nibble the left pixel).
const GLYPH_BYTES: usize = GLYPH_W * GLYPH_H / 2;
/// Its glyph values: 1 fill, 2 shadow, the colours of that index in
/// the top screen's BG palette 14 (measured: the name's colours on
/// screen are those; palette 0 is close but not the same).
const NAME_PALETTE: u32 = 0x0500_0000 + 14 * 32;

/// The text drawn in the game's name font (native RGBA8, see-through
/// where the font is, a cell per code), or `None` if a glyph can't be
/// had.
fn hidden_text(nds: &mut Nds, a: &Addrs, source: &NameSource) -> Option<Vec<u8>> {
    // BGR555 -> the frame's colour (5 bits to the screen's 6, then 8).
    let colour = |nds: &mut Nds, index: u32| {
        let c = nds.read16(NAME_PALETTE + 2 * index);
        let expand = |v: u16| {
            let v = ((v & 0x1f) * 2) as u8;
            (v << 2) | (v >> 4)
        };
        [expand(c), expand(c >> 5), expand(c >> 10), 0xff]
    };
    let ink = [colour(nds, 1), colour(nds, 2)];
    let glyphs = match &source.glyphs {
        Some(glyphs) => glyphs.clone(),
        None => {
            // The game's font in memory (8x16; a table of u16 code, u8
            // width, u8 0, u32 bitmap).
            let count = nds.read16(a.font + 2) as u32;
            let table = nds.read32(a.font + 4);
            if nds.read8(a.font) as usize != GLYPH_W || nds.read8(a.font + 1) as usize != GLYPH_H || !in_ram(table) || count > 0x1000 {
                return None;
            }
            let mut glyphs = Vec::new();
            for &code in &source.codes {
                let bitmap = (0..count)
                    .find(|&g| nds.read16(table + 8 * g) as u32 == code)
                    .map(|g| nds.read32(table + 8 * g + 4))
                    .filter(|&b| in_ram(b))?;
                let glyph: [u8; GLYPH_BYTES] = std::array::from_fn(|i| nds.read8(bitmap + i as u32));
                glyphs.push(glyph);
            }
            glyphs
        }
    };
    let w = GLYPH_W * glyphs.len();
    let mut out = vec![0u8; w * GLYPH_H * 4];
    for (i, glyph) in glyphs.iter().enumerate() {
        for y in 0..GLYPH_H {
            for x in 0..GLYPH_W {
                let byte = glyph[y * GLYPH_W / 2 + x / 2];
                let v = if x % 2 == 0 { byte & 0xf } else { byte >> 4 };
                if v == 1 || v == 2 {
                    let at = (y * w + i * GLYPH_W + x) * 4;
                    out[at..at + 4].copy_from_slice(&ink[v as usize - 1]);
                }
            }
        }
    }
    Some(out)
}
const FIRST_SPECIAL_CARD: u32 = 0x500;

fn decode(png: &[u8]) -> Vec<u8> {
    image::load_from_memory(png).unwrap().to_rgba8().into_raw()
}

/// The blank cards, decoded (native RGBA8, 20x15), by class, then white.
fn blank_cards() -> &'static [Vec<u8>; 4] {
    static CARDS: std::sync::OnceLock<[Vec<u8>; 4]> = std::sync::OnceLock::new();
    CARDS.get_or_init(|| BLANK_CARDS.map(decode))
}

fn white_square() -> &'static [u8] {
    static SQUARE: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    SQUARE.get_or_init(|| decode(WHITE_SQUARE))
}

/// The current card's class (0 Standard, 1 Mega, 2 Giga), from the
/// game's card table.
fn current_card_class(nds: &mut Nds, a: &Addrs) -> usize {
    let id = nds.read16(a.hud + HUD_CURRENT_CARD) as u32;
    if id == 0 || id >= FIRST_SPECIAL_CARD {
        return 0;
    }
    match nds.read8(a.cards + (id - 1) * 16) & 3 {
        2 => 1,
        3 => 2,
        _ => 0,
    }
}
/// The Noise number in the top-right box (up to "999.9", the % sign
/// right of it stays): covered with the box's own colour, taken per row
/// just left of it, so the box keeps its colour. From row 2: row 1 is
/// the box's top border, whose colour differs left of the digits.
const NOISE_DIGITS: Rect = Rect { x: 214, y: 2, w: 34, h: 13 };
const NOISE_BOX_SAMPLE_X: usize = 213;
/// Where the Noise box's own colour (green under 50%, orange to 200%,
/// red from there) is read: left of the digits, never drawn over.
const NOISE_BOX_COLOUR_AT: (usize, usize) = (213, 8);
/// What stands in the hidden number's place: the project owner's art,
/// sheets of three gauges (green, orange, red; 20 rows apart), drawn on
/// the preview sheet of the game's gauge graphics. Their digits' place
/// (x 2..39, y 1..13) is the screen's x 210..247, y 2..14; in it, the
/// greys and the digits' shadow colour are the letters, the rest box.
const NOISE_RANGES: &[u8] = include_bytes!("../assets/noise_ranges.png");
const NOISE_QUESTIONS: [&[u8]; 3] = [
    include_bytes!("../assets/noise_question_1.png"),
    include_bytes!("../assets/noise_question_2.png"),
    include_bytes!("../assets/noise_question_3.png"),
];
const NOISE_SHEET_ROW: usize = 20;
/// The letters start left of the digits' place: "<200" / ">200" reach
/// x 211 (the box is there; only the sheets' greys and shadow count).
const NOISE_LETTERS_FROM_X: usize = 210;
const NOISE_SHEET_TO_SCREEN: (usize, usize) = (208, 1);
/// The question marks' decimal changes as the game's own decimal does
/// (measured frame by frame): a step every 2 frames, taken about 2
/// times in 3, so mostly 2-frame holds, now and then 4 to 8.
const NOISE_STEP_TICKS: u64 = 2;
const NOISE_CHANGE_PERCENT: u32 = 68;
/// The box's colours on an ordinary frame (green, orange, red); a fade
/// or flash moves them, and the letters are moved the same way.
const NOISE_BOX_COLOURS: [[u8; 3]; 3] = [[0, 146, 0], [211, 154, 56], [195, 0, 0]];

/// One gauge's letters from a sheet: (screen x, y, colour) by band.
type NoiseLetters = [Vec<(usize, usize, [u8; 4])>; 3];

fn noise_letters(png: &[u8]) -> NoiseLetters {
    let sheet = image::load_from_memory(png).unwrap().to_rgba8();
    // The sheet's colours are 5-bit ones as the preview drew them (c *
    // 255 / 31); the screen's are 6-bit ones (see `hidden_text`).
    let screen = |c: u8| {
        let v = ((c as u32 * 31 + 127) / 255 * 2) as u8;
        (v << 2) | (v >> 4)
    };
    std::array::from_fn(|band| {
        let mut letters = Vec::new();
        for y in NOISE_DIGITS.y..NOISE_DIGITS.y + NOISE_DIGITS.h {
            for x in NOISE_LETTERS_FROM_X..NOISE_DIGITS.x + NOISE_DIGITS.w {
                let (sx, sy) = (x - NOISE_SHEET_TO_SCREEN.0, band * NOISE_SHEET_ROW + y - NOISE_SHEET_TO_SCREEN.1);
                let p = sheet.get_pixel(sx as u32, sy as u32).0;
                let grey = p[0] == p[1] && p[1] == p[2];
                // The digits' shadow, and the "<" and ">"'s.
                if p[3] != 0 && (grey || p[..3] == [41, 41, 57] || p[..3] == [40, 40, 56]) {
                    letters.push((x, y, [screen(p[0]), screen(p[1]), screen(p[2]), 0xff]));
                }
            }
        }
        letters
    })
}

/// The sheets, decoded: the ranges, then the three question marks.
fn noise_sheets() -> &'static [NoiseLetters; 4] {
    static SHEETS: std::sync::OnceLock<[NoiseLetters; 4]> = std::sync::OnceLock::new();
    SHEETS.get_or_init(|| [NOISE_RANGES, NOISE_QUESTIONS[0], NOISE_QUESTIONS[1], NOISE_QUESTIONS[2]].map(noise_letters))
}

/// The owner's dash for the list's score banner: a bar glyph (8x16)
/// with a dash on it, as the game's set has none.
const SCORE_DASH: &[u8] = include_bytes!("../assets/score_dash.png");

/// The banner glyphs in a row, 8 px apart, with `over` glyphs drawn on
/// top at their x (the digits over the bar, as the game puts them).
fn banner_row(art: &crate::dataview::rom::HudArt, parts: &[&image::RgbaImage], over: &[(usize, i64)]) -> image::RgbaImage {
    let mut out = image::RgbaImage::new(8 * parts.len() as u32, 16);
    for (i, part) in parts.iter().enumerate() {
        image::imageops::overlay(&mut out, *part, 8 * i as i64, 0);
    }
    for &(glyph, x) in over {
        image::imageops::overlay(&mut out, &art.banner[glyph], x, 0);
    }
    out
}

/// The live spectating list's final score for an ended match, "a - b"
/// on the turn banner's orange bar: the bar's ends, each number's digits
/// over bar glyphs, the owner's dash between with a glyph's room either
/// side.
pub fn list_score_banner(art: &crate::dataview::rom::HudArt, a: u32, b: u32) -> image::RgbaImage {
    static DASH: std::sync::OnceLock<image::RgbaImage> = std::sync::OnceLock::new();
    let dash = DASH.get_or_init(|| image::load_from_memory(SCORE_DASH).unwrap().to_rgba8());
    let (a, b) = (a.min(99).to_string(), b.min(99).to_string());
    let bar = &art.banner[1];
    let mut parts = vec![&art.banner[0], bar];
    let mut over = vec![];
    for (i, side) in [&a, &b].into_iter().enumerate() {
        // A bar's width of room either side of the dash.
        if i == 1 {
            parts.extend([bar, dash, bar]);
        }
        for d in side.bytes() {
            over.push((30 + (d - b'0') as usize, 8 * parts.len() as i64));
            parts.push(bar);
        }
    }
    parts.extend([bar, &art.banner[2]]);
    banner_row(art, &parts, &over)
}

/// Its width in pixels (16 high).
pub fn list_score_banner_width(a: u32, b: u32) -> u32 {
    8 * (7 + a.min(99).to_string().len() + b.min(99).to_string().len()) as u32
}

/// The game's own "DRAW!" banner (72x16), for an ended match neither
/// player won.
pub fn list_draw_banner(art: &crate::dataview::rom::HudArt) -> image::RgbaImage {
    let letter = |c: u8| &art.banner[3 + (c - b'A') as usize];
    let parts = [&art.banner[0], &art.banner[1], letter(b'D'), letter(b'R'), letter(b'A'), letter(b'W'), &art.banner[29], &art.banner[1], &art.banner[2]];
    banner_row(art, &parts, &[])
}

/// The owner's "?" glyph (8x16, as the game's letters) and "D/C" mark
/// (39x16, its own bar ends), as the game's set has neither.
const QUESTION_MARK: &[u8] = include_bytes!("../assets/question_mark.png");
const DISCONNECTED_DC: &[u8] = include_bytes!("../assets/disconnected_dc.png");

/// What goes under an ended match's player's HP box.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ListResult {
    Lost,
    Won,
    /// The other player disconnected.
    WonMaybe,
    /// This player disconnected.
    Disconnected,
}

impl ListResult {
    /// Its width in pixels (16 high).
    pub fn width(self) -> u32 {
        match self {
            Self::Disconnected => 39,
            _ => 48,
        }
    }
}

/// [`ListResult`]'s picture: "LOST", "WON!" or "WON?" (48x16), the
/// banner's letters between its slanted ends; or the owner's "D/C".
pub fn list_result_banner(art: &crate::dataview::rom::HudArt, result: ListResult) -> image::RgbaImage {
    static OWN: std::sync::OnceLock<[image::RgbaImage; 2]> = std::sync::OnceLock::new();
    let [question, dc] = OWN.get_or_init(|| {
        [QUESTION_MARK, DISCONNECTED_DC].map(|png| image::load_from_memory(png).unwrap().to_rgba8())
    });
    let word: &[u8] = match result {
        ListResult::Disconnected => return dc.clone(),
        ListResult::Lost => b"LOST",
        ListResult::Won => b"WON!",
        ListResult::WonMaybe => b"WON?",
    };
    let mut parts = vec![&art.banner[0]];
    parts.extend(word.iter().map(|&c| match c {
        b'!' => &art.banner[29],
        b'?' => question,
        _ => &art.banner[3 + (c - b'A') as usize],
    }));
    parts.push(&art.banner[2]);
    banner_row(art, &parts, &[])
}

/// A word on the banner's bar between its ends, as the game's banners
/// (letters and "!").
fn word_banner(art: &crate::dataview::rom::HudArt, word: &[u8]) -> image::RgbaImage {
    let mut parts = vec![&art.banner[0], &art.banner[1]];
    parts.extend(word.iter().map(|&c| if c == b'!' { &art.banner[29] } else { &art.banner[3 + (c - b'A') as usize] }));
    parts.extend([&art.banner[1], &art.banner[2]]);
    banner_row(art, &parts, &[])
}

/// "ERROR" on the banner's bar (72x16), for a match the relay ended
/// (its limits or errors, its network, its shutdown).
pub fn list_error_banner(art: &crate::dataview::rom::HudArt) -> image::RgbaImage {
    word_banner(art, b"ERROR")
}

/// "ONGOING" on the banner's bar (88x16, the turn banner's width), for
/// the link embed's picture of a live match.
pub fn list_ongoing_banner(art: &crate::dataview::rom::HudArt) -> image::RgbaImage {
    word_banner(art, b"ONGOING")
}

/// "START!" on the banner's bar (80x16; STARTING would be 96, past the
/// turn banner's 88), for a live match before its first turn.
pub fn list_start_banner(art: &crate::dataview::rom::HudArt) -> image::RgbaImage {
    word_banner(art, b"START!")
}

/// "! D/C !" on the banner's bar (88x16, the turn banner's width), for
/// an ended match that ended by a disconnect: the game's glyphs and the
/// "/" from the owner's D/C mark (its third 8 px cell, at x 15).
pub fn list_disconnect_banner(art: &crate::dataview::rom::HudArt) -> image::RgbaImage {
    static SLASH: std::sync::OnceLock<image::RgbaImage> = std::sync::OnceLock::new();
    let slash = SLASH.get_or_init(|| {
        let dc = image::load_from_memory(DISCONNECTED_DC).unwrap().to_rgba8();
        image::imageops::crop_imm(&dc, 15, 0, 8, 16).to_image()
    });
    let letter = |c: u8| &art.banner[3 + (c - b'A') as usize];
    let (bar, bang) = (&art.banner[1], &art.banner[29]);
    let parts = [&art.banner[0], bar, bang, bar, letter(b'D'), slash, letter(b'C'), bar, bang, bar, &art.banner[2]];
    banner_row(art, &parts, &[])
}

/// The live spectating list's Noise Gauge with its number hidden: the
/// box in `band` (0 green, 1 orange, 2 red) and "%", with the owner's
/// ranges, question marks or nothing where the number would be (`hidden`), as
/// [`HudArt::noise_gauge`] draws it (its x 0 the box's, the screen's 208;
/// its rows the screen's).
///
/// [`HudArt::noise_gauge`]: crate::dataview::rom::HudArt::noise_gauge
///
/// `question` is the question marks' decimal (0 ?, 1 !, 2 ¿).
pub fn list_hidden_noise(
    art: &crate::dataview::rom::HudArt,
    band: usize,
    hidden: sango_match::spectator::HiddenNoise,
    question: usize,
) -> image::RgbaImage {
    const GAUGE_X: usize = NOISE_SHEET_TO_SCREEN.0;
    let band = band.min(2);
    let mut out = art.noise_gauge(band, None);
    image::imageops::overlay(&mut out, &art.noise_percent, 40, 0);
    let sheet = match hidden {
        sango_match::spectator::HiddenNoise::Ranges => 0,
        sango_match::spectator::HiddenNoise::QuestionMarks => 1 + question.min(2),
        sango_match::spectator::HiddenNoise::ColourOnly => return out,
    };
    for &(x, y, colour) in &noise_sheets()[sheet][band] {
        if let Some(p) = out.get_pixel_mut_checked((x - GAUGE_X) as u32, y as u32) {
            p.0 = colour;
        }
    }
    out
}

/// The Noise box's band from its colour: 0 green, 1 orange, 2 red.
fn noise_band(c: [u8; 4]) -> usize {
    if c[1] > c[0] {
        0
    } else if c[1] >= c[0] / 3 {
        1
    } else {
        2
    }
}

#[derive(Clone, Copy)]
struct Rect {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

/// One console's state for the frame edits.
#[derive(Default)]
struct Console {
    /// On the battle's screens: fighting (the Custom Screen is the
    /// bottom screen all battle), or the battle over until the results
    /// ([`BATTLE_OVER`]).
    fighting: bool,
    /// The Custom Screen open on this console.
    in_custom: bool,
    /// Its player pressed OK this Custom Screen (it is still open).
    done: bool,
    /// The card bar as the viewer last saw it before OK (scale, the
    /// composed frame's rows), kept while the cards when done are
    /// hidden: emptying it then would tell that the player is done.
    shown_bar: Option<(usize, Vec<u8>)>,
    /// Ticks seen, for the banner's blink.
    tick: u64,
    /// The current card's class (0 Standard, 1 Mega, 2 Giga).
    card_class: usize,
    /// The question marks' decimal (0 ?, 1 !, 2 ¿), stepped by Sango's
    /// own random numbers, never the game's.
    noise_question: usize,
    noise_random: u32,
    /// "Hidden" in the game's font, once read.
    hidden_text: Option<Vec<u8>>,
    /// The counter's last step before OK, seen (its value and tick): the
    /// banner's blink goes on from it, exactly, for a viewer there then.
    last_step: Option<(u8, u64)>,
    /// The counter last tick.
    last_counter: Option<u8>,
    /// The banner's lit map entries (rows 0-1, [`BANNER_MAP_COLS`]), as
    /// last seen before OK.
    lit_map: Option<Vec<u16>>,
    /// The top screen faded (to white or black) this tick or the one
    /// before (a frame shows a tick late): nothing is kept from it.
    faded: [bool; 2],
    /// The banner's cover while it lasts ([`BannerCover`]).
    banner_cover: Option<BannerCover>,
    /// The lit banner's graphics, as last seen on this console before OK
    /// (a done one draws "CUSTOMIZING" in the same tiles).
    looks: Option<BannerLooks>,
    /// Frames still to cover after a jump: the first one shown is drawn
    /// from before it (the emulator shows a frame a tick late), with the
    /// game's "CUSTOMIZING". Also after the game put its "CUSTOMIZING"
    /// letters into the tiles our lit banner stands on (garbled letters
    /// for a frame or two): then with the banner as last shown
    /// (`paste_banner`).
    cover_frames: u8,
    paste_banner: bool,
    /// Our banner lit, as last written over a done player's.
    banner_lit: bool,
    /// The banner as last shown without a cover (scale, its rows).
    shown_banner: Option<(usize, Vec<u8>)>,
    /// This console's build (its game code), to share what's found.
    build: u32,
    /// Background 3's map in main memory, once found ([`find_shadow`]).
    shadow: Option<Option<u32>>,
    /// Lit or not, as the banner should show the last few ticks (the
    /// screen trails the counter, see [`COUNTER_TO_SCREEN_TICKS`]).
    lit_trail: std::collections::VecDeque<bool>,
    /// The timer's digits to paint over this console's top screen, while
    /// its player hides being done: the other console's
    /// ([`timer_digits`]), as read the last few ticks (oldest first; the
    /// screen trails them, [`DIGITS_TO_SCREEN_TICKS`]). Empty: none.
    timer_trail: std::collections::VecDeque<Vec<Sprite>>,
}

/// Whether the top screen is faded: its engine's master brightness (the
/// match opens fading from white, to and from black between rounds) at
/// some level.
fn top_faded(nds: &mut Nds) -> bool {
    // POWCNT1 bit 15: engine A on the top screen.
    let engine = if nds.read16(0x0400_0304) & 0x8000 != 0 { 0x0400_006c } else { 0x0400_106c };
    let bright = nds.read16(engine);
    bright & 0xc000 != 0 && bright & 0x1f != 0
}

/// A sprite as the screen shows it: its top-left (native pixels), size,
/// and RGBA8 pixels (alpha 0 where it lets the screen through).
#[derive(Clone)]
struct Sprite {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    rgba: Vec<u8>,
}

/// The Custom Screen timer's three digits: 8x16 sprites at x 116, 124
/// and 132, y 16, on the top screen (RE notes docs/wifi_timer.md; their
/// OAM entries seen on a recorded match: 16 colours, palette 2).
const TIMER_XS: [u32; 3] = [116, 124, 132];
const TIMER_Y: u32 = 16;
/// The sprites read after a tick are on screen two ticks later (the
/// painted digits matched the other console's own, pixel for pixel, on
/// every tick of a recorded Custom Screen).
const DIGITS_TO_SCREEN_TICKS: usize = 2;

/// A sprite's size (width, height) by its shape (OAM attribute 0's top
/// bits) and size (attribute 1's).
const SPRITE_SIZES: [[(u32, u32); 4]; 3] = [
    [(8, 8), (16, 16), (32, 32), (64, 64)],
    [(16, 8), (32, 8), (32, 16), (64, 32)],
    [(8, 16), (8, 32), (16, 32), (32, 64)],
];

/// One of a 15-bit colour's channels as the emulator's frames have it.
fn channel(c: u16) -> u8 {
    let v = (c & 0x1f) as u8;
    (v << 3) | (v >> 3)
}

/// The timer's digits as `nds` shows them on its top screen now: its
/// sprites at the timer's places, from its OAM, video memory and
/// palette (reads only). None while they blink off or aren't drawn, and
/// none while the top screen is brightened or darkened or the sprites
/// are of a kind not read here (only unrotated 16-colour ones, mapped
/// in one dimension, as the game's are).
fn timer_digits(nds: &mut Nds) -> Vec<Sprite> {
    // POWCNT1 bit 15: engine A on the top screen.
    let (io, oam, palette, vram) = if nds.read16(0x0400_0304) & 0x8000 != 0 {
        (0x0400_0000, 0x0700_0000, 0x0500_0200, 0x0640_0000)
    } else {
        (0x0400_1000, 0x0700_0400, 0x0500_0600, 0x0660_0000)
    };
    let dispcnt = nds.read32(io);
    if dispcnt & 0x10 == 0 {
        return Vec::new();
    }
    let bright = nds.read16(io + 0x6c);
    if bright & 0xc000 != 0 && bright & 0x1f != 0 {
        return Vec::new();
    }
    // The blend unit brightening or darkening sprites.
    let blend = nds.read16(io + 0x50);
    if blend & 0x10 != 0 && (blend >> 6) & 3 >= 2 && nds.read16(io + 0x54) & 0x1f != 0 {
        return Vec::new();
    }
    let boundary = 32u32 << ((dispcnt >> 20) & 3);
    let mut out = Vec::new();
    for i in 0..128u32 {
        let attr0 = nds.read16(oam + i * 8);
        let attr1 = nds.read16(oam + i * 8 + 2);
        let attr2 = nds.read16(oam + i * 8 + 4);
        // Rotated or hidden, 256 colours, or not a plain one (see-through,
        // a window, a bitmap).
        if attr0 & 0x0300 != 0 || attr0 & 0x2000 != 0 || (attr0 >> 10) & 3 != 0 {
            continue;
        }
        let (x, y) = ((attr1 & 0x1ff) as u32, (attr0 & 0xff) as u32);
        if y != TIMER_Y || !TIMER_XS.contains(&x) {
            continue;
        }
        let Some(&(w, h)) = SPRITE_SIZES.get((attr0 >> 14) as usize).map(|s| &s[(attr1 >> 14) as usize]) else {
            continue;
        };
        let bank = (attr2 >> 12) as u32;
        let colours: Vec<[u8; 4]> = (0..16)
            .map(|k| {
                let c = nds.read16(palette + bank * 32 + k * 2);
                [channel(c), channel(c >> 5), channel(c >> 10), 0xff]
            })
            .collect();
        let base = vram + (attr2 & 0x3ff) as u32 * boundary;
        let (hflip, vflip) = (attr1 & 0x1000 != 0, attr1 & 0x2000 != 0);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for py in 0..h {
            for px in 0..w {
                let sx = if hflip { w - 1 - px } else { px };
                let sy = if vflip { h - 1 - py } else { py };
                let byte = nds.read8(base + ((sy / 8) * (w / 8) + sx / 8) * 32 + (sy % 8) * 4 + (sx % 8) / 2);
                let index = if sx % 2 == 0 { byte & 0xf } else { byte >> 4 };
                if index != 0 {
                    let at = ((py * w + px) * 4) as usize;
                    rgba[at..at + 4].copy_from_slice(&colours[index as usize]);
                }
            }
        }
        out.push(Sprite { x: x as usize, y: y as usize, w: w as usize, h: h as usize, rgba });
    }
    out
}

/// `sprite` over the top screen, where it isn't see-through.
fn paint_sprite(frame: &mut [u8], scale: usize, sprite: &Sprite) {
    let stride = 512 * scale * 4;
    for py in 0..sprite.h {
        for px in 0..sprite.w {
            let at = (py * sprite.w + px) * 4;
            let colour = &sprite.rgba[at..at + 4];
            if colour[3] == 0 || sprite.x + px >= W || sprite.y + py >= H {
                continue;
            }
            for sy in (sprite.y + py) * scale..(sprite.y + py + 1) * scale {
                for sx in (sprite.x + px) * scale..(sprite.x + px + 1) * scale {
                    let to = sy * stride + sx * 4;
                    if to + 4 <= frame.len() {
                        frame[to..to + 4].copy_from_slice(colour);
                    }
                }
            }
        }
    }
}

/// Background 3's map entry address and its tiles' base (engine A, the
/// top screen in battle), from its control register.
fn bg3(nds: &mut Nds) -> (u32, u32) {
    let cnt = nds.read16(0x0400_000e) as u32;
    (0x0600_0000 + ((cnt >> 8) & 0x1f) * 0x800, 0x0600_0000 + ((cnt >> 2) & 0xf) * 0x4000)
}

/// The banner's map entries (rows 0-1, [`BANNER_MAP_COLS`]).
fn banner_map(nds: &mut Nds) -> Option<Vec<u16>> {
    let (map, _) = bg3(nds);
    Some(
        (0..BANNER_MAP_ROWS)
            .flat_map(|y| BANNER_MAP_COLS.map(move |x| (y, x)))
            .map(|(y, x)| nds.read16(map + (y * 32 + x) * 2))
            .collect(),
    )
}

/// Whether banner map entries show "MORE n TURN" (palette 14).
fn map_lit(map: &[u16]) -> bool {
    map.iter().any(|&e| e & 0x3ff != 0 && e >> 12 == 14)
}

/// Background 3's map in main memory: the build's address, once it holds
/// what video memory does with the banner showing, or the place near it
/// that does (the copy can trail by a step, so it is asked again until
/// then). `None` until then.
fn find_shadow(nds: &mut Nds, a: &Addrs) -> Option<Option<u32>> {
    if a.bg3_shadow_seen {
        return Some(Some(a.bg3_shadow));
    }
    let map = banner_map(nds)?;
    if map.iter().all(|&e| e == 0) {
        return None;
    }
    let cols = BANNER_MAP_COLS.end - BANNER_MAP_COLS.start;
    let holds = |nds: &mut Nds, base: u32| {
        (0..BANNER_MAP_ROWS)
            .all(|y| BANNER_MAP_COLS.enumerate().all(|(k, x)| nds.read16(base + (y * 32 + x) * 2) == map[(y * cols) as usize + k]))
    };
    let near = (0..=0x400u32).step_by(2).flat_map(|d| [a.bg3_shadow.wrapping_add(d), a.bg3_shadow.wrapping_sub(d)]);
    let found = near.into_iter().find(|&base| holds(nds, base))?;
    log::info!("spectate: background 3's map copy at {found:#x} (guessed {:#x})", a.bg3_shadow);
    Some(Some(found))
}

/// What a done player's banner cover put in their console's video memory
/// and map copy, and what the game had there: undone when it ends, where
/// still ours (left in, the next turn showed stray letters).
#[derive(Default)]
struct BannerCover {
    /// Address -> (the game's, ours), for the map entries (video memory
    /// and the copy) and the tiles' words written.
    #[allow(dead_code)]
    words16: std::collections::HashMap<u32, (u16, u16)>,
    words32: std::collections::HashMap<u32, (u32, u32)>,
}

impl BannerCover {
    fn write16(&mut self, nds: &mut Nds, at: u32, value: u16) {
        let now = nds.read16(at);
        let entry = self.words16.entry(at).or_insert((now, value));
        // Changed since we wrote it: the game's new one.
        if now != entry.1 {
            entry.0 = now;
        }
        entry.1 = value;
        nds.write16(at, value);
    }

    fn write32(&mut self, nds: &mut Nds, at: u32, value: u32) {
        let now = nds.read32(at);
        let entry = self.words32.entry(at).or_insert((now, value));
        if now != entry.1 {
            entry.0 = now;
        }
        entry.1 = value;
        nds.write32(at, value);
    }

    /// Whether the game wrote over our graphics since we did (its
    /// "CUSTOMIZING" letters go into the same tiles).
    fn overwritten(&self, nds: &mut Nds) -> bool {
        self.words32.iter().any(|(&at, &(_, ours))| nds.read32(at) != ours)
    }

    /// At the Custom Screen's close: the game's graphics back where ours
    /// still stand, and the banner's map entries emptied (the game's,
    /// "CUSTOMIZING", are gone by then: put back, they stayed on).
    fn undo(self, nds: &mut Nds) {
        for (at, (game, ours)) in self.words32 {
            if nds.read32(at) == ours {
                nds.write32(at, game);
            }
        }
        for (at, (_, ours)) in self.words16 {
            if nds.read16(at) == ours {
                nds.write16(at, 0);
            }
        }
    }
}

/// The graphics behind a lit banner's map: its tiles' words (address,
/// eight words each) and palette 14.
#[derive(Clone, Default)]
struct BannerLooks {
    tiles: Vec<(u32, Vec<u32>)>,
    palette: Vec<u32>,
}

/// A console's banner graphics for `map`, as in its video memory now.
fn banner_looks(nds: &mut Nds, map: &[u16]) -> BannerLooks {
    let (_, chars) = bg3(nds);
    let mut ids: Vec<u32> = map.iter().map(|&e| (e & 0x3ff) as u32).filter(|&t| t != 0).collect();
    ids.sort_unstable();
    ids.dedup();
    BannerLooks {
        tiles: ids
            .into_iter()
            .map(|id| {
                let at = chars + id * 32;
                (at, (0..8).map(|i| nds.read32(at + i * 4)).collect())
            })
            .collect(),
        palette: (0..8).map(|i| nds.read32(0x0500_0000 + 14 * 32 + i * 4)).collect(),
    }
}

/// A console's banner lit (`lit`: the map's entries and their graphics)
/// or unlit: written to its video memory and the game's copy of the map,
/// after the game's own (kept in `cover`).
fn set_banner(dst: &mut Nds, lit: Option<(&[u16], &BannerLooks)>, shadow: Option<u32>, cover: &mut BannerCover) {
    let lit_map = lit.map(|(map, _)| map);
    let (map_at, _) = bg3(dst);
    if let Some((_, looks)) = lit {
        for (at, words) in &looks.tiles {
            for (i, w) in words.iter().enumerate() {
                cover.write32(dst, at + i as u32 * 4, *w);
            }
        }
        for (i, w) in looks.palette.iter().enumerate() {
            cover.write32(dst, 0x0500_0000 + 14 * 32 + i as u32 * 4, *w);
        }
    }
    let cols = BANNER_MAP_COLS.end - BANNER_MAP_COLS.start;
    for y in 0..BANNER_MAP_ROWS {
        for (k, x) in BANNER_MAP_COLS.enumerate() {
            let e = lit_map.map_or(0, |m| m[(y * cols) as usize + k]);
            cover.write16(dst, map_at + (y * 32 + x) * 2, e);
            // The game's own copy too, or its next copy undoes this.
            if let Some(shadow) = shadow {
                cover.write16(dst, shadow + (y * 32 + x) * 2, e);
            }
        }
    }
}

/// The viewer's frame edits (see the module doc).
pub struct Filter {
    hiding: Arc<Hiding>,
    names: [NameSource; 2],
    consoles: Mutex<[Console; 2]>,
}

impl Filter {
    /// `names`: each console's "Hidden" ([`NameSource::from_rom`]).
    pub fn new(hiding: Arc<Hiding>, names: [NameSource; 2]) -> Self {
        Self {
            hiding,
            names,
            consoles: Mutex::new(Default::default()),
        }
    }
}

/// Fill `r` of the top screen, row by row, with that row's colour at
/// native x `sample_x` (so a gradient or a box keeps its colour).
fn fill_rows(frame: &mut [u8], scale: usize, r: Rect, sample_x: usize) {
    let stride = 512 * scale * 4;
    for y in r.y * scale..(r.y + r.h) * scale {
        let sample = y * stride + sample_x * scale * 4;
        if sample + 4 > frame.len() {
            break;
        }
        let colour: [u8; 4] = frame[sample..sample + 4].try_into().unwrap();
        for x in r.x * scale..(r.x + r.w) * scale {
            let at = y * stride + x * 4;
            if at + 4 <= frame.len() {
                frame[at..at + 4].copy_from_slice(&colour);
            }
        }
    }
}

/// The composed frame's top-screen pixel at native (x, y), at `scale`'s
/// first sub-pixel.
fn pixel(frame: &[u8], scale: usize, (x, y): (usize, usize)) -> Option<[u8; 4]> {
    let at = (y * scale * 512 * scale + x * scale) * 4;
    frame.get(at..at + 4).map(|p| p.try_into().unwrap())
}

/// Fill the card bar's inside (native x `xs` of it) with its own
/// colour, read from the frame, if the bar is on screen. A screen flash
/// changes the colour read with the rest, so the cover flashes too.
/// "Hidden" where the card's name goes.
fn draw_hidden(frame: &mut [u8], scale: usize, text: Option<&[u8]>, bar: [u8; 4]) {
    if let Some(text) = text {
        let r = Rect { x: NAME_X, y: NAME_Y, w: text.len() / 4 / GLYPH_H, h: GLYPH_H };
        draw_art(frame, scale, r, text, bar);
    }
}

/// How far a colour `now` has gone from its ordinary `was` toward white
/// (> 0) or black (< 0), as a fade or flash moves the whole screen; a
/// channel at that end already doesn't tell.
fn brightness_shift(now: [u8; 4], was: [u8; 3]) -> f32 {
    let toward_white = (0..3).any(|i| now[i] > was[i]);
    let shifts: Vec<f32> = (0..3)
        .filter_map(|i| {
            let (now, was) = (now[i] as f32, was[i] as f32);
            if toward_white {
                (was < 255.0).then(|| (now - was) / (255.0 - was))
            } else {
                (was > 0.0).then(|| now / was - 1.0)
            }
        })
        .collect();
    if shifts.is_empty() { 0.0 } else { shifts.iter().sum::<f32>() / shifts.len() as f32 }
}

/// `v` moved by `shift` ([`brightness_shift`]).
fn tint(v: u8, shift: f32) -> u8 {
    let v = v as f32;
    (if shift >= 0.0 { v + (255.0 - v) * shift } else { v * (1.0 + shift) }).round().clamp(0.0, 255.0) as u8
}

/// Whether the card bar is on screen (its inside's colour where it
/// should be, and not on its border).
fn bar_on_screen(frame: &[u8], scale: usize) -> bool {
    let Some(colour) = pixel(frame, scale, BAR_SAMPLE) else { return false };
    BAR_CHECKS.iter().all(|&p| pixel(frame, scale, p) == Some(colour)) && pixel(frame, scale, BAR_BORDER) != Some(colour)
}

/// Returns the bar's inside colour if the bar is on screen.
fn cover_bar(frame: &mut [u8], scale: usize, xs: std::ops::RangeInclusive<usize>) -> Option<[u8; 4]> {
    let colour = pixel(frame, scale, BAR_SAMPLE)?;
    if !bar_on_screen(frame, scale) {
        return None;
    }
    let stride = 512 * scale * 4;
    // The border rows above, in their own colours.
    for y in BAR_BORDER_ROWS {
        let (x0, x1) = (BAR_BORDER_FROM_X.max(*xs.start()), BAR_BORDER_TO_X.min(*xs.end()));
        let Some(row) = pixel(frame, scale, (BAR_BORDER_SAMPLE_X, y)) else { continue };
        if x1 < x0 {
            continue;
        }
        for sy in y * scale..(y + 1) * scale {
            for sx in x0 * scale..(x1 + 1) * scale {
                let at = sy * stride + sx * 4;
                if at + 4 <= frame.len() {
                    frame[at..at + 4].copy_from_slice(&row);
                }
            }
        }
    }
    for &(y, x0, x1) in &BAR_INSIDE {
        let (x0, x1) = (x0.max(*xs.start()), x1.min(*xs.end()));
        if x1 < x0 {
            continue;
        }
        for sy in y * scale..(y + 1) * scale {
            for sx in x0 * scale..(x1 + 1) * scale {
                let at = sy * stride + sx * 4;
                if at + 4 <= frame.len() {
                    frame[at..at + 4].copy_from_slice(&colour);
                }
            }
        }
    }
    Some(colour)
}

/// `art` (native RGBA8, `r` sized) at `r` over the bar (its see-through
/// pixels stay), lightened or darkened as the bar's colour `bar` is from
/// its ordinary one (a flash or fade).
fn draw_art(frame: &mut [u8], scale: usize, r: Rect, art: &[u8], bar: [u8; 4]) {
    let stride = 512 * scale * 4;
    // How far the bar has gone toward white (> 0) or black (< 0).
    let shift = brightness_shift(bar, BAR_COLOUR);
    let tint = |v: u8| tint(v, shift);
    for y in r.y..r.y + r.h {
        for x in r.x..r.x + r.w {
            let at = ((y - r.y) * r.w + (x - r.x)) * 4;
            let p = &art[at..at + 4];
            if p[3] == 0 {
                continue;
            }
            let c = [tint(p[0]), tint(p[1]), tint(p[2]), 0xff];
            for sy in y * scale..(y + 1) * scale {
                for sx in x * scale..(x + 1) * scale {
                    let at = sy * stride + sx * 4;
                    if at + 4 <= frame.len() {
                        frame[at..at + 4].copy_from_slice(&c);
                    }
                }
            }
        }
    }
}

impl sango_backend_melonds::DisplayFilter for Filter {
    fn observe(&self, link: &mut Link) {
        let mut consoles = self.consoles.lock().unwrap();
        for seat in 0..2 {
            let nds = link.console(seat);
            let Some(a) = addrs_of(nds) else { continue };
            let c = &mut consoles[seat];
            let state = nds.read8(a.battle);
            c.fighting = state == FIGHTING || state == BATTLE_OVER;
            c.faded = [c.faded[1], top_faded(nds)];
            let in_custom = state == FIGHTING && nds.read8(a.battle + 0x07) == IN_CUSTOM;
            // OK: the Custom Screen object's step +0x04 2 with +0x05 2 for
            // a moment, then +0x04 7 until the screen closes (a viewer who
            // came in since only ever sees the 7).
            let step = nds.read8(a.custom + 0x04);
            let ok_now = step == 2 && nds.read8(a.custom + 0x05) == 2;
            let done = ok_now || step == 7;
            let counter = nds.read8(a.custom + CUSTOM_COUNTER);
            let stepped = c.last_counter.is_some_and(|n| n != counter);
            if in_custom && !done && stepped {
                c.last_step = Some((counter, c.tick));
            }
            c.last_counter = in_custom.then_some(counter);
            c.build = nds.read32(HEADER_GAME_CODE);
            // Not on a done console being covered: its video memory holds
            // what we wrote.
            if in_custom && c.shadow.is_none() && !(c.done && self.hiding.hides(seat, item::CUSTOM_DONE)) {
                c.shadow = find_shadow(nds, a);
            }
            if in_custom && !done {
                // The banner's lit map, as the game writes it this turn.
                if let Some(map) = banner_map(nds).filter(|m| map_lit(m)) {
                    c.looks = Some(banner_looks(nds, &map));
                    c.lit_map = Some(map);
                }
            }
            if !in_custom {
                c.last_step = None;
                c.lit_map = None;
                c.looks = None;
                c.lit_trail.clear();
            }
            c.in_custom = in_custom;
            c.card_class = if c.fighting { current_card_class(nds, a) } else { 0 };
            if c.tick % NOISE_STEP_TICKS == 0 {
                // xorshift32, seeded per console.
                let mut r = if c.noise_random == 0 { 0x9e37_79b9 ^ seat as u32 } else { c.noise_random };
                r ^= r << 13;
                r ^= r >> 17;
                r ^= r << 5;
                c.noise_random = r;
                if (r >> 8) % 100 < NOISE_CHANGE_PERCENT {
                    c.noise_question = (c.noise_question + 1 + (r & 1) as usize) % 3;
                }
            }
            // Not every cart's font has the letters (see `hidden_text`):
            // look again now and then, not every tick.
            if c.fighting && c.hidden_text.is_none() && c.tick % 60 == 0 {
                c.hidden_text = hidden_text(nds, a, &self.names[seat]);
            }
            // Latched from OK until the screen closes.
            c.done = in_custom && (c.done || done);
            c.tick += 1;
            c.cover_frames = c.cover_frames.saturating_sub(1);
            // Where the banner's blink stands, as it would had the player
            // not pressed OK: counted on from the counter's last step
            // before it, for a viewer there then; for one who came in
            // since, the counter plus what its hold cost (unlit while it
            // holds).
            let held = step == 7 && nds.read8(a.custom + 0x05) < 2 || ok_now;
            let would_be = if !c.done {
                Some(counter)
            } else if let Some((at, tick)) = c.last_step {
                // (Ticks counted to the frame after this one: what the
                // screen trail below lands on, checked frame by frame
                // across OK on a recorded match.)
                Some(at.wrapping_add(((c.tick + 1 - tick) / 2) as u8))
            } else if !held {
                // (+1: as the count from before OK, which runs a count
                // ahead of the counter to land on the screen's frames;
                // checked against a viewer there before OK.)
                Some(counter.wrapping_add(OK_HOLD_COUNTS + 1 + u8::from(!stepped)))
            } else {
                None
            };
            if c.lit_trail.len() >= COUNTER_TO_SCREEN_TICKS {
                c.lit_trail.pop_front();
            }
            c.lit_trail.push_back(would_be.is_some_and(|n| n & 0x10 != 0));
        }
        // The map copy, found on either console (the one still choosing:
        // its video memory is the game's alone), is the other's too on
        // the same build.
        for seat in 0..2 {
            if consoles[seat].shadow.is_none() && consoles[1 - seat].shadow.is_some() && consoles[0].build == consoles[1].build {
                consoles[seat].shadow = consoles[1 - seat].shadow;
            }
        }
        // A done player's banner, while they hide being done: the game
        // draws "CUSTOMIZING" (and nothing, while the counter holds)
        // where "MORE n TURN" blinked. Put the turn's banner back into that
        // console's own background, as the game draws it, from the other
        // console (still choosing: the same turn, the same graphics),
        // blinking where it would have: the same for every viewer, there
        // before OK or not. Video memory and the game's copy of the map
        // only, which nothing but its drawing reads (the battle checked
        // unchanged); the game's own put back when it ends.
        for seat in 0..2 {
            let [c0, c1] = &mut *consoles;
            let (c, o) = if seat == 0 { (c0, &*c1) } else { (c1, &*c0) };
            if !(c.in_custom && c.done && self.hiding.hides(seat, item::CUSTOM_DONE)) {
                // Over (the screen closed): the game's own back.
                if let Some(cover) = c.banner_cover.take() {
                    cover.undo(link.console(seat));
                }
                continue;
            }
            // The frame after this tick shows what the counter said a
            // few ticks before.
            let lit = c.lit_trail.front().copied().unwrap_or(false);
            // The turn's banner: as the other console draws it, still
            // choosing; both done (the screen about to close), as seen
            // before, so neither tells which went last. Not seen yet
            // (just after a join): unlit, never the game's own.
            let map = o.lit_map.clone().or_else(|| c.lit_map.clone());
            let looks = if o.done { c.looks.clone().or_else(|| o.looks.clone()) } else { o.looks.clone() };
            let shadow = c.shadow.flatten();
            let cover = c.banner_cover.get_or_insert_with(Default::default);
            // The game's "CUSTOMIZING" letters went into the tiles under
            // our lit banner during this tick (its first step after the
            // hold): the frames drawn meanwhile show garbled letters, so
            // they get the banner as last shown.
            if c.banner_lit && cover.overwritten(link.console(seat)) {
                c.cover_frames = c.cover_frames.max(4);
                c.paste_banner = true;
            }
            let lit_parts = map.as_deref().zip(looks.as_ref()).filter(|_| lit);
            c.banner_lit = lit_parts.is_some();
            set_banner(link.console(seat), lit_parts, shadow, cover);
        }
        // A done player's timer, while they hide being done: the game
        // clears it at OK and its digits go. The other console, still
        // choosing, counts the same (both screens open on the same battle
        // step and count every step), so its digits, as its video memory
        // holds them, go over this console's top screen (`apply`): on the
        // picture alone, the console left to do the player's work (keeping
        // its count going moved its frames). Both done: no digits on
        // either, as in the game.
        for seat in 0..2 {
            let paint = {
                let (c, o) = (&consoles[seat], &consoles[1 - seat]);
                c.in_custom && c.done && self.hiding.hides(seat, item::CUSTOM_DONE) && o.in_custom && !o.done
            };
            let digits = if paint { timer_digits(link.console(1 - seat)) } else { Vec::new() };
            let trail = &mut consoles[seat].timer_trail;
            trail.push_back(digits);
            while trail.len() > DIGITS_TO_SCREEN_TICKS + 1 {
                trail.pop_front();
            }
        }
    }

    fn restored(&self, link: &mut Link) {
        // A jump (a join, a catch-up): what was seen before is of another
        // moment. A done player's banner is covered (unlit) before the
        // first tick from here draws it: its blink is taken up from the
        // next tick on.
        let mut consoles = self.consoles.lock().unwrap();
        for seat in 0..2 {
            let nds = link.console(seat);
            let Some(a) = addrs_of(nds) else { continue };
            let c = &mut consoles[seat];
            let state = nds.read8(a.battle);
            c.fighting = state == FIGHTING || state == BATTLE_OVER;
            c.in_custom = state == FIGHTING && nds.read8(a.battle + 0x07) == IN_CUSTOM;
            let step = nds.read8(a.custom + 0x04);
            c.done = c.in_custom && (step == 7 || (step == 2 && nds.read8(a.custom + 0x05) == 2));
            c.last_step = None;
            c.last_counter = None;
            c.lit_map = None;
            c.looks = None;
            c.lit_trail.clear();
            c.banner_lit = false;
            c.paste_banner = false;
            c.timer_trail.clear();
            // Of another moment too: the memory it would put back is the
            // snapshot's now.
            c.banner_cover = None;
            c.build = nds.read32(HEADER_GAME_CODE);
            if c.in_custom && c.shadow.is_none() {
                c.shadow = find_shadow(nds, a);
            }
        }
        for seat in 0..2 {
            let nds = link.console(seat);
            if addrs_of(nds).is_none() {
                continue;
            }
            // The players' consoles draw the Lock-On markers, so what a
            // jump brings came untagged: a marker would show from it
            // until the game's next flushes, one that stood when the
            // state was taken too (gone since, its polygons still
            // latched). In a battle, with either hidden, all of it is
            // left out of the picture, the draw the state cut in two
            // included (host state, like the tags): the first few
            // pictures' 3D, which the viewer is never shown, is missing
            // all or part of it.
            let hidden = hidden_tags(&self.hiding, seat);
            if hidden != 0 && consoles[seat].fighting {
                nds.set_hidden_gx_host_tags(hidden);
                nds.tag_held_gx(TAG_LOADED);
            }
            // Sounds: what the traps knew is of another moment. Until
            // they read the engine's records again, at the sound
            // driver's next pass (about 5 ms), nothing is heard.
            if [item::CUSTOM_SCREEN, item::LOCK_ON, item::LOCK_ON_TYPE].into_iter().any(|i| self.hiding.hides(seat, i)) {
                nds.set_audio_host_mute(u16::MAX);
            }
        }
        for seat in 0..2 {
            if consoles[seat].shadow.is_none() && consoles[1 - seat].shadow.is_some() && consoles[0].build == consoles[1].build {
                consoles[seat].shadow = consoles[1 - seat].shadow;
            }
        }
        for seat in 0..2 {
            let c = &consoles[seat];
            if c.in_custom && c.done && self.hiding.hides(seat, item::CUSTOM_DONE) {
                let shadow = c.shadow.flatten();
                let mut cover = BannerCover::default();
                set_banner(link.console(seat), None, shadow, &mut cover);
                consoles[seat].banner_cover = Some(cover);
                consoles[seat].cover_frames = 2;
            }
        }
    }

    fn apply(&self, seat: usize, frame: &mut [u8], scale: usize) {
        let mut consoles = self.consoles.lock().unwrap();
        let c = &mut consoles[seat];
        let h = &self.hiding;
        if !c.fighting {
            c.shown_bar = None;
            return;
        }
        // The bar as the game drew it, asked before any edit ("Hidden"
        // drawn over it reads as no bar), and not faded (the match opens
        // in a fade from white: a bar kept then stayed faded).
        let bar_drawn = bar_on_screen(frame, scale) && !c.faded.iter().any(|&f| f);
        // The Custom Screen: that console's touch screen, blank all battle.
        if h.hides(seat, item::CUSTOM_SCREEN) {
            let stride = 512 * scale * 4;
            for y in 0..H * scale {
                let at = y * stride + 256 * scale * 4;
                if at + 256 * scale * 4 <= frame.len() {
                    for px in frame[at..at + 256 * scale * 4].chunks_exact_mut(4) {
                        px.copy_from_slice(&[0, 0, 0, 0xff]);
                    }
                }
            }
        }
        // Right after a jump, a done player's banner as drawn before it:
        // the sky beside it over it, for that frame. Garbled by the game's
        // letters: the banner as last shown.
        let stride = 512 * scale * 4;
        let banner_rows = |y: usize| {
            let at = (BANNER_PASTE_RECT.y * scale + y) * stride + BANNER_PASTE_RECT.x * scale * 4;
            at..at + BANNER_PASTE_RECT.w * scale * 4
        };
        if c.cover_frames > 0 {
            match &c.shown_banner {
                Some((s, rows)) if c.paste_banner && *s == scale && BANNER_PASTE_RECT.y * scale * stride + rows.len() <= frame.len() => {
                    let w = BANNER_PASTE_RECT.w * scale * 4;
                    for y in 0..BANNER_PASTE_RECT.h * scale {
                        frame[banner_rows(y)].copy_from_slice(&rows[y * w..(y + 1) * w]);
                    }
                }
                _ => fill_rows(frame, scale, BANNER_RECT, BANNER_RECT.x - 1),
            }
        } else {
            c.paste_banner = false;
            if (BANNER_PASTE_RECT.y + BANNER_PASTE_RECT.h) * scale * stride <= frame.len() {
                let mut rows = Vec::with_capacity(BANNER_PASTE_RECT.w * BANNER_PASTE_RECT.h * scale * scale * 4);
                for y in 0..BANNER_PASTE_RECT.h * scale {
                    rows.extend_from_slice(&frame[banner_rows(y)]);
                }
                c.shown_banner = Some((scale, rows));
            }
        }
        // A done player's timer, while they hide being done: the other
        // console's digits (see `observe`).
        if c.timer_trail.len() > DIGITS_TO_SCREEN_TICKS {
            for sprite in &c.timer_trail[0] {
                paint_sprite(frame, scale, sprite);
            }
        }
        // The Noise number: the box's colour over the digits, then what
        // stands in its place for this box colour.
        if h.hides(seat, item::NOISE_NUMBER) {
            fill_rows(frame, scale, NOISE_DIGITS, NOISE_BOX_SAMPLE_X);
            let sheet = match h.hidden_noise() {
                sango_match::spectator::HiddenNoise::Ranges => Some(0),
                sango_match::spectator::HiddenNoise::QuestionMarks => Some(1 + c.noise_question),
                sango_match::spectator::HiddenNoise::ColourOnly => None,
            };
            if let (Some(sheet), Some(box_colour)) = (sheet, pixel(frame, scale, NOISE_BOX_COLOUR_AT)) {
                let band = noise_band(box_colour);
                let shift = brightness_shift(box_colour, NOISE_BOX_COLOURS[band]);
                let stride = 512 * scale * 4;
                for &(x, y, colour) in &noise_sheets()[sheet][band] {
                    let colour = [tint(colour[0], shift), tint(colour[1], shift), tint(colour[2], shift), 0xff];
                    for sy in y * scale..(y + 1) * scale {
                        for sx in x * scale..(x + 1) * scale {
                            let at = sy * stride + sx * 4;
                            if at + 4 <= frame.len() {
                                frame[at..at + 4].copy_from_slice(&colour);
                            }
                        }
                    }
                }
            }
        }
        // Done with the Custom Screen: the bar shows the cards just
        // picked, so unless the player shows them, it stays as the viewer
        // last saw it before OK (emptied, it would tell that they're
        // done) until the Custom Screen closes. Joined since: empty.
        let stride = 512 * scale * 4;
        let bar_rows = BAR_ROWS.start * scale * stride..(BAR_ROWS.end * scale * stride).min(frame.len());
        if c.done && h.hides(seat, item::HAND_WHEN_DONE) {
            // Hand and count both hidden: before OK the bar only ever
            // said "Hidden" on an empty bar, so that, drawn on the live
            // bar (a bar kept from the match's opening fade stayed faded).
            if h.hides(seat, item::HAND) && h.hides(seat, item::HAND_COUNT) {
                if let Some(bar) = cover_bar(frame, scale, 0..=W) {
                    draw_hidden(frame, scale, c.hidden_text.as_deref(), bar);
                }
                return;
            }
            match &c.shown_bar {
                Some((s, bar)) if *s == scale && bar.len() == bar_rows.len() => {
                    // Only the top screen's half of each row.
                    for (row, src) in frame[bar_rows].chunks_mut(stride).zip(bar.chunks(stride)) {
                        row[..256 * scale * 4].copy_from_slice(&src[..256 * scale * 4]);
                    }
                }
                _ => {
                    // Joined since (nothing seen before OK): the bar as
                    // this player's hiding shows it with no card up, and
                    // "Hidden" where they hide their hand.
                    if let Some(bar) = cover_bar(frame, scale, 0..=W) {
                        if h.hides(seat, item::HAND) {
                            draw_hidden(frame, scale, c.hidden_text.as_deref(), bar);
                        }
                    }
                }
            }
            return;
        }
        // The bar's inside in its own colour, as it looks with no card:
        // the class squares' part for the count, the rest for the cards.
        match (h.hides(seat, item::HAND), h.hides(seat, item::HAND_COUNT)) {
            (true, true) => {
                // The count hidden too: "Hidden" whether or not a card
                // is up, so it tells nothing.
                if let Some(bar) = cover_bar(frame, scale, 0..=W) {
                    draw_hidden(frame, scale, c.hidden_text.as_deref(), bar);
                }
            }
            (true, false) => {
                // A card up now? Then a blank one in its place.
                let up = pixel(frame, scale, BAR_SAMPLE).is_some_and(|bar| {
                        (PICTURE.y..PICTURE.y + PICTURE.h)
                            .any(|y| (PICTURE.x..PICTURE.x + PICTURE.w).any(|x| pixel(frame, scale, (x, y)) != Some(bar)))
                    });
                let class = if h.hides(seat, item::CARD_CLASS) { WHITE } else { c.card_class };
                if let Some(bar) = cover_bar(frame, scale, SQUARES_END_X + 1..=W) {
                    if up {
                        draw_art(frame, scale, PICTURE, &blank_cards()[class], bar);
                        draw_hidden(frame, scale, c.hidden_text.as_deref(), bar);
                    }
                }
            }
            (false, true) => {
                cover_bar(frame, scale, 0..=SQUARES_END_X);
            }
            (false, false) => {}
        }
        // The class hidden, the count shown: white squares over the ones
        // shown. Under them are the game's own squares in their classes'
        // colours; every class's square has the same outline, and what
        // the art leaves uncovered at its corners is the same for all of
        // them (checked on a recorded match's 64 squares).
        if h.hides(seat, item::CARD_CLASS) && !h.hides(seat, item::HAND_COUNT) && bar_on_screen(frame, scale) {
            if let Some(bar) = pixel(frame, scale, BAR_SAMPLE) {
                let mut covered = false;
                for k in 0..MAX_SQUARES {
                    let r = Rect { x: SQUARES_RIGHT_X - SQUARE_W * k, y: SQUARES_Y, w: SQUARE_W, h: SQUARE_H };
                    if pixel(frame, scale, (r.x + SQUARE_W / 2, r.y + SQUARE_H / 2)) != Some(bar) {
                        draw_art(frame, scale, r, white_square(), bar);
                        covered = true;
                    }
                }
                if covered {
                    count(3);
                }
            }
        }
        // Kept only as the game drew it: a viewer catching up (a jump to
        // a snapshot), or a console not drawn while not shown, can give a
        // frame that isn't (all white), which kept and pasted after OK
        // was a white strip.
        if bar_drawn {
            c.shown_bar = Some((scale, frame[bar_rows].to_vec()));
        }
    }
}
