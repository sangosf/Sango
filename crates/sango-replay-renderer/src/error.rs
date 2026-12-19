//! What can go wrong rendering a replay.

/// What can go wrong rendering a replay.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Encoding, muxing, or writing the output. Carries
    /// [`encoder_facade::Error::Cancelled`] too — a killed
    /// [`Canceller`](crate::Canceller) ends the render as an error, and hosts tell that
    /// apart from a failure by asking the canceller.
    #[error(transparent)]
    Encoder(#[from] encoder_facade::Error),
    /// Booting, priming, or restoring the re-simulation pair.
    #[error(transparent)]
    Engine(#[from] sango_match::Error),
    /// A replay naming a side the two-seat pair doesn't have.
    #[error("bad local player index {0}")]
    BadLocalPlayer(usize),
    /// [`Render::pump`](crate::Render::pump) called after it reported
    /// [`Progress::Done`](crate::Progress::Done).
    #[error("this render has already finished")]
    AlreadyFinished,
}

pub type Result<T> = std::result::Result<T, Error>;
