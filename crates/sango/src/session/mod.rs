//! The app-facing half of emulator sessions: per-session UI state,
//! Message + update + view + subscription. Owned by App as
//! `session: session::State` and routed via `Message::Session(_)`.
//!
//! Portable drivers and controls live in [`sango_session`]. `launch` resolves
//! library inputs and starts desktop workers; `runtime` owns their cleanup
//! and save persistence. Hosts install the resulting [`Launch`] through
//! [`State::install`], which also resets the presentation for the new session.
//! `update` holds each session kind's controls and the [`update::Effect`]s
//! they hand the App; `view` only renders.
//!
//! The rest is split by topic and re-exported here, so outside paths stay
//! `crate::session::<item>`: the session pane's [`State`] (`state`), its
//! [`Message`]s and how they are handled (`messages`), the frame wake
//! stream (`subscription`) and small shared readouts (`readouts`).

mod launch;
mod made_up_net;
mod messages;
mod readouts;
mod recording;
mod results;
mod runtime;
mod state;
mod stylus;
mod subscription;
pub use launch::{build_live_playback, build_playback, spawn_pvp, spawn_singleplayer, spawn_training, Launch};
pub use messages::*;
pub use readouts::*;
pub use runtime::PrefetchStatsFeed;
pub use state::*;
pub use subscription::*;

pub mod scrubber;
pub mod update;
pub mod view;

pub use sango_session::{pvp, replay, singleplayer, training, Priming, Session};

use crate::config;
use crate::i18n::t;
use crate::platform::audio;
use crate::platform::video::framebuffer::Effect;
use crate::ui::anim;
use crate::ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use crate::ui::widgets;
use iced::widget::canvas::{self, Canvas, Frame, LineCap, Path, Stroke};
use iced::widget::space::horizontal as horizontal_space;
use iced::widget::{button, container, stack, text};
use iced::{mouse, Alignment, Color, Element, Fill, Length, Point, Rectangle, Renderer, Theme};
use lucide_icons::Icon;
use pvp::{MAX_FRAME_DELAY, MIN_FRAME_DELAY};
use results::capture_results;
pub use results::MatchResults;
use stylus::{Stylus, StylusEvent};
use unic_langid::LanguageIdentifier;
use update::pvp::{MetricSample, PvpPanes, METRIC_HISTORY_LEN};
use update::replay::Scrub;
