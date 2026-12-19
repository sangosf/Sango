//! tango's concrete in-match payload for the unreliable netplay datagram
//! channel: the [`Element`] each seq slot carries, the [`Meta`] side-channel
//! that rides on every frame, and the [`InMatch`] [`rennet::Codec`] descriptor
//! that pairs them, plus the queue-budget constants the horizon is sized
//! from.
//!
//! The envelope (per-tick seq `base`, the delta-encoded cumulative `ack`, and
//! the per-frame [`Meta`]), the LEB128 codec, and the redundancy-window /
//! cumulative-ack reliability machinery all live in the transport- and
//! packing-agnostic [`rennet`] crate. rennet owns the run framing too — it
//! concatenates the elements and decodes them back until the datagram runs out,
//! so each [`Element`] only has to self-delimit and the [`Meta`] likewise. This
//! module supplies both (tango's meta is the time-sync `tick_advantage` plus the
//! clock-sync stamps, see [`Meta`]).
//!
//! The element run is the last thing in the datagram, so it needs no length
//! prefix — rennet reads elements until the bytes run out. Elements are
//! **variable-length**, tagged by the top bit of their first byte:
//!
//! * an **input** is two bytes — first the tag-and-high byte (top bit clear;
//!   bit 6 flags a stylus sample; bits 4..0 are joyflags bits 12..8), then the
//!   joyflags low byte — plus, when the stylus flag is set, two more bytes for
//!   the touch x and y;
//! * a **marker** (round/match boundary) is a single byte with the top bit set
//!   and the kind in the low bits.
//!
//! So inputs (the common case) stay two bytes — the stylus costs two more only
//! on the console that has one, and only while it is down — while markers cost
//! just one, and the decoder tells them apart from that first byte alone.

use std::io;

/// The 13-bit input mask inputs are packed under: the GBA's 10 bits,
/// the DS's X and Y, and the DS's mic-static bit above them. Kept as
/// this crate's own constant so the pure codec crate doesn't drag in the
/// emulator stack; `sango-session` const-asserts it equal to
/// `sango_match::keys::MASK` (it sees both crates).
pub const KEYS_MASK: u16 = 0x1fff;

/// The input-buffer depth the rollback horizon is sized from: local
/// inputs buffered with nothing from the peer to match them. Once the
/// reconnect watchdog's trip depth; a session now holds far short of it
/// (its guess-ahead cap) and trips on the peer's silence instead, so this
/// is the bound no queue outgrows. 180 frames ≈ 3 s of play (at 60 fps,
/// just above the GBA frame rate).
pub const RECONNECT_QUEUE_LENGTH: usize = 180;

/// Slack between the reconnect trip depth and the hard overflow bail —
/// see [`RECONNECT_QUEUE_LENGTH`]. It need not match the trip depth
/// itself; the slop it has to cover is a handful of frames, far short
/// of the depth's worth of growth. 90 frames ≈ 1.5 s.
const STALL_HEADROOM: usize = 90;

/// Per-side input-queue capacity (the rollback horizon): how many local
/// inputs may sit unmatched against remote ones (and vice versa) before
/// the match bails. Derived from [`RECONNECT_QUEUE_LENGTH`] — the
/// backpressure bound other layers size against (rennet's redundancy
/// window and reorder buffer via [`HORIZON`]).
pub const MAX_QUEUE_LENGTH: usize = RECONNECT_QUEUE_LENGTH + STALL_HEADROOM;

/// Top bit of an element's first byte: set => a 1-byte marker, clear => an
/// input's tag-and-high byte (always clear there — joyflags fit in 13 bits and
/// the flag bits stop at bit 6).
const MARKER_FLAG: u8 = 0x80;

/// Bit 6 of an input's first byte: a stylus sample (two coordinate bytes)
/// follows the joyflags low byte. Bit 5 is reserved and written zero; bit 4 is
/// the joyflags' own bit 12 (the mic), which used to be reserved beside it.
const TOUCH_FLAG: u8 = 0x40;

/// Marker kind, carried in the low bits of a marker byte.
const KIND_END_OF_MATCH: u8 = 1;

/// Hard cap on elements decoded from one datagram. A legitimate redundancy
/// window can't exceed the rollback horizon (the out-stream trims it to that),
/// so a datagram claiming more is malformed or hostile; rennet enforces this in
/// [`Frame::decode`](rennet::Frame::decode) via [`InMatch::MAX_RUN`].
const MAX_ENTRIES: usize = MAX_QUEUE_LENGTH;

/// Rollback horizon for the in-match reliability streams: a gap wider than this
/// can't be rolled back to, so the receiver bails. Sized to the input-buffer
/// budget ([`MAX_QUEUE_LENGTH`]).
pub const HORIZON: u32 = MAX_QUEUE_LENGTH as u32;

/// Cumulative ack frontier — re-exported so callers keep saying `data::Ack`.
pub use rennet::Ack;

/// One whole in-match datagram: tango's [`Element`] run and [`Meta`] wired into
/// the generic [`rennet::Frame`] via the [`InMatch`] descriptor. A `Frame` *is*
/// the message — see [`rennet::frame`] for the envelope layout. Build them with
/// [`data_frame`]; an "ack-only" frame is just one with no entries.
pub type Frame = rennet::Frame<InMatch>;

/// The [`rennet::Protocol`] descriptor for tango's in-match datagrams: pairs the
/// [`Element`] stream with the [`Meta`] side-channel. A zero-sized marker — it's
/// only ever a type parameter (`rennet::Frame<InMatch>`, stream aliases, …).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InMatch;

impl rennet::Protocol for InMatch {
    type Element = Element;
    type Meta = Meta;
    const MAX_RUN: usize = MAX_ENTRIES;
}

/// The per-frame meta tango rides on every in-match datagram. It's a struct
/// rather than a bare `i16` so more synced-once-per-frame fields can join
/// `tick_advantage` without touching the wire plumbing — add a field here
/// and extend its [`Codec`](rennet::Codec) impl.
///
/// Wire form: `tick_advantage` (svarint), a flags byte, then the optional
/// parts in flag order — [`META_TX`]: `tx_us` (u32 LE); [`META_ECHO`]:
/// `echo.tx_us` (u32 LE) and `echo.hold_us` (uvarint); [`META_LEAD`]:
/// `lead.lead_us` (svarint) and `lead.seq_back` (uvarint);
/// [`META_STATE_HASH`]: `state_hash.tick` (uvarint) and `state_hash.hash`
/// (u64 LE). Unknown flag bits are an error: the parts they would
/// announce have no length.
///
/// rennet keeps the latest pushed meta and repeats it on every resend, so
/// the clock fields are built fresh for each datagram by the sender and
/// read off each datagram by the receiver (rennet's `accept` only keeps the
/// newest-by-seq meta).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    /// The newest local input's time-sync lead, fed to the throttler on the far
    /// side.
    pub tick_advantage: i16,
    /// The sender's link clock when it sent this datagram: µs since its
    /// in-match channel came up, wrapping.
    pub tx_us: Option<u32>,
    /// The newest `tx_us` the sender has received, and how long it held it.
    pub echo: Option<Echo>,
    /// The sender's newest tick-lead sample.
    pub lead: Option<Lead>,
    /// The sender's newest settled-state hash, for the desync check.
    pub state_hash: Option<StateHash>,
}

/// The in-match desync check's sample: a hash of the sender's settled
/// state at `tick` (the number of input rows folded into it). Repeated on
/// every datagram until a newer one replaces it, so a lost datagram loses
/// nothing; the receiver compares it with its own hash of the same tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateHash {
    pub tick: u32,
    pub hash: u64,
}

/// An NTP-style echo: the peer's `tx_us`, returned with the time it was held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Echo {
    /// The `tx_us` of the newest datagram the sender received.
    pub tx_us: u32,
    /// µs between that datagram's arrival and this one's send.
    pub hold_us: u32,
}

/// One tick-lead sample: for seq `j`, when the peer's seq `j` arrived at the
/// sender minus the sender's own reference instant for tick `j` (its pacer
/// deadline plus its typical lateness), both on the sender's clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lead {
    pub lead_us: i32,
    /// `j` counted back from this frame's newest seq (`base + len - 1`).
    pub seq_back: u32,
}

/// [`Meta`] flag: `tx_us` follows.
pub const META_TX: u8 = 0x01;
/// [`Meta`] flag: a [`Lead`] follows.
pub const META_LEAD: u8 = 0x02;
/// [`Meta`] flag: an [`Echo`] follows.
pub const META_ECHO: u8 = 0x04;
/// [`Meta`] flag: a [`StateHash`] follows.
pub const META_STATE_HASH: u8 = 0x08;

fn write_u32<W: io::Write>(w: &mut W, v: u32) -> io::Result<()> {
    w.write_all(&v.to_le_bytes())
}

fn read_u32<R: io::Read>(r: &mut R) -> io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_u32_varint<R: io::Read>(r: &mut R, what: &str) -> io::Result<u32> {
    u32::try_from(rennet::read_uvarint(r)?).map_err(|_| invalid(format!("{what} out of range")))
}

impl rennet::Codec for Meta {
    fn encode<W: io::Write>(&self, w: &mut W) -> io::Result<()> {
        rennet::write_svarint(w, self.tick_advantage as i64)?;
        let mut flags = 0u8;
        if self.tx_us.is_some() {
            flags |= META_TX;
        }
        if self.lead.is_some() {
            flags |= META_LEAD;
        }
        if self.echo.is_some() {
            flags |= META_ECHO;
        }
        if self.state_hash.is_some() {
            flags |= META_STATE_HASH;
        }
        w.write_all(&[flags])?;
        if let Some(tx) = self.tx_us {
            write_u32(w, tx)?;
        }
        if let Some(echo) = self.echo {
            write_u32(w, echo.tx_us)?;
            rennet::write_uvarint(w, echo.hold_us as u64)?;
        }
        if let Some(lead) = self.lead {
            rennet::write_svarint(w, lead.lead_us as i64)?;
            rennet::write_uvarint(w, lead.seq_back as u64)?;
        }
        if let Some(sh) = self.state_hash {
            rennet::write_uvarint(w, sh.tick as u64)?;
            w.write_all(&sh.hash.to_le_bytes())?;
        }
        Ok(())
    }

    fn decode<R: io::Read>(r: &mut R) -> io::Result<Option<Self>> {
        // The meta is required: a short read errors (never a clean `None`).
        let tick_advantage =
            i16::try_from(rennet::read_svarint(r)?).map_err(|_| invalid("tick_advantage out of range".to_string()))?;
        let mut flags = [0u8; 1];
        r.read_exact(&mut flags)?;
        let flags = flags[0];
        if flags & !(META_TX | META_LEAD | META_ECHO | META_STATE_HASH) != 0 {
            return Err(invalid(format!("unknown meta flags: {flags:#04x}")));
        }
        let tx_us = if flags & META_TX != 0 { Some(read_u32(r)?) } else { None };
        let echo = if flags & META_ECHO != 0 {
            let tx_us = read_u32(r)?;
            let hold_us = read_u32_varint(r, "echo hold")?;
            Some(Echo { tx_us, hold_us })
        } else {
            None
        };
        let lead = if flags & META_LEAD != 0 {
            let lead_us =
                i32::try_from(rennet::read_svarint(r)?).map_err(|_| invalid("lead out of range".to_string()))?;
            let seq_back = read_u32_varint(r, "lead seq")?;
            Some(Lead { lead_us, seq_back })
        } else {
            None
        };
        let state_hash = if flags & META_STATE_HASH != 0 {
            let tick = read_u32_varint(r, "state hash tick")?;
            let mut b = [0u8; 8];
            r.read_exact(&mut b)?;
            Some(StateHash {
                tick,
                hash: u64::from_le_bytes(b),
            })
        } else {
            None
        };
        Ok(Some(Meta {
            tick_advantage,
            tx_us,
            echo,
            lead,
            state_hash,
        }))
    }
}

/// One element of the input stream, occupying a single seq slot: either a tick's
/// input, or a round/match boundary that rides in-band on the seq line (see the
/// module header for its wire packing).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    /// One tick's input.
    Input {
        /// The 13-bit input word (the GBA pad layout, which the DS
        /// extends with X, Y and its mic bit; higher bits must be 0).
        joyflags: u16,
        /// The stylus, for the console that has one: its position on
        /// the touch screen in that screen's own pixels (the DS's fits
        /// a byte per axis), or `None` for a lifted stylus.
        touch: Option<(u8, u8)>,
    },
    /// End-of-match boundary.
    EndOfMatch,
}

impl rennet::Codec for Element {
    /// Write this element's wire bytes (see the module header).
    fn encode<W: io::Write>(&self, w: &mut W) -> io::Result<()> {
        match *self {
            Element::Input { joyflags, touch } => {
                assert!(
                    joyflags & !KEYS_MASK == 0,
                    "joyflags use reserved high bits: {joyflags:#06x}"
                );
                // Tag-and-high byte first; its top bit is clear, which is what
                // tells an input from a marker on the way back in.
                let mut b0 = (joyflags >> 8) as u8;
                if touch.is_some() {
                    b0 |= TOUCH_FLAG;
                }
                w.write_all(&[b0, joyflags as u8])?;
                if let Some((x, y)) = touch {
                    w.write_all(&[x, y])?;
                }
                Ok(())
            }
            Element::EndOfMatch => w.write_all(&[MARKER_FLAG | KIND_END_OF_MATCH]),
        }
    }

    /// Read one element off `r` — the top bit of the first byte tells an input
    /// from a marker. `None` at a clean EOF (the run's end); an input cut off
    /// mid-element is a truncation error.
    fn decode<R: io::Read>(r: &mut R) -> io::Result<Option<Self>> {
        let mut b0 = [0u8; 1];
        // 0 bytes read = clean EOF at the run boundary.
        if r.read(&mut b0)? == 0 {
            return Ok(None);
        }
        let b0 = b0[0];
        let element = if b0 & MARKER_FLAG != 0 {
            match b0 & !MARKER_FLAG {
                KIND_END_OF_MATCH => Element::EndOfMatch,
                other => return Err(invalid(format!("unknown marker kind: {other}"))),
            }
        } else {
            // Input: the joyflags low byte, then the stylus coordinates if the
            // tag flagged them (EOF inside either is a truncated element, not a
            // clean end).
            let mut b1 = [0u8; 1];
            r.read_exact(&mut b1)?;
            let joyflags = ((b0 as u16) << 8 | b1[0] as u16) & KEYS_MASK;
            let touch = if b0 & TOUCH_FLAG != 0 {
                let mut xy = [0u8; 2];
                r.read_exact(&mut xy)?;
                Some((xy[0], xy[1]))
            } else {
                None
            };
            Element::Input { joyflags, touch }
        };
        Ok(Some(element))
    }
}

fn invalid(msg: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

/// Build an in-match frame from the `base`/`ack` header, the per-frame [`Meta`],
/// and a run of [`Element`]s — a thin [`rennet::Frame::new`] wrapper that pins
/// the [`InMatch`] descriptor. An empty `entries` makes an "ack-only" frame.
pub fn data_frame(base: u32, ack: Ack, meta: Meta, entries: Vec<Element>) -> Frame {
    rennet::Frame::new(base, ack, meta, entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(joyflags: u16) -> Element {
        Element::Input { joyflags, touch: None }
    }

    #[test]
    fn tango_entries_exact_bytes() {
        // base=12345, ack=12345 (delta 0), meta tick_advantage=+2 and no
        // flags, [Right(0x010), A(0x001)]. Untouched inputs are two bytes
        // (tag-and-high, low).
        let meta = Meta {
            tick_advantage: 2,
            ..Meta::default()
        };
        let f = data_frame(12345, 12345, meta, vec![keys(0x010), keys(0x001)]);
        assert_eq!(f.to_vec(), vec![0xB9, 0x60, 0x00, 0x04, 0x00, 0x00, 0x10, 0x00, 0x01]);
    }

    #[test]
    fn touched_input_exact_bytes() {
        // A stylus sample sets bit 6 of the tag byte and appends (x, y); the
        // joyflags' high bits share the tag byte below it.
        let f = data_frame(
            9,
            9,
            Meta::default(),
            vec![Element::Input {
                joyflags: 0xf01,
                touch: Some((128, 96)),
            }],
        );
        assert_eq!(f.to_vec(), vec![0x09, 0x00, 0x00, 0x00, 0x4f, 0x01, 128, 96]);
    }

    #[test]
    fn all_variants_roundtrip() {
        let f = data_frame(
            7,
            6,
            Meta {
                tick_advantage: -3,
                ..Meta::default()
            },
            vec![
                // Every input bit set, mic included: the tag byte carries
                // the top of the word, so a full one has to survive it.
                keys(0x1fff),
                keys(0),
                Element::Input {
                    joyflags: 0x3,
                    touch: Some((255, 191)),
                },
                Element::Input {
                    joyflags: 0,
                    touch: Some((0, 0)),
                },
                Element::EndOfMatch,
            ],
        );
        assert_eq!(Frame::decode(&mut &f.to_vec()[..]).unwrap(), f);
    }

    #[test]
    fn truncated_touch_errors() {
        // base=1, ack=1, meta=0 (no flags), then a touch-flagged input whose
        // coordinate bytes are missing.
        let bytes = vec![0x01, 0x00, 0x00, 0x00, 0x43, 0x01];
        assert!(Frame::decode(&mut &bytes[..]).is_err());
    }

    #[test]
    fn empty_run_is_an_ack_only_frame() {
        // No entries: base=9, ack=9 (delta 0), meta tick_advantage=0 and no
        // flags, no run.
        let f = data_frame(9, 9, Meta::default(), vec![]);
        assert_eq!(f.to_vec(), vec![0x09, 0x00, 0x00, 0x00]);
        let back = Frame::decode(&mut &f.to_vec()[..]).unwrap();
        assert_eq!(back, f);
        assert!(back.entries.is_empty());
    }

    #[test]
    fn unknown_marker_kind_errors() {
        // base=1, ack=1, meta=0 (no flags), then a marker byte (top bit set)
        // with an undefined kind (2).
        let bytes = vec![0x01, 0x00, 0x00, 0x00, 0x82];
        assert!(Frame::decode(&mut &bytes[..]).is_err());
    }

    #[test]
    fn truncated_input_errors() {
        // base=1, ack=1, meta=0 (no flags), then a lone input high byte with
        // no low byte.
        let bytes = vec![0x01, 0x00, 0x00, 0x00, 0x03];
        assert!(Frame::decode(&mut &bytes[..]).is_err());
    }

    fn clock_meta() -> Meta {
        Meta {
            tick_advantage: -1,
            tx_us: Some(0x0403_0201),
            echo: Some(Echo {
                tx_us: 0x0807_0605,
                hold_us: 300,
            }),
            lead: Some(Lead {
                lead_us: -70,
                seq_back: 2,
            }),
            state_hash: None,
        }
    }

    #[test]
    fn clock_meta_exact_bytes() {
        // base=5, ack=5, tick_advantage=-1 (0x01), flags TX|LEAD|ECHO (0x07),
        // tx_us LE, echo tx_us LE, hold 300 (0xac 0x02), lead -70 (0x8b 0x01),
        // seq_back 2, then one input.
        let f = data_frame(5, 5, clock_meta(), vec![keys(0x001)]);
        assert_eq!(
            f.to_vec(),
            vec![
                0x05, 0x00, 0x01, 0x07, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0xac, 0x02, 0x8b, 0x01, 0x02,
                0x00, 0x01
            ]
        );
    }

    #[test]
    fn clock_meta_roundtrips() {
        let full = clock_meta();
        let only_tx = Meta {
            tx_us: Some(u32::MAX),
            ..Meta::default()
        };
        let only_lead = Meta {
            lead: Some(Lead {
                lead_us: i32::MIN,
                seq_back: u32::MAX,
            }),
            ..Meta::default()
        };
        let only_echo = Meta {
            echo: Some(Echo {
                tx_us: 0,
                hold_us: u32::MAX,
            }),
            ..Meta::default()
        };
        let only_hash = Meta {
            state_hash: Some(StateHash {
                tick: u32::MAX,
                hash: u64::MAX,
            }),
            ..Meta::default()
        };
        let everything = Meta {
            state_hash: Some(StateHash {
                tick: 600,
                hash: 0x0123_4567_89ab_cdef,
            }),
            ..full
        };
        for meta in [full, only_tx, only_lead, only_echo, only_hash, everything] {
            let f = data_frame(70_000, 69_990, meta, vec![keys(0x3), Element::EndOfMatch]);
            assert_eq!(Frame::decode(&mut &f.to_vec()[..]).unwrap(), f);
            let ack_only = data_frame(3, 3, meta, vec![]);
            assert_eq!(Frame::decode(&mut &ack_only.to_vec()[..]).unwrap(), ack_only);
        }
    }

    #[test]
    fn unknown_meta_flag_errors() {
        // base=1, ack=1, meta=0, flags with an undefined bit (0x10).
        let bytes = vec![0x01, 0x00, 0x00, 0x10];
        assert!(Frame::decode(&mut &bytes[..]).is_err());
    }

    #[test]
    fn state_hash_meta_exact_bytes() {
        // base=5, ack=5, tick_advantage=0, flags STATE_HASH (0x08), tick
        // 600 (0xd8 0x04), hash LE, then one input.
        let meta = Meta {
            state_hash: Some(StateHash {
                tick: 600,
                hash: 0x0807_0605_0403_0201,
            }),
            ..Meta::default()
        };
        let f = data_frame(5, 5, meta, vec![keys(0x001)]);
        assert_eq!(
            f.to_vec(),
            vec![0x05, 0x00, 0x00, 0x08, 0xd8, 0x04, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x00, 0x01]
        );
    }

    #[test]
    fn truncated_state_hash_errors() {
        // STATE_HASH flagged, tick 1, then only three of the hash's bytes.
        let bytes = vec![0x01, 0x00, 0x00, 0x08, 0x01, 0x01, 0x02, 0x03];
        assert!(Frame::decode(&mut &bytes[..]).is_err());
    }

    #[test]
    fn truncated_clock_meta_errors() {
        // TX flagged but only two of its four bytes present.
        let bytes = vec![0x01, 0x00, 0x00, 0x01, 0x01, 0x02];
        assert!(Frame::decode(&mut &bytes[..]).is_err());
    }
}
