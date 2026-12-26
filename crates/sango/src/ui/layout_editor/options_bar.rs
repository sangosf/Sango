//! The editor's options along the top of the window, its own UI state,
//! and what it asks of the app.

use crate::config::{DsDisplay, DsLayoutContext, DsLayoutKey, OpponentView};
use crate::platform::video::ds_layout::{LayoutType, Sizing};
use crate::ui::screen_layout::key_params;

use super::choices::{aspect_options, key_label, layout_options_for, rotation_options, shown_layout, swap_labels};
use super::drag::has_line;

/// The configuration's settings back to a new setup's (`default`, from
/// [`crate::config::Config::default_display`]): its layout, sizing, gap,
/// swaps, aspects, its Custom places and the picture-in-picture's. The
/// screen filter and the other configurations' places stay.
pub fn reset(display: DsDisplay, key: DsLayoutKey, default: DsDisplay) -> DsDisplay {
    let mut out = DsDisplay {
        filter: display.filter,
        placements: display.placements,
        pip: None,
        ..default
    };
    out.set_placements(key, None);
    out
}

/// The screens editor's own UI state.
#[derive(Clone, Copy, Debug)]
pub struct EditorUi {
    /// The kind of session whose layout is shown (outside a session; a
    /// running session shows its own).
    pub context: DsLayoutContext,
    /// Live spectating's configuration with both bottom screens hidden.
    pub hidden: bool,
    /// The options folded away, leaving the screens in full view.
    pub collapsed: bool,
}

/// What the screens editor asks of the app.
#[derive(Clone, Debug)]
pub enum Message {
    /// New screen settings (dragged, picked or ticked).
    Display(DsDisplay),
    /// The shown configuration's screen settings back to a new setup's
    /// (see [`reset`]).
    Reset,
    /// Show another kind of session's layout.
    Context(DsLayoutContext),
    /// Live spectating's configuration with both bottom screens hidden,
    /// or the usual one.
    Hidden(bool),
    /// How a replay or live match shows the other console (the opponent
    /// view setting of [`EditorUi::context`]).
    Consoles(OpponentView),
    /// Fractional scaling on or off.
    Fractional(bool),
    /// The video filter (`config.video_filter`).
    VideoFilter(String),
    /// Fold the options away, or back.
    Collapse(bool),
    Done,
}

/// The editor's options along the top of the window: what to do, which
/// kind of session (outside one) and how its consoles show, the settings
/// that resizing the screens leaves alone, Reset and Done.
pub fn options_bar<'a>(
    lang: &unic_langid::LanguageIdentifier,
    display: DsDisplay,
    fractional_scaling: bool,
    video_filter: &str,
    // The Screen sizing picker's choices (see [`sizing_choices`]).
    sizings: Vec<(Sizing, String, DsDisplay)>,
    key: DsLayoutKey,
    // Outside a session: the kinds of session to pick from, and how the
    // picked one shows its consoles.
    pick: Option<OpponentView>,
    collapsed: bool,
    // The settings with Hybrid mode flipped ([`with_hybrid`]); `None`
    // where it does nothing ([`hybrid_applies`]).
    hybrid: Option<DsDisplay>,
    // Live spectating named "???? ??????????" ([`key_label`]).
    hide_spectating: bool,
) -> iced::Element<'a, Message> {
    use crate::i18n::t;
    use crate::ui::style::{TEXT_BODY, TEXT_CAPTION};
    use crate::ui::widgets::{self, Choice};
    use iced::widget::{button, checkbox, column, container, row, text, Row};
    use iced::Alignment;

    let chip = |label: String, lit: bool, message: Message| {
        button(text(label).size(TEXT_BODY))
            .padding([5, 12])
            .style(widgets::pill_tab_style(lit))
            .on_press(message)
    };
    let plain = |key: &str, message: Message| {
        button(text(t(lang, key)).size(TEXT_BODY))
            .padding([5, 12])
            .style(widgets::neutral)
            .on_press(message)
    };
    let done = button(text(t(lang, "layout-editor-done")).size(TEXT_BODY))
        .padding([5, 14])
        .style(widgets::primary_button)
        .on_press(Message::Done);
    if collapsed {
        let unfold = plain("layout-editor-show-options", Message::Collapse(false));
        return container(row![unfold, done].spacing(8).align_y(Alignment::Center))
            .padding([6, 10])
            .style(widgets::hud_bar)
            .into();
    }

    // Top line: whose layout, then Reset, Fold and Done on the right.
    let gap = |w: u32| iced::widget::Space::new().width(w);
    let mut top = Row::new().spacing(6).align_y(Alignment::Center);
    top = top.push(text(t(lang, "layout-editor-title")).size(TEXT_BODY)).push(gap(8));
    if let Some(view) = pick {
        for c in [DsLayoutContext::Matches, DsLayoutContext::Replays, DsLayoutContext::Spectating] {
            top = top.push(chip(key_label(lang, DsLayoutKey::one(c), hide_spectating), c == key.context, Message::Context(c)));
        }
        if key.context == DsLayoutContext::Spectating {
            top = top.push(gap(12));
            top = top.push(chip(t(lang, "layout-editor-hidden"), key.hidden, Message::Hidden(!key.hidden)));
        }
        if key.context != DsLayoutContext::Matches {
            top = top.push(gap(12));
            top = top.push(text(t(lang, "layout-editor-other-console")).size(TEXT_CAPTION));
            for v in OpponentView::ORDER {
                let label = crate::session::view::opponent_view_label(lang, v);
                top = top.push(chip(label, v == view, Message::Consoles(v)));
            }
        }
    } else {
        top = top.push(text(key_label(lang, key, hide_spectating)).size(TEXT_CAPTION).style(widgets::muted_text_style));
    }
    let right = row![
        plain("layout-editor-reset", Message::Reset),
        plain("layout-editor-hide-options", Message::Collapse(true)),
        done
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    // The settings resizing leaves alone: each a caption over its
    // control, a picker of the settings' values, or a tick.
    fn captioned<'a>(caption: String, control: impl Into<iced::Element<'a, Message>>) -> iced::Element<'a, Message> {
        column![text(caption).size(TEXT_CAPTION).style(widgets::muted_text_style), control.into()]
            .spacing(2)
            .into()
    }
    fn pick_one<'a, T: Copy + PartialEq + std::fmt::Debug + 'static>(
        caption: String,
        display: DsDisplay,
        current: T,
        options: Vec<(T, String)>,
        set: fn(&mut DsDisplay, T),
    ) -> iced::Element<'a, Message> {
        let options: Vec<Choice<T>> = options.into_iter().map(|(v, l)| Choice::new(v, l)).collect();
        let selected = options.iter().find(|c| c.value == current).cloned();
        captioned(
            caption,
            widgets::picker(options, selected, move |c: Choice<T>| {
                let mut d = display;
                set(&mut d, c.value);
                Message::Display(d)
            }),
        )
    }
    fn tick<'a>(label: String, checked: bool, on: impl Fn(bool) -> Message + 'a) -> iced::Element<'a, Message> {
        row![
            checkbox(checked)
                .on_toggle(on)
                .size(crate::ui::style::TEXT_HEADING)
                .style(widgets::chunky_checkbox),
            text(label).size(TEXT_BODY),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .into()
    }
    // A tick that flips one of the screen settings.
    let flip = |label: String, checked: bool, set: fn(&mut DsDisplay, bool)| {
        tick(label, checked, move |b: bool| {
            let mut d = display;
            set(&mut d, b);
            Message::Display(d)
        })
    };
    let filters: Vec<Choice<String>> = crate::platform::video::effects::EFFECTS
        .iter()
        .map(|effect| Choice::new(effect.id.into(), effect.name))
        .collect();
    let filter = filters.iter().find(|c| c.value == video_filter).cloned();
    // One console's top screen alone: no second screen to swap with,
    // put a gap beside or shape.
    let one_alone = key.hidden && !key.both;
    let (swap_label, swap_emphasis_label) = swap_labels(lang, key);
    let sizing = {
        let options: Vec<Choice<usize>> =
            sizings.iter().enumerate().map(|(i, (_, label, _))| Choice::new(i, label.clone())).collect();
        let selected = sizings
            .iter()
            .position(|(s, _, _)| *s == display.sizing)
            .or((sizings.len() == 1).then_some(0))
            .and_then(|i| options.get(i).cloned());
        let results: Vec<DsDisplay> = sizings.into_iter().map(|(_, _, d)| d).collect();
        captioned(
            t(lang, "settings-ds-sizing"),
            widgets::picker(options, selected, move |c: Choice<usize>| {
                Message::Display(results.get(c.value).copied().unwrap_or(display))
            }),
        )
    };
    let mut settings = Row::new()
        .spacing(14)
        .align_y(Alignment::End)
        .push(pick_one(
            t(lang, "settings-ds-layout"),
            display,
            shown_layout(key, display.layout),
            layout_options_for(lang, key),
            |d, v| d.layout = v,
        ))
        .push(sizing)
        .push(pick_one(
            t(lang, "settings-ds-rotation"),
            display,
            display.rotation,
            rotation_options(),
            |d, v| d.rotation = v,
        ));
    if !one_alone {
        settings = settings.push(captioned(
            t(lang, "settings-ds-gap"),
            widgets::screen_gap_field(display.gap, move |g| Message::Display(DsDisplay { gap: g, ..display })),
        ));
    }
    settings = settings.push(pick_one(
        t(lang, "settings-ds-aspect-top"),
        display,
        display.aspect_top,
        aspect_options(lang),
        |d, v| d.aspect_top = v,
    ));
    // Both bottom screens hidden: no bottom screen's shape (both top
    // screens laid out as one console's take the top screens' one).
    if !key.hidden {
        settings = settings.push(pick_one(
            t(lang, "settings-ds-aspect-bottom"),
            display,
            display.aspect_bottom,
            aspect_options(lang),
            |d, v| d.aspect_bottom = v,
        ));
    }
    if !one_alone {
        settings = settings.push(
            column![
                flip(swap_label, display.swap, |d, b| d.swap = b),
                flip(swap_emphasis_label, display.swap_emphasis, |d, b| d.swap_emphasis = b),
            ]
            .spacing(4),
        );
    }
    if let Some(flipped) = hybrid {
        settings = settings.push(tick(t(lang, "settings-ds-hybrid"), display.hybrid, move |_| Message::Display(flipped)));
    }
    let settings = settings
        .push(
            column![
                flip(t(lang, "settings-ds-filter"), display.filter, |d, b| d.filter = b),
                tick(t(lang, "settings-fractional-scaling"), fractional_scaling, Message::Fractional),
            ]
            .spacing(4),
        )
        .push(captioned(
            t(lang, "settings-video-filter"),
            widgets::picker(filters, filter, |c: Choice<String>| Message::VideoFilter(c.value)),
        ))
        .wrap()
        .vertical_spacing(8);

    let hint = if display.layout == LayoutType::Custom {
        t(lang, "layout-editor-hint-custom")
    } else if !has_line(&key_params(display, key, pick.unwrap_or(OpponentView::StackVertically), fractional_scaling)) {
        t(lang, "layout-editor-hint-hybrid")
    } else {
        t(lang, "layout-editor-hint-line")
    };
    container(
        column![
            row![container(top.wrap().vertical_spacing(6)).width(iced::Fill), right]
                .spacing(12)
                .align_y(Alignment::Center),
            settings,
            text(hint).size(TEXT_CAPTION).style(widgets::muted_text_style),
        ]
        .spacing(10),
    )
    .width(iced::Fill)
    .padding([10, 14])
    .style(widgets::hud_bar)
    .into()
}
