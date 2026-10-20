//! Reads the controllers on the emulation thread, right before each
//! frame, the way melonDS does (`inputProcess`, then `SetKeyMask`, then
//! `RunFrame`).
//!
//! The UI sees SDL's gamepad events only when it redraws (see
//! [`super::input_capture`]), and a session redraws just after a frame
//! is shown. A pad press read there goes into the frame after next,
//! most of a frame later than melonDS would take it. So the drive
//! thread asks SDL for every open pad's current state just before it
//! ticks (`SDL_UpdateGamepads` and the state getters are documented
//! safe from any thread) and combines it with the keyboard and stylus
//! the UI last [`publish`]ed. The UI's gamepad events still drive the
//! menus, rebinding and the speed-up key.
//!
//! The UI's own writes use the pads as the drive thread last read
//! them, so a keyboard event landing between a [`poll`] and the tick
//! never puts an older pad state back.

use std::sync::Mutex;

use sdl3_sys::gamepad::{
    SDL_GamepadAxis, SDL_GamepadButton, SDL_GetGamepadAxis, SDL_GetGamepadButton, SDL_GetGamepadFromID,
    SDL_GetGamepads, SDL_UpdateGamepads,
};

use super::input::{GamepadAxis, GamepadButton, HeldState, Mapping};

/// What the UI last published: the mapping, the keyboard's held keys,
/// and the stylus.
struct Published {
    mapping: Mapping,
    keys: HeldState,
    touch: Option<(u16, u16)>,
}

/// One open pad as the drive thread last read it.
struct Pad {
    id: gamepad_facade::Id,
    buttons: Vec<GamepadButton>,
    axes: [(GamepadAxis, f32); AXES.len()],
}

struct State {
    published: Option<Published>,
    pads: Vec<Pad>,
}

static STATE: Mutex<State> = Mutex::new(State {
    published: None,
    pads: Vec::new(),
});

const BUTTONS: [(SDL_GamepadButton, GamepadButton); 26] = [
    (SDL_GamepadButton::SOUTH, GamepadButton::South),
    (SDL_GamepadButton::EAST, GamepadButton::East),
    (SDL_GamepadButton::WEST, GamepadButton::West),
    (SDL_GamepadButton::NORTH, GamepadButton::North),
    (SDL_GamepadButton::BACK, GamepadButton::Select),
    (SDL_GamepadButton::GUIDE, GamepadButton::Mode),
    (SDL_GamepadButton::START, GamepadButton::Start),
    (SDL_GamepadButton::LEFT_STICK, GamepadButton::LeftThumb),
    (SDL_GamepadButton::RIGHT_STICK, GamepadButton::RightThumb),
    (SDL_GamepadButton::LEFT_SHOULDER, GamepadButton::LeftShoulder),
    (SDL_GamepadButton::RIGHT_SHOULDER, GamepadButton::RightShoulder),
    (SDL_GamepadButton::DPAD_UP, GamepadButton::DPadUp),
    (SDL_GamepadButton::DPAD_DOWN, GamepadButton::DPadDown),
    (SDL_GamepadButton::DPAD_LEFT, GamepadButton::DPadLeft),
    (SDL_GamepadButton::DPAD_RIGHT, GamepadButton::DPadRight),
    (SDL_GamepadButton::MISC1, GamepadButton::Misc1),
    (SDL_GamepadButton::RIGHT_PADDLE1, GamepadButton::RightPaddle1),
    (SDL_GamepadButton::LEFT_PADDLE1, GamepadButton::LeftPaddle1),
    (SDL_GamepadButton::RIGHT_PADDLE2, GamepadButton::RightPaddle2),
    (SDL_GamepadButton::LEFT_PADDLE2, GamepadButton::LeftPaddle2),
    (SDL_GamepadButton::TOUCHPAD, GamepadButton::Touchpad),
    (SDL_GamepadButton::MISC2, GamepadButton::Misc2),
    (SDL_GamepadButton::MISC3, GamepadButton::Misc3),
    (SDL_GamepadButton::MISC4, GamepadButton::Misc4),
    (SDL_GamepadButton::MISC5, GamepadButton::Misc5),
    (SDL_GamepadButton::MISC6, GamepadButton::Misc6),
];

const AXES: [(SDL_GamepadAxis, GamepadAxis); 6] = [
    (SDL_GamepadAxis::LEFTX, GamepadAxis::LeftStickX),
    (SDL_GamepadAxis::LEFTY, GamepadAxis::LeftStickY),
    (SDL_GamepadAxis::RIGHTX, GamepadAxis::RightStickX),
    (SDL_GamepadAxis::RIGHTY, GamepadAxis::RightStickY),
    (SDL_GamepadAxis::LEFT_TRIGGER, GamepadAxis::TriggerLeft),
    (SDL_GamepadAxis::RIGHT_TRIGGER, GamepadAxis::TriggerRight),
];

/// Whether SDL's gamepad subsystem is up. Without it there is nothing
/// to read here, and the UI's own input stands.
fn available() -> bool {
    // SAFETY: a flag read, safe from any thread.
    unsafe { sdl3_sys::init::SDL_WasInit(sdl3_sys::init::SDL_INIT_GAMEPAD).0 != 0 }
}

/// Every open pad's current state, fresh from the drivers.
fn read_pads() -> Vec<Pad> {
    let mut pads = Vec::new();
    // SAFETY: all of these are documented safe from any thread. Only
    // pads the main thread has opened come back non-null, and SDL
    // validates the handle on every read, so a pad the main thread
    // closes meanwhile just reads as released.
    unsafe {
        SDL_UpdateGamepads();
        let mut count = 0;
        let ids = SDL_GetGamepads(&mut count);
        if ids.is_null() {
            return pads;
        }
        for &id in std::slice::from_raw_parts(ids, count.max(0) as usize) {
            let pad = SDL_GetGamepadFromID(id);
            if pad.is_null() {
                continue;
            }
            pads.push(Pad {
                id: gamepad_facade::Id(id.0),
                buttons: BUTTONS
                    .iter()
                    .filter(|(sdl, _)| SDL_GetGamepadButton(pad, *sdl))
                    .map(|(_, b)| *b)
                    .collect(),
                // Normalized as `gamepad_facade` does for its events.
                axes: AXES.map(|(sdl, a)| (a, (SDL_GetGamepadAxis(pad, sdl) as f32 / 0x7FFF as f32).clamp(-1.0, 1.0))),
            });
        }
        sdl3_sys::stdinc::SDL_free(ids.cast());
    }
    pads
}

fn resolve(published: &Published, pads: &[Pad]) -> tango_session::HostInput {
    let mut held = published.keys.clone();
    for pad in pads {
        for &b in &pad.buttons {
            held.set_button(pad.id, b, true);
        }
        for &(a, v) in &pad.axes {
            held.set_axis(pad.id, a, v);
        }
    }
    tango_session::HostInput {
        keys: published.mapping.to_joyflags(&held),
        touch: published.touch,
    }
}

/// The UI's side: record the mapping, the keyboard and the stylus, and
/// get back the session input they make with the pads as last
/// [`poll`]ed. `None` when SDL's gamepads aren't up, and the caller
/// keeps its own event-built input.
pub fn publish(mapping: &Mapping, held: &HeldState, touch: Option<(u16, u16)>) -> Option<tango_session::HostInput> {
    if !available() {
        return None;
    }
    let mut state = STATE.lock().unwrap();
    let published = Published {
        mapping: mapping.clone(),
        keys: held.keys_only(),
        touch,
    };
    let input = resolve(&published, &state.pads);
    state.published = Some(published);
    Some(input)
}

/// The drive thread's side, right before a tick: read the pads and
/// return the session input. `None` when SDL's gamepads aren't up or
/// the UI hasn't published yet.
pub fn poll() -> Option<tango_session::HostInput> {
    if !available() {
        return None;
    }
    let pads = read_pads();
    let mut state = STATE.lock().unwrap();
    state.pads = pads;
    let published = state.published.as_ref()?;
    Some(resolve(published, &state.pads))
}
