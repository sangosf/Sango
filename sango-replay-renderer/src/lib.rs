//! Turning a recorded replay back into video: re-simulates it through
//! the seam's replay path ([`sango_match::ReplaySet`]) and feeds the
//! frames and audio to [`encoder_facade`], which muxes the raw
//! streams directly or encodes the shareable ones into a video file.
//!
//! Engine-neutral on purpose: the boot comes from the game's own
//! [`sango_match::Backend`] — the same registration the player watches
//! replays through — and everything read back (RGBA8 frames, interleaved
//! audio, the console's screen layout and frame clock) is the seam's,
//! so a GBA replay and a DS replay render through the same pipeline.
//!
//! Nothing here picks a backend or opens a file. [`encoder_facade`]
//! copies raw media itself, or starts the ffmpeg encoder subprocesses.
//! The host passes in something seekable to write to — a `File` or a
//! `Cursor<Vec<u8>>`.
//!
//! A render is driven, not run: [`Render::pump`] advances a slice of
//! ticks and hands control back. A thread can pump until it's done —
//! that's [`render`](fn@render), which is what the desktop app calls.
//! [`Progress`] says which phase a render is in and how far along, and
//! the [`Canceller`] stops it wherever it is.
//!
//! Split by topic; everything a host uses is re-exported here.

mod audio;
mod compose;
mod cut;
mod encoder;
mod error;
mod pump;
mod render;
mod request;
mod settings;
mod speedup;
mod tick;

#[cfg(test)]
mod tests;

/// The cancel handle and the chapter list both belong to the encoder;
/// hosts reach them through this module.
pub use encoder_facade::{Canceller, Chapter};

pub use compose::{Canvas, Placement, SeatPlacement};
pub use cut::Cut;
pub use encoder::container;
pub use error::{Error, Result};
pub use pump::{render, Progress, Report};
pub use render::{Render, Writer};
pub use request::{Clip, Overlay, Request};
pub use settings::{ColorMode, Encoding, ExportAudio, Quality, Speed};
