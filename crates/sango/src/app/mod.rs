//! Desktop application state, initialization, and subscriptions.
//!
//! [`message`] defines the event vocabulary and navigation destinations.
//! [`dispatch`] routes events and coordinates screen transitions;
//! feature modules own their actions and effects; [`view`] renders the shell.
//! The host wires these methods into `iced::application` in `main.rs`.
//!
//! The [`App`] itself is split by topic and re-exported here: its state
//! and the small types it keeps (`state`), building it at launch and
//! writing its config back (`startup`), and which screen is up, the window
//! title and the subscription (`screens`).

use crate::library::Catalog;
use crate::platform::audio;
use crate::ui::anim;
use crate::{config, discord, i18n, netplay, selection, session, tabs, updater};
use i18n::t;
use tabs::patches::PatchesState;
use tabs::replays::ReplaysState;

mod debug_playback;
mod desktop;
mod dispatch;
mod game_window;
mod downloads;
mod library;
mod lobby;
mod message;
mod package_notes;
mod update_note;
mod patches;
mod play;
mod preview_load;
mod replay;
mod replay_controller;
mod screens;
mod sessions;
mod settings;
mod spectate;
mod startup;
mod state;
mod view;

pub use message::{Message, RescanFollowup, Tab};
use message::RomAction;
pub use state::*;
