//! The layout settings a configuration's screens are laid out with,
//! and how two consoles share the game area.

use crate::config::{DsDisplay, DsLayoutKey, OpponentView};
use crate::platform::video::ds_layout::{self, LayoutType, Sizing};
use crate::platform::video::framebuffer::AreaOf;

/// The layout settings a screens editor or the settings' pixel positions
/// lay the screens out with: the display settings, Auto's guess as Even.
pub fn base_params(display: DsDisplay, fractional_scaling: bool) -> ds_layout::Params {
    let (sizing, custom) = display.resolve(match display.sizing {
        Sizing::Auto => Sizing::Even,
        s => s,
    });
    ds_layout::Params {
        custom,
        layout: display.layout,
        rotation: display.rotation,
        sizing,
        gap: display.gap,
        integer: !fractional_scaling,
        swap: display.swap,
        aspect_top: display.aspect_top,
        aspect_bottom: display.aspect_bottom,
        placement: None,
        hybrid: display.hybrid,
    }
}

/// [`base_params`] for two consoles' top screens laid out as one
/// console's two (see [`DsLayoutKey::joint`]): console 1's as the top
/// screen, console 2's as the bottom one, both with the top screens'
/// aspect; Natural (and Custom before it has places) follows the
/// stacking (`view`), side by side or one over the other.
pub fn joint_params(display: DsDisplay, view: OpponentView, fractional_scaling: bool) -> ds_layout::Params {
    let display = DsDisplay {
        sizing: crate::config::joint_sizing(display.sizing),
        ..display
    };
    let mut params = base_params(display, fractional_scaling);
    params.aspect_bottom = params.aspect_top;
    // No bottom screens to copy.
    params.hybrid = false;
    let unplaced = params.layout == LayoutType::Custom && display.placements.joint().is_none();
    // Natural, Horizontal and Vertical all follow the stacking (the
    // window's shape, while the view is picked for the viewer): two top
    // screens side by side or one over the other is the stacking itself.
    let follows = matches!(params.layout, LayoutType::Natural | LayoutType::Horizontal | LayoutType::Vertical);
    if follows || unplaced {
        params.layout = if view == OpponentView::StackHorizontally {
            LayoutType::Horizontal
        } else {
            LayoutType::Vertical
        };
    }
    params
}

/// [`base_params`] for a configuration: with both bottom screens hidden
/// (live spectating), one console's top screen alone, or both consoles'
/// as one console's two ([`joint_params`], stacked as `view` says).
pub fn key_params(
    display: DsDisplay,
    key: DsLayoutKey,
    view: OpponentView,
    fractional_scaling: bool,
) -> ds_layout::Params {
    if key.joint() {
        return joint_params(display, view, fractional_scaling);
    }
    let mut params = base_params(display, fractional_scaling);
    if key.hidden {
        params.sizing = Sizing::TopOnly;
        params.custom = None;
        // Hybrid lays out both screens whatever the sizing.
        if params.layout == LayoutType::Hybrid {
            params.layout = LayoutType::Natural;
        }
        params.hybrid = false;
    }
    params
}

/// A configuration's screens laid out in a pane of `w` × `h`: both top
/// screens as one console's two as [`ds_layout::setup_joint`] does
/// (both kept where whole scales leave one no room), any other as
/// [`ds_layout::setup`].
pub fn lay_out(key: DsLayoutKey, w: f32, h: f32, params: ds_layout::Params) -> ds_layout::Layout {
    if key.joint() {
        ds_layout::setup_joint(w, h, params)
    } else {
        ds_layout::setup(w, h, params)
    }
}

/// Both consoles one over the other, the second under the first, so the
/// bar's strip under them is kept free: stacked vertically, or both top
/// screens as one console's two laid out one over the other (`layout`:
/// theirs as [`joint_params`] gives it; one placed by hand stays in the
/// area the stacking left it).
pub fn stacks_vertically(key: DsLayoutKey, layout: LayoutType, view: OpponentView) -> bool {
    if key.joint() {
        match layout {
            LayoutType::Vertical => return true,
            LayoutType::Horizontal | LayoutType::Hybrid => return false,
            LayoutType::Natural | LayoutType::Custom => {}
        }
    }
    view == OpponentView::StackVertically
}

/// How both consoles share the game area when shown side by side or
/// stacked (and their Custom layout has no places yet).
pub fn split_of(view: OpponentView) -> AreaOf {
    match view {
        OpponentView::StackVertically => AreaOf::TopOfTwo,
        _ => AreaOf::LeftOfTwo,
    }
}

/// The strip (physical pixels, at `scale` per logical one) under a
/// configuration's game area that both its consoles one over the other
/// may size their panes into: the bar's ([`crate::session::view::bar_rest`]),
/// none when they aren't one over the other.
pub fn scene_extra(key: DsLayoutKey, layout: LayoutType, view: OpponentView, scale: f32) -> f32 {
    if key.both && stacks_vertically(key, layout, view) {
        crate::session::view::bar_rest(key.context) * scale
    } else {
        0.0
    }
}
