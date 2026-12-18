//! Shared controls and layouts used by the per-game save editors.

use super::{Action, EditState};
use crate::i18n::t;
use crate::style::{self, TEXT_BODY, TEXT_CAPTION};
use crate::widgets::{muted_color, muted_text_style};
use iced::widget::{button, container, scrollable, text, Space};
use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{layout, overlay, renderer, Clipboard, Layout, Shell, Widget};
use iced::mouse;
use iced::{Alignment, Element, Fill, Length, Point, Rectangle, Size, Vector};
use sweeten::widget::{column, pick_list, row, text_input};
use unic_langid::LanguageIdentifier;

/// A sort mode paired with its localized label, for the editors' sort
/// pick_lists — the picker renders options via `Display`, which can't
/// reach the language, so the label is resolved up front. Equality is
/// by mode so the picker can match the current selection.
#[derive(Clone)]
struct SortChoice<S> {
    sort: S,
    label: String,
}

impl<S: PartialEq> PartialEq for SortChoice<S> {
    fn eq(&self, other: &Self) -> bool {
        self.sort == other.sort
    }
}

impl<S> std::fmt::Display for SortChoice<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// A picker for a game's own editor: one of `labels`, `selected` the
/// index the save holds now (none shown if it is past the list).
pub fn edit_choice<'a>(
    labels: Vec<String>,
    selected: usize,
    width: Length,
    on_pick: impl Fn(usize) -> Action + 'a,
) -> Element<'a, Action> {
    let options: Vec<SortChoice<usize>> =
        labels.into_iter().enumerate().map(|(sort, label)| SortChoice { sort, label }).collect();
    let current = options.get(selected).cloned();
    pick_list(options, current, move |c: SortChoice<usize>| on_pick(c.sort))
        .padding(style::CONTROL_PADDING)
        .text_size(TEXT_BODY)
        .width(width)
        .style(crate::widgets::chunky_pick_list)
        .into()
}

/// The filter box + sort picker strip shared by the editor library panes.
/// A one-line field for a game's own editor: `value` is what the save
/// holds now, and each keystroke goes straight to `on_input`, so there is
/// no draft state to keep.
pub fn edit_field<'a>(
    value: &str,
    width: Length,
    on_input: impl Fn(String) -> Action + 'a,
) -> Element<'a, Action> {
    text_input("", value)
        .on_input(on_input)
        .padding(style::CONTROL_PADDING)
        .size(TEXT_BODY)
        .width(width)
        .style(crate::widgets::chunky_text_input)
        .into()
}

/// A number field for a game's own editor, digits only, `key` naming
/// it among the editor's fields. Emptying it leaves it empty rather than
/// writing 0 at once, so a new number can be typed; it takes 0 only if it
/// loses focus still empty.
pub fn edit_number_field<'a>(
    key: u32,
    value: u32,
    max: u32,
    edit: &EditState,
    width: Length,
    on_value: impl Fn(u32) -> Action + Clone + 'a,
) -> Element<'a, Action> {
    let emptied = edit.emptied_field == Some(key);
    let shown = if emptied { String::new() } else { value.to_string() };
    let set = on_value.clone();
    let input = text_input("0", &shown)
        .on_input(move |t| {
            let digits: String = t.chars().filter(|c| c.is_ascii_digit()).take(10).collect();
            if digits.is_empty() {
                Action::EmptyField(Some(key))
            } else {
                set(digits.parse::<u64>().unwrap_or(u64::MAX).min(max as u64) as u32)
            }
        })
        .padding(style::CONTROL_PADDING)
        .size(TEXT_BODY)
        .width(width)
        .style(crate::widgets::chunky_text_input);
    if emptied {
        input.on_blur(on_value(0)).into()
    } else {
        input.into()
    }
}

/// `search_placeholder` is the filter box's pre-resolved placeholder
/// text (`t!` only takes literal keys, so the lookup stays at the call
/// site); `sort_label` is the sort enum's `label` method.
pub fn library_header<'a, S: Copy + PartialEq + 'static>(
    lang: &LanguageIdentifier,
    search_placeholder: String,
    filter_value: &str,
    on_filter: fn(String) -> Action,
    sorts: &[S],
    current: S,
    sort_label: fn(S, &LanguageIdentifier) -> String,
    on_sort: fn(S) -> Action,
) -> Element<'a, Action> {
    sorted_library_header(
        lang,
        search_placeholder,
        filter_value,
        on_filter,
        sorts,
        current,
        sort_label,
        on_sort,
        None,
    )
}

/// [`library_header`] with, given `direction` (whether the list runs
/// descending, and the action for flipping it), an ascending /
/// descending toggle after the sort picker.
pub fn sorted_library_header<'a, S: Copy + PartialEq + 'static>(
    lang: &LanguageIdentifier,
    search_placeholder: String,
    filter_value: &str,
    on_filter: fn(String) -> Action,
    sorts: &[S],
    current: S,
    sort_label: fn(S, &LanguageIdentifier) -> String,
    on_sort: fn(S) -> Action,
    direction: Option<(bool, fn(bool) -> Action)>,
) -> Element<'a, Action> {
    let filter_input = text_input(&search_placeholder, filter_value)
        .on_input(on_filter)
        .padding(style::CONTROL_PADDING)
        .size(TEXT_BODY)
        .width(Fill)
        .style(crate::widgets::chunky_text_input);
    // The search box takes the spare width; under SEARCH_MIN_WIDTH of
    // it, the sort controls wrap under it.
    const SEARCH_MIN_WIDTH: f32 = 120.0;
    let mut strip = super::wrap_bar().spacing(10.0).push_stretch(filter_input, SEARCH_MIN_WIDTH);
    for part in sort_control_parts(lang, sorts, current, sort_label, on_sort, direction) {
        strip = strip.push_end(part);
    }
    container(strip).width(Fill).padding(style::HEADER_PADDING).into()
}

/// The "Sort" caption and picker, then the ascending / descending toggle
/// when given a `direction`.
pub fn sort_controls<'a, S: Copy + PartialEq + 'static>(
    lang: &LanguageIdentifier,
    sorts: &[S],
    current: S,
    sort_label: fn(S, &LanguageIdentifier) -> String,
    on_sort: fn(S) -> Action,
    direction: Option<(bool, fn(bool) -> Action)>,
) -> Element<'a, Action> {
    let sort_options: Vec<SortChoice<S>> = sorts
        .iter()
        .map(|&sort| SortChoice {
            sort,
            label: sort_label(sort, lang),
        })
        .collect();
    let sort_selected = sort_options.iter().find(|c| c.sort == current).cloned();
    let sort_pick = pick_list(sort_options, sort_selected, move |c: SortChoice<S>| on_sort(c.sort))
        .padding(style::CONTROL_PADDING)
        .text_size(TEXT_BODY)
        .style(crate::widgets::chunky_pick_list);
    let mut strip = row![
        text(t!(lang, "save-edit-sort"))
            .size(TEXT_CAPTION)
            .style(muted_text_style),
        sort_pick,
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    if let Some((descending, on_direction)) = direction {
        strip = strip.push(sort_direction_button(lang, descending, on_direction));
    }
    strip.into()
}

/// [`sort_controls`] as the parts a [`wrap_bar`](super::wrap_bar) takes
/// one by one, so the direction toggle can go to the next line by itself
/// instead of being squeezed: the "Sort" label with its picker, then the
/// toggle.
pub fn sort_control_parts<'a, S: Copy + PartialEq + 'static>(
    lang: &LanguageIdentifier,
    sorts: &[S],
    current: S,
    sort_label: fn(S, &LanguageIdentifier) -> String,
    on_sort: fn(S) -> Action,
    direction: Option<(bool, fn(bool) -> Action)>,
) -> Vec<Element<'a, Action>> {
    let mut parts = vec![sort_controls(lang, sorts, current, sort_label, on_sort, None)];
    if let Some((descending, on_direction)) = direction {
        parts.push(sort_direction_button(lang, descending, on_direction));
    }
    parts
}

/// The ascending / descending toggle: its arrow shows the way the list
/// runs now, its tooltip says so, and a press flips it.
fn sort_direction_button<'a>(
    lang: &LanguageIdentifier,
    descending: bool,
    on_direction: fn(bool) -> Action,
) -> Element<'a, Action> {
    let (icon, tip) = if descending {
        (
            lucide_icons::Icon::ListSortDescending,
            t!(lang, "save-edit-sort-descending"),
        )
    } else {
        (
            lucide_icons::Icon::ListSortAscending,
            t!(lang, "save-edit-sort-ascending"),
        )
    };
    let toggle = button(icon.widget().size(TEXT_BODY))
        .padding(style::CONTROL_PADDING)
        .style(crate::widgets::neutral)
        .on_press(on_direction(!descending));
    iced::widget::tooltip(
        toggle,
        container(text(tip).size(TEXT_CAPTION)).padding(6).style(tooltip_style),
        iced::widget::tooltip::Position::Bottom,
    )
    .into()
}

/// One editor pane: a header strip pinned above a scrollable body, on
/// the standard pane plate. Every pane in the four editors is this
/// shape.
pub fn editor_pane<'a>(
    header: impl Into<Element<'a, Action>>,
    body: impl Into<Element<'a, Action>>,
) -> Element<'a, Action> {
    container(column![
        header.into(),
        super::drag_scroll::drag_scrolling(
            scrollable(crate::widgets::scroll_snap(body))
                .style(crate::widgets::chunky_scrollable)
                .height(Fill)
                .width(Fill)
        )
    ])
    .width(Fill)
    .height(Fill)
    // The list stops a corner's radius short of the pane's bottom, so its
    // square rows don't cover the rounded corners (owner, 2026-12-16).
    .padding(iced::Padding {
        bottom: crate::widgets::PANE_RADIUS,
        ..iced::Padding::ZERO
    })
    .style(crate::widgets::pane)
    .into()
}

/// The editors' two-pane layout: working set on the left, library /
/// palette on the right.
pub fn editor_panes<'a>(left: Element<'a, Action>, right: Element<'a, Action>) -> Element<'a, Action> {
    row![left, right]
        .spacing(style::PANE_GAP)
        .width(Fill)
        .height(Fill)
        .into()
}

/// The red "Clear" button atop every save-editor pane — identical across the
/// panes apart from the action it fires.
pub fn clear_all_button<'a>(lang: &LanguageIdentifier, action: Action) -> Element<'a, Action> {
    crate::widgets::labeled_icon_button(
        lucide_icons::Icon::Trash2,
        t!(lang, "save-edit-clear"),
        action,
        style::CONTROL_PADDING,
        crate::widgets::danger_button,
    )
}

/// Standard editor-pane header chrome: a body-size title, any inline stat
/// captions (`extras`), a flexible spacer, then the clear-all button. The
/// folder pane adds a second stats line and builds its own column.
pub fn editor_header<'a>(
    lang: &LanguageIdentifier,
    title: String,
    extras: Vec<Element<'a, Action>>,
    clear_action: Action,
) -> Element<'a, Action> {
    let title: Element<'a, Action> = text(title).size(TEXT_BODY).into();
    let header = super::wrap_bar()
        .push(baseline_row(std::iter::once(title).chain(extras.into_iter().map(caption_on_baseline))))
        .push_end(clear_all_button(lang, clear_action));
    container(header).width(Fill).padding(style::HEADER_PADDING).into()
}

/// Texts of different sizes on one line, on one baseline: their tops
/// lined up, every smaller text lowered by [`on_baseline`]. A line that
/// also holds buttons, ticks or pictures keeps those centred and puts
/// just its texts in one of these.
///
/// Why it takes more than an alignment: the font (Noto Sans) is taller
/// than iced's line box (ascender + descender 1.36 em, line 1.3 em) and
/// is centred in it, so centred or bottom-aligned texts of different
/// sizes land up to a pixel apart. On top of that, the renderer
/// (cryoglyph) puts a text's baseline at its top cut down to a whole
/// screen pixel plus its in-line baseline rounded to one, each on its
/// own, so even two equal baselines can come out a pixel apart. Tops
/// that differ by a whole number of screen pixels are cut down alike,
/// so [`on_baseline`] lowers a smaller text by exactly the whole screen
/// pixels between the two rounded in-line baselines.
pub fn baseline_row<'a, M: 'a>(parts: impl IntoIterator<Item = Element<'a, M>>) -> iced::widget::Row<'a, M> {
    iced::widget::Row::with_children(parts).spacing(8).align_y(Alignment::Start)
}

/// Where a text's baseline sits below the top of its line box, per pixel
/// of font size: cosmic-text centres the font's ascender + descender in
/// the 1.3 em line box, so 0.65 em plus half of ascender minus descender.
/// Noto Sans: ascender 2189 and descender 600 of 2048 units (hhea; OS/2
/// the same).
pub const BASELINE_DEPTH: f32 = 0.65 + (2189.0 / 2048.0 - 600.0 / 2048.0) / 2.0;

/// How far to lower `small_size` text so that it sits on the baseline of
/// `big_size` text whose top is level with it: whole screen pixels (see
/// [`baseline_row`]), in logical pixels.
pub fn baseline_drop(small_size: f32, big_size: f32) -> f32 {
    let scale = crate::widgets::pixel_scale();
    let screen = |size: f32| (size * BASELINE_DEPTH * scale).round();
    // A hair over, so float error can't cut the lowered top down a pixel.
    ((screen(big_size) - screen(small_size)).max(0.0) + 0.001) / scale
}

/// `small` (text of `small_size`), lowered onto the baseline of
/// `big_size` text beside it in a [`baseline_row`] (or any line whose tops
/// are lined up).
pub fn on_baseline<'a, M: 'a>(small: impl Into<Element<'a, M>>, small_size: f32, big_size: f32) -> Element<'a, M> {
    container(small)
        .padding(iced::Padding {
            top: baseline_drop(small_size, big_size),
            ..iced::Padding::ZERO
        })
        .into()
}

/// [`on_baseline`] for the usual pair: caption-size text beside body text.
pub fn caption_on_baseline<'a, M: 'a>(small: impl Into<Element<'a, M>>) -> Element<'a, M> {
    on_baseline(small, TEXT_CAPTION, TEXT_BODY)
}

/// Caption text that turns danger-red when an editor budget is blown
/// (folder class limits, patch-card MB, folder over-fill) and reads
/// muted otherwise.
pub fn limit_caption<'a>(label: String, over: bool) -> iced::widget::Text<'a> {
    text(label)
        .size(TEXT_CAPTION)
        .style(move |theme: &iced::Theme| iced::widget::text::Style {
            color: Some(if over {
                theme.palette().danger
            } else {
                muted_color(theme)
            }),
        })
}

/// The "✕" button that removes a chip / patch-card from its slot, backing the
/// row out to the library. Identical across the folder and patch-card editors
/// apart from the action it fires. See [`remove_button_right`].
pub fn remove_button<'a>(action: Action) -> Element<'a, Action> {
    remove_button_right(action, None)
}

/// [`remove_button`] whose right-click sends `on_right`: the reverse of
/// what right-clicking the row does (a row that fills slots with its
/// entry, right-clicked on its ✕, takes them all out again).
///
/// The button takes the presses just above and below it too, across its
/// width ([`REMOVE_GUARD`]): rows that add a copy of themselves when
/// clicked would otherwise add one when a quick remove misses the ✕ by a
/// few pixels. A left press there removes, a right press there sends
/// `on_right`, and neither reaches the row.
pub fn remove_button_right<'a>(action: Action, on_right: Option<Action>) -> Element<'a, Action> {
    let button = button(lucide_icons::Icon::X.widget().size(TEXT_BODY))
        .padding([3, 8])
        .style(crate::widgets::neutral)
        .on_press(action.clone());
    Element::new(RemoveGuard {
        content: button.into(),
        on_press: action,
        on_right,
    })
}

/// How far above and below the ✕ a press still counts as one, in logical
/// pixels: the row's padding and the room the ✕ leaves in a row, so a
/// press never reaches the next row's ✕.
pub const REMOVE_GUARD: f32 = 6.0;

struct RemoveGuard<'a> {
    content: Element<'a, Action>,
    on_press: Action,
    on_right: Option<Action>,
}

/// The button's bounds grown by [`REMOVE_GUARD`] above and below.
fn guard_band(layout: Layout<'_>) -> Rectangle {
    let b = layout.bounds();
    Rectangle {
        y: b.y - REMOVE_GUARD,
        height: b.height + 2.0 * REMOVE_GUARD,
        ..b
    }
}

/// The cursor as the button sees it: inside the band, moved onto the
/// button, so the two hover as one control.
fn guard_cursor(layout: Layout<'_>, cursor: mouse::Cursor) -> mouse::Cursor {
    match cursor.position() {
        Some(p) if guard_band(layout).contains(p) => {
            let b = layout.bounds();
            mouse::Cursor::Available(Point::new(p.x, p.y.clamp(b.y, b.y + b.height - 0.01)))
        }
        _ => cursor,
    }
}

impl Widget<Action, iced::Theme, iced::Renderer> for RemoveGuard<'_> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &iced::Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Action>,
        viewport: &Rectangle,
    ) {
        let in_band = cursor.position().is_some_and(|p| guard_band(layout).contains(p));
        let on_button = cursor.is_over(layout.bounds());
        match event {
            // A right press anywhere on the ✕ or its band is the ✕'s.
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) if in_band => {
                if let Some(action) = &self.on_right {
                    shell.publish(action.clone());
                }
                shell.capture_event();
                return;
            }
            // A left press in the band but off the button removes, as the
            // button would.
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if in_band && !on_button => {
                shell.publish(self.on_press.clone());
                shell.capture_event();
                return;
            }
            _ => {}
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content
            .as_widget()
            .mouse_interaction(&tree.children[0], layout, guard_cursor(layout, cursor), viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            guard_cursor(layout, cursor),
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Action, iced::Theme, iced::Renderer>> {
        self.content
            .as_widget_mut()
            .overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

/// Wrap an editor row's content with the class-accent stripe + zebra
/// background, matching the read-only chip list.
pub fn edit_row_wrap<'a>(
    inner: Element<'a, Action>,
    accent: Option<iced::Color>,
    row_idx: usize,
    leading: Option<Element<'a, Action>>,
) -> Element<'a, Action> {
    edit_row_wrap_maybe_danger_text(inner, accent, row_idx, leading, false)
}

/// [`edit_row_wrap`] with optional danger-red text. The zebra background and
/// chip-class stripe remain unchanged.
pub fn edit_row_wrap_maybe_danger_text<'a>(
    inner: Element<'a, Action>,
    accent: Option<iced::Color>,
    row_idx: usize,
    leading: Option<Element<'a, Action>>,
    danger: bool,
) -> Element<'a, Action> {
    let stripe: Element<'a, Action> = container(Space::new())
        .width(Length::Fixed(6.0))
        .height(Length::Fill)
        .style(move |_theme: &iced::Theme| container::Style {
            background: accent.map(iced::Background::Color),
            ..Default::default()
        })
        .into();
    // `leading` (e.g. the library's add arrow) sits in the gutter to the
    // left of the accent stripe.
    let mut r = row![].height(Length::Shrink).align_y(Alignment::Center);
    if let Some(lead) = leading {
        r = r.push(container(lead).padding([0, 6]));
    }
    r = r.push(stripe).push(container(inner).width(Fill));
    container(r)
        .width(Fill)
        .style(move |theme: &iced::Theme| {
            let mut style = crate::widgets::zebra_row(row_idx)(theme);
            if danger {
                style.text_color = Some(theme.palette().danger);
            }
            style
        })
        .into()
}

/// A muted grip glyph marking a row as drag-to-reorder. The whole row is the
/// drag surface (sweeten's `Column` owns the gesture); this is just the visual
/// affordance, in a fixed-width cell so rows line up. Wrapped in a `mouse_area`
/// only to show the grab-hand cursor on hover — it sets no handlers, so it
/// doesn't capture the press (the drag gesture still reaches the column).
pub fn drag_handle<'a>() -> Element<'a, Action> {
    use lucide_icons::Icon;
    let grip = container(Icon::GripVertical.widget().size(TEXT_BODY).style(muted_text_style))
        .width(Length::Fixed(16.0))
        .align_x(iced::alignment::Horizontal::Center);
    iced::widget::mouse_area(grip)
        .interaction(iced::mouse::Interaction::Grab)
        .into()
}

/// Drag styling shared by the reorderable folder / patch-card columns. The
/// default sweeten style tints the rows that shift aside with the theme's
/// *primary* color (green in this app); we don't want any overlay, so it's
/// turned off. The floating ghost is softened to a plain panel.
pub fn reorder_drag_style(theme: &iced::Theme) -> sweeten::widget::column::Style {
    let ep = theme.extended_palette();
    let ghost = {
        let mut c = ep.background.weak.color;
        c.a = 0.92;
        c
    };
    sweeten::widget::column::Style {
        // Keep the dragged row at its size: enlarging a row warps its art.
        scale: 1.0,
        // No tint on the rows that move to open a gap.
        moved_item_overlay: iced::Color::TRANSPARENT,
        ghost_border: iced::Border {
            width: 1.0,
            color: ep.background.strong.color,
            radius: 4.0.into(),
        },
        ghost_background: iced::Background::Color(ghost),
    }
}

/// A drag-to-reorder list of editor rows, styled like the folder's:
/// `on_drag` gets every gesture, and only a drop moves anything.
pub fn reorder_list<'a>(
    rows: Vec<Element<'a, Action>>,
    on_drag: impl Fn(sweeten::widget::drag::DragEvent) -> Action + 'a,
) -> Element<'a, Action> {
    // `width(Fill)`: sweeten's `from_vec` defaults to `Shrink`, which
    // would collapse rows made of `Fill` cells to nothing.
    let rows = rows.into_iter().map(super::drag_scroll::dragged_row).collect();
    crate::widgets::hover_gaps(
        sweeten::widget::Column::from_vec(rows)
            .width(Fill)
            .spacing(crate::widgets::row_gap())
            .style(reorder_drag_style)
            .on_drag(on_drag),
    )
}

/// Small toggle button used for the REG / TAG columns in the folder editor
/// and the patch-card ON column: tinted in `on_color` when active, neutral
/// (greyed) when not. A `None` message renders it disabled (greyed,
/// unclickable) — for the folder REG/TAG toggles when the chip's MB won't
/// fit Regular/Tag memory.
pub fn edit_toggle_maybe<'a>(
    label: &'static str,
    on: bool,
    on_color: iced::Color,
    msg: Option<Action>,
) -> Element<'a, Action> {
    let mut b = button(text(label).size(TEXT_CAPTION)).padding([4, 8]);
    if let Some(msg) = msg {
        b = b.on_press(msg);
    }
    if on {
        b.style(move |theme: &iced::Theme, status| crate::widgets::tinted_button(theme, status, on_color))
            .into()
    } else {
        b.style(crate::widgets::neutral).into()
    }
}

/// Wraps the inner row content with a 4 px colored stripe on the
/// left for mega/giga/dark chip class accents. The outer container
/// carries the standard zebra-row style so every chip row matches
/// the patch-card / ABD / settings-bindings tables visually; the
/// accent strip sits as a sibling element on the left and paints
/// over the zebra wash where present. Rows without an accent
/// reserve the same 6 px gutter so columns line up across rows.
pub fn card_wrap<M: 'static>(
    inner: Element<'static, M>,
    accent: Option<iced::Color>,
    row_idx: usize,
) -> Element<'static, M> {
    card_wrap_maybe_danger_text(inner, accent, row_idx, false)
}

/// [`card_wrap`] with optional danger-red text. The read-only Folder viewer
/// uses this for the same legality feedback as its editable counterpart.
pub fn card_wrap_maybe_danger_text<M: 'static>(
    inner: Element<'static, M>,
    accent: Option<iced::Color>,
    row_idx: usize,
    danger: bool,
) -> Element<'static, M> {
    // Square corners on every row, like `edit_row_wrap` and the library
    // rows: rows sit flush against the pane edges and `zebra_row` is flat
    // by design, so rounding the first/last row only where a list happens
    // to start or end a pane reads as an accidental indent.
    let strip: Element<'static, M> = container(iced::widget::Space::new())
        .width(Length::Fixed(6.0))
        .height(Length::Fill)
        .style(move |_theme: &iced::Theme| container::Style {
            background: accent.map(iced::Background::Color),
            ..Default::default()
        })
        .into();
    let body: Element<'static, M> = container(inner).width(Fill).into();
    container(row![strip, body].height(Length::Shrink))
        .width(Fill)
        .style(move |theme: &iced::Theme| {
            let mut style = crate::widgets::zebra_row(row_idx)(theme);
            if danger {
                style.text_color = Some(theme.palette().danger);
            }
            style
        })
        .into()
}

pub fn badge<M: 'static>(label: &'static str, color: iced::Color) -> Element<'static, M> {
    container(text(label).size(10).color(iced::Color::WHITE))
        .padding([1, 4])
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(color)),
            border: iced::Border {
                radius: 3.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

pub fn colored_badge<M: 'static>(label: String, bg: iced::Color, text_color: iced::Color) -> Element<'static, M> {
    // Chunkier than a chrome chip but smaller than a CTA button.
    colored_badge_sized(label, bg, text_color, TEXT_BODY, [3.0, 8.0], Fill)
}

/// Variant that lets callers (NCP parts list) pick a larger text size
/// when the badge is being used as primary content rather than chrome,
/// and a width. Badges stacked in a column pass `Fill` so they all span
/// it and their edges line up instead of going ragged with the label —
/// which only works if that column has a width of its own to fill, since
/// iced sizes a fluid child against its non-fluid siblings and a column
/// of nothing but fluid badges would collapse to zero.
pub fn colored_badge_sized<M: 'static>(
    label: String,
    bg: iced::Color,
    text_color: iced::Color,
    size: f32,
    padding: [f32; 2],
    width: Length,
) -> Element<'static, M> {
    colored_badge_sized_with_danger(label, bg, text_color, size, padding, width, false)
}

/// A colored content badge with an optional theme-aware danger border, which
/// marks it illegal without discarding its own color.
pub fn colored_badge_sized_with_danger<M: 'static>(
    label: String,
    bg: iced::Color,
    text_color: iced::Color,
    size: f32,
    padding: [f32; 2],
    width: Length,
    danger: bool,
) -> Element<'static, M> {
    container(text(label).size(size).color(text_color))
        .padding(padding)
        .width(width)
        .style(move |theme: &iced::Theme| container::Style {
            background: Some(iced::Background::Color(bg)),
            border: iced::Border {
                color: if danger {
                    theme.palette().danger
                } else {
                    iced::Color::TRANSPARENT
                },
                width: if danger { 2.0 } else { 0.0 },
                radius: 6.0.into(),
            },
            ..Default::default()
        })
        .into()
}

pub fn tooltip_style(_theme: &iced::Theme) -> container::Style {
    container::Style {
        background: Some(iced::Background::Color(iced::Color::from_rgba8(0, 0, 0, 0.85))),
        text_color: Some(iced::Color::WHITE),
        border: iced::Border {
            radius: 4.0.into(),
            width: 1.0,
            color: iced::Color::from_rgba8(255, 255, 255, 0.2),
        },
        ..Default::default()
    }
}

/// One stat as a tight inline pair: a muted caption label with its
/// value flush beside it in plain body text (no stretched gap). Neither
/// half wraps, so a row of these stays one line.
///
/// This is how every stat beside a name is drawn — the navi strip's HP
/// and MegaBuster levels, a cartridge's own facts — so a game's editor
/// that shows one of its own reaches for this rather than restyling the
/// pair.
pub fn stat<M: 'static>(label: String, value: String) -> Element<'static, M> {
    baseline_row([
        caption_on_baseline(
            text(label)
                .size(TEXT_CAPTION)
                .style(muted_text_style)
                .wrapping(text::Wrapping::None),
        ),
        text(value).size(TEXT_BODY).wrapping(text::Wrapping::None).into(),
    ])
    .spacing(5)
    .into()
}

pub fn placeholder<M: 'static>(msg: String) -> Element<'static, M> {
    // Centered icon-over-message card rather than a bare line of
    // text in the pane corner — the empty state is a whole-pane
    // situation, so let it own the pane like one.
    container(
        column![
            lucide_icons::Icon::FileQuestion
                .widget()
                .size(36.0)
                .style(muted_text_style),
            text(msg).size(crate::style::TEXT_HEADING).style(muted_text_style),
        ]
        .spacing(8)
        .align_x(Alignment::Center),
    )
    .width(Fill)
    .align_x(Alignment::Center)
    .padding(32)
    .style(crate::widgets::pane)
    .into()
}
