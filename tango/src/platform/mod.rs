//! Host-machine glue — everything that talks to the OS or hardware,
//! and nothing that knows about tabs, saves, or netplay:
//!
//! * [`audio`]: CPAL audio output and session-stream routing.
//! * [`input`] + [`input_capture`]: physical-input mapping for the
//!   emulator sessions and the capture flow that rebinds it. Gamepad
//!   input itself comes from the standalone [`gamepad_facade`] crate;
//!   [`pad_poll`] reads it again on the emulation thread before each frame.
//! * [`video`]: the wgpu framebuffer widget and its upscale effects.
//! * [`crash`]: native crash capture — the supervisor process and the
//!   hooks it installs in the child UI.
//! * `mac_quit` (macOS): routes the app menu's Quit (⌘Q) through the
//!   window's close request, so `App::quit` runs.
//! * `win_icon` (Windows): sets the exe's multi-size icon on the window.

pub mod audio;
pub mod crash;
pub mod input;
pub mod input_capture;
#[cfg(target_os = "macos")]
pub mod mac_quit;
pub mod pad_poll;
pub mod video;
#[cfg(target_os = "windows")]
pub mod win_icon;
