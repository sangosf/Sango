//! This frontend's config: the library's settings model plus the
//! preferences only this frontend has, and the platform locations it all
//! lives in.
//!
//! [`sango_library::config::Config`] holds what both hosts read: paths,
//! service endpoints, and the library's selection memory. Everything
//! else — identity, appearance, window geometry, audio, netplay knobs,
//! and the input mapping — is this frontend's, so it lives here,
//! `flatten`ed into the same JSON object. The on-disk format is the one
//! the single-struct config wrote, and [`Config`] derefs to the
//! library's, so every `config.<library field>` access reads as before.
//!
//! It is split by topic and re-exported here: [`Config`] itself and
//! what a fresh install has (`model`), the readers for fields older
//! builds wrote otherwise (`fields`), the platform folders, loading and
//! saving (`storage`), and the settings types by area: the look and the
//! game's windows (`appearance`), a DS's screens (`ds_display`) and the
//! ones each kind of session keeps (`ds_configurations`), netplay and
//! spectators (`netplay`), and replay export (`replay_export`).

mod appearance;
pub use appearance::*;

mod ds_configurations;
pub use ds_configurations::*;

mod ds_display;
pub use ds_display::*;

mod fields;
pub(crate) use fields::nickname_overflow;

mod model;
pub use model::*;

mod netplay;
pub use netplay::*;

mod replay_export;
pub use replay_export::*;

mod storage;
pub use storage::*;

#[cfg(test)]
mod tests;
