//! Remembers how far each page's lists are scrolled.
//!
//! iced keeps a scroll offset with the widget, matched from one frame to
//! the next by its kind and its place in the window alone. A tab replaced
//! by one laid out differently lost its offset, and one replaced by a tab
//! laid out alike handed its offset over. Wrapped in [`remember_scroll`],
//! each page has its own offsets: noted when it leaves the screen (or
//! gives its place to another page), and put back when it returns.
//!
//! The offsets last as long as Sango runs. A page never seen starts at
//! the top.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{overlay, renderer, Clipboard, Shell};
use iced::widget::scrollable::{self, SavedOffset};
use iced::{mouse, Element, Event, Length, Rectangle, Size, Vector};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash, Hasher};

/// How many pages are remembered; past it, the one noted longest ago goes.
const MAX_PAGES: usize = 512;

/// A page, and how many scrollables it had. A page whose layout changes
/// (a list that becomes two panes) has offsets for each.
type Page = (u64, usize);

thread_local! {
    static OFFSETS: RefCell<VecDeque<(Page, Vec<SavedOffset>)>> = const { RefCell::new(VecDeque::new()) };
}

/// `content` with the offsets of its scrollables remembered as those of
/// the page `key`. Two pages on screen at once need different keys. A
/// page inside another one remembers its own.
pub fn remember_scroll<'a, Message, Theme, Renderer>(
    key: impl Hash,
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: renderer::Renderer + 'a,
{
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    Element::new(RememberScroll {
        content: content.into(),
        key: hasher.finish(),
    })
}

struct RememberScroll<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    key: u64,
}

/// The page on screen. It holds the content's state itself, to read the
/// offsets out of it when it's dropped.
struct Shown {
    key: u64,
    content: Tree,
    /// The page has just come up, and its offsets are still to be put
    /// back. That waits for the end of the first layout: by then an old
    /// copy of the page elsewhere in the window has been dropped, and
    /// content built during layout (`responsive`) is there.
    fresh: bool,
}

impl Shown {
    fn note(&mut self) {
        // Never laid out: the offsets aren't this page's yet.
        if self.fresh {
            return;
        }
        let mut offsets = Vec::new();
        each_scrollable(&mut self.content, &mut |tree| offsets.extend(scrollable::saved_offset(tree)));
        if offsets.is_empty() {
            return;
        }
        let page = (self.key, offsets.len());
        // Nothing to note it for once the window's thread ends.
        let _ = OFFSETS.try_with(|all| {
            let mut all = all.borrow_mut();
            all.retain(|(of, _)| *of != page);
            if all.len() >= MAX_PAGES {
                all.pop_front();
            }
            all.push_back((page, offsets));
        });
    }

    fn put_back(&mut self) {
        let mut count = 0;
        each_scrollable(&mut self.content, &mut |_| count += 1);
        let offsets = OFFSETS.with(|all| {
            let all = all.borrow();
            all.iter()
                .find(|(of, _)| *of == (self.key, count))
                .map(|(_, offsets)| offsets.clone())
        });
        let mut offsets = offsets.unwrap_or_default().into_iter();
        each_scrollable(&mut self.content, &mut |tree| {
            scrollable::restore_offset(tree, offsets.next().unwrap_or_default());
        });
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.note();
    }
}

/// Every scrollable under `tree`, in order. A page inside keeps its state
/// out of reach, so its scrollables aren't among them.
fn each_scrollable(tree: &mut Tree, f: &mut impl FnMut(&mut Tree)) {
    if scrollable::saved_offset(tree).is_some() {
        f(tree);
    }
    for child in &mut tree.children {
        each_scrollable(child, f);
    }
}

fn shown(tree: &Tree) -> &Tree {
    &tree.state.downcast_ref::<Shown>().content
}

fn shown_mut(tree: &mut Tree) -> &mut Tree {
    &mut tree.state.downcast_mut::<Shown>().content
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for RememberScroll<'_, Message, Theme, Renderer>
where
    Renderer: renderer::Renderer,
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Shown>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Shown {
            key: self.key,
            content: Tree::new(&self.content),
            fresh: true,
        })
    }

    fn diff(&self, tree: &mut Tree) {
        let shown = tree.state.downcast_mut::<Shown>();
        if shown.key != self.key {
            shown.note();
            shown.key = self.key;
            shown.fresh = true;
        }
        shown.content.diff(&self.content);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let shown = tree.state.downcast_mut::<Shown>();
        let node = self.content.as_widget_mut().layout(&mut shown.content, renderer, limits);
        if shown.fresh {
            shown.put_back();
            shown.fresh = false;
        }
        node
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget()
            .draw(shown(tree), renderer, theme, style, layout, cursor, viewport);
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        self.content
            .as_widget_mut()
            .operate(shown_mut(tree), layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        self.content
            .as_widget_mut()
            .update(shown_mut(tree), event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(shown(tree), layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(shown_mut(tree), layout, renderer, viewport, translation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::advanced::widget::operation::Scrollable;
    use iced::advanced::widget::Id;
    use iced::widget::scrollable::AbsoluteOffset;
    use iced::widget::{column, responsive, row, scrollable, Space};

    type View = Element<'static, (), iced::Theme, iced_tiny_skia::Renderer>;

    /// Scrolls each pane by its `by`, and notes how far down it was.
    struct Scroll {
        by: Vec<f32>,
        was: Vec<f32>,
    }

    impl Operation for Scroll {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }

        fn scrollable(
            &mut self,
            _id: Option<&Id>,
            bounds: Rectangle,
            content_bounds: Rectangle,
            translation: Vector,
            state: &mut dyn Scrollable,
        ) {
            let by = self.by.get(self.was.len()).copied().unwrap_or(0.0);
            self.was.push(translation.y);
            state.scroll_by(AbsoluteOffset { x: 0.0, y: by }, bounds, content_bounds);
        }
    }

    fn list(height: u32) -> View {
        scrollable(Space::new().width(50).height(height)).height(100).into()
    }

    fn panes() -> View {
        row![list(1000), list(1000)].into()
    }

    /// One frame of the window showing `view`, its panes scrolled by
    /// `by`: how far down they were before.
    fn frame(window: &mut Tree, mut view: View, by: &[f32]) -> Vec<f32> {
        window.diff(&view);
        let renderer = iced_tiny_skia::Renderer::new(iced::Font::DEFAULT, iced::Pixels(16.0));
        let limits = layout::Limits::new(Size::ZERO, Size::new(200.0, 200.0));
        let node = view.as_widget_mut().layout(window, &renderer, &limits);
        let mut scroll = Scroll { by: by.to_vec(), was: Vec::new() };
        view.as_widget_mut()
            .operate(window, Layout::new(&node), &renderer, &mut scroll);
        scroll.was
    }

    #[test]
    fn tabs_laid_out_alike_keep_apart() {
        let mut window = Tree::empty();
        frame(&mut window, remember_scroll("a", panes()), &[100.0, 200.0]);
        assert_eq!(frame(&mut window, remember_scroll("b", panes()), &[30.0, 40.0]), [0.0, 0.0]);
        assert_eq!(frame(&mut window, remember_scroll("a", panes()), &[]), [100.0, 200.0]);
        assert_eq!(frame(&mut window, remember_scroll("b", panes()), &[]), [30.0, 40.0]);
    }

    #[test]
    fn a_tab_comes_back_from_one_laid_out_differently() {
        let mut window = Tree::empty();
        frame(&mut window, remember_scroll("a", panes()), &[100.0, 200.0]);
        frame(&mut window, Space::new().into(), &[]);
        assert_eq!(frame(&mut window, remember_scroll("a", panes()), &[]), [100.0, 200.0]);
    }

    /// The tabs' entrance wraps the page for its first frames.
    #[test]
    fn a_page_moved_in_the_window_keeps_its_scroll() {
        let mut window = Tree::empty();
        frame(&mut window, remember_scroll("a", list(1000)), &[300.0]);
        let wrapped = column![Space::new(), remember_scroll("a", list(1000))];
        assert_eq!(frame(&mut window, wrapped.into(), &[50.0]), [300.0]);
        assert_eq!(frame(&mut window, remember_scroll("a", list(1000)), &[]), [350.0]);
    }

    #[test]
    fn content_built_during_layout_is_remembered() {
        let page = || remember_scroll("a", responsive(|_| list(1000)));
        let mut window = Tree::empty();
        frame(&mut window, page(), &[300.0]);
        frame(&mut window, Space::new().into(), &[]);
        assert_eq!(frame(&mut window, page(), &[]), [300.0]);
    }

    #[test]
    fn a_page_inside_another_is_its_own() {
        let page = |inner| -> View { remember_scroll("outer", row![list(1000), remember_scroll(inner, list(1000))]) };
        let mut window = Tree::empty();
        frame(&mut window, page("x"), &[100.0, 200.0]);
        assert_eq!(frame(&mut window, page("y"), &[]), [100.0, 0.0]);
        assert_eq!(frame(&mut window, page("x"), &[]), [100.0, 200.0]);
    }

    #[test]
    fn one_page_in_two_layouts_has_offsets_for_each() {
        let mut window = Tree::empty();
        frame(&mut window, remember_scroll("a", list(1000)), &[300.0]);
        frame(&mut window, Space::new().into(), &[]);
        assert_eq!(frame(&mut window, remember_scroll("a", panes()), &[10.0, 20.0]), [0.0, 0.0]);
        frame(&mut window, Space::new().into(), &[]);
        assert_eq!(frame(&mut window, remember_scroll("a", list(1000)), &[]), [300.0]);
    }

    #[test]
    fn a_list_that_got_shorter_shows_its_end() {
        let mut window = Tree::empty();
        frame(&mut window, remember_scroll("a", list(1000)), &[800.0]);
        frame(&mut window, Space::new().into(), &[]);
        assert_eq!(frame(&mut window, remember_scroll("a", list(250)), &[]), [150.0]);
    }
}
