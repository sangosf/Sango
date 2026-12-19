//! The game area a configuration's screens are measured in, and the
//! [`Scene`] the settings lay them out as there.

use crate::config::{DsDisplay, DsLayoutContext, DsLayoutKey, OpponentView};
use crate::platform::video::ds_layout::{self, Placement};
use crate::platform::video::framebuffer::AreaOf;

use super::params::{key_params, scene_extra, split_of};
use super::scene::Scene;

/// The places each console's pane takes when both consoles share the
/// game area without four-screen places of their own: the one-console
/// configuration's, as the session draws them.
pub fn split_placement(config: &crate::config::Config, key: DsLayoutKey) -> Option<Placement> {
    let one = DsLayoutKey::one(key.context).with_hidden(key.hidden);
    config.display(one).placement(one, 0)
}

/// Physical pixels per logical one now.
pub fn pixel_scale() -> f32 {
    let s = sango_ui::widgets::pixel_scale();
    if s.is_finite() && s > 0.0 {
        s
    } else {
        ds_layout::pixel_scale().unwrap_or(1.0)
    }
}

/// The game area a Custom layout was last drawn in and how two consoles
/// split it there, else the window (physical pixels) split as `view`
/// asks.
pub fn area_for(key: DsLayoutKey, display: DsDisplay, view: OpponentView) -> ((f32, f32), AreaOf) {
    match ds_layout::game_area(key.index()) {
        Some((area, split)) => (area, AreaOf::from_code(split)),
        None => {
            let s = pixel_scale();
            let window = sango_ui::widgets::window_size()
                .map(|(w, h)| (w * s, h * s))
                .unwrap_or((1280.0, 720.0));
            (fallback_area(window, key, display, view, s), split_of(view))
        }
    }
}

/// The game area before one is drawn: the window (physical pixels at
/// `scale` per logical one), less the strip consoles one over the other
/// keep for the bar under them (`display`: the configuration's settings).
pub fn fallback_area(
    window: (f32, f32),
    key: DsLayoutKey,
    display: DsDisplay,
    view: OpponentView,
    scale: f32,
) -> (f32, f32) {
    let layout = key_params(display, key, view, true).layout;
    let reserve = scene_extra(key, layout, view, scale);
    (window.0, (window.1 - reserve).max(1.0))
}

/// How a configuration's session shows the other console, as Settings
/// lays its screens out: the opponent view setting, but both top screens
/// as one console's two follow the stacking a live viewer's window picks
/// (see [`crate::session::view::joint_view`]).
pub fn settings_view(config: &crate::config::Config, key: DsLayoutKey) -> OpponentView {
    let view = match key.context {
        DsLayoutContext::Replays => config.opponent_view,
        DsLayoutContext::Spectating => config.live_opponent_view,
        DsLayoutContext::Matches => OpponentView::Off,
    };
    if key.joint() {
        crate::session::view::joint_view(view, config.display(key))
    } else {
        view
    }
}

/// A Custom layout's game area as the settings measure it: as last
/// drawn, else the window's size.
pub fn scene_for(config: &crate::config::Config, key: DsLayoutKey) -> Scene {
    let view = settings_view(config, key);
    let (area, split) = area_for(key, config.display(key), view);
    let params = key_params(config.display(key), key, view, config.fractional_scaling);
    let scale = pixel_scale();
    Scene {
        display: config.display(key),
        shown: config.display(key.with_hidden(false)),
        key,
        params,
        area,
        scale,
        split: match split {
            AreaOf::Whole => split_of(view),
            s => s,
        },
        pip: !key.both && key.context != DsLayoutContext::Matches && view == OpponentView::PictureInPicture,
        view,
        split_placement: split_placement(config, key),
        video: false,
    }
}
