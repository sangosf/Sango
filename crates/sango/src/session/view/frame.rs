//! Putting the emulator's frames on screen: the main pane, the opponent's
//! pane or picture-in-picture inset, and the DS screen layout all of them
//! share.

use super::priming::{priming_copy, priming_notice};
use super::*;
// Explicit so these win over iced's prelude macros; see the parent module.
use sweeten::widget::{column, row};

use crate::platform::video::ds_layout;
use crate::platform::video::framebuffer::{DsPresent, Published, DS_COMPOSITE};

/// How the active session's frames present in this view. A two-screen
/// console is laid out by [`ds_layout`] (melonDS's layouts) in the GPU
/// pass, over the whole pane; anything else is the session's frame,
/// scaled whole. Taken live from config, like the effect, so changing a
/// setting re-lays out an active session immediately. Every pane showing
/// a perspective of the session presents through the same one, since
/// they are the same console shape.
struct Presentation {
    /// The DS layout, for a two-screen console.
    ds: Option<ds_layout::Params>,
    /// What the picture-in-picture's default size is measured against:
    /// [`Self::ds`], or with the bottom screens hidden, the configuration
    /// with them shown (its Custom places too).
    pip_basis: Option<ds_layout::Params>,
    /// The configuration this session's panes use.
    key: crate::config::DsLayoutKey,
    /// Its screen settings.
    display: crate::config::DsDisplay,
    /// Both consoles' four screens are placed over the whole game area
    /// (a Custom layout made for both consoles, both shown side by side
    /// or stacked): the panes then overlap, each the whole area.
    four_screens: bool,
    /// Both consoles' top screens laid out as one console's two (both
    /// bottom screens hidden, both consoles shown side by side or
    /// stacked): each pane is the whole area, drawing its own top screen
    /// ([`crate::config::DsLayoutKey::joint`]).
    joint: bool,
    /// Native size of a presented single-screen frame.
    native: (u32, u32),
}

impl Presentation {
    fn of(ctx: Ctx<'_>) -> Self {
        let active = ctx.state.active.as_ref();
        let key = layout_key(ctx.state, ctx.opponent_view);
        let d = ctx.ds_displays.get(key);
        let four_screens =
            key.both && !key.hidden && d.layout == ds_layout::LayoutType::Custom && d.placements_of(key).is_some();
        // Split panes without four-screen places each take the one-console
        // layout's.
        let placement = if four_screens || key.joint() {
            d.placement(key, 0)
        } else {
            let one = crate::config::DsLayoutKey::one(key.context).with_hidden(key.hidden);
            ctx.ds_displays.get(one).placement(one, 0)
        };
        let ds = ds_params(ctx.state, d, ctx.fractional_scaling, placement, ctx.opponent_view);
        let pip_basis = if key.hidden {
            let shown = key.with_hidden(false);
            let s = ctx.ds_displays.get(shown);
            ds_params_as(ctx.state, s, ctx.fractional_scaling, s.placement(shown, 0), false)
        } else {
            ds
        };
        if key.joint() {
            ds_layout::remember_joint_view(ctx.opponent_view);
        }
        let four_screens = four_screens && ds.is_some();
        let joint = key.joint() && ds.is_some();
        let native = active
            .map(|s| s.frame_size())
            // Unreachable in practice — the app only renders this view
            // over an active session — and an absent one draws only the
            // black placeholder, where shape doesn't matter.
            .unwrap_or((1, 1));
        Self {
            ds,
            pip_basis,
            key,
            display: d,
            four_screens,
            joint,
            native,
        }
    }

    /// The other console's layout: the main one's, but in a four-screen
    /// Custom layout with its own places.
    fn other_ds(&self) -> Option<ds_layout::Params> {
        self.ds.map(|p| ds_layout::Params {
            placement: if self.four_screens { self.display.placement(self.key, 1) } else { p.placement },
            ..p
        })
    }

    /// The game area the main pane's GPU pass measures for the screen
    /// editor: its own when it covers the whole area (consoles one over
    /// the other too), else the area of two panes side by side.
    fn area(&self, view: crate::config::OpponentView) -> Option<(usize, crate::platform::video::framebuffer::AreaOf)> {
        use crate::config::OpponentView as V;
        use crate::platform::video::framebuffer::AreaOf;
        let split = match view {
            V::StackHorizontally => Some(AreaOf::LeftOfTwo),
            V::StackVertically => Some(AreaOf::TopOfTwo),
            _ => None,
        };
        let index = self.key.index();
        // One console's layout (matches never stack; training's stacked
        // panes each draw it whole) covers the pane.
        if !self.key.both {
            return Some((index, AreaOf::Whole));
        }
        match split {
            _ if self.four_screens || self.joint => Some((index, AreaOf::Whole)),
            Some(split) => Some((index, split)),
            None => None,
        }
    }

    /// Both consoles one over the other, so the bar's strip under them
    /// is kept free (see [`crate::ui::layout_editor::stacks_vertically`]).
    fn stacks_vertically(&self, view: crate::config::OpponentView) -> bool {
        let layout = self.ds.map_or(ds_layout::LayoutType::Natural, |p| p.layout);
        crate::ui::layout_editor::stacks_vertically(self.key, layout, view)
    }

    /// The strip (logical px) kept free under both consoles one over the
    /// other for the bar ([`bar_rest`]), which their screens may size
    /// into where they still fit above it; none otherwise.
    fn bar_strip(&self, view: crate::config::OpponentView) -> f32 {
        if self.key.both && self.stacks_vertically(view) {
            bar_rest(self.key.context)
        } else {
            0.0
        }
    }

    /// Both consoles one over the other as melonDS lays each out, packed
    /// the screen gap apart over the whole area
    /// ([`ds_layout::stacked_panes`]): each pane is the whole area.
    fn packed(&self, view: crate::config::OpponentView) -> bool {
        self.ds.is_some()
            && self.key.both
            && view == crate::config::OpponentView::StackVertically
            && !self.four_screens
            && !self.joint
    }

    /// Where the other console shows beside the main one, when both
    /// consoles' screens share the whole game area (both top screens as
    /// one console's, or a Custom layout for both): side by side or one
    /// over the other, as the layout places them, and whether the main
    /// console comes second (right of or under the other). `None` when
    /// the panes split the area as the opponent view says.
    fn placed_stacking(&self) -> Option<(crate::config::OpponentView, bool)> {
        let params = self.ds?;
        if !(self.joint || self.four_screens) {
            return None;
        }
        let (w, h) = ds_layout::game_area(self.key.index()).map_or((1920.0, 1080.0), |(area, _)| area);
        let (main, other) = if self.joint {
            let laid = ds_layout::setup_joint(w, h, params);
            (laid.joint_part(0), laid.joint_part(1))
        } else {
            (ds_layout::setup(w, h, params), ds_layout::setup(w, h, self.other_ds()?))
        };
        Some(stacking_of(screens_center(&main)?, screens_center(&other)?))
    }

    /// The screens worth composing, as a mask over the session's own
    /// order (upper, touch): one alone is all a one-screen sizing shows.
    fn presented_mask(&self) -> u8 {
        // The bottom screens hidden: black, whatever the sizing.
        if self.key.hidden {
            return 0b01;
        }
        // Laid out as melonDS's Hybrid (Hybrid mode, a Custom layout
        // without places too): both screens whatever the sizing.
        let hybrid = self.ds.is_some_and(|p| p.draws_as_hybrid());
        match self.ds.map(|p| p.sizing) {
            Some(ds_layout::Sizing::TopOnly) if !hybrid => 0b01,
            Some(ds_layout::Sizing::BottomOnly) if !hybrid => 0b10,
            _ => u8::MAX,
        }
    }
}

/// The DS layout the active session's screens are drawn with, for a
/// two-screen console: the display settings, with Auto's guess made.
/// A live match's viewer whose players both hide their Custom Screen
/// (their touch screens black all battle) gets their top screens only:
/// one console's alone, both consoles' laid out as one console's two
/// (see [`crate::ui::layout_editor::joint_params`]).
fn ds_params(
    state: &State,
    d: crate::config::DsDisplay,
    fractional_scaling: bool,
    placement: Option<ds_layout::Placement>,
    view: crate::config::OpponentView,
) -> Option<ds_layout::Params> {
    if layout_key(state, view).joint() {
        return two_screens(state).then(|| ds_layout::Params {
            placement,
            ..crate::ui::layout_editor::joint_params(d, view, fractional_scaling)
        });
    }
    ds_params_as(state, d, fractional_scaling, placement, live_custom_screens_hidden(state))
}

/// The session's console has two screens, laid out by [`ds_layout`].
fn two_screens(state: &State) -> bool {
    state
        .active
        .as_ref()
        .map(|s| s.screen_layout())
        .is_some_and(|layout| layout.screens.len() == 2 && layout.composite_size() == DS_COMPOSITE)
}

/// [`ds_params`] with the bottom screens `hidden` or not.
fn ds_params_as(
    state: &State,
    d: crate::config::DsDisplay,
    fractional_scaling: bool,
    placement: Option<ds_layout::Placement>,
    hidden: bool,
) -> Option<ds_layout::Params> {
    let active = state.active.as_ref();
    two_screens(state).then(|| {
        let sizing = match d.sizing {
            // melonDS's guess, from which screen the 3D engine is on;
            // even until the session has said.
            ds_layout::Sizing::Auto => active
                .and_then(|s| s.main_engine_history())
                .map(ds_layout::auto_sizing)
                .unwrap_or(ds_layout::Sizing::Even),
            s => s,
        };
        let (sizing, custom) = d.resolve(sizing);
        let sizing = if hidden { ds_layout::Sizing::TopOnly } else { sizing };
        ds_layout::Params {
            custom,
            // Hybrid lays out both screens whatever the sizing.
            layout: if hidden && d.layout == ds_layout::LayoutType::Hybrid {
                ds_layout::LayoutType::Natural
            } else {
                d.layout
            },
            rotation: d.rotation,
            sizing,
            gap: d.gap,
            integer: !fractional_scaling,
            swap: d.swap,
            aspect_top: d.aspect_top,
            aspect_bottom: d.aspect_bottom,
            placement,
            // Nothing with the top screens alone.
            hybrid: d.hybrid && !hidden,
        }
    })
}

/// The Custom layout a session's panes use: [`layout_context`]'s, for
/// both consoles when both are shown side by side or stacked.
pub(crate) fn layout_key(state: &State, opponent_view: crate::config::OpponentView) -> crate::config::DsLayoutKey {
    use crate::config::OpponentView as V;
    crate::config::DsLayoutKey::new(
        layout_context(state),
        matches!(opponent_view, V::StackHorizontally | V::StackVertically),
    )
    // Both bottom screens hidden from a live match's viewer: the top
    // screens' own configuration.
    .with_hidden(live_custom_screens_hidden(state))
}

/// Which Custom layout a session's panes use: a live match being
/// watched, a replay, or a match being played.
pub(crate) fn layout_context(state: &State) -> crate::config::DsLayoutContext {
    use crate::config::DsLayoutContext as C;
    if state.live.is_some() {
        C::Spectating
    } else if state.match_look.is_some() {
        // A replay shown as the match its player played.
        C::Matches
    } else if state.replay_path.is_some() {
        C::Replays
    } else {
        C::Matches
    }
}

/// A live match's viewer, both of whose players hide their Custom
/// Screen from spectators: the touch screens show nothing all battle.
/// As the window shows it: a change (a player's details unlocked) waits
/// for its frames like a change of view ([`hold_view`]).
pub(crate) fn live_custom_screens_hidden(state: &State) -> bool {
    if state.live.is_some() {
        if let Some(h) = state.view_hold.lock().as_ref() {
            return h.hidden;
        }
    }
    custom_screens_hidden_now(state)
}

/// The players' setups shown in a live viewer's window, while a view hold
/// keeps them ([`hold_view`]).
pub(crate) fn held_setup(state: &State) -> Option<[bool; 2]> {
    state.live.as_ref()?;
    state.view_hold.lock().as_ref().map(|h| h.setup)
}

/// [`live_custom_screens_hidden`] as the players' settings have it now.
fn custom_screens_hidden_now(state: &State) -> bool {
    use sango_match::spectator::CUSTOM_SCREEN;
    state.live.is_some()
        && state
            .active
            .as_deref()
            .and_then(|s| s.downcast_ref::<crate::session::replay::ReplaySession>())
            .is_some_and(|r| !r.shows(0, CUSTOM_SCREEN) && !r.shows(1, CUSTOM_SCREEN))
}

/// The view a live match's viewer gets when they keep a stacked one and
/// haven't picked a view by hand this match: the stack, side by side or
/// one over the other, that draws the screens bigger in the game area
/// (the window less the open setup drawers).
/// With the touch screens hidden, both top screens laid out as one
/// console's (every layout but Custom follows the stacking); with them
/// shown, the whole console, so side by side only where the window is
/// wide enough for that (one over the other on a tie).
pub(crate) fn live_opponent_view(
    state: &State,
    chosen: crate::config::OpponentView,
    picked: bool,
    display: &dyn Fn(crate::config::DsLayoutKey) -> crate::config::DsDisplay,
    renderer: sango_match::DisplayRenderer,
    integer: bool,
) -> crate::config::OpponentView {
    use crate::config::{DsLayoutContext as C, DsLayoutKey as K, OpponentView as V};
    // Minimized (no size): the view up stays, whatever it waits for;
    // laid out against nothing, the stacking would be the setting's.
    if sango_ui::widgets::window_size().is_none() {
        if let Some(h) = state.view_hold.lock().as_ref() {
            return h.shown;
        }
    }
    // Laid out as the players' settings have the bottom screens now,
    // shown or hidden, even while the window still shows them otherwise.
    let hidden = custom_screens_hidden_now(state);
    // And the players' setup drawers as their settings have them.
    let replay = state.active.as_deref().and_then(|s| s.downcast_ref::<crate::session::replay::ReplaySession>());
    let setup = replay.map_or([false; 2], |r| super::replay::setup_seats_now(state, r));
    let drawers: f32 = super::replay::live_drawer_slots_as(state, setup).iter().flatten().sum();
    let d = display(K::both(C::Spectating).with_hidden(hidden));
    let most = std::cell::Cell::new([0.0f32; 2]);
    // Laid out both ways even when picked by hand: what a flip between
    // them waits for (see `hold_view`).
    let wanted = if !matches!(chosen, V::StackHorizontally | V::StackVertically) {
        chosen
    } else {
        let pick = pick_live_stack(state, chosen, d, hidden, drawers, &most);
        if picked { chosen } else { pick }
    };
    // For a change of the bottom screens or drawers shown: one console
    // alone's biggest screen in the game area it will have, and the
    // inset's resolution there.
    let ahead = sango_ui::widgets::window_size()
        .and_then(|(w, h)| {
            let key = K::one(C::Spectating).with_hidden(hidden);
            let d = display(key);
            let params = ds_params_as(state, d, true, d.placement(key, 0), hidden)?;
            let (w, h) = ((w - drawers).max(1.0), h);
            let one = ds_layout::setup(w, h, params).max_screen_scale();
            let inset = (wanted == V::PictureInPicture).then(|| {
                let shown = key.with_hidden(false);
                let basis = ds_params_as(state, display(shown), true, display(shown).placement(shown, 0), false);
                pip_inset_in(state, d, params, basis.unwrap_or(params), (w, h))
            });
            Some((Some(one), inset))
        })
        .unwrap_or((None, None));
    hold_view(state, wanted, (hidden, setup), most.get(), ahead, renderer, integer)
}

/// The inset's resolution in a game area of `w` × `h` (logical px) laid
/// out with `params` (`basis`: with the bottom screens shown), as
/// [`pip_scale_ahead`] has it for the area drawn.
fn pip_inset_in(
    state: &State,
    d: crate::config::DsDisplay,
    params: ds_layout::Params,
    basis: ds_layout::Params,
    (w, h): (f32, f32),
) -> u8 {
    let dpi = state.ds_published[0].lock().unwrap().as_ref().map_or(1.0, |p| p.scale);
    let area = (w * dpi, h * dpi);
    let scale = match d.pip {
        Some(place) => place.scale,
        None => ds_layout::setup(area.0, area.1, params)
            .screens
            .iter()
            .rev()
            .find(|(s, _)| *s == ds_layout::Screen::Bottom)
            .map(|(_, m)| ds_layout::down_scale(m))
            .unwrap_or_else(|| ds_layout::pip_default_scale(area, basis)),
    }
    .floor()
    .max(1.0);
    let (nw, nh) = ds_layout::pip_native(params);
    let most = ds_layout::setup(nw * scale, nh * scale, ds_layout::pip_params(params)).max_screen_scale();
    ((most - 0.001).ceil().max(1.0) as i32).clamp(1, 16) as u8
}

/// A change of view the window is holding back ([`hold_view`]).
struct ViewHold {
    /// The view on screen.
    shown: crate::config::OpponentView,
    /// The bottom screens hidden on screen ([`live_custom_screens_hidden`]).
    hidden: bool,
    /// The players' setup drawers on screen ([`held_setup`]).
    setup: [bool; 2],
    /// The one wanted, waiting for its frames, and since when.
    pending: Option<(crate::config::OpponentView, std::time::Instant, HoldFor)>,
    /// The last one let go, until the window has drawn its view once (the
    /// screens' sizes the renderers follow are the old view's till then,
    /// so its renderers stay as they were set for it), and its draw
    /// before that: `(origin x, origin y, biggest screen)`.
    ended: Option<(HoldFor, (f32, f32, f32), std::time::Instant)>,
    /// A wait given up before its frames came (the view up wanted again),
    /// and since when: frames drawn for it don't go up meanwhile, the
    /// consoles drawing for the view up again.
    dropped: Option<std::time::Instant>,
}

/// What a held view change waits for: what its consoles are drawn at
/// meanwhile, and what its frames come out at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HoldFor {
    /// A stacking flip to one drawn at another resolution: both
    /// consoles' frames at this one.
    Flip(u8),
    /// One console after two: the main one's frames at this resolution,
    /// its own without the other's beside it.
    Single(u8),
    /// Two consoles after one: the other one's first frame (it wasn't
    /// drawn while not on screen), and with a stack, both consoles' at
    /// its resolution.
    Double(Option<u8>),
    /// Picture-in-picture after a stack: the main console's frames at the
    /// first resolution (the whole game area's), the inset's at the
    /// second.
    Inset(u8, u8),
    /// The bottom screens shown or hidden (`hidden`), the players' setup
    /// drawers (`setup`): the main console's frames at `main`, the
    /// other's (when shown) at `other`, a few of them composed with every
    /// screen.
    Hidden { hidden: bool, setup: [bool; 2], main: u8, other: Option<u8> },
}

/// Frames a change of the bottom screens or the drawers shown waits for
/// at least: drawn after the session composes every screen again.
const HIDDEN_FRAMES: u8 = 3;

/// A live viewer's view change being held back ([`hold_view`]), kept in
/// the session state beside [`HeldFrames`] (a new session starts with
/// none: the view it starts with isn't a change from the last one's).
/// Locked because the view (`&State`) moves it on.
#[derive(Default)]
pub(crate) struct ViewHoldState(std::sync::Mutex<Option<ViewHold>>);

impl ViewHoldState {
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<ViewHold>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether a live viewer's view change is waiting for its frames.
    pub(crate) fn pending(&self) -> bool {
        self.lock().as_ref().is_some_and(|h| h.pending.is_some())
    }
}

/// The longest a view change waits for its frames.
const VIEW_HOLD_WAIT: std::time::Duration = std::time::Duration::from_secs(1);

/// The view a live viewer's window shows when it wants `wanted`: the one
/// up until the consoles' frames for it have come ([`hold_frames`] lets
/// it go then, at most [`VIEW_HOLD_WAIT`] later; the session draws them
/// meanwhile, see `tell_session`, and the frames up stay till then), so
/// a change shows no picture at another resolution (stretched up: what
/// looked like the software renderer) and no black console. `most`: the
/// most a screen is drawn at in each stacking (logical px per DS pixel;
/// side by side, then one over the other); `renderer`: the one picked.
/// A view picked by hand waits the same.
fn hold_view(
    state: &State,
    wanted: crate::config::OpponentView,
    (hidden, setup): (bool, [bool; 2]),
    most: [f32; 2],
    (one, inset_ahead): (Option<f32>, Option<u8>),
    renderer: sango_match::DisplayRenderer,
    integer: bool,
) -> crate::config::OpponentView {
    use crate::config::OpponentView as V;
    let stack = |v: V| matches!(v, V::StackHorizontally | V::StackVertically);
    let index = |v: V| usize::from(v == V::StackVertically);
    let dpi = state.ds_published[0].lock().unwrap().as_ref().map_or(1.0, |p| p.scale);
    // What the screens of a stacking are drawn at, as the 3D can be.
    let cap = renderer.scale.max(1);
    let known = |v: V| most[index(v)] > 0.0;
    // Rounded as it will be drawn: down to a whole scale with integer
    // scaling (`most` is the smooth fit), up to the next one without.
    let rounded = |s: f32| {
        let s = s * dpi;
        let s = if integer { (s + 0.001).floor() } else { (s - 0.001).ceil() };
        ((s as i32).clamp(1, 16) as u8).min(cap)
    };
    let scale = |v: V| rounded(most[index(v)]);
    // Before the lock: they read the frames last drawn.
    let inset = pip_inset_ahead(state);
    let drawn_main = main_scale(state);
    let mut hold = state.view_hold.lock();
    let Some(h) = hold.as_mut() else {
        *hold = Some(ViewHold { shown: wanted, hidden, setup, pending: None, ended: None, dropped: None });
        return wanted;
    };
    let gl = renderer.kind != sango_match::DisplayRendererKind::Native;
    let wait = if hidden != h.hidden || setup != h.setup {
        // The bottom screens or a setup drawer shown or hidden, the view
        // changed with it or not: one change, its consoles' frames at
        // their new sizes.
        let main = if !gl {
            1
        } else if stack(wanted) {
            // Not laid out ahead (a Custom layout draws the same either
            // way): as drawn now.
            if known(wanted) { scale(wanted) } else { drawn_main.unwrap_or(cap).min(cap) }
        } else {
            one.map_or(cap, rounded)
        };
        let other = match wanted {
            V::Off => None,
            _ if stack(wanted) => Some(main),
            _ if gl => Some(inset_ahead.or(inset).unwrap_or(1).min(cap)),
            _ => Some(1),
        };
        Some(HoldFor::Hidden { hidden, setup, main, other })
    } else if wanted == h.shown {
        None
    } else if stack(wanted) && stack(h.shown) {
        (gl && known(wanted) && known(h.shown) && scale(wanted) != scale(h.shown)).then(|| HoldFor::Flip(scale(wanted)))
    } else if wanted == V::Off {
        gl.then(|| HoldFor::Single(cap))
    } else if h.shown == V::Off {
        Some(HoldFor::Double((gl && stack(wanted) && known(wanted)).then(|| scale(wanted))))
    } else if stack(wanted) {
        // A stack after picture-in-picture: both consoles at its size.
        (gl && known(wanted)).then(|| HoldFor::Flip(scale(wanted)))
    } else if gl {
        // Picture-in-picture after a stack: the main console as big as
        // one console alone, the other at the inset's size.
        let inset = inset.unwrap_or(1).min(cap);
        Some(HoldFor::Inset(cap, inset))
    } else {
        None
    };
    match wait {
        None => {
            // A wait given up (the view, or the screens and drawers,
            // wanted are those up again).
            if h.pending.is_some() && wanted == h.shown {
                h.dropped = Some(std::time::Instant::now());
            }
            h.shown = wanted;
            h.pending = None;
        }
        Some(wait) => {
            let since = match h.pending {
                Some((v, since, w)) if v == wanted && w == wait => since,
                _ => std::time::Instant::now(),
            };
            h.pending = Some((wanted, since, wait));
        }
    }
    h.shown
}

/// Frames the window keeps aside while a view change waits for them
/// ([`hold_view`]): the first ones drawn for the view wanted, put up with
/// it, and the wait they are for.
#[derive(Default)]
pub(crate) struct HeldFrames {
    wait: Option<HoldFor>,
    /// Frames taken since the wait began.
    taken: u8,
    main: Option<crate::platform::video::framebuffer::Frame>,
    other: Option<crate::platform::video::framebuffer::Frame>,
}

/// A frame's display renderer resolution, from its width.
fn frame_scale(f: &crate::platform::video::framebuffer::Frame) -> u32 {
    (f.width / DS_COMPOSITE.0).max(1)
}

/// The frames just taken from a live viewer's session, `main` and the
/// other console's: up in `current` and `current_other`, but while a view
/// change waits for its frames ([`hold_view`]), those for the view wanted
/// are kept in `held` instead, and frames at any other size than the one
/// up don't go up (the view up shows the frames it was drawn for; one
/// whose console is redrawn for the view wanted stands still); once all
/// it waits for have come (or it waited long enough), the change is let
/// go and they go up with it.
pub(crate) fn hold_frames(
    main: crate::platform::video::framebuffer::Frame,
    other: Option<crate::platform::video::framebuffer::Frame>,
    current: &mut Option<crate::platform::video::framebuffer::Frame>,
    current_other: &mut Option<crate::platform::video::framebuffer::Frame>,
    held: &mut HeldFrames,
    view_hold: &ViewHoldState,
    published: &std::sync::Mutex<Option<Published>>,
) {
    use crate::platform::video::framebuffer::Frame;
    let mut hold = view_hold.lock();
    // Up if at the size of the one up (or nothing is).
    let fits = |f: &Frame, up: &Option<Frame>| up.as_ref().is_none_or(|u| frame_scale(u) == frame_scale(f));
    let Some((wanted, since, wait)) = hold.as_ref().and_then(|h| h.pending) else {
        *held = HeldFrames::default();
        // A wait just given up: its frames don't go up, the consoles
        // drawing at the view's own sizes again soon.
        let dropped = hold
            .as_mut()
            .and_then(|h| h.dropped.take_if(|at| at.elapsed() < VIEW_HOLD_WAIT).map(|at| (h, at)));
        if let Some((h, at)) = dropped {
            let main_fits = fits(&main, current);
            let other_fits = other.as_ref().is_none_or(|o| fits(o, current_other));
            if main_fits {
                *current = Some(main);
            }
            if other_fits {
                *current_other = other;
            }
            if !(main_fits && other_fits) {
                h.dropped = Some(at);
            }
            return;
        }
        *current = Some(main);
        *current_other = other;
        return;
    };
    if held.wait != Some(wait) {
        *held = HeldFrames { wait: Some(wait), ..Default::default() };
    }
    let (main_need, other_need) = match wait {
        HoldFor::Flip(n) => (Some(n), Some(n)),
        HoldFor::Single(n) => (Some(n), None),
        HoldFor::Double(n) => (n, None),
        HoldFor::Inset(m, i) => (Some(m), Some(i)),
        HoldFor::Hidden { main, other, .. } => (Some(main), other),
    };
    held.taken = held.taken.saturating_add(1);
    let at = |f: &Option<Frame>, n: u8| f.as_ref().is_some_and(|f| frame_scale(f) == u32::from(n));
    // A frame at the size waited for, where the one up isn't: kept aside;
    // one at the size up goes up (its console still draws for the view
    // up); any other is dropped.
    match main_need {
        Some(n) if frame_scale(&main) == u32::from(n) && !at(current, n) => held.main = Some(main),
        _ if fits(&main, current) => *current = Some(main),
        _ => {}
    }
    match (other_need, other) {
        (Some(n), Some(o)) if frame_scale(&o) == u32::from(n) && !at(current_other, n) => held.other = Some(o),
        // Not drawn while one console was up: whatever comes is new.
        (_, Some(o)) if matches!(wait, HoldFor::Double(_)) || fits(&o, current_other) => *current_other = Some(o),
        (_, Some(_)) => {}
        (_, None) => *current_other = None,
    }
    let main_ready = main_need.is_none_or(|n| at(current, n) || at(&held.main, n));
    let other_ready = match other_need {
        Some(n) => at(current_other, n) || at(&held.other, n),
        // Not drawn while one console was up: its first frame is new.
        None if matches!(wait, HoldFor::Double(_)) => current_other.is_some(),
        None => true,
    };
    // Composed with every screen since the change.
    let composed = !matches!(wait, HoldFor::Hidden { .. }) || held.taken >= HIDDEN_FRAMES;
    let waited = since.elapsed() >= VIEW_HOLD_WAIT;
    if !(main_ready && other_ready && composed) && !waited {
        return;
    }
    if waited {
        log::info!("view: {wait:?} waited for its frames long enough (main {main_ready}, other {other_ready}): shown");
    }
    if let Some(m) = held.main.take() {
        *current = Some(m);
    }
    if let Some(o) = held.other.take() {
        *current_other = Some(o);
    }
    held.wait = None;
    let drawn = published
        .lock()
        .unwrap()
        .as_ref()
        .map_or((0.0, 0.0, 0.0), |p| (p.origin.0, p.origin.1, p.layout.max_screen_scale()));
    if let Some(h) = hold.as_mut() {
        h.shown = wanted;
        if let HoldFor::Hidden { hidden, setup, .. } = wait {
            h.hidden = hidden;
            h.setup = setup;
        }
        h.pending = None;
        h.ended = Some((wait, drawn, std::time::Instant::now()));
    }
}

/// The inset's resolution for picture-in-picture before it is drawn, from
/// the window's last draw (the main view's bottom screen, see
/// [`pip_scale_ahead`]'s fallback).
fn pip_inset_ahead(state: &State) -> Option<u8> {
    let main = state.ds_published[0].lock().unwrap();
    let laid = &main.as_ref()?.layout;
    let bottom = laid
        .screens
        .iter()
        .rev()
        .find(|(s, _)| *s == ds_layout::Screen::Bottom)
        .map(|(_, m)| ds_layout::down_scale(m))?;
    Some((bottom.floor().max(1.0) as i32).clamp(1, 16) as u8)
}

/// The view change a live viewer's window is holding back, if one is
/// ([`hold_view`]), or the one just let go until the window has drawn
/// its view: the view wanted (`None` let go) and what it waits for.
fn view_hold(state: &State) -> Option<(Option<crate::config::OpponentView>, HoldFor)> {
    let hold = state.view_hold.lock();
    let h = hold.as_ref()?;
    if let Some((view, _, wait)) = h.pending {
        return Some((Some(view), wait));
    }
    let (wait, before, at) = h.ended?;
    let drawn = state.ds_published[0]
        .lock()
        .unwrap()
        .as_ref()
        .map(|p| (p.origin.0, p.origin.1, p.layout.max_screen_scale()));
    // (Minimized, nothing is drawn: until it is.)
    let drawing = sango_ui::widgets::window_size().is_some();
    (drawn == Some(before) && (!drawing || at.elapsed() < std::time::Duration::from_millis(500))).then_some((None, wait))
}

/// [`live_opponent_view`]'s pick, `most` raised to the most any screen is
/// drawn at in each stacking.
fn pick_live_stack(
    state: &State,
    chosen: crate::config::OpponentView,
    d: crate::config::DsDisplay,
    hidden: bool,
    drawers: f32,
    most: &std::cell::Cell<[f32; 2]>,
) -> crate::config::OpponentView {
    let Some((w, h)) = sango_ui::widgets::window_size() else {
        return chosen;
    };
    // The game area: the window less the players' setup drawers open
    // beside it (`drawers` wide), as the screens will be drawn.
    let w = (w - drawers).max(1.0);
    if hidden {
        // Both top screens as one console's two.
        if !two_screens(state) {
            return chosen;
        }
        let pick = pick_joint_view(chosen, d, (w, h), most);
        note_stack_pick("both top screens", pick, (w, h), drawers, most.get(), d);
        return pick;
    }
    let reserve = bar_rest(crate::config::DsLayoutContext::Spectating);
    let Some(params) = ds_params_as(state, d, true, None, false) else {
        return chosen;
    };
    // The screens' area in a console's pane, at the smooth fit (the
    // window's shape is what decides, not its whole-pixel steps).
    let area = |view, aw: f32, ah: f32, extra: f32| {
        let (pw, ph) = stack_pane(view, aw, ah, params, extra);
        let laid = ds_layout::setup(pw, ph, params);
        let mut m = most.get();
        let i = usize::from(view == crate::config::OpponentView::StackVertically);
        m[i] = m[i].max(laid.max_screen_scale());
        most.set(m);
        screens_size(&laid)
    };
    let pick = pick_stack(w, h, reserve, area);
    note_stack_pick("both consoles", pick, (w, h), drawers, most.get(), d);
    pick
}

/// The log line for the automatic stacking, when its pick or what it
/// picked from changes: the game area, the drawers' width, the biggest
/// screen each stacking draws, the display settings.
fn note_stack_pick(
    path: &str,
    pick: crate::config::OpponentView,
    (w, h): (f32, f32),
    drawers: f32,
    most: [f32; 2],
    d: crate::config::DsDisplay,
) {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    let line = format!(
        "stacking ({path}): {pick:?} in {w:.0}x{h:.0} (drawers {drawers:.0}), biggest screen side by side {:.2}, one over the other {:.2}; {:?} {:?} gap {}",
        most[0], most[1], d.layout, d.sizing, d.gap
    );
    let mut last = LAST.lock().unwrap();
    if *last != line {
        log::info!("{line}");
        *last = line;
    }
}

/// One console's pane (logical px) where both share a `w` × `h` game
/// area as `view` stacks them: side by side, half of it inside the
/// margins; one over the other, packed ([`ds_layout::stacked_panes`]),
/// sized into up to `extra` of the strip under the area.
fn stack_pane(
    view: crate::config::OpponentView,
    w: f32,
    h: f32,
    params: ds_layout::Params,
    extra: f32,
) -> (f32, f32) {
    use crate::platform::video::framebuffer::SPLIT_MARGIN;
    if view == crate::config::OpponentView::StackHorizontally {
        (((w - 2.0 * SPLIT_MARGIN) / 2.0).max(1.0), h)
    } else {
        ds_layout::stacked_panes(w, h, params, SPLIT_MARGIN, extra)[0].1
    }
}

/// The middle of what a laid-out pane draws: of its last screen (a
/// Hybrid's big copy) alone, when it draws one screen twice.
fn screens_center(laid: &ds_layout::Layout) -> Option<(f32, f32)> {
    let first = laid.screens.first()?.0;
    let (x0, y0, x1, y1) = if laid.screens.iter().all(|(s, _)| *s == first) {
        ds_layout::screen_bounds(&laid.screens.last()?.1)
    } else {
        ds_layout::bounds(laid)
    };
    Some(((x0 + x1) / 2.0, (y0 + y1) / 2.0))
}

/// Side by side or one over the other, from the middles of the main
/// console's screens and the other's, and whether the main one comes
/// second (right or under). One over the other on a tie.
fn stacking_of(main: (f32, f32), other: (f32, f32)) -> (crate::config::OpponentView, bool) {
    use crate::config::OpponentView as V;
    let (dx, dy) = (other.0 - main.0, other.1 - main.1);
    if dx.abs() > dy.abs() {
        (V::StackHorizontally, dx < 0.0)
    } else {
        (V::StackVertically, dy < 0.0)
    }
}

/// Whose view shows where, for naming the players: the opponent view,
/// and whether the main console comes second (right of or under the
/// other). Where both consoles' screens share the whole game area, as
/// their layout places them ("Swap consoles" included).
pub(crate) fn pov_stacking(ctx: Ctx<'_>) -> (crate::config::OpponentView, bool) {
    use crate::config::OpponentView as V;
    let view = ctx.opponent_view;
    if !matches!(view, V::StackHorizontally | V::StackVertically) {
        return (view, false);
    }
    Presentation::of(ctx).placed_stacking().unwrap_or((view, false))
}

/// The stacking both top screens as one console's two follow, for
/// Settings: as last drawn ([`ds_layout::last_joint_view`]; a live
/// viewer's window picks it, see [`live_opponent_view`]), else what a
/// live viewer's window would pick (`chosen`: the opponent view
/// setting; `d`: their settings).
pub(crate) fn joint_view(
    chosen: crate::config::OpponentView,
    d: crate::config::DsDisplay,
) -> crate::config::OpponentView {
    use crate::config::OpponentView as V;
    if let Some(view) = ds_layout::last_joint_view() {
        return view;
    }
    if !matches!(chosen, V::StackHorizontally | V::StackVertically) {
        return chosen;
    }
    match sango_ui::widgets::window_size() {
        Some(window) => pick_joint_view(chosen, d, window, &std::cell::Cell::new([0.0; 2])),
        None => chosen,
    }
}

/// [`pick_stack`] for both top screens as one console's two (see
/// [`ds_layout::Layout::joint_part`]) in a `window` (logical px):
/// Natural, Horizontal and Vertical follow the stacking; Custom draws the
/// same either way.
fn pick_joint_view(
    chosen: crate::config::OpponentView,
    d: crate::config::DsDisplay,
    (w, h): (f32, f32),
    most: &std::cell::Cell<[f32; 2]>,
) -> crate::config::OpponentView {
    // Only Custom keeps its places whatever the window.
    if !matches!(
        d.layout,
        ds_layout::LayoutType::Natural | ds_layout::LayoutType::Horizontal | ds_layout::LayoutType::Vertical
    ) {
        return chosen;
    }
    let area = |view, aw: f32, ah: f32, extra: f32| {
        let params = crate::ui::layout_editor::joint_params(d, view, true);
        let (_, (pw, ph)) = ds_layout::joint_pane(aw, ah, params, extra);
        let laid = ds_layout::setup_joint(pw, ph, params);
        let mut m = most.get();
        let i = usize::from(view == crate::config::OpponentView::StackVertically);
        m[i] = m[i].max(laid.max_screen_scale());
        most.set(m);
        screens_size(&laid)
    };
    pick_stack(w, h, bar_rest(crate::config::DsLayoutContext::Spectating), area)
}

/// How big a laid-out pane's screens are drawn: the smallest one's
/// scale (logical px per DS pixel), then the area they cover together.
/// A spectator watches every screen, so a big one beside a small one
/// mustn't beat two that are both bigger than the small one.
fn screens_size(laid: &ds_layout::Layout) -> (f32, f32) {
    let det = |m: &ds_layout::M23| (m[0] * m[3] - m[1] * m[2]).abs();
    let least = laid.screens.iter().map(|(_, m)| det(m).sqrt()).fold(f32::INFINITY, f32::min);
    let area = laid.screens.iter().map(|(_, m)| det(m)).sum();
    (if least.is_finite() { least } else { 0.0 }, area)
}

/// Side by side or one over the other, whichever draws the screens
/// bigger in a `w` × `h` game area: `size` is a console's screens' size
/// ([`screens_size`]: the smallest screen's scale, then their area,
/// logical px) with both stacked as the view says in a game area, the
/// last number the strip under it they may size into. The smallest
/// screen decides; their area only when it is a tie. One over the
/// other keeps `reserve` free under the stack, for the bar.
fn pick_stack(
    w: f32,
    h: f32,
    reserve: f32,
    size: impl Fn(crate::config::OpponentView, f32, f32, f32) -> (f32, f32),
) -> crate::config::OpponentView {
    use crate::config::OpponentView as V;
    let side = size(V::StackHorizontally, w, h, 0.0);
    let over = size(V::StackVertically, w, (h - reserve).max(1.0), reserve);
    let side_wins = if side.0 > over.0 * 1.001 {
        true
    } else if over.0 > side.0 * 1.001 {
        false
    } else {
        side.1 > over.1 * 1.001
    };
    if side_wins {
        V::StackHorizontally
    } else {
        V::StackVertically
    }
}

/// Room (logical px) kept under consoles one over the other for the bar
/// that floats there, so the bottom console sits above it (the bar at
/// rest; the strip stays when it hides): none where no bar floats. The
/// consoles' panes are sized as if the area took it in too, where their
/// screens packed together still fit above it ([`ds_layout::stacked_panes`]).
pub fn bar_rest(context: crate::config::DsLayoutContext) -> f32 {
    use crate::config::DsLayoutContext as C;
    match context {
        C::Replays => super::replay::REPLAY_BAR_REST,
        C::Spectating => super::replay::LIVE_BAR_REST,
        C::Matches => 0.0,
    }
}

/// The internal resolution the main console's screens as last drawn
/// can show: the most physical pixels per native one they have, rounded
/// up (one pixel past a whole scale is the next one). `None` before
/// anything is drawn. The other console's picture-in-picture is held to
/// its own (see `tell_session`).
///
/// Only a replay or a live match's viewer showing both consoles at once
/// (the opponent view, stacked or inset) is held to it: everywhere else
/// the internal resolution is the one picked. `None` there too. Told by
/// the opponent view setting, not by an opponent picture being up: a
/// joining live viewer has none until it is caught up, and a cap that
/// came only then changed the 3D resolution (a shader rebuild and a
/// stall) right as the match was shown.
pub(crate) fn needed_scale(state: &State, opponent_view: crate::config::OpponentView) -> Option<u8> {
    let replay = state
        .active
        .as_deref()
        .is_some_and(|s| s.downcast_ref::<crate::session::replay::ReplaySession>().is_some());
    if !replay || opponent_view == crate::config::OpponentView::Off {
        return None;
    }
    main_scale(state)
}

/// The scale the screens are drawn at on screen, the biggest of them,
/// rounded up: what a display renderer's frames are read back at (the
/// GPU shrinks a bigger picture first, so only what is shown is copied
/// out). `None` before anything is drawn.
pub(crate) fn shown_scale(state: &State) -> Option<u8> {
    scale_of(state, &[0, 1, 2])
}

/// [`shown_scale`] of the main console's screens alone (the main view
/// and a separate bottom screen), and of the other console's inset
/// alone: each console's display renderer is sized to its own.
fn main_scale(state: &State) -> Option<u8> {
    scale_of(state, &[0, 2])
}

fn pip_scale(state: &State) -> Option<u8> {
    scale_of(state, &[1])
}

/// The inset's scale before it is first drawn (a live viewer joining
/// has no opponent picture until caught up), so its console starts at
/// the size it keeps rather than changing resolution as the inset shows:
/// the screens editor's size, else the main bottom screen's whole size
/// (what `ds_layout::pip_rect` gives it in a window big enough). The
/// other stacked views are as big as the main one.
fn pip_scale_ahead(ctx: Ctx<'_>) -> Option<u8> {
    if ctx.opponent_view != crate::config::OpponentView::PictureInPicture {
        return main_scale(ctx.state);
    }
    let presentation = Presentation::of(ctx);
    let params = presentation.ds?;
    let scale = match presentation.display.pip {
        Some(place) => place.scale,
        None => {
            let main = ctx.state.ds_published[0].lock().unwrap();
            main.as_ref()?
                .layout
                .screens
                .iter()
                .rev()
                .find(|(s, _)| *s == ds_layout::Screen::Bottom)
                .map(|(_, m)| ds_layout::down_scale(m))
                // No bottom screen drawn (hidden, or Top only): the size
                // `pip_overlay` gives it in the same game area.
                .or_else(|| {
                    let basis = presentation.pip_basis.unwrap_or(params);
                    ds_layout::game_area(presentation.key.index())
                        .map(|(area, _)| ds_layout::pip_default_scale(area, basis))
                })
                .unwrap_or(1.0)
        }
    }
    .floor()
    .max(1.0);
    // The inset at that whole size, as it is laid out (a stretched top
    // screen is drawn wider than its height says): rounded as
    // `scale_of` rounds the drawn one.
    let (nw, nh) = ds_layout::pip_native(params);
    let laid = ds_layout::setup(nw * scale, nh * scale, ds_layout::pip_params(params));
    let most = laid.max_screen_scale();
    (most > 0.0).then(|| ((most - 0.001).ceil() as u8).clamp(1, 16))
}

fn scale_of(state: &State, surfaces: &[usize]) -> Option<u8> {
    let most = surfaces
        .iter()
        .filter_map(|&i| state.ds_published[i].lock().unwrap().as_ref().map(|p| p.layout.max_screen_scale()))
        .fold(0.0f32, f32::max);
    (most > 0.0).then(|| ((most - 0.001).ceil() as u8).clamp(1, 16))
}

/// The frame's on-screen size in a pane of `size`: an exact integer
/// multiple of `img` (crisp, the default) or, with fractional scaling, a
/// smooth aspect-fit.
fn fit(size: iced::Size, (img_w, img_h): (f32, f32), fractional_scaling: bool) -> (f32, f32) {
    let raw = (size.width / img_w).min(size.height / img_h);
    let scale = if fractional_scaling {
        raw.max(0.0)
    } else {
        raw.floor().max(1.0)
    };
    (img_w * scale, img_h * scale)
}

/// `fb` (drawn at `w` × `h`) with a recorded touch over it at `spot`: an
/// event-less canvas, so the pointer passes straight through it.
fn with_touch_spot<'a>(fb: Element<'a, Message>, spot: Option<SpotAt>, w: Length, h: Length) -> Element<'a, Message> {
    let Some(at) = spot else { return fb };
    let overlay = Canvas::new(TouchSpot { at }).width(w).height(h);
    stack![fb, overlay].into()
}

/// Seat a `w` × `h` frame in its pane at the given alignment. An
/// integer-scaled frame gets a tight container so its drop shadow traces
/// the frame's edges, not the surrounding pane; a smooth aspect-fit gets
/// none.
fn place<'a>(
    fb: Element<'a, Message>,
    (w, h): (f32, f32),
    fractional_scaling: bool,
    horizontal_alignment: iced::alignment::Horizontal,
    vertical_alignment: iced::alignment::Vertical,
) -> Element<'a, Message> {
    let content: Element<'a, Message> = if fractional_scaling {
        fb
    } else {
        container(fb)
            .width(Length::Fixed(w))
            .height(Length::Fixed(h))
            .style(|_theme: &iced::Theme| iced::widget::container::Style {
                shadow: iced::Shadow {
                    color: iced::Color::from_rgba(0.0, 0.0, 0.0, 0.55),
                    offset: iced::Vector::new(0.0, 8.0),
                    blur_radius: 24.0,
                },
                ..Default::default()
            })
            .into()
    };
    container(content)
        .width(Fill)
        .height(Fill)
        .align_x(horizontal_alignment)
        .align_y(vertical_alignment)
        .into()
}

/// The stylus over a DS pane: pointer events over the whole widget,
/// handed to the session mapped through the layout the pane was last
/// drawn with into the touch screen's own pixels. The whole surface
/// reports (so a drag can scrape along the screen's edges); whether a
/// *press* lands on the touch screen travels with each move as `inside`.
fn ds_stylus<'a>(
    fb: Element<'a, Message>,
    published: std::sync::Arc<std::sync::Mutex<Option<Published>>>,
) -> Element<'a, Message> {
    iced::widget::mouse_area(fb)
        .on_move(move |p| {
            let guard = published.lock().unwrap();
            let Some(drawn) = guard.as_ref() else {
                return Message::Stylus(StylusEvent::Released);
            };
            let at = drawn.to_layout((p.x, p.y));
            match drawn.layout.touch(at, true) {
                Some(pos) => Message::Stylus(StylusEvent::Moved {
                    pos,
                    inside: drawn.layout.touch(at, false).is_some(),
                }),
                // No touch screen shown (top screen only).
                None => Message::Stylus(StylusEvent::Released),
            }
        })
        .on_press(Message::Stylus(StylusEvent::Pressed))
        .on_release(Message::Stylus(StylusEvent::Released))
        .on_exit(Message::Stylus(StylusEvent::Released))
        .into()
}

/// Tells the session how its game is shown: which screens are worth
/// composing (`mask`, over the session's own order: upper, touch), the
/// display renderer, and whether the frame may come in a shared GPU image.
fn tell_session(ctx: Ctx<'_>, mask: u8, base_frame: &mut crate::platform::video::framebuffer::Frame) {
    // The layout is settled here, so this is where the session learns
    // which screens are worth composing. Cheap enough to repeat every
    // repaint (one atomic store), which is also what makes a setting
    // flipped mid-session take effect straight away.
    if let Some(active) = ctx.state.active.as_ref() {
        if Presentation::of(ctx).ds.is_some() {
            // A live viewer's view change held back for its frames (see
            // `hold_view`), or just let go and not drawn yet: the session
            // draws for the view wanted already, whose frames are kept
            // aside till they are all there.
            let hold = if ctx.state.live.is_some() { view_hold(ctx.state) } else { None };
            // The bottom screens shown or hidden: every screen composed
            // meanwhile (those up and those wanted), and the consoles
            // drawn as the change of view that goes with it.
            let stack = |v| {
                matches!(v, crate::config::OpponentView::StackHorizontally | crate::config::OpponentView::StackVertically)
            };
            // In picture-in-picture, the main console's 3D stays held to its
            // screens (`hidden_pip`), not raised as for one console after two.
            let mut hidden_pip = None;
            let (mask, hold) = match hold {
                Some((view, HoldFor::Hidden { main, other, .. })) => (
                    u8::MAX,
                    Some((
                        view,
                        match other {
                            None => HoldFor::Single(main),
                            Some(_) if stack(view.unwrap_or(ctx.opponent_view)) => HoldFor::Flip(main),
                            Some(inset) => {
                                hidden_pip = Some(main);
                                HoldFor::Inset(main, inset)
                            }
                        },
                    )),
                ),
                hold => (mask, hold),
            };
            active.set_displayed_screens(mask);
            // The display renderer, the same way: the session applies
            // a change and ignores the rest. For a replay or a live
            // match's viewer showing both consoles, its resolution no
            // higher than the screens are drawn at (see `needed_scale`).
            let picked = ctx.ds_renderer;
            let mut renderer = picked;
            let needed = needed_scale(ctx.state, ctx.opponent_view);
            let both = needed.is_some();
            // Both consoles at one resolution: a stacking's, flipped to
            // or from one console.
            let stacked = match hold {
                Some((_, HoldFor::Flip(need))) | Some((_, HoldFor::Double(Some(need)))) => Some(need),
                _ => None,
            };
            if let Some(needed) = needed {
                // Each console to its own screens: the main one to the
                // main view, the inset's to the inset (below).
                renderer.scale = renderer.scale.min(stacked.unwrap_or(needed));
            }
            // Read back no bigger than shown: the 3D is still drawn at
            // the resolution picked, as melonDS draws its big picture
            // into a smaller window.
            renderer.output_scale = if both { main_scale(ctx.state) } else { shown_scale(ctx.state) }.unwrap_or(0);
            if let Some(stacked) = stacked {
                renderer.scale = picked.scale.min(stacked);
                renderer.output_scale = stacked;
            }
            // One console after two: the main one at the resolution
            // picked, no longer held to the two's screens; and the same
            // for the main console of a picture-in-picture after a stack.
            if let Some((_, HoldFor::Single(need) | HoldFor::Inset(need, _))) = hold {
                renderer.scale = hidden_pip.map_or(picked.scale, |main| picked.scale.min(main));
                renderer.output_scale = need;
            }
            // Picture-in-picture after one console: the main one held to
            // its view's size already (the same view as one console's).
            if let Some((Some(crate::config::OpponentView::PictureInPicture), HoldFor::Double(None))) = hold {
                if let Some(main) = main_scale(ctx.state) {
                    renderer.scale = picked.scale.min(main);
                }
            }
            // Two after one: the other console drawn as the view wanted
            // draws it, beside or inside the one up.
            let both_ctx = match hold {
                Some((Some(view), HoldFor::Double(_))) => Some(Ctx { opponent_view: view, ..ctx }),
                // The same for the screens or drawers changed with it.
                Some((Some(view), _)) if ctx.opponent_view == crate::config::OpponentView::Off && view != ctx.opponent_view => {
                    Some(Ctx { opponent_view: view, ..ctx })
                }
                _ => both.then_some(ctx),
            };
            if let Some(both_ctx) = both_ctx {
                // The other console's picture-in-picture, drawn and read
                // back at no more than the inset shows: a small inset
                // costs a small picture's drawing, not the main view's.
                // Handed over first: the main one applies both at once.
                let mut pip = picked;
                let shown_pip = if both { pip_scale(ctx.state) } else { None };
                let inset = match hold {
                    Some((_, HoldFor::Inset(_, inset))) => Some(inset),
                    _ => None,
                };
                if let Some(needed) = stacked.or(inset).or(shown_pip).or_else(|| pip_scale_ahead(both_ctx)) {
                    pip.scale = pip.scale.min(needed);
                    pip.output_scale = needed;
                } else if both {
                    pip = renderer;
                }
                active.set_pip_display_renderer(pip);
            } else {
                // None while it is off: one from before would be stale
                // when it comes back on.
                active.set_pip_display_renderer(sango_match::DisplayRenderer::default());
            }
            if ctx.state.live.is_some() {
                // A live viewer's other console drawn while either view
                // (up, or held back) shows it.
                let off = crate::config::OpponentView::Off;
                let visible = ctx.opponent_view != off || matches!(hold, Some((Some(view), _)) if view != off);
                if let Some(r) = ctx.state.active.as_deref().and_then(|s| s.downcast_ref::<crate::session::replay::ReplaySession>()) {
                    r.keep_opponent_visible(visible);
                }
                // And its size as last drawn forgotten while it isn't:
                // when it is again, it is sized ahead as it will be
                // drawn, not as it was.
                if !visible {
                    *ctx.state.ds_published[1].lock().unwrap() = None;
                }
            }
            active.set_display_renderer(renderer);
            // An OpenGL display renderer's frames can come straight from
            // the GPU, in images shared with the window.
            if renderer.kind != sango_match::DisplayRendererKind::Native {
                base_frame.share_screen = active.shareable_screen();
            }
        }
    }
}

/// The running session's frames for the screens editor, when it is a DS:
/// the main console's (composed whole, as the editor shows every screen)
/// and the other console's when there is one, and the Custom layout the
/// session shows them with.
pub fn editor_frames(
    ctx: Ctx<'_>,
) -> Option<(
    crate::platform::video::framebuffer::Frame,
    Option<crate::platform::video::framebuffer::Frame>,
    crate::config::DsLayoutKey,
    // As the session lays its screens out (Auto's guess, a spectator's
    // top screens only).
    ds_layout::Params,
)> {
    let presentation = Presentation::of(ctx);
    let params = presentation.ds?;
    let mut main = ctx
        .state
        .current_frame
        .clone()
        .unwrap_or_else(crate::platform::video::framebuffer::Frame::black);
    main.effect = ctx.effect;
    tell_session(ctx, u8::MAX, &mut main);
    if main.width > DS_COMPOSITE.0 {
        main.effect = &crate::platform::video::effects::PASSTHROUGH;
    }
    let other = ctx.state.pip_frame.clone().map(|mut f| {
        f.effect = ctx.effect;
        f
    });
    Some((main, other, presentation.key, params))
}

/// Which of a session's screens a game window of its own shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameScreen {
    /// Both, laid out as the display settings say.
    Both,
    Top,
    Bottom,
}

/// A game window of its own: the main console's screens and nothing
/// else, over black, the stylus on its touch screen. The screens are laid
/// out as in the main window, with the one screen alone for [`GameScreen::Top`]
/// and [`GameScreen::Bottom`].
pub fn game_window_view<'a>(ctx: Ctx<'a>, screen: GameScreen) -> Element<'a, Message> {
    let state = ctx.state;
    let presentation = Presentation::of(ctx);
    let mut base_frame = state
        .current_frame
        .clone()
        .unwrap_or_else(crate::platform::video::framebuffer::Frame::black);
    base_frame.effect = ctx.effect;
    // Every screen some game window shows is composed (the top and the
    // bottom windows each show one).
    tell_session(ctx, u8::MAX, &mut base_frame);
    if base_frame.width > DS_COMPOSITE.0 {
        base_frame.effect = &crate::platform::video::effects::PASSTHROUGH;
    }
    fn black<'a>(e: Element<'a, Message>) -> Element<'a, Message> {
        iced::widget::container(e)
            .width(Fill)
            .height(Fill)
            .style(|_| iced::widget::container::Style {
                background: Some(iced::Color::BLACK.into()),
                ..Default::default()
            })
            .into()
    }
    let Some(mut params) = presentation.ds else {
        // A one-screen console: its frame, fitted.
        let (native_w, native_h) = presentation.native;
        let effect = ctx.effect;
        let img = ((native_w * effect.scale) as f32, (native_h * effect.scale) as f32);
        let fractional_scaling = ctx.fractional_scaling;
        return black(
            iced::widget::responsive(move |size| {
                let (w, h) = fit(size, img, fractional_scaling);
                let fb = iced::widget::shader::Shader::new(crate::platform::video::framebuffer::Program::new(
                    base_frame.clone(),
                ))
                .width(Length::Fixed(w))
                .height(Length::Fixed(h));
                place(
                    fb.into(),
                    (w, h),
                    fractional_scaling,
                    iced::alignment::Horizontal::Center,
                    iced::alignment::Vertical::Center,
                )
            })
            .into(),
        );
    };
    if presentation.joint {
        // Both top screens laid out as one console's: this window shows
        // the main console's alone, as one console's view does.
        let one = crate::config::DsLayoutKey::one(presentation.key.context).with_hidden(true);
        let d = ctx.ds_displays.get(one);
        if let Some(p) = ds_params_as(state, d, ctx.fractional_scaling, d.placement(one, 0), true) {
            params = p;
        }
    }
    params.sizing = match screen {
        GameScreen::Both => params.sizing,
        GameScreen::Top => ds_layout::Sizing::TopOnly,
        GameScreen::Bottom => ds_layout::Sizing::BottomOnly,
    };
    // One screen alone: no Hybrid mode, which lays out both whatever the
    // sizing.
    if !matches!(screen, GameScreen::Both) {
        params.hybrid = false;
    }
    let published = match screen {
        GameScreen::Bottom => state.ds_published[2].clone(),
        _ => state.ds_published[0].clone(),
    };
    let ds = DsPresent {
        params,
        smooth: presentation.display.filter,
        published: published.clone(),
        game_view: false,
        area: None,
        joint: None,
        stacked: None,
        extra: 0.0,
    };
    let fb = iced::widget::shader::Shader::new(crate::platform::video::framebuffer::Program::ds(base_frame, ds))
        .width(Fill)
        .height(Fill);
    black(ds_stylus(fb.into(), published))
}

/// The main window's game pane while the game is in windows of its own.
fn game_elsewhere_notice<'a>(lang: &LanguageIdentifier) -> Element<'a, Message> {
    iced::widget::container(
        iced::widget::text(t!(lang, "game-window-elsewhere"))
            .size(crate::ui::style::TEXT_HEADING)
            .style(|theme: &iced::Theme| iced::widget::text::Style {
                color: Some(theme.extended_palette().background.weak.text),
            }),
    )
    .center(Fill)
    .into()
}

/// The rows (logical px: top, height) the main console's screens take
/// in a `size` (logical px) game area at `scale` physical pixels per
/// logical one, with consoles packed one over the other
/// ([`ds_layout::stacked_panes`]) laid out with `params` and sized into
/// `extra` (logical px) of strip: what is shown over the main console
/// goes there, clear of the other console drawn over it.
fn main_console_rows(params: ds_layout::Params, extra: f32, size: iced::Size, scale: f32) -> (f32, f32) {
    let ds = DsPresent {
        params,
        smooth: false,
        published: Default::default(),
        game_view: false,
        area: None,
        joint: None,
        stacked: Some(0),
        extra,
    };
    let (laid, _) =
        crate::platform::video::framebuffer::present_layout(&ds, size.width * scale, size.height * scale, scale);
    let (_, y0, _, y1) = ds_layout::bounds(&laid);
    if laid.screens.is_empty() || y1 <= y0 {
        return (0.0, size.height);
    }
    let top = (y0 / scale).clamp(0.0, size.height);
    (top, ((y1 - y0) / scale).min(size.height - top))
}

/// `e` over the `rows` (logical px: top, height) of the area.
fn in_rows<'a>(e: Element<'a, Message>, (top, height): (f32, f32)) -> Element<'a, Message> {
    container(container(e).width(Fill).height(Length::Fixed(height)))
        .padding(iced::Padding {
            top,
            ..iced::Padding::ZERO
        })
        .width(Fill)
        .height(Fill)
        .into()
}

/// The live framebuffer, rendered through a custom wgpu shader widget
/// (one persistent GPU texture, written in place each vblank) instead
/// of a per-frame `image` handle. A DS frame fills the pane and the GPU
/// pass lays its screens out; any other frame is sized here, to an exact
/// integer multiple (crisp, the default) or a smooth aspect-fit, using
/// `responsive` for the pane size. Before the first frame, a 1×1 black
/// placeholder keeps the pane opaque.
pub(super) fn framebuffer_view<'a>(
    ctx: Ctx<'a>,
    // A recorded touch to draw at its spot on the touch screen (the
    // replay input display); `None` everywhere else.
    touch_spot: Option<(u16, u16)>,
    // Stacked layouts dock the two frames against their center seam; every
    // other presentation centers the main frame in its pane.
    horizontal_alignment: iced::alignment::Horizontal,
    vertical_alignment: iced::alignment::Vertical,
) -> Element<'a, Message> {
    let state = ctx.state;
    let (fractional_scaling, effect) = (ctx.fractional_scaling, ctx.effect);
    // Resolved out here, where the language is still in hand; the
    // closure below only lays it out (see `priming_notice`).
    let priming = priming_copy(ctx.lang, state);
    let presentation = Presentation::of(ctx);
    let mut base_frame = state
        .current_frame
        .clone()
        .unwrap_or_else(crate::platform::video::framebuffer::Frame::black);
    // The uploaded texture is always the native frame; the effect is just
    // the draw-time pipeline pick. Taken live from config here (not from
    // whatever was current when the frame was produced) so switching the
    // video filter re-renders immediately — even on a paused replay that
    // isn't producing new frames.
    base_frame.effect = effect;

    if ctx.game_elsewhere {
        // Over the main console, clear of the other one drawn over it.
        let lang = ctx.lang;
        return match presentation.ds.filter(|_| presentation.packed(ctx.opponent_view)) {
            Some(params) => {
                let extra = presentation.bar_strip(ctx.opponent_view);
                iced::widget::responsive(move |size| {
                    let rows = main_console_rows(params, extra, size, crate::ui::layout_editor::pixel_scale());
                    in_rows(game_elsewhere_notice(lang), rows)
                })
                .into()
            }
            None => game_elsewhere_notice(lang),
        };
    }
    tell_session(ctx, presentation.presented_mask(), &mut base_frame);
    // A display renderer's frame is already high resolution: the pixel
    // art filters are for native frames.
    if base_frame.width > DS_COMPOSITE.0 {
        base_frame.effect = &crate::platform::video::effects::PASSTHROUGH;
    }

    let filter = presentation.display.filter;
    if let Some(params) = presentation.ds {
        let published = state.ds_published[0].clone();
        let area = presentation.area(ctx.opponent_view);
        let joint = presentation.joint.then_some(0);
        let stacked = presentation.packed(ctx.opponent_view).then_some(0);
        let extra = presentation.bar_strip(ctx.opponent_view);
        // Only a match takes the stylus. Elsewhere its area would catch
        // every press over the game, which a replay's click to play or
        // pause has to get (the other console, drawn over this one,
        // takes none).
        let stylus = presentation.key.context == crate::config::DsLayoutContext::Matches;
        return iced::widget::responsive(move |size| {
            let ds = DsPresent {
                params,
                smooth: filter,
                published: published.clone(),
                game_view: true,
                area,
                joint,
                stacked,
                extra,
            };
            let fb = iced::widget::shader::Shader::new(crate::platform::video::framebuffer::Program::ds(
                base_frame.clone(),
                ds,
            ))
            .width(Fill)
            .height(Fill);
            let spot = touch_spot.map(|touch| SpotAt::Ds {
                touch,
                published: published.clone(),
            });
            let fb = with_touch_spot(fb.into(), spot, Fill, Fill);
            let mut fb = if stylus { ds_stylus(fb, published.clone()) } else { fb };
            // The priming notice over the pane, last in, so it sits over
            // the stylus area: while it's up there is no battle to point
            // at, and its own dismissal (the failure case) has to be the
            // thing a press lands on. Consoles packed one over the other,
            // over the main console's screens, clear of the other one.
            if let Some(copy) = priming.as_ref() {
                let rows = match stacked {
                    Some(_) => main_console_rows(params, extra, size, crate::ui::layout_editor::pixel_scale()),
                    None => (0.0, size.height),
                };
                fb = stack![fb, in_rows(priming_notice(copy, size.width, rows.1), rows)].into();
            }
            fb
        })
        .into();
    }

    // The widget is sized to native·scale — the same rectangle the old CPU
    // upscalers produced — and the effect's fragment shader magnifies the
    // native texture to fill it.
    let (native_w, native_h) = presentation.native;
    let img = ((native_w * effect.scale) as f32, (native_h * effect.scale) as f32);
    iced::widget::responsive(move |size| {
        let (w, h) = fit(size, img, fractional_scaling);
        let fb =
            iced::widget::shader::Shader::new(crate::platform::video::framebuffer::Program::new(base_frame.clone()))
                .width(Length::Fixed(w))
                .height(Length::Fixed(h));
        let mut fb: Element<'_, Message> = fb.into();
        if let Some(copy) = priming.as_ref() {
            fb = stack![fb, priming_notice(copy, w, h)].into();
        }
        place(fb, (w, h), fractional_scaling, horizontal_alignment, vertical_alignment)
    })
    .into()
}

/// The frame the other console's pane draws, `None` to draw nothing:
/// its own once it has one. Before that a one-screen console's pane keeps
/// a black pixel, stretched into the same aspect-sized widget, so the pane
/// stays mounted and the layout doesn't jump when the first frame comes.
/// A DS's pane draws nothing instead: the black pixel isn't the two-screen
/// composite, so it isn't laid out screen by screen but stretched over the
/// whole pane, and with the consoles one over the other (or both top
/// screens as one console's, or a Custom layout for both) that pane is the
/// whole game area, drawn over the main console: a live match's viewer has
/// no other frame until the match is shown, so all through joining it
/// blacked out the main console and the joining notice on it.
fn other_pane_frame(
    pip_frame: Option<&crate::platform::video::framebuffer::Frame>,
    ds: bool,
) -> Option<crate::platform::video::framebuffer::Frame> {
    match pip_frame {
        Some(frame) => Some(frame.clone()),
        None if ds => None,
        None => Some(crate::platform::video::framebuffer::Frame::black()),
    }
}

/// The auxiliary opponent framebuffer as a full pane. This uses the PiP
/// primitive type so iced gives it an independent resident GPU texture, but
/// otherwise mirrors the main framebuffer's layout, scaling, filter, touch
/// marker, and shadow treatment.
fn opponent_framebuffer_view<'a>(
    ctx: Ctx<'a>,
    touch_spot: Option<(u16, u16)>,
    horizontal_alignment: iced::alignment::Horizontal,
    vertical_alignment: iced::alignment::Vertical,
) -> Element<'a, Message> {
    let (fractional_scaling, effect) = (ctx.fractional_scaling, ctx.effect);
    let presentation = Presentation::of(ctx);
    let ds = presentation.other_ds();
    let Some(mut base_frame) = other_pane_frame(ctx.state.pip_frame.as_ref(), ds.is_some()) else {
        return iced::widget::Space::new().width(Fill).height(Fill).into();
    };
    base_frame.effect = effect;

    if let Some(params) = ds {
        let published = ctx.state.ds_published[1].clone();
        let ds = DsPresent {
            params,
            smooth: presentation.display.filter,
            published: published.clone(),
            game_view: false,
            area: None,
            joint: presentation.joint.then_some(1),
            stacked: presentation.packed(ctx.opponent_view).then_some(1),
            extra: presentation.bar_strip(ctx.opponent_view),
        };
        let fb = iced::widget::shader::Shader::new(crate::platform::video::framebuffer::PipProgram::ds(base_frame, ds))
            .width(Fill)
            .height(Fill);
        let spot = touch_spot.map(|touch| SpotAt::Ds { touch, published });
        return with_touch_spot(fb.into(), spot, Fill, Fill);
    }

    let (native_w, native_h) = presentation.native;
    let img = ((native_w * effect.scale) as f32, (native_h * effect.scale) as f32);
    iced::widget::responsive(move |size| {
        let (w, h) = fit(size, img, fractional_scaling);
        let fb =
            iced::widget::shader::Shader::new(crate::platform::video::framebuffer::PipProgram::new(base_frame.clone()))
                .width(Length::Fixed(w))
                .height(Length::Fixed(h));
        place(
            fb.into(),
            (w, h),
            fractional_scaling,
            horizontal_alignment,
            vertical_alignment,
        )
    })
    .into()
}

/// Show both consoles as the selected view stacks them. Side by side,
/// two equal panes with a zero-width center seam. One over the other, a
/// DS's two consoles each over the whole area, laid out packed the
/// screen gap apart ([`ds_layout::stacked_panes`]); anything else's in
/// two equal panes. The bar's strip ([`bar_rest`]) is kept empty under
/// consoles one over the other, so the bottom one ends above it.
pub(super) fn stacked_framebuffers<'a>(
    ctx: Ctx<'a>,
    main: Element<'a, Message>,
    opponent_touch: Option<(u16, u16)>,
    view: crate::config::OpponentView,
) -> Element<'a, Message> {
    // One over the other only: the area both consoles share ends above
    // the strip.
    let presentation = Presentation::of(ctx);
    let vertical = presentation.stacks_vertically(view);
    let bottom_reserve = bar_rest(presentation.key.context);
    let reserve = |e: Element<'a, Message>| -> Element<'a, Message> {
        if !vertical || bottom_reserve <= 0.0 {
            return e;
        }
        container(e)
            .padding(iced::Padding {
                bottom: bottom_reserve,
                ..iced::Padding::ZERO
            })
            .width(Fill)
            .height(Fill)
            .into()
    };
    // A Custom layout for both consoles, both top screens laid out as
    // one console's, or two consoles packed one over the other: each
    // console's pane is the whole area, the screens wherever the layout
    // puts them. The main console's stylus (a match's only) is under the
    // other's pane, which takes no pointer events.
    if (presentation.four_screens || presentation.joint || presentation.packed(view))
        && matches!(
            view,
            crate::config::OpponentView::StackHorizontally | crate::config::OpponentView::StackVertically
        )
    {
        let opponent = opponent_framebuffer_view(
            ctx,
            opponent_touch,
            iced::alignment::Horizontal::Center,
            iced::alignment::Vertical::Center,
        );
        return reserve(
            stack![
                container(main).width(Fill).height(Fill),
                container(opponent).width(Fill).height(Fill),
            ]
            .width(Fill)
            .height(Fill)
            .into(),
        );
    }
    match view {
        crate::config::OpponentView::StackHorizontally => {
            let opponent = opponent_framebuffer_view(
                ctx,
                opponent_touch,
                iced::alignment::Horizontal::Left,
                iced::alignment::Vertical::Center,
            );
            row![
                container(main).width(Length::FillPortion(1)).height(Fill),
                container(opponent).width(Length::FillPortion(1)).height(Fill),
            ]
            .spacing(0)
            .padding([0.0, crate::platform::video::framebuffer::SPLIT_MARGIN])
            .width(Fill)
            .height(Fill)
            .into()
        }
        crate::config::OpponentView::StackVertically => {
            let opponent = opponent_framebuffer_view(
                ctx,
                opponent_touch,
                iced::alignment::Horizontal::Center,
                iced::alignment::Vertical::Top,
            );
            reserve(
                column![
                    container(main).width(Fill).height(Length::FillPortion(1)),
                    container(opponent).width(Fill).height(Length::FillPortion(1)),
                ]
                .spacing(0)
                .padding([crate::platform::video::framebuffer::SPLIT_MARGIN, 0.0])
                .width(Fill)
                .height(Fill)
                .into(),
            )
        }
        _ => main,
    }
}

/// Picture-in-picture inset, top-right below the corner commands: the
/// other side's screen. Both cores render anyway (replay re-simulates the
/// opponent, training runs a live pair); this just insets the extra one.
/// Drawn through its own shader surface ([`PipProgram`]) because the main
/// framebuffer's pipeline owns a single resident texture. Reads the
/// host's captured [`State::pip_frame`], so it's pure presentation with no
/// message of its own — every session kind can push it directly.
///
/// [`PipProgram`]: crate::platform::video::framebuffer::PipProgram
pub(crate) fn pip_overlay<'a>(
    ctx: Ctx<'a>,
    // The PiP side's recorded touch to draw on its touch screen (the
    // replay input display); `None` everywhere else.
    touch_spot: Option<(u16, u16)>,
) -> Option<Element<'a, Message>> {
    // The PiP mirrors the main pane's layout — it's the same console
    // shape, just the other side's screens.
    let presentation = Presentation::of(ctx);
    let mut frame = ctx.state.pip_frame.clone()?;
    frame.effect = ctx.effect;
    let fb: Element<'a, Message> = match presentation.ds {
        Some(params) => {
            // Where the screens editor put it (physical pixels of the
            // pane), else beside the main top screen, at most at the main
            // bottom screen's whole size (see `ds_layout::pip_rect`).
            let place = presentation.display.pip;
            let basis = presentation.pip_basis.unwrap_or(params);
            let smooth = presentation.display.filter;
            let published = ctx.state.ds_published[1].clone();
            return Some(
                iced::widget::responsive(move |size| {
                    let ps = sango_ui::widgets::pixel_scale().max(0.01);
                    let area = (size.width * ps, size.height * ps);
                    let ((x0, y0, x1, y1), _) = ds_layout::pip_rect(
                        area,
                        params,
                        place,
                        ds_layout::pip_default_scale(area, basis),
                        (PIP_MARGIN.0 * ps, PIP_MARGIN.1 * ps),
                    );
                    let (w, h) = ((x1 - x0) / ps, (y1 - y0) / ps);
                    let ds = DsPresent {
                        params: ds_layout::pip_params(params),
                        smooth,
                        published: published.clone(),
                        game_view: false,
                        area: None,
                        joint: None,
                        stacked: None,
                        extra: 0.0,
                    };
                    let fb = iced::widget::shader::Shader::new(crate::platform::video::framebuffer::PipProgram::ds(
                        frame.clone(),
                        ds,
                    ))
                    .width(Length::Fixed(w))
                    .height(Length::Fixed(h));
                    let spot = touch_spot.map(|touch| SpotAt::Ds {
                        touch,
                        published: published.clone(),
                    });
                    let fb = with_touch_spot(fb.into(), spot, Length::Fixed(w), Length::Fixed(h));
                    // The picture alone, nothing behind or around it.
                    container(fb)
                        .width(Fill)
                        .height(Fill)
                        .padding(iced::Padding {
                            top: y0 / ps,
                            left: x0 / ps,
                            right: 0.0,
                            bottom: 0.0,
                        })
                        .into()
                })
                .into(),
            );
        }
        None => {
            // 1.5x native: readable without dominating the main view.
            let (w, h) = (frame.width as f32 * 1.5, frame.height as f32 * 1.5);
            iced::widget::shader::Shader::new(crate::platform::video::framebuffer::PipProgram::new(frame))
                .width(Length::Fixed(w))
                .height(Length::Fixed(h))
                .into()
        }
    };
    let plate = container(fb).padding(3).style(hud_chip_plate);
    Some(
        container(plate)
            .width(Fill)
            .height(Fill)
            .align_x(iced::alignment::Horizontal::Right)
            .align_y(iced::alignment::Vertical::Top)
            .padding(iced::Padding {
                // Clear the corner commands' resting spot.
                top: 56.0,
                right: 12.0,
                bottom: 0.0,
                left: 0.0,
            })
            .into(),
    )
}

/// The picture-in-picture's default gap from the pane's top right
/// corner (logical pixels: right, top), clear of the corner commands'
/// resting spot.
pub const PIP_MARGIN: (f32, f32) = (12.0 + PIP_RIM, 56.0 + PIP_RIM);
/// The picture-in-picture plate's rim (logical pixels).
const PIP_RIM: f32 = 3.0;

/// Radius of a displayed touch, in native touch-screen pixels — about
/// a stylus tip. Scales with the pane like everything else drawn in it.
const TOUCH_SPOT_R: f32 = 6.0;

/// Where a recorded touch is drawn: through the layout a DS pane was
/// last drawn with.
#[derive(Clone)]
enum SpotAt {
    Ds {
        touch: (u16, u16),
        published: std::sync::Arc<std::sync::Mutex<Option<Published>>>,
    },
}

/// A recorded stylus touch, drawn over the framebuffer at the spot the
/// touch landed: a translucent accent fill under a solid ring, so it
/// reads over any game art without hiding what it points at.
struct TouchSpot {
    at: SpotAt,
}

impl<M> canvas::Program<M> for TouchSpot {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let SpotAt::Ds { touch, published } = &self.at;
        let guard = published.lock().unwrap();
        let Some(drawn) = guard.as_ref() else {
            return Vec::new();
        };
        let Some(at) = drawn.layout.touch_spot(*touch) else {
            return Vec::new();
        };
        let (x, y) = drawn.to_widget(at);
        // The touch screen's scale, from its transform's first column.
        let screen_scale = drawn
            .layout
            .screens
            .iter()
            .find(|(s, _)| *s == ds_layout::Screen::Bottom)
            .map(|(_, m)| ds_layout::across_scale(m))
            .unwrap_or(1.0);
        let mut frame = Frame::new(renderer, bounds.size());
        let center = Point::new(x, y);
        // Floor of 4px so the spot stays visible however small the
        // pane gets.
        let radius = (TOUCH_SPOT_R * screen_scale / drawn.scale).max(4.0);
        let accent = theme.palette().primary;
        frame.fill(&Path::circle(center, radius), iced::Color { a: 0.35, ..accent });
        frame.stroke(
            &Path::circle(center, radius),
            Stroke::default().with_width(2.0).with_color(accent),
        );
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DsLayoutContext as C, OpponentView as V};

    #[test]
    fn only_consoles_one_over_the_other_keep_room_for_the_bar() {
        assert_eq!(bar_rest(C::Replays), 96.0);
        assert_eq!(bar_rest(C::Spectating), 62.0);
        assert_eq!(bar_rest(C::Matches), 0.0);
        let at = |key: crate::config::DsLayoutKey, layout| Presentation {
            ds: Some(ds_layout::Params {
                layout,
                ..crate::ui::layout_editor::base_params(crate::config::DsDisplay::default(), false)
            }),
            pip_basis: None,
            key,
            display: crate::config::DsDisplay::default(),
            four_screens: false,
            joint: key.joint(),
            native: (1, 1),
        };
        let both = crate::config::DsLayoutKey::both(C::Spectating);
        let joint = both.with_hidden(true);
        use ds_layout::LayoutType as L;
        // Split panes: as the opponent view stacks them.
        assert!(at(both, L::Vertical).stacks_vertically(V::StackVertically));
        assert!(!at(both, L::Vertical).stacks_vertically(V::StackHorizontally));
        // Both top screens as one console's: as their layout puts them.
        assert!(at(joint, L::Vertical).stacks_vertically(V::StackHorizontally));
        assert!(!at(joint, L::Horizontal).stacks_vertically(V::StackVertically));
        assert!(!at(joint, L::Hybrid).stacks_vertically(V::StackVertically));
        // Placed by hand: in the area the stacking left them.
        assert!(at(joint, L::Custom).stacks_vertically(V::StackVertically));
    }

    #[test]
    fn joint_picks_the_stacking_that_draws_bigger() {
        let d = crate::config::DsDisplay {
            gap: 8,
            ..Default::default()
        };
        let area = |view, w, h, extra| {
            let params = crate::ui::layout_editor::joint_params(d, view, true);
            let (_, (pw, ph)) = ds_layout::joint_pane(w, h, params, extra);
            screens_size(&ds_layout::setup_joint(pw, ph, params))
        };
        assert_eq!(pick_stack(1920.0, 1080.0, 62.0, area), V::StackHorizontally);
        assert_eq!(pick_stack(1080.0, 1920.0, 62.0, area), V::StackVertically);
    }

    #[test]
    fn a_window_picks_the_joint_stacking_for_all_but_custom() {
        let d = crate::config::DsDisplay {
            gap: 8,
            ..Default::default()
        };
        assert_eq!(pick_joint_view(V::StackVertically, d, (1920.0, 1080.0), &std::cell::Cell::new([0.0; 2])), V::StackHorizontally);
        assert_eq!(pick_joint_view(V::StackHorizontally, d, (1080.0, 1920.0), &std::cell::Cell::new([0.0; 2])), V::StackVertically);
        // Horizontal and Vertical follow the window too.
        for layout in [ds_layout::LayoutType::Horizontal, ds_layout::LayoutType::Vertical] {
            let d = crate::config::DsDisplay { layout, ..d };
            assert_eq!(pick_joint_view(V::StackVertically, d, (1920.0, 1080.0), &std::cell::Cell::new([0.0; 2])), V::StackHorizontally);
            assert_eq!(pick_joint_view(V::StackHorizontally, d, (1080.0, 1920.0), &std::cell::Cell::new([0.0; 2])), V::StackVertically);
        }
        // Custom keeps its places: the view as it was.
        let custom = crate::config::DsDisplay {
            layout: ds_layout::LayoutType::Custom,
            ..d
        };
        assert_eq!(pick_joint_view(V::StackHorizontally, custom, (1080.0, 1920.0), &std::cell::Cell::new([0.0; 2])), V::StackHorizontally);
    }

    /// The POV labels name the players where the joint layout puts
    /// them: "Swap consoles" puts the main one second, and the opponent
    /// view decides the direction (Natural, Horizontal and Vertical alike).
    #[test]
    fn joint_consoles_are_named_where_they_are_drawn() {
        let joint = crate::config::DsLayoutKey::both(C::Spectating).with_hidden(true);
        let at = |d: crate::config::DsDisplay, view| {
            Presentation {
                ds: Some(crate::ui::layout_editor::joint_params(d, view, false)),
                pip_basis: None,
                key: joint,
                display: d,
                four_screens: false,
                joint: true,
                native: (1, 1),
            }
            .placed_stacking()
        };
        let d = crate::config::DsDisplay::default();
        assert_eq!(at(d, V::StackVertically), Some((V::StackVertically, false)));
        assert_eq!(at(d, V::StackHorizontally), Some((V::StackHorizontally, false)));
        let swapped = crate::config::DsDisplay { swap: true, ..d };
        assert_eq!(at(swapped, V::StackVertically), Some((V::StackVertically, true)));
        assert_eq!(at(swapped, V::StackHorizontally), Some((V::StackHorizontally, true)));
        // Horizontal follows the stacking like Natural.
        let across = crate::config::DsDisplay {
            layout: ds_layout::LayoutType::Horizontal,
            ..d
        };
        assert_eq!(at(across, V::StackVertically), Some((V::StackVertically, false)));
        // Split panes go as the opponent view says.
        let split = Presentation {
            joint: false,
            key: joint.with_hidden(false),
            ..Presentation {
                ds: Some(crate::ui::layout_editor::base_params(d, false)),
                pip_basis: None,
                key: joint,
                display: d,
                four_screens: false,
                joint: true,
                native: (1, 1),
            }
        };
        assert_eq!(split.placed_stacking(), None);
        assert_eq!(stacking_of((0.0, 0.0), (10.0, 10.0)), (V::StackVertically, false));
        assert_eq!(stacking_of((100.0, 0.0), (0.0, 10.0)), (V::StackHorizontally, true));
    }

    #[test]
    fn hidden_bottom_screens_are_never_composed() {
        let joint = crate::config::DsLayoutKey::both(C::Spectating).with_hidden(true);
        let display = crate::config::DsDisplay::default();
        let at = |key: crate::config::DsLayoutKey| Presentation {
            ds: Some(crate::ui::layout_editor::key_params(display, key, V::StackHorizontally, false)),
            pip_basis: None,
            key,
            display,
            four_screens: false,
            joint: key.joint(),
            native: (1, 1),
        };
        // Even sizing, but the two drawn screens are both top screens.
        assert_eq!(at(joint).presented_mask(), 0b01);
        assert_eq!(at(crate::config::DsLayoutKey::one(C::Spectating).with_hidden(true)).presented_mask(), 0b01);
        assert_eq!(at(joint.with_hidden(false)).presented_mask(), u8::MAX);
        let whole = crate::platform::video::framebuffer::AreaOf::Whole;
        assert_eq!(at(joint).area(V::StackVertically).map(|(_, a)| a), Some(whole));
    }

    #[test]
    fn the_bar_strip_can_tip_a_square_window_to_side_by_side() {
        // Two whole DS consoles (256 x 384), smooth, as they are drawn.
        let params = crate::ui::layout_editor::base_params(crate::config::DsDisplay::default(), true);
        let area = |view, w: f32, h: f32, extra: f32| {
            let (pw, ph) = stack_pane(view, w, h, params, extra);
            screens_size(&ds_layout::setup(pw, ph, params))
        };
        // 1024 x 1560: one over the other fits 768 per console between
        // the margins (2x), side by side 500 x 1560 (1.95x); stacked
        // wins without the strip...
        assert_eq!(pick_stack(1024.0, 1560.0, 0.0, area), V::StackVertically);
        // ...but not once 62 px are kept for the bar (1.92x): the pair
        // packed has to fit above it.
        assert_eq!(pick_stack(1024.0, 1560.0, 62.0, area), V::StackHorizontally);
        // A tall window stays one over the other, a wide one side by side.
        assert_eq!(pick_stack(800.0, 2000.0, 62.0, area), V::StackVertically);
        assert_eq!(pick_stack(1920.0, 1080.0, 62.0, area), V::StackHorizontally);
    }

    /// A notice over the main console of two packed one over the other
    /// takes its screens' rows, clear of the other console's.
    #[test]
    fn the_main_consoles_rows_are_its_screens() {
        let params = crate::ui::layout_editor::base_params(crate::config::DsDisplay::default(), true);
        let size = iced::Size::new(1000.0, 1000.0);
        for scale in [1.0f32, 1.5] {
            let (top, height) = main_console_rows(params, 96.0, size, scale);
            let ds = |console| DsPresent {
                params,
                smooth: false,
                published: Default::default(),
                game_view: false,
                area: None,
                joint: None,
                stacked: Some(console),
                extra: 96.0,
            };
            let at = |console| {
                let (laid, _) = crate::platform::video::framebuffer::present_layout(
                    &ds(console),
                    1000.0 * scale,
                    1000.0 * scale,
                    scale,
                );
                let (_, y0, _, y1) = ds_layout::bounds(&laid);
                (y0 / scale, y1 / scale)
            };
            let ((a0, a1), (b0, _)) = (at(0), at(1));
            assert!((top - a0).abs() < 0.01 && (top + height - a1).abs() < 0.01, "{top} {height} {a0} {a1}");
            assert!(top > 0.0 && top + height <= b0 && height > 300.0, "{top} {height} {b0}");
        }
    }

    /// Consoles one over the other draw packed over the whole area,
    /// sized into the bar's strip; side by side, in their own panes.
    #[test]
    fn consoles_one_over_the_other_are_packed() {
        let both = crate::config::DsLayoutKey::both(C::Replays);
        let at = |key: crate::config::DsLayoutKey, four_screens| Presentation {
            ds: Some(crate::ui::layout_editor::base_params(crate::config::DsDisplay::default(), false)),
            pip_basis: None,
            key,
            display: crate::config::DsDisplay::default(),
            four_screens,
            joint: key.joint(),
            native: (1, 1),
        };
        assert!(at(both, false).packed(V::StackVertically));
        assert_eq!(at(both, false).bar_strip(V::StackVertically), 96.0);
        assert!(!at(both, false).packed(V::StackHorizontally));
        assert_eq!(at(both, false).bar_strip(V::StackHorizontally), 0.0);
        assert!(!at(both, true).packed(V::StackVertically));
        // Training: packed, no bar.
        let training = crate::config::DsLayoutKey::both(C::Matches);
        assert!(at(training, false).packed(V::StackVertically));
        assert_eq!(at(training, false).bar_strip(V::StackVertically), 0.0);
        // Both top screens as one console's: their own pane.
        let joint = crate::config::DsLayoutKey::both(C::Spectating).with_hidden(true);
        assert!(!at(joint, false).packed(V::StackVertically));
    }

    /// Before the other console's first frame (a live match's viewer has
    /// none all through joining) its DS pane draws nothing: the black
    /// placeholder would be stretched over the whole pane, the whole game
    /// area with the consoles one over the other, over the main console and
    /// the joining notice on it. A one-screen console's pane keeps it.
    #[test]
    fn the_other_ds_console_draws_nothing_before_its_first_frame() {
        use crate::platform::video::framebuffer::Frame;
        assert!(other_pane_frame(None, true).is_none());
        let kept = other_pane_frame(None, false).expect("the placeholder");
        assert_eq!((kept.width, kept.height), (1, 1));
        let frame = Frame {
            pixels: std::sync::Arc::new(vec![0; 512 * 192 * 4]),
            width: 512,
            height: 192,
            revision: 7,
            effect: &crate::platform::video::effects::PASSTHROUGH,
            share_screen: None,
        };
        for ds in [true, false] {
            let drawn = other_pane_frame(Some(&frame), ds).expect("its frame");
            assert!(std::sync::Arc::ptr_eq(&drawn.pixels, &frame.pixels));
            assert_eq!(drawn.revision, 7);
        }
    }
}
