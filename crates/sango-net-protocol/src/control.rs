//! Wire protocol for the reliable control/lobby channel: the `Packet`
//! enum + bincode framing (moved verbatim from the sango bin crate's
//! `net/control/protocol.rs`), the commit/reveal `NegotiatedState` and
//! its commitment construction, and the reveal's chunking constant.
//!
//! `VERSION` is derived from [`crate::PROTOCOL_VERSION`] (the
//! signaling-server reject path sends the full u32; the per-peer Hello
//! sends this u8), so the two can't disagree — but the Hello field is a
//! byte, so the version must stay ≤ 0xff. The assert below turns the
//! eventual overflow into a build failure instead of a silent wrap that
//! would let peers 256 versions apart negotiate as "equal".

use bincode::Options;
use std::sync::LazyLock;

pub const VERSION: u8 = crate::PROTOCOL_VERSION as u8;
const _: () = assert!(
    crate::PROTOCOL_VERSION <= u8::MAX as u32,
    "PROTOCOL_VERSION no longer fits the Hello packet's u8; widen the wire field before bumping past 0xff"
);

/// The reveal stream's chunking: the zstd'd [`NegotiatedState`] travels
/// as [`Chunk`] packets of at most this many payload bytes (the last
/// one smaller), inside the control channel's 64 KiB packet limit.
pub const REVEAL_CHUNK_SIZE: usize = 32 * 1024;

static BINCODE_OPTIONS: LazyLock<
    bincode::config::WithOtherLimit<
        bincode::config::WithOtherIntEncoding<bincode::config::DefaultOptions, bincode::config::VarintEncoding>,
        bincode::config::Bounded,
    >,
> = LazyLock::new(|| {
    bincode::DefaultOptions::new()
        .with_varint_encoding()
        .with_limit(64 * 1024)
});

static STATE_BINCODE_OPTIONS: LazyLock<
    bincode::config::WithOtherIntEncoding<bincode::config::DefaultOptions, bincode::config::VarintEncoding>,
> = LazyLock::new(|| bincode::DefaultOptions::new().with_varint_encoding());

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub enum Packet {
    // Handshake.
    Hello(Hello),

    // Ping.
    Ping(Ping),
    Pong(Pong),

    // Lobby.
    Settings(Settings),
    Commit(Commit),
    Uncommit(Uncommit),
    ChunkStart(ChunkStart),
    Chunk(Chunk),
    StartMatch(StartMatch),

    /// Sent once the sender's pair has finished priming to its link
    /// battle. Neither side advances a tick until it has both primed
    /// itself and seen this, so the two start within a round trip of
    /// each other however far apart their prime times land. See
    /// [`Primed`].
    Primed(Primed),

    // The live match's per-frame Input / EndOfRound / EndOfMatch traffic no
    // longer rides this reliable channel — it's the data plane's job, carried
    // as `data::wire` frames/markers over a separate unreliable channel (see
    // [`crate::data`]). Only lobby/handshake packets remain here, plus:
    /// Deliberate mid-match quit, sent just before teardown. The teardown's
    /// close_notify alone is ambiguous to the peer — its own reconnect
    /// produces the same clean EOF — so without this it burns the short
    /// reconnect path on us; the goodbye lets it end at once.
    /// A peer that predates this variant fails to decode it, which its
    /// mid-match watch ignores as stray traffic (hence no version bump) —
    /// it just falls back to that window.
    Goodbye(Goodbye),
}

impl Packet {
    pub fn serialize(&self) -> bincode::Result<Vec<u8>> {
        BINCODE_OPTIONS.serialize(self)
    }

    pub fn deserialize(d: &[u8]) -> bincode::Result<Self> {
        BINCODE_OPTIONS.deserialize(d)
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Hello {
    pub protocol_version: u8,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Commit {
    pub commitment: [u8; 16],
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Uncommit {}

/// Opens a reveal stream: the total byte length of the zstd'd
/// NegotiatedState the Chunk packets that follow will carry. The
/// receiver counts arriving bytes against this — there is no
/// end-of-stream sentinel.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct ChunkStart {
    pub len: u64,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Chunk {
    pub chunk: Vec<u8>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Ping {
    pub ts: u16,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Pong {
    pub ts: u16,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct PatchInfo {
    pub name: String,
    pub version: semver::Version,
    /// What the sender's copy does to the ROM
    /// (`sango_mods::Package::rom_hash`), so two different files under
    /// one name and version don't start a match. `None`: the sender
    /// doesn't have the package.
    pub hash: Option<[u8; 32]>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct GameInfo {
    pub family_and_variant: (String, u8),
    pub patch: Option<PatchInfo>,
    /// The sender's shared Sango Mod and Patches (`sango_mods`), sorted
    /// by name. Both players need the same list to play.
    pub mods: Vec<PatchInfo>,
    /// How the sender's build simulates this game
    /// (`sango_match::Backend::sim_version`, the same number its
    /// replays are stamped with). Two builds that disagree here would
    /// simulate the same inputs into different matches, so the lobby
    /// refuses the pairing before either side commits.
    ///
    /// This is what keeps a change to one game's netplay from costing
    /// every game a [`crate::PROTOCOL_VERSION`] bump: the protocol
    /// version gates the wire, this gates the simulation, and only the
    /// games that actually changed are turned away.
    pub sim_version: u32,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub nickname: String,
    pub match_type: (u8, u8),
    pub game_info: Option<GameInfo>,
    pub blind_setup: bool,
    /// Live spectating (Sango): this player's choices for spectators.
    /// See [`Spectators`].
    pub spectators: Spectators,
    /// Index in the DS firmware palette (0–15), or absent.
    pub firmware_color: Option<u8>,
    /// Whether the sender's Star Force 3 matches are on sim 15 (the
    /// default; their Sim 14 setting is off). Their `sim_version`
    /// doesn't tell it while their direct wireless input is off, and the
    /// lobby names every setting the two players differ on.
    pub sf3_sim15: bool,
    /// The sender's copies of the packages the receiver uses, so the
    /// receiver hears about a different file too, even when the sender
    /// doesn't use the package.
    pub peer_mods: Vec<PatchInfo>,
}

pub const DS_FIRMWARE_COLOR_COUNT: u8 = 16;

pub fn ds_firmware_color(color: u8) -> Option<u8> {
    (color < DS_FIRMWARE_COLOR_COUNT).then_some(color)
}

/// One player's live spectating choices, sent with their lobby
/// [`Settings`].
///
/// Every match can be watched by whoever has its code (see
/// [`crate::derive::spectate_code`]); `hidden` only keeps it out of the
/// public list, and either player setting it is enough. Each player
/// decides what viewers may see of their *own* screens: `public_preset`
/// for everyone, `password_preset` for viewers with that player's
/// password. The password itself stays with its player's Sango; only its
/// salted hash travels, for the side that uploads the match to hand to
/// the spectating server.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spectators {
    /// "Don't allow spectators": not in the public list (code only).
    pub hidden: bool,
    pub public_preset: SpectatorPreset,
    pub password_preset: SpectatorPreset,
    pub password: PasswordHash,
    /// What viewers without the password see, item by item
    /// (`sango_match::spectator`'s bits): the preset's, or the player's
    /// own choice.
    pub public_shown: u32,
    /// What viewers with the password see, the same way (on top of
    /// `public_shown`).
    pub password_shown: u32,
}

/// A spectator password as the server checks it: `hash` =
/// SHA-256(`salt` || the password in UTF-8). All zero: none.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PasswordHash {
    pub salt: [u8; 16],
    pub hash: [u8; 32],
}

impl PasswordHash {
    pub fn of(salt: [u8; 16], password: &str) -> Self {
        use sha2::Digest;
        let mut h = sha2::Sha256::new();
        h.update(salt);
        h.update(password.as_bytes());
        Self {
            salt,
            hash: h.finalize().into(),
        }
    }

    pub fn is_set(&self) -> bool {
        *self != Self::default()
    }
}

/// A fresh spectator password for one match: 8 characters a person can
/// read out and type (no 0/O, 1/l/I), and its hash.
pub fn new_spectator_password(rng: &mut impl rand::Rng) -> (String, PasswordHash) {
    const ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let password: String = (0..8)
        .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
        .collect();
    let mut salt = [0u8; 16];
    rng.fill(&mut salt);
    let hash = PasswordHash::of(salt, &password);
    (password, hash)
}

/// Listed; when watched: nothing for the public, everything with the
/// password.
impl Default for Spectators {
    fn default() -> Self {
        Self {
            hidden: false,
            public_preset: SpectatorPreset::ShowNothing,
            password_preset: SpectatorPreset::ShowEverything,
            password: PasswordHash::default(),
            public_shown: 0,
            password_shown: u32::MAX,
        }
    }
}

/// What a viewer may be shown of a player's screens (the spectating
/// server's `Preset`). Only carried as match info so far; the viewer's
/// Sango applies it.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpectatorPreset {
    ShowNothing,
    ShowHand,
    ShowEverything,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct StartMatch {}

/// "My pair is primed and I am ready to tick."
///
/// Priming is a pure function of ROM/save/rtc, so both peers walk to the
/// same state — but they take as long as their own hardware takes, and
/// nothing else on the wire marks the boundary. Without this the peer
/// that finishes first starts advancing alone, piling its own inputs up
/// with nothing to match them against, and trips the input-queue stall
/// watchdog into a spurious mid-match reconnect while the other side is
/// still walking menus.
///
/// `at_us` is the sender's link clock (µs since its in-match channel came
/// up, the clock its datagrams' `tx_us` stamps count) when its pair
/// primed. With the clock offset the stamps measure, each side turns the
/// two prime times into one agreed start instant. A re-announce after a
/// reconnect carries the same value.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Primed {
    pub at_us: u64,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct Goodbye {}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug)]
pub struct NegotiatedState {
    pub nonce: [u8; 16],
    /// Sender's wall clock at commit time, milliseconds since the unix epoch.
    /// The offerer's value becomes the match clock: the fixed time every core
    /// on both sides pins its cart RTC to, and the `ts` recorded in the replay
    /// metadata — so RTC-reading games (exe45) run deterministically in PvP
    /// and on playback.
    pub ts: u64,
    pub save_data: Vec<u8>,
    /// Firmware color at Ready, bound to the committed save and clock.
    pub firmware_color: Option<u8>,
}

impl NegotiatedState {
    pub fn serialize(&self) -> bincode::Result<Vec<u8>> {
        STATE_BINCODE_OPTIONS.serialize(self)
    }

    pub fn deserialize(d: &[u8]) -> bincode::Result<Self> {
        STATE_BINCODE_OPTIONS.deserialize(d)
    }
}

/// `Shake128("tango:lobby:" || buf)` truncated to 16 bytes — the commitment
/// hash over the compressed reveal. Shared by the lobby challenge flow and the
/// peer-to-peer reveal verification so both ends agree on the construction.
pub fn make_commitment(buf: &[u8]) -> [u8; 16] {
    use sha3::digest::{ExtendableOutput, Update, XofReader};
    let mut h = sha3::Shake128::default();
    h.update(b"tango:lobby:");
    h.update(buf);
    let mut out = [0u8; 16];
    h.finalize_xof().read(&mut out);
    out
}
