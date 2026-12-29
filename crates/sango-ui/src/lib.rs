//! The iced look-and-feel the desktop app and the save editor share: the
//! [`widgets`] and [`style`] metrics drawn on both sides of the
//! gamesupport boundary, the [`anim`] timelines they move on,
//! [`copy_feedback`]'s "Copied!" flash, and the Fluent lookups each side's
//! own string bundle goes through ([`i18n`]).
//!
//! Strictly the overlap. The app (`sango::ui`) and the save-editor layer
//! (`sango-common-editor::editor`) each own their own `widgets` /
//! `style` / `anim` modules that re-export these and add whatever only
//! they use, so nothing one-sided accumulates here — and this crate
//! carries no game-support knowledge at all.

pub mod anim;
pub mod copy_feedback;
pub mod drag_scroll;
pub mod i18n;
pub mod scroll_memory;
pub mod style;
pub mod widgets;
