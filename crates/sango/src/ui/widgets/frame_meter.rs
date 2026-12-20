//! Debug tab: counts the window's redraws, for finding what keeps the
//! menus redrawing (and the GPU busy). Wraps the whole window; while
//! [`FRAME_METER`] is on, each second with redraws logs how many there
//! were and how long building their pictures took.

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{overlay, renderer, Clipboard, Shell};
use iced::{mouse, Element, Event, Length, Rectangle, Size, Theme, Vector};

/// On: log the window's redraws each second. Off at every launch.
pub static FRAME_METER: AtomicBool = AtomicBool::new(false);

/// A short trace of everything the window does after a save or version
/// pick: each message handled, each widget build, layout and picture
/// build, with its time since the pick. For finding what a pick stalls
/// on. Window thread only.
pub mod switch_trace {
    use std::cell::Cell;
    use std::time::{Duration, Instant};

    thread_local! {
        static SINCE: Cell<Option<Instant>> = const { Cell::new(None) };
    }

    const SPAN: Duration = Duration::from_millis(1500);

    /// Start (or restart) the trace window.
    pub fn start(why: &str) {
        let now = Instant::now();
        SINCE.with(|s| s.set(Some(now)));
        log::info!("switch trace: start ({why})");
    }

    /// Whether the trace window is open.
    pub fn on() -> bool {
        SINCE.with(|s| s.get()).is_some_and(|since| since.elapsed() < SPAN)
    }

    /// Log `what` that took `took` and ended now, if the trace is on.
    pub fn note(what: &str, took: Duration) {
        let Some(since) = SINCE.with(|s| s.get()).filter(|since| since.elapsed() < SPAN) else {
            return;
        };
        let end = since.elapsed();
        log::info!(
            "switch trace: {:7.1} ms {what} took {:.2} ms",
            (end.saturating_sub(took)).as_secs_f64() * 1000.0,
            took.as_secs_f64() * 1000.0,
        );
    }
}

thread_local! {
    /// The second being counted: its start, its redraws, the time spent
    /// building their pictures and the longest one.
    static SECOND: Cell<(Option<Instant>, u32, Duration, Duration)> = const { Cell::new((None, 0, Duration::ZERO, Duration::ZERO)) };
}

/// Wraps the window's content, see the module docs.
pub fn frame_meter<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Element::new(FrameMeter { content: content.into() })
}

struct FrameMeter<'a, M> {
    content: Element<'a, M>,
}

impl<M> Widget<M, Theme, iced::Renderer> for FrameMeter<'_, M> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let start = Instant::now();
        let node = self.content.as_widget_mut().layout(tree, renderer, limits);
        switch_trace::note("layout", start.elapsed());
        node
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget_mut()
            .update(tree, event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if !FRAME_METER.load(Ordering::Relaxed) {
            let start = Instant::now();
            self.content.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
            switch_trace::note("draw", start.elapsed());
            return;
        }
        let start = Instant::now();
        self.content.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
        let took = start.elapsed();
        SECOND.with(|second| {
            let (began, frames, total, longest) = second.get();
            let began = match began {
                // A quiet gap: a new second starts with this frame.
                Some(began) if start.duration_since(began) < Duration::from_secs(2) => began,
                _ => {
                    second.set((Some(start), 1, took, took));
                    return;
                }
            };
            let (frames, total, longest) = (frames + 1, total + took, longest.max(took));
            let span = start.duration_since(began);
            if span >= Duration::from_secs(1) {
                log::info!(
                    "UI frames: {:.0} a second ({frames} in {:.2} s), building their pictures {:.2} ms each on average, {:.2} ms at most",
                    frames as f64 / span.as_secs_f64(),
                    span.as_secs_f64(),
                    total.as_secs_f64() * 1000.0 / frames as f64,
                    longest.as_secs_f64() * 1000.0,
                );
                second.set((Some(start), 0, Duration::ZERO, Duration::ZERO));
            } else {
                second.set((Some(began), frames, total, longest));
            }
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(tree, layout, renderer, viewport, translation)
    }
}
