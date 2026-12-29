//! Graphics pane: window, emulator display, DS screen layout.

use super::*;
// Explicit: macros reached only through the glob above are ambiguous.
use sweeten::widget::column;

use crate::platform::video::ds_layout::{Aspect, LayoutType, Rotation, Sizing};

/// One DS display setting's picker: `options` labeled, the current one
/// selected, and a pick sending the whole [`config::DsDisplay`] with it
/// changed.
fn ds_picker<'a, T: Copy + PartialEq + std::fmt::Debug + 'static>(
    display: config::DsDisplay,
    current: T,
    options: Vec<(T, String)>,
    set: fn(&mut config::DsDisplay, T),
) -> Element<'a, Message> {
    let options: Vec<Choice<T>> = options.into_iter().map(|(v, label)| Choice::new(v, label)).collect();
    let selected = options.iter().find(|c| c.value == current).cloned();
    widgets::picker(options, selected, move |c: Choice<T>| {
        let mut display = display;
        set(&mut display, c.value);
        Message::DsDisplayChanged(display)
    })
    .into()
}

fn aspect_options(lang: &LanguageIdentifier) -> Vec<(Aspect, String)> {
    crate::ui::layout_editor::aspect_options(lang)
}

/// melonDS's video settings: the 3D renderer and its OpenGL options.
fn ds_rendering_rows<'a>(lang: &'a LanguageIdentifier, config: &'a config::Config) -> Vec<Element<'a, Message>> {
    let r = config.ds_rendering;
    fn pick<'a, T: Copy + PartialEq + std::fmt::Debug + 'static>(
        r: config::DsRendering,
        current: T,
        options: Vec<Choice<T>>,
        set: fn(&mut config::DsRendering, T),
    ) -> Element<'a, Message> {
        let selected = options.iter().find(|c| c.value == current).cloned();
        widgets::picker(options, selected, move |c: Choice<T>| {
            let mut r = r;
            set(&mut r, c.value);
            Message::DsRenderingChanged(r)
        })
        .into()
    }
    let renderers = vec![
        Choice::new(
            config::DsRenderer3d::Software,
            t!(lang, "settings-ds-renderer-software"),
        ),
        Choice::new(config::DsRenderer3d::OpenGl, t!(lang, "settings-ds-renderer-opengl")),
        Choice::new(
            config::DsRenderer3d::OpenGlCompute,
            t!(lang, "settings-ds-renderer-opengl-compute"),
        ),
    ];
    let scales: Vec<Choice<u8>> = (1..=16u8)
        .map(|scale| {
            let width = 256 * u32::from(scale);
            let height = 192 * u32::from(scale);
            Choice::new(scale, t!(lang, "settings-ds-native-resolution", scale = scale, width = width, height = height))
        })
        .collect();
    let opengl = r.renderer != config::DsRenderer3d::Software;
    let mut rows = vec![option_row::<Message>(
        t!(lang, "settings-ds-renderer-graphics"),
        pick(r, r.renderer, renderers, |r, v| r.renderer = v),
    )];
    if opengl {
        rows.push(
            row![
                Icon::AlertTriangle
                    .widget()
                    .size(TEXT_BODY)
                    .style(widgets::danger_text_style),
                text(t!(lang, "settings-ds-renderer-latency-warning"))
                    .size(TEXT_BODY)
                    .width(Fill)
                    .style(widgets::danger_text_style),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
        );
        rows.push(option_row::<Message>(
            t!(lang, "settings-ds-internal-resolution"),
            pick(r, r.scale, scales, |r, v| r.scale = v),
        ));
    }
    if r.renderer == config::DsRenderer3d::OpenGl {
        rows.push(option_row(
            t!(lang, "settings-ds-better-polygons"),
            toggle(r.better_polygons, Message::ToggleDsBetterPolygons),
        ));
    }
    if r.renderer == config::DsRenderer3d::OpenGlCompute {
        rows.push(option_row(
            t!(lang, "settings-ds-hires-coordinates"),
            toggle(r.hires_coordinates, Message::ToggleDsHiresCoordinates),
        ));
    }
    rows
}

/// The DS screen settings, melonDS's set: layout, swap, rotation, gap,
/// sizing and each screen's aspect (its filtering is with the other
/// picture settings, [`picture_rows`]).
fn ds_rows<'a>(lang: &'a LanguageIdentifier, config: &'a config::Config, key: config::DsLayoutKey) -> Vec<Element<'a, Message>> {
    use crate::ui::layout_editor as editor;
    let d = config.display(key);
    let mut rows = vec![option_row::<Message>(
        t!(lang, "settings-ds-layout"),
        ds_picker(
            d,
            editor::shown_layout(key, d.layout),
            editor::layout_options_for(lang, key),
            |d, v| d.layout = v,
        ),
    )];
    // One console's top screen alone (both bottom screens hidden): no
    // swaps, sizing or gap between two screens, no bottom screen's
    // shape. Both consoles' top screens are laid out as one console's
    // two: the swaps and sizing are between the consoles.
    let one_alone = key.hidden && !key.both;
    if !one_alone {
        let (swap, swap_emphasis) = editor::swap_labels(lang, key);
        rows.push(option_row(swap, toggle(d.swap, Message::ToggleDsSwap)));
        rows.push(option_row(swap_emphasis, toggle(d.swap_emphasis, Message::ToggleDsSwapEmphasis)));
    }
    // Only the top screens shown: Hybrid mode does nothing there.
    if editor::hybrid_applies(key) {
        rows.push(option_row(t!(lang, "settings-ds-hybrid"), toggle(d.hybrid, Message::ToggleDsHybrid)));
    }
    if !one_alone {
        let sizings = if key.joint() {
            vec![
                (Sizing::Even, t!(lang, "settings-ds-sizing-even")),
                (Sizing::EmphasizeTop, t!(lang, "settings-ds-sizing-emphasize-console-1")),
                (Sizing::EmphasizeBottom, t!(lang, "settings-ds-sizing-emphasize-console-2")),
                (Sizing::Custom, t!(lang, "settings-ds-sizing-custom")),
            ]
        } else {
            vec![
                (Sizing::Even, t!(lang, "settings-ds-sizing-even")),
                (Sizing::EmphasizeTop, t!(lang, "settings-ds-sizing-emphasize-top")),
                (Sizing::EmphasizeBottom, t!(lang, "settings-ds-sizing-emphasize-bottom")),
                (Sizing::Auto, t!(lang, "settings-ds-sizing-auto")),
                (Sizing::TopOnly, t!(lang, "settings-ds-sizing-top-only")),
                (Sizing::BottomOnly, t!(lang, "settings-ds-sizing-bottom-only")),
                (Sizing::Custom, t!(lang, "settings-ds-sizing-custom")),
            ]
        };
        rows.push(option_row::<Message>(
            t!(lang, "settings-ds-sizing"),
            ds_picker(d, d.sizing, sizings, |d, v| d.sizing = v),
        ));
        // Custom's two size multipliers, right under it: always shown,
        // grayed out unless Custom is picked.
        rows.push(custom_size_row(lang, config, true, key));
        rows.push(custom_size_row(lang, config, false, key));
    }
    rows.push(option_row::<Message>(
        t!(lang, "settings-ds-rotation"),
        ds_picker(
            d,
            d.rotation,
            vec![
                (Rotation::Deg0, "0°".into()),
                (Rotation::Deg90, "90°".into()),
                (Rotation::Deg180, "180°".into()),
                (Rotation::Deg270, "270°".into()),
            ],
            |d, v| d.rotation = v,
        ),
    ));
    if !one_alone {
        rows.push(option_row::<Message>(
            t!(lang, "settings-ds-gap"),
            widgets::screen_gap_field(d.gap, move |g| {
                let mut d = d;
                d.gap = g;
                Message::DsDisplayChanged(d)
            }),
        ));
    }
    rows.push(option_row::<Message>(
        t!(lang, "settings-ds-aspect-top"),
        ds_picker(d, d.aspect_top, aspect_options(lang), |d, v| d.aspect_top = v),
    ));
    if !key.hidden {
        rows.push(option_row::<Message>(
            t!(lang, "settings-ds-aspect-bottom"),
            ds_picker(d, d.aspect_bottom, aspect_options(lang), |d, v| d.aspect_bottom = v),
        ));
    }
    rows
}

/// How the picture is magnified: the video filter, bilinear filtering and
/// fractional scaling. Under Manual mode's configuration picker, bilinear
/// filtering is the picked configuration's own (`key`); in Interactive
/// mode, with none picked, it is every configuration's (the screens editor
/// has each one's), on when it is on in all of them.
fn picture_rows<'a>(
    lang: &'a LanguageIdentifier,
    config: &'a config::Config,
    key: Option<config::DsLayoutKey>,
) -> Vec<Element<'a, Message>> {
    let bilinear = key.map_or_else(|| config.filtered_everywhere(), |key| config.display(key).filter);
    let video_filter = option_row::<Message>(t!(lang, "settings-video-filter"), {
        // `value` is the `config.video_filter` key (`""`, `"hq2x"`, …).
        let options = crate::ui::layout_editor::video_filter_options(lang);
        let selected = options.iter().find(|c| c.value == config.video_filter).cloned();
        widgets::picker(options, selected, |c: Choice<String>| {
            Message::VideoFilterChanged(c.value)
        })
    });
    vec![
        video_filter,
        widgets::option_row_noted(
            t!(lang, "settings-ds-filter"),
            t!(lang, "settings-ds-filter-note"),
            true,
            toggle(bilinear, Message::ToggleDsFilter),
        ),
        widgets::option_row_noted(
            t!(lang, "settings-fractional-scaling"),
            t!(lang, "settings-fractional-scaling-note"),
            true,
            toggle(config.fractional_scaling, Message::ToggleFractionalScaling),
        ),
    ]
}

/// The DS screens' rows: how they're set up (Manual or Interactive),
/// then Manual's rows of settings, or Interactive's screens editor button
/// (the editor has the rest along its top), with the picture's
/// ([`picture_rows`]).
fn screen_rows<'a>(lang: &'a LanguageIdentifier, config: &'a config::Config, state: &'a State) -> Vec<Element<'a, Message>> {
    let mode = config.ds_edit_mode;
    let pill = |label: String, m: config::DsEditMode| {
        button(text(label))
            .padding(STANDARD_PADDING)
            .style(widgets::pill_tab_style(mode == m))
            .on_press(Message::DsEditModeChanged(m))
    };
    let mut rows = vec![option_row::<Message>(
        t!(lang, "settings-ds-edit-mode"),
        iced::widget::row![
            pill(t!(lang, "settings-ds-edit-mode-manual"), config::DsEditMode::Manual),
            pill(t!(lang, "settings-ds-edit-mode-interactive"), config::DsEditMode::Interactive),
        ]
        .spacing(6),
    )];
    match mode {
        config::DsEditMode::Interactive => {
            rows.push(option_row::<Message>(
                t!(lang, "settings-ds-edit-layout"),
                button(text(t!(lang, "settings-ds-edit-layout-button")))
                    .on_press(Message::EditScreenLayout)
                    .padding(STANDARD_PADDING)
                    .style(widgets::primary_button),
            ));
            rows.extend(picture_rows(lang, config, None));
        }
        config::DsEditMode::Manual => {
            // Which configuration: each kind of session keeps its own
            // screen settings (the screens editor has its own picker).
            let options: Vec<Choice<usize>> = config::DsLayoutKey::ALL
                .iter()
                .enumerate()
                .map(|(i, k)| Choice::new(i, crate::ui::layout_editor::key_label(lang, *k, config.hide_spectate_name)))
                .collect();
            let selected = options.get(state.place_key.min(options.len() - 1)).cloned();
            rows.push(widgets::option_row_noted(
                t!(lang, "settings-ds-config"),
                t!(lang, "settings-ds-config-note"),
                true,
                widgets::picker(options, selected, |c: Choice<usize>| Message::DsPlaceKeyPicked(c.value)),
            ));
            rows.extend(picture_rows(lang, config, Some(state.ds_key())));
            rows.extend(ds_rows(lang, config, state.ds_key()));
            rows.extend(place_rows(lang, config, state));
        }
    }
    rows
}

/// Manual mode's screen places: which Custom layout, then each screen's
/// left and top edges (pixels in the game area as last drawn) and size.
/// Grayed out unless the Custom layout is picked; typing one switches to
/// it, every other screen staying where it is.
fn place_rows<'a>(lang: &'a LanguageIdentifier, config: &'a config::Config, state: &'a State) -> Vec<Element<'a, Message>> {
    use crate::platform::video::ds_layout::{self, Spot};
    use crate::ui::layout_editor::{self as editor, PlaceField};
    let key = state.ds_key();
    let index = key.index();
    let custom = config.display(key).layout == LayoutType::Custom;
    let scene = editor::scene_for(config, key);
    let places = editor::effective_places(&scene);
    let gray = |e: Element<'a, Message>| -> Element<'a, Message> {
        if custom {
            e
        } else {
            container(e)
                .style(|theme: &iced::Theme| container::Style {
                    text_color: Some(widgets::muted_color(theme)),
                    ..container::Style::default()
                })
                .into()
        }
    };
    let mut rows = vec![gray(widgets::option_row_noted(
        t!(lang, "settings-ds-place-for"),
        // Measured in the window until this layout has been drawn.
        if crate::platform::video::ds_layout::game_area(scene.key.index()).is_some() {
            t!(
                lang,
                "settings-ds-place-note",
                width = format!("{}", scene.area.0.round()),
                height = format!("{}", scene.area.1.round())
            )
        } else {
            t!(
                lang,
                "settings-ds-place-note-window",
                width = format!("{}", scene.area.0.round()),
                height = format!("{}", scene.area.1.round())
            )
        },
        true,
        Space::new(),
    ))];
    // Hybrid mode's large copy, where it shows.
    let hybrid = config.display(key).hybrid_for(key);
    for console in 0..key.consoles() {
        for spot in [Spot::Top, Spot::Bottom, Spot::Large] {
            // The bottom screens hidden: never drawn, nothing to place.
            if key.hidden && spot == Spot::Bottom {
                continue;
            }
            if spot == Spot::Large && !(hybrid && places.get(console).is_some_and(|p| p.hybrid.is_some())) {
                continue;
            }
            let (x, y, size) = editor::position(&scene, &places, console, spot);
            let field = |f: PlaceField, value: f32, width: f32| {
                let place = (index, console, spot, f);
                let shown = match f {
                    PlaceField::Size if value.fract() != 0.0 => format!("{value:.2}"),
                    _ => format!("{}", value.round()),
                };
                // What's typed while it is still being typed (empty, a
                // trailing point, a 0 before its point) or is this
                // number; else the place as it is.
                let typed = state.place_drafts.get(&place).filter(|d| {
                    let d = d.trim();
                    d.is_empty()
                        || d.ends_with('.')
                        || d.parse::<f32>().is_ok_and(|v| {
                            v == 0.0
                                || match f {
                                    PlaceField::Size => (v - value).abs() < 0.005,
                                    _ => (v - value).abs() < 0.5,
                                }
                        })
                });
                text_input("", typed.cloned().as_deref().unwrap_or(&shown))
                    .on_input(move |s| Message::DsPlaceTyped(place, s))
                    .padding(STANDARD_PADDING)
                    .width(Length::Fixed(width))
                    .style(widgets::chunky_text_input)
            };
            let caption = |s: String| text(s).size(TEXT_CAPTION).style(widgets::muted_text_style);
            let content = iced::widget::row![
                caption("X".into()),
                field(PlaceField::X, x, 72.0),
                caption("Y".into()),
                field(PlaceField::Y, y, 72.0),
                caption(t!(lang, "settings-ds-place-size")),
                field(PlaceField::Size, size, 64.0),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            let mut label = match spot.screen(scene.params.swap) {
                ds_layout::Screen::Top => t!(lang, "layout-editor-top-screen"),
                ds_layout::Screen::Bottom => t!(lang, "layout-editor-bottom-screen"),
            };
            if spot == Spot::Large {
                label = t!(lang, "layout-editor-large-screen", screen = label);
            }
            if key.both {
                let name = if console == 0 { t!(lang, "layout-editor-console-1") } else { t!(lang, "layout-editor-console-2") };
                label = format!("{name} - {label}");
            }
            rows.push(gray(option_row::<Message>(label, content)));
        }
    }
    rows
}

/// A Custom sizing multiplier's row (`top`: the top screen's): its box,
/// and on its left a red note when what is typed isn't a size, or when
/// the game view (as last drawn) has no room for it: "Not enough
/// space, currently reduced to n".
fn custom_size_row<'a>(
    lang: &'a LanguageIdentifier,
    config: &'a config::Config,
    top: bool,
    key: config::DsLayoutKey,
) -> Element<'a, Message> {
    let d = config.display(key);
    let custom = d.sizing == Sizing::Custom;
    let typed = if top { &config.ds_custom_top } else { &config.ds_custom_bottom };
    let mut field = text_input(if top { "5" } else { "2" }, typed)
        .padding(STANDARD_PADDING)
        .width(Length::Fixed(80.0))
        .style(widgets::chunky_text_input);
    if custom {
        field = field.on_input(move |s| Message::DsCustomSizeChanged(top, s));
    }
    let red = |label: String| -> Element<'a, Message> {
        text(label)
            .size(TEXT_CAPTION)
            .style(|theme: &iced::Theme| iced::widget::text::Style {
                color: Some(theme.palette().danger),
            })
            .into()
    };
    // An empty box keeps the last size, quietly.
    // Hybrid mode sizes melonDS's own layouts itself (a Custom layout
    // without places lays out as Natural).
    let hybrid = d.hybrid_for(key) && (d.layout != LayoutType::Custom || d.placements_of(key).is_none());
    let note: Option<Element<'a, Message>> = if !custom || typed.trim().is_empty() || hybrid {
        None
    } else if config::parse_ds_multiplier(typed, config.fractional_scaling).is_none() {
        Some(if config.fractional_scaling {
            red(t!(lang, "settings-ds-custom-invalid"))
        } else {
            // A hint, gray: whole numbers are all it takes.
            text(t!(lang, "settings-ds-custom-invalid-whole"))
                .size(TEXT_CAPTION)
                .style(widgets::muted_text_style)
                .into()
        })
    } else {
        // The game view as last drawn, laid out as the game would.
        crate::platform::video::ds_layout::last_game_pane().and_then(|pane| {
            // As the game lays them out: both top screens as one
            // console's two too (console 1's the top one), in the
            // stacking the game draws them in.
            let params = crate::ui::layout_editor::key_params(
                config::DsDisplay {
                    sizing: Sizing::Custom,
                    ..d
                },
                key,
                crate::ui::layout_editor::settings_view(config, key),
                config.fractional_scaling,
            );
            // The pane these sizes take there: consoles packed one
            // over the other size theirs by their screens.
            let (w, h) = pane.size(params);
            let laid = crate::ui::layout_editor::lay_out(key, w, h, params);
            let screen = if top {
                crate::platform::video::ds_layout::Screen::Top
            } else {
                crate::platform::video::ds_layout::Screen::Bottom
            };
            let got = laid.screen_scale(screen)?;
            let wanted = if top { d.custom_top } else { d.custom_bottom };
            let wanted = if config.fractional_scaling { wanted } else { wanted.floor().max(1.0) };
            (got < wanted - 0.005).then(|| {
                let size = if config.fractional_scaling {
                    format!("{:.2}", (got * 100.0).floor() / 100.0)
                } else {
                    format!("{}", got.floor())
                };
                red(t!(lang, "settings-ds-custom-reduced", size = size))
            })
        })
    };
    let label = match (key.joint(), top) {
        (true, true) => t!(lang, "settings-ds-custom-console-1"),
        (true, false) => t!(lang, "settings-ds-custom-console-2"),
        (false, true) => t!(lang, "settings-ds-custom-top"),
        (false, false) => t!(lang, "settings-ds-custom-bottom"),
    };
    // The note's slot is always there (empty without one), so the box
    // keeps its place in the widget tree and its focus while typing.
    let note = note.unwrap_or_else(|| Space::new().into());
    let content = iced::widget::row![note, field].spacing(10).align_y(Alignment::Center);
    let row = option_row::<Message>(label, content);
    if custom {
        row
    } else {
        container(row).style(|theme: &iced::Theme| container::Style {
            text_color: Some(widgets::muted_color(theme)),
            ..container::Style::default()
        })
        .into()
    }
}

/// A window resolution as a pick_list [`Choice`]. PartialEq is exact
/// f32 — fine since the values come straight from
/// [`window::STANDARD_RESOLUTIONS`] constants and matched by equality.
fn resolution_choice(width: f32, height: f32) -> Choice<(f32, f32)> {
    Choice::new((width, height), format!("{}×{}", width as u32, height as u32))
}

/// UI scale presets surfaced in the graphics-settings pick-list.
/// Multiplies on top of the OS DPI scale.
pub(crate) const UI_SCALE_PRESETS: &[f32] = &[0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

/// A UI scale multiplier as a pick_list [`Choice`]. Integer percent —
/// 25%-step decimals would just clutter the dropdown. `PartialEq` is
/// exact on f32, which is fine since values come from the
/// `UI_SCALE_PRESETS` constants and matched by equality.
pub(crate) fn ui_scale_choice(scale: f32) -> Choice<f32> {
    Choice::new(scale, format!("{}%", (scale * 100.0).round() as u32))
}

/// The seconds the mouse sits still before it hides, typed. Grayed out
/// while the mouse doesn't hide.
fn hide_mouse_seconds_row<'a>(
    lang: &'a LanguageIdentifier,
    config: &'a config::Config,
    state: &'a State,
) -> Element<'a, Message> {
    let on = config.hide_mouse;
    let seconds = config.hide_mouse_seconds.to_string();
    let shown = state.hide_mouse_draft.as_ref().unwrap_or(&seconds);
    let field = text_input(&seconds, shown)
        .on_input_maybe(on.then_some(Message::HideMouseTyped))
        .padding(STANDARD_PADDING)
        .width(Length::Fixed(80.0))
        .style(widgets::chunky_text_input);
    let row = option_row::<Message>(t!(lang, "settings-hide-mouse-after"), field);
    container(row)
        .style(move |theme: &iced::Theme| container::Style {
            text_color: (!on).then(|| widgets::muted_color(theme)),
            ..container::Style::default()
        })
        .into()
}

pub(super) fn settings_graphics<'a>(
    lang: &'a LanguageIdentifier,
    config: &'a config::Config,
    state: &'a State,
) -> Element<'a, Message> {
    let resolution_options: Vec<Choice<(f32, f32)>> = window::STANDARD_RESOLUTIONS
        .iter()
        .map(|&(w, h)| resolution_choice(w as f32, h as f32))
        .collect();
    // Match the current windowed size against the preset list so
    // the picker shows a selected value when it lines up exactly.
    // No match (custom drag-resized size) renders as blank.
    let selected_resolution = config
        .last_window_size
        .and_then(|size| resolution_options.iter().find(|o| o.value == size).cloned());
    // Disable the window-size picker while fullscreen is on:
    // picking a sub-monitor size while fullscreen is meaningless
    // (the live window stays at monitor resolution). Render the
    // shared disabled-dropdown placeholder so it reads as the
    // same control family as the live picker.
    let window_size_picker: Element<'a, Message> = if config.fullscreen {
        let label = selected_resolution.map(|r| r.label).unwrap_or_else(|| "—".into());
        widgets::disabled_pick_list(label).into()
    } else {
        widgets::picker(resolution_options, selected_resolution, |c: Choice<(f32, f32)>| {
            Message::ResolutionChanged(c.value)
        })
        .into()
    };
    let ui_scale_options: Vec<Choice<f32>> = UI_SCALE_PRESETS.iter().copied().map(ui_scale_choice).collect();
    let selected_ui_scale = ui_scale_options
        .iter()
        .find(|c| (c.value - config.ui_scale).abs() < f32::EPSILON)
        .cloned();
    column![
        settings_group(
            t!(lang, "settings-group-window"),
            vec![
                option_row::<Message>(t!(lang, "settings-window-size"), window_size_picker),
                option_row(
                    t!(lang, "settings-fullscreen"),
                    toggle(config.fullscreen, Message::ToggleFullscreen),
                ),
                option_row::<Message>(
                    t!(lang, "settings-ui-scale"),
                    widgets::picker(ui_scale_options, selected_ui_scale, |c: Choice<f32>| {
                        Message::UiScaleChanged(c.value)
                    }),
                ),
                option_row(
                    t!(lang, "settings-netgraph-moves-screen"),
                    toggle(config.netgraph_moves_screen, Message::ToggleNetgraphMovesScreen),
                ),
                option_row(
                    t!(lang, "settings-hide-netgraph"),
                    toggle(config.hide_netgraph, Message::ToggleHideNetgraph),
                ),
                option_row(
                    t!(lang, "settings-hide-mouse"),
                    toggle(config.hide_mouse, Message::ToggleHideMouse),
                ),
                hide_mouse_seconds_row(lang, config, state),
                option_row(t!(lang, "settings-show-fps"), toggle(config.show_fps, Message::ToggleShowFps)),
                option_row(t!(lang, "settings-vsync"), toggle(config.vsync, Message::ToggleVsync)),
                // Only with VSync on: greyed out without.
                widgets::option_row_noted(
                    t!(lang, "settings-fast-vsync"),
                    t!(lang, "settings-fast-vsync-note"),
                    config.vsync,
                    iced::widget::checkbox(config.fast_vsync)
                        .on_toggle_maybe(config.vsync.then_some(Message::ToggleFastVsync as fn(bool) -> Message))
                        .size(crate::ui::style::TEXT_HEADING)
                        .style(widgets::chunky_checkbox),
                ),
            ],
        ),
        settings_group(
            t!(lang, "settings-group-emulator"),
            screen_rows(lang, config, state),
        ),
        settings_group(t!(lang, "settings-group-ds-rendering"), ds_rendering_rows(lang, config)),
    ]
    .spacing(24)
    .padding(style::PANE_PADDING)
    .into()
}
