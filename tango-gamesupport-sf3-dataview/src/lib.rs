//! The Mega Man Star Force 3 dataview.
//!
//! Recognition only so far: a dump is identified by the build tag the
//! game writes at the head of its flash, and handed back as an opaque
//! save that round-trips its bytes. Nothing inside the save is mapped
//! yet, so there is no editor and no folder view.

pub mod save;
