//! The motion timelines both sides draw with, plus the activity
//! registry they all report to. Presentation-only: state stays in
//! plain bools / enums, and these wrappers project it through time so
//! overlays and pane swaps ease in instead of popping.
//!
//! Nothing here starts a redraw loop itself — every timeline [`kick`]s
//! the registry when it starts, and the host polls [`any_active`] to
//! decide whether to keep a per-frame subscription alive.

use iced::animation::{Animation, Easing};
use iced::time::Instant;
use iced::Element;
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::LazyLock;

/// One duration for every show/hide transition in the app, so all
/// the chrome moves at the same tempo. Short enough to never gate
/// the user (an overlay is interactive the frame it appears — the
/// motion is purely visual).
pub const TRANSITION: std::time::Duration = std::time::Duration::from_millis(160);

/// Duration of a two-phase fade-through swap ([`Transition::swap`] +
/// [`swap_phase`]): one [`TRANSITION`] for the outgoing half, one for
/// the incoming half.
pub const TRANSITION_SWAP: std::time::Duration = std::time::Duration::from_millis(320);

/// Process-wide animation clock base for the activity registry.
static EPOCH: LazyLock<std::time::Instant> = LazyLock::new(std::time::Instant::now);

/// Millis-since-[`EPOCH`] until which at least one animation is
/// known to be running. Every animation starter bumps it via
/// [`kick`]; `App::subscription` polls [`any_active`] to decide
/// whether to keep the per-frame redraw subscription alive. A
/// central registry instead of threading `is_animating` through
/// every tab/state that owns an animation.
static ACTIVE_UNTIL_MS: AtomicU64 = AtomicU64::new(0);

/// Register that an animation of `duration` just started, keeping
/// per-frame redraws flowing until it (plus a small scheduling
/// margin) has finished.
pub fn kick(duration: std::time::Duration) {
    let until = (EPOCH.elapsed() + duration + std::time::Duration::from_millis(80)).as_millis() as u64;
    ACTIVE_UNTIL_MS.fetch_max(until, Ordering::Relaxed);
}

/// The pace of animation redraws, in microseconds; 0 = one redraw per
/// window frame. See [`set_frame_pace`].
static FRAME_PACE_US: AtomicU64 = AtomicU64::new(0);

/// Pace animation redraws with a timer of `pace` instead of the window's
/// frames. For a window without VSync: its frames come as fast as the
/// GPU can draw them, so an animation paced by them redraws hundreds or
/// thousands of times a second for nothing (the GPU at full load, and
/// the coil whine that comes with it). `None`: the window's frames.
pub fn set_frame_pace(pace: Option<std::time::Duration>) {
    let us = pace.map_or(0, |d| d.as_micros().max(1) as u64);
    DISPLAY_PACE_US.store(us, Ordering::Relaxed);
    apply_pace(us);
}

/// The pace [`set_frame_pace`] set, which [`cap_frame_rate`] goes back to.
static DISPLAY_PACE_US: AtomicU64 = AtomicU64::new(0);

/// Debug tab test: animations and dragged lists redraw at most `cap`
/// times a second (never faster than [`set_frame_pace`]'s pace); `None`
/// goes back to that pace.
pub fn cap_frame_rate(cap: Option<u32>) {
    let display = DISPLAY_PACE_US.load(Ordering::Relaxed);
    apply_pace(match cap {
        Some(hz) => display.max(1_000_000 / hz.max(1) as u64),
        None => display,
    });
}

fn apply_pace(us: u64) {
    FRAME_PACE_US.store(us, Ordering::Relaxed);
    // The drag-and-drop lists redraw at the same pace while dragged.
    sweeten::set_frame_pace((us != 0).then(|| std::time::Duration::from_micros(us)));
}

/// See [`set_frame_pace`].
pub fn frame_pace() -> Option<std::time::Duration> {
    match FRAME_PACE_US.load(Ordering::Relaxed) {
        0 => None,
        us => Some(std::time::Duration::from_micros(us)),
    }
}

/// Whether any [`kick`]ed animation may still be in flight.
pub fn any_active() -> bool {
    (EPOCH.elapsed().as_millis() as u64) < ACTIVE_UNTIL_MS.load(Ordering::Relaxed)
}

/// A restartable 0 → 1 entrance animation. States keep one per
/// thing that enters (a pane, a band, a row of controls), restart
/// it with [`start`] when that thing (re)appears, and views shape
/// the entrance with [`progress`]. `Default`s to at-rest so
/// owning states can keep `#[derive(Default)]`.
///
/// [`start`]: Enter::start
/// [`progress`]: Enter::progress
#[derive(Debug)]
pub struct Enter {
    anim: Animation<f32>,
    /// When the timeline was started, for [`Enter::start_after_first_frame`].
    started: Instant,
    /// [`Enter::start_after_first_frame`]'s hold: 2 until the first
    /// [`Enter::progress`] read, 1 until the second, 0 after.
    hold: AtomicU8,
    /// How far the clock was moved on at the second read, in
    /// nanoseconds: the entrance runs from there.
    shift_ns: AtomicU64,
}

impl Clone for Enter {
    fn clone(&self) -> Self {
        Self {
            anim: self.anim.clone(),
            started: self.started,
            hold: AtomicU8::new(self.hold.load(Ordering::Relaxed)),
            shift_ns: AtomicU64::new(self.shift_ns.load(Ordering::Relaxed)),
        }
    }
}

impl Default for Enter {
    fn default() -> Self {
        // At rest: progress 1.0, not animating.
        Self {
            anim: Animation::new(1.0),
            started: Instant::now(),
            hold: AtomicU8::new(0),
            shift_ns: AtomicU64::new(0),
        }
    }
}

impl Enter {
    /// Restart the entrance at `now`, keeping redraws flowing
    /// through the activity registry while it runs.
    pub fn start(&mut self, now: Instant) {
        self.start_delayed(now, std::time::Duration::ZERO);
    }

    /// [`start`], but holding at progress 0 for `delay` first.
    /// Used to chain an entrance after some exit finishes (e.g.
    /// the bottom strip rising in once the lobby band has slid
    /// away) — there's no completion callback to hook, so the
    /// follow-up is scheduled up front.
    ///
    /// [`start`]: Enter::start
    pub fn start_delayed(&mut self, now: Instant, delay: std::time::Duration) {
        kick(TRANSITION + delay);
        self.anim = Animation::new(0.0)
            .duration(TRANSITION)
            .delay(delay)
            .easing(Easing::EaseOutCubic)
            .go(1.0, now);
        self.started = now;
        *self.hold.get_mut() = 0;
        *self.shift_ns.get_mut() = 0;
    }

    /// [`start`], with the clock held at the start until the frame
    /// after the first one is read. For an entrance whose first
    /// frame is slow to draw (a save arriving brings new text and
    /// pictures): timed from that frame, the entrance would skip
    /// ahead the moment it got through, at the fastest part of the
    /// curve.
    ///
    /// [`start`]: Enter::start
    pub fn start_after_first_frame(&mut self, now: Instant) {
        self.start(now);
        *self.hold.get_mut() = 2;
    }

    /// `Some(progress)` while mid-flight, `None` once at rest —
    /// so views can skip the transform wrapper entirely outside
    /// the entrance window.
    pub fn progress(&self, now: Instant) -> Option<f32> {
        // Not drawn until well after it started (another tab was
        // showing): no entrance to hold for.
        if self.hold.load(Ordering::Relaxed) == 2 && now.saturating_duration_since(self.started) > TRANSITION {
            self.hold.store(0, Ordering::Relaxed);
        }
        match self.hold.load(Ordering::Relaxed) {
            2 => {
                self.hold.store(1, Ordering::Relaxed);
                kick(TRANSITION);
                return Some(0.0);
            }
            1 => {
                self.hold.store(0, Ordering::Relaxed);
                let shift = now.saturating_duration_since(self.started);
                self.shift_ns.store(shift.as_nanos() as u64, Ordering::Relaxed);
                kick(TRANSITION);
            }
            _ => {}
        }
        let now = now
            .checked_sub(std::time::Duration::from_nanos(self.shift_ns.load(Ordering::Relaxed)))
            .unwrap_or(now);
        self.anim
            .is_animating(now)
            .then(|| self.anim.interpolate_with(|v| v, now))
    }
}

/// A show/hide animation around a boolean. The owning state keeps
/// its plain `bool` as the source of truth and mirrors it in here
/// once per update; views render while [`visible`] and shape the
/// entrance/exit with [`progress`]. When the bool is a simple
/// toggle, prefer the host's `Overlay`, which bundles the two
/// together.
///
/// [`visible`]: Transition::visible
/// [`progress`]: Transition::progress
#[derive(Debug, Clone)]
pub struct Transition {
    anim: Animation<bool>,
    duration: std::time::Duration,
}

impl Transition {
    pub fn new(shown: bool) -> Self {
        Self::with_duration(shown, TRANSITION, Easing::EaseOutCubic)
    }

    /// A [`Transition`] sized for a two-phase fade-through swap
    /// (see [`swap_phase`]): two transition lengths with a linear
    /// ramp, so the view can spend the first half on the outgoing
    /// side and the second on the incoming one, easing each half
    /// itself.
    pub fn swap(shown: bool) -> Self {
        Self::with_duration(shown, TRANSITION_SWAP, Easing::Linear)
    }

    /// A [`Transition`] with a custom tempo/easing.
    pub fn with_duration(shown: bool, duration: std::time::Duration, easing: Easing) -> Self {
        Self {
            anim: Animation::new(shown).duration(duration).easing(easing),
            duration,
        }
    }

    /// Drive toward `shown`. No-op when already there / heading
    /// there, so it's safe to call unconditionally once per update.
    pub fn set(&mut self, shown: bool, now: Instant) {
        if self.anim.value() != shown {
            self.anim.go_mut(shown, now);
            kick(self.duration);
        }
    }

    /// Whether the element should be in the tree at all — true
    /// while shown *or* still animating out.
    pub fn visible(&self, now: Instant) -> bool {
        self.anim.value() || self.anim.is_animating(now)
    }

    /// The state the transition is heading toward.
    pub fn shown(&self) -> bool {
        self.anim.value()
    }

    pub fn is_animating(&self, now: Instant) -> bool {
        self.anim.is_animating(now)
    }

    /// 0.0 = fully hidden, 1.0 = fully shown.
    pub fn progress(&self, now: Instant) -> f32 {
        self.anim.interpolate(0.0, 1.0, now)
    }
}

/// Entrance for freshly-swapped screens/panes: the content starts
/// displaced by `from` and glides into its resting position —
/// e.g. `Vector::new(24.0, 0.0)` enters from the right,
/// `Vector::new(0.0, 10.0)` rises up from below. Translate-only
/// (no scale) — a whole page zooming reads as a glitch, but a
/// short glide reads as "the new screen arrived". Layout and
/// hit-testing use the rest position; only the drawing
/// moves, and at `progress == 1.0` the wrapper is a free
/// pass-through.
pub fn slide_in<'a, M: 'a>(content: impl Into<Element<'a, M>>, progress: f32, from: iced::Vector) -> Element<'a, M> {
    let offset = iced::Vector::new(from.x * (1.0 - progress), from.y * (1.0 - progress));
    iced::widget::float(content)
        .translate(move |_bounds, _viewport| offset)
        .into()
}

/// [`slide_in`] gated on an entrance's progress — the standard way
/// views apply an [`Enter`]: mid-flight (`Some`) the content glides
/// in from `from`; at rest (`None`) it passes through with no
/// wrapper at all.
pub fn slide_in_opt<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    progress: Option<f32>,
    from: iced::Vector,
) -> Element<'a, M> {
    match progress {
        Some(p) => slide_in(content, p, from),
        None => content.into(),
    }
}

/// Sample a two-phase fade-through swap driven by a
/// [`Transition::swap`]: returns which side to render (`true` =
/// the transition's "shown" side) and, while mid-swap, the eased
/// progress of the current half plus whether it's the incoming
/// half. The first half of the timeline shows the outgoing side
/// accelerating away (ease-in), the second shows the incoming
/// side settling in (ease-out); the midpoint is fully dissolved,
/// so the layout change between the two sides happens behind the
/// wash. Apply the returned phase with [`swap_transform`].
pub fn swap_phase(transition: &Transition, now: Instant) -> (bool, Option<(f32, bool)>) {
    let shown = transition.shown();
    if !transition.is_animating(now) {
        return (shown, None);
    }
    // Unified 0 → 1 timeline regardless of direction.
    let p = transition.progress(now);
    let t = if shown { p } else { 1.0 - p };
    if t < 0.5 {
        (!shown, Some((Easing::EaseInCubic.value(t * 2.0), false)))
    } else {
        (shown, Some((Easing::EaseOutCubic.value(t * 2.0 - 1.0), true)))
    }
}

/// Apply one half of a [`swap_phase`] to the side being rendered:
/// the outgoing half slides toward `from` while dissolving into
/// `backdrop`, the incoming half rises out of it along the same
/// axis.
pub fn swap_transform<'a, M: 'a>(
    el: Element<'a, M>,
    (eased, entering): (f32, bool),
    from: iced::Vector,
    backdrop: impl Fn(&iced::Theme) -> iced::Color + 'a,
) -> Element<'a, M> {
    if entering {
        slide_in(exit_fade(el, 1.0 - eased, backdrop), eased, from)
    } else {
        slide_in(exit_fade(el, eased, backdrop), 1.0 - eased, from)
    }
}

/// Dissolve an exiting element into its backdrop: a wash in the
/// backdrop color stacked over the content, its alpha rising with
/// `fade` (0 = untouched, 1 = fully dissolved). Pass the color of
/// whatever sits behind the element (the window background, the
/// pane plate) so "fully washed" and "gone" look identical — the
/// exit slide then ends on nothing instead of stopping dead and
/// vanishing. Passive: events keep flowing to the content.
pub fn exit_fade<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    fade: f32,
    backdrop: impl Fn(&iced::Theme) -> iced::Color + 'a,
) -> Element<'a, M> {
    let wash = iced::widget::container(iced::widget::Space::new().width(iced::Fill).height(iced::Fill))
        .width(iced::Fill)
        .height(iced::Fill)
        .style(move |theme: &iced::Theme| iced::widget::container::Style {
            background: Some(iced::Background::Color(iced::Color {
                a: fade.clamp(0.0, 1.0),
                ..backdrop(theme)
            })),
            ..Default::default()
        });
    iced::widget::Stack::new().push(content.into()).push(wash).into()
}

/// [`slide_in`] drawn in place: the content moves only in drawing, inside
/// its own bounds, in the layer it sits in. A [`slide_in`] floats above
/// every widget, so a sliding page drew over the tooltips of what stays
/// put (the top bar's); this one stays under them. Events and overlays
/// follow the moved content.
pub fn slide_in_place<'a, M: 'a>(content: impl Into<Element<'a, M>>, progress: f32, from: iced::Vector) -> Element<'a, M> {
    let offset = iced::Vector::new(from.x * (1.0 - progress), from.y * (1.0 - progress));
    Element::new(SlideInPlace { content: content.into(), offset })
}

struct SlideInPlace<'a, M> {
    content: Element<'a, M>,
    offset: iced::Vector,
}

impl<M> iced::advanced::Widget<M, iced::Theme, iced::Renderer> for SlideInPlace<'_, M> {
    fn children(&self) -> Vec<iced::advanced::widget::Tree> {
        vec![iced::advanced::widget::Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut iced::advanced::widget::Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> iced::Size<iced::Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> iced::Size<iced::Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        renderer: &iced::Renderer,
        limits: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &iced::advanced::widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let Some(clip) = layout.bounds().intersection(viewport) else {
            return;
        };
        let offset = self.offset;
        renderer.with_layer(clip, |renderer| {
            renderer.with_translation(offset, |renderer| {
                self.content.as_widget().draw(
                    &tree.children[0],
                    renderer,
                    theme,
                    style,
                    layout,
                    cursor - offset,
                    &(clip - offset),
                );
            });
        });
    }

    fn update(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        event: &iced::Event,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, M>,
        viewport: &iced::Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor - self.offset,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
        renderer: &iced::Renderer,
    ) -> iced::mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(&tree.children[0], layout, cursor - self.offset, viewport, renderer)
    }

    fn operate(
        &mut self,
        tree: &mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn iced::advanced::widget::Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut iced::advanced::widget::Tree,
        layout: iced::advanced::Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &iced::Rectangle,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation + self.offset,
        )
    }
}
