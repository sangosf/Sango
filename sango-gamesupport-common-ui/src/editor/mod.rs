//! The save editor — everything that loads, draws, and edits a save.
//!
//! [`GameSaveEditor`] is the per-game interface: each
//! `sango-gamesupport-GAME-ui` crate implements it and wraps it in a
//! [`SaveEditorShell`], the one implementation of the public
//! `sango_gamesupport::SaveEditor` embedding API (in [`shell`], along
//! with the opaque-envelope plumbing). [`view`] holds the shell view +
//! shared components the implementations compose; [`loaded`] bakes the
//! model into the render-ready [`loaded::OpenSave`] the whole editor
//! reads from.
//!
//! The per-game interface and its [`BuildReport`] are in `game_editor`,
//! the [`EmptyEditor`] in `empty`.

mod empty;
mod game_editor;
pub mod loaded;
pub(crate) mod shell;
pub mod view;

pub use shell::SaveEditorShell;

use crate::editor::loaded::OpenSave;
use crate::editor::view::{RenderOpts, State, Tab};
use iced::Element;
use unic_langid::LanguageIdentifier;

pub use crate::editor::view::Action;
pub use crate::legality::BuildViolationKind;
pub use sango_gamesupport::{BuildWarnings, OpaqueBuildWarnings};

pub type Save = dyn crate::dataview::save::Save + Send + Sync;
pub type Assets = dyn crate::dataview::rom::Assets + Send + Sync;

pub use empty::*;
pub use game_editor::*;
