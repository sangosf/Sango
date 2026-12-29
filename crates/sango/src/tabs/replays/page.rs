//! The Export page: a replay's render settings over the whole tab, in
//! place of the list and the detail. A header with Back, the video's
//! layout preview (left) with the round selection under it, the
//! settings in folding sections (right), and a bar along the bottom
//! that sums the video up and starts, follows and finishes the render.
//!
//! The settings are the export's own (see [`ExportSettings`]), kept
//! across replays and shared with the replay viewer's clip strip; the
//! rows themselves are built in [`super::export`].

use super::export::{
    audio_row, encoding_rows, form_label, input_players_row, perspective_row, player_label, rendering_rows,
    screen_rows, size_rows, skip_custom_rows, uneven_pixels_warning, warning_text_style, ExportJob,
};
use super::*;
use crate::platform::video::ds_layout;
// Explicit so the macros win over iced's prelude `column!`/`row!` (see mod.rs).
use sweeten::widget::{column, row};

/// The settings column's width.
const SETTINGS_W: f32 = 320.0;

/// The Export page for `r`, the selected replay.
pub(super) fn export_page<'a>(
    lang: &'a LanguageIdentifier,
    r: &replays::ScannedReplay,
    state: &'a ReplaysState,
    config: &'a config::Config,
    // Netplay holds renders back (see `export::netplay_blocks_export`).
    export_blocked: bool,
) -> Element<'a, Message> {
    let path = r.path.clone();
    let settings = &state.export_settings;
    let md = &r.metadata;
    let recorder = r.local_player_index as usize;
    let swap = state.swap_sides_for(&path);
    let nicknames: [Option<String>; 2] =
        [0u8, 1].map(|p| md.side(p).map(|s| s.nickname.clone()).filter(|n| !n.is_empty()));
    // The pickers' names: number, nickname and who recorded it, as the
    // viewer's input display menu names them.
    let player_labels = [0usize, 1].map(|p| player_label(lang, p, nicknames[p].as_deref(), p == recorder));

    // Header: Back, then whose match this is, by player number.
    let names = [0usize, 1].map(|p| {
        nicknames[p]
            .clone()
            .unwrap_or_else(|| t!(lang, "playback-input-display-player", number = (p + 1) as i64))
    });
    let [first_name, second_name] = names.clone();
    let header = container(
        row![
            widgets::labeled_icon_button(
                Icon::ArrowLeft,
                t!(lang, "replays-export-back"),
                Message::Export(ExportMessage::Back),
                STANDARD_PADDING,
                widgets::neutral,
            ),
            Icon::Clapperboard.widget().size(18.0),
            text(t!(
                lang,
                "replays-export-title",
                first = first_name,
                second = second_name
            ))
            .size(TEXT_TITLE),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding([8.0, style::PANE_PADDING])
    .style(widgets::pane);

    // The video as the render will lay it out.
    let video = super::canvas::canvas(&settings.layout, settings.fit_scale());
    // The shown player's screens are the first seat's: the recorder's,
    // or the other player's with the Perspective pick.
    let shown = if swap { 1 - recorder } else { recorder };
    let pads = settings.input_display.then(|| {
        // As the render sizes them (see `spawn_replay_render`): as big as
        // the player draws them in a window of the video's height, at the
        // UI scale.
        let scale = (video.height as f32 / 1080.0).max(0.5) * config.ui_scale;
        let chip = crate::replay_inputs::Overlay::chip_size(scale);
        preview::Pads {
            spots: super::canvas::input_spots(
                &settings.layout,
                video.width,
                video.height,
                chip,
                scale,
                settings.pad_places(),
            ),
            chip,
            players: settings.input_players,
        }
    });
    let labels = preview::Labels {
        players: [1i64, 2].map(|number| t!(lang, "replays-export-player-short", number = number)),
        screens: [
            t!(lang, "layout-editor-top-screen"),
            t!(lang, "layout-editor-bottom-screen"),
        ],
        inputs: t!(lang, "replays-export-summary-inputs"),
    };
    let mut boxes = preview::boxes(&video, [shown, 1 - shown], &labels, pads.as_ref());
    if settings.pov {
        // The POV indicator, as the render places it.
        let card = crate::replay_inputs::PovCard::new(lang, settings.layout.opponent, &names[shown], &names[1 - shown]);
        let (w, h) = card.size();
        let scale = (video.height as f32 / 1080.0).max(0.5) * config.ui_scale;
        let ((x, y), k) = super::canvas::pov_spot(video.width, video.height, (w, h), scale, settings.pov_place());
        boxes.push(preview::PreviewBox {
            rect: iced::Rectangle {
                x,
                y,
                width: w * k,
                height: h * k,
            },
            label: t!(lang, "replays-export-pov"),
            player: shown,
            kind: preview::BoxKind::Pov,
            drag: Some((super::export::POV_SLOT, k / scale)),
        });
    }
    let preview = preview::Preview {
        video: (video.width, video.height),
        boxes,
        colors: [0u8, 1].map(|p| {
            md.side(p)
                .and_then(|s| s.firmware_color)
                .and_then(|c| u8::try_from(c).ok())
        }),
        recorder,
    };

    // The round selection and how long it runs.
    let rounds = state.rounds_for(&path);
    let total = state
        .stats
        .get(&path)
        .map(|s| s.tick_count)
        .or(state.loaded_total_ticks);
    let chart = state.hp_charts.get(&path);
    let marks = chart.filter(|c| c.complete).map(|c| c.marks.as_slice()).unwrap_or(&[]);
    let length = selected_ticks(marks, rounds, total).or(total);
    let strip = range_strip(
        lang,
        rounds,
        chart.is_some_and(|c| c.has_setup),
        state.hp_pending.contains(&path),
        length,
    );
    // The screens editor over the preview, on the video's frame: drag a
    // screen (or the picture-in-picture) to move it, its corner to
    // resize it, as in the viewer's screens editor. Moving one makes the
    // layout Custom, its places set in this video.
    let layout = settings.layout;
    let area = (video.width as f32, video.height as f32);
    // Auto's emphasized top is the shape the video is made for.
    let scene = super::canvas::scene(&layout, area, ds_layout::Sizing::EmphasizeTop);
    let top_label = t!(lang, "layout-editor-top-screen");
    let bottom_label = t!(lang, "layout-editor-bottom-screen");
    let player_short = |p: usize| t!(lang, "replays-export-player-short", number = (p + 1) as i64);
    let editor_labels = [
        top_label.clone(),
        bottom_label.clone(),
        player_short(shown),
        player_short(1 - shown),
        t!(lang, "layout-editor-large-screen", screen = top_label),
        t!(lang, "layout-editor-large-screen", screen = bottom_label),
    ];
    let video_size = (video.width, video.height);
    // The outlines and handles in each player's DS colour (the preview's
    // own outline colour), not the theme's: console 1 is the shown one.
    let ds_colors: [Option<u8>; 2] =
        [0u8, 1].map(|p| md.side(p).and_then(|s| s.firmware_color).and_then(|c| u8::try_from(c).ok()));
    let accents = [shown, 1 - shown].map(|p| preview::player_colors(ds_colors[p], p == recorder).1);
    let preview_view = iced::widget::responsive(move |size| {
        let frame = preview::letterbox(video_size, size);
        let editor = crate::ui::layout_editor::Editor {
            scene,
            stand_in: false,
            labels: editor_labels.clone(),
            accents: Some(accents),
            on_change: Box::new(move |d| Message::Export(ExportMessage::SetLayout(edited(layout, &scene, d, area)))),
        };
        // The pads and the POV indicator, dragged over the screen
        // editor (presses elsewhere go on to it).
        let overlays = preview::OverlayDrag {
            video: video_size,
            items: preview
                .boxes
                .iter()
                .filter_map(|b| {
                    let (slot, factor) = b.drag?;
                    let color = preview::player_colors(ds_colors[b.player.min(1)], b.player == recorder).1;
                    Some((slot, factor, b.rect, color))
                })
                .collect(),
            screens: super::canvas::screen_bounds(&settings.layout, video_size.0, video_size.1)
                .into_iter()
                .flatten()
                .collect(),
            margin: 12.0 * (video_size.1 as f32 / 1080.0).max(0.5) * config.ui_scale,
            on_place: Box::new(|slot, place| Message::Export(ExportMessage::SetOverlayPlace(slot, place))),
            on_reset: Box::new(|slot| Message::Export(ExportMessage::ResetOverlayPlace(slot))),
        };
        iced::widget::stack![
            iced::widget::canvas(preview.clone()).width(Fill).height(Fill),
            container(
                iced::widget::canvas(editor)
                    .width(Length::Fixed(frame.width))
                    .height(Length::Fixed(frame.height))
            )
            .padding(iced::Padding {
                top: frame.y,
                left: frame.x,
                right: 0.0,
                bottom: 0.0,
            }),
            iced::widget::canvas(overlays).width(Fill).height(Fill),
        ]
        .into()
    });
    let preview_pane = container(
        column![
            form_label(t!(lang, "replays-export-preview")),
            preview_view,
            strip,
        ]
        .spacing(8),
    )
    .width(Fill)
    .height(Fill)
    .padding(style::PANE_PADDING)
    .style(widgets::pane);

    // The settings, in folding sections.
    let video_rows = || -> Element<'a, Message> {
        column![
            size_rows(
                lang,
                settings.layout,
                state.export_custom_size.as_ref(),
                settings.doubled_size(),
            ),
            // The clip strip uses this exact picker and state too, so
            // changing either surface updates the other.
            widgets::replay_export_scale_picker(
                lang,
                settings.scale_pick(),
                |scale| Message::Export(ExportMessage::SetScale(scale)),
                None,
            ),
            perspective_row(lang, &path, swap, &player_labels, recorder),
        ]
        .spacing(8)
        .into()
    };
    let screens = || screen_rows(lang, settings.layout, &state.export_viewer_gaps);
    let overlays = || -> Element<'a, Message> {
        column![
            input_players_row(
                lang,
                settings.input_display,
                settings.input_players,
                player_labels.clone(),
            ),
            iced::widget::checkbox(settings.pov)
                .label(t!(lang, "replays-export-pov"))
                .text_size(TEXT_CAPTION)
                .style(widgets::chunky_checkbox)
                .on_toggle(|b| Message::Export(ExportMessage::SetPov(b))),
        ]
        .spacing(8)
        .into()
    };
    let audio = || -> Element<'a, Message> {
        // The sound only has a choice with two consoles in the video.
        column![]
            .push(
                (settings.layout.opponent != crate::config::OpponentView::Off).then(|| audio_row(lang, settings.audio)),
            )
            .push(
                iced::widget::checkbox(settings.no_battle_music)
                    .label(t!(lang, "replays-export-no-battle-music"))
                    .text_size(TEXT_CAPTION)
                    .style(widgets::chunky_checkbox)
                    .on_toggle(|b| Message::Export(ExportMessage::SetNoBattleMusic(b))),
            )
            .spacing(8)
            .into()
    };
    let rendering = || -> Element<'a, Message> {
        column![
            rendering_rows(lang, settings.rendering, uneven_pixels_warning(lang, settings)),
            iced::widget::checkbox(settings.custom_screen_speedup)
                .label(t!(lang, "replays-export-custom-screen-speedup"))
                .text_size(TEXT_CAPTION)
                .style(widgets::chunky_checkbox)
                .on_toggle(|b| Message::Export(ExportMessage::SetCustomSpeedup(b))),
            skip_custom_rows(lang, settings.skip_custom, state.export_skip_fields.as_ref()),
        ]
        .spacing(8)
        .into()
    };
    let advanced_toggle = iced::widget::checkbox(settings.advanced)
        .label(t!(lang, "replays-export-advanced"))
        .text_size(TEXT_CAPTION)
        .style(widgets::chunky_checkbox)
        .on_toggle(|b| Message::Export(ExportMessage::SetAdvanced(b)));
    let advanced_toggle = row![
        advanced_toggle,
        iced::widget::space::horizontal(),
        widgets::labeled_icon_button(
            Icon::RotateCcw,
            t!(lang, "replays-export-reset"),
            Message::Export(ExportMessage::ResetSettings),
            [4.0, 10.0],
            widgets::neutral,
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    // Without Advanced mode: the few settings most changed, in one list,
    // the rest kept as they are.
    let simple = || -> Element<'a, Message> {
        column![
            size_rows(
                lang,
                settings.layout,
                state.export_custom_size.as_ref(),
                settings.doubled_size(),
            ),
            perspective_row(lang, &path, swap, &player_labels, recorder),
            super::export::simple_screen_rows(lang, settings.layout),
            input_players_row(
                lang,
                settings.input_display,
                settings.input_players,
                player_labels.clone(),
            ),
            iced::widget::checkbox(settings.no_battle_music)
                .label(t!(lang, "replays-export-no-battle-music"))
                .text_size(TEXT_CAPTION)
                .style(widgets::chunky_checkbox)
                .on_toggle(|b| Message::Export(ExportMessage::SetNoBattleMusic(b))),
            skip_custom_rows(lang, settings.skip_custom, state.export_skip_fields.as_ref()),
            text(t!(lang, "replays-export-advanced-hint")).size(TEXT_CAPTION).style(widgets::muted_text_style),
        ]
        .spacing(12)
        .into()
    };
    let sections = if !settings.advanced {
        column![advanced_toggle, simple()]
    } else {
        column![advanced_toggle]
        .push(section(
            state,
            ExportSection::Video,
            t!(lang, "replays-export-section-video"),
            video_rows,
        ))
        .push(section(
            state,
            ExportSection::Screens,
            t!(lang, "replays-export-section-screens"),
            screens,
        ))
        .push(section(
            state,
            ExportSection::Overlays,
            t!(lang, "replays-export-section-overlays"),
            overlays,
        ))
        .push(section(
            state,
            ExportSection::Audio,
            t!(lang, "replays-export-section-audio"),
            audio,
        ))
        // The encoder's choices only mean something for an MP4.
        .push((settings.scale != 0).then(|| {
            section(
                state,
                ExportSection::Quality,
                t!(lang, "replays-export-quality"),
                || encoding_rows(lang, settings.encoding, settings.laid_out_size()),
            )
        }))
        .push(section(
            state,
            ExportSection::Rendering,
            t!(lang, "replays-export-section-rendering"),
            rendering,
        ))
    }
        .spacing(10)
        .padding(iced::Padding {
            top: 10.0,
            right: 18.0,
            bottom: 10.0,
            left: 10.0,
        });
    let settings_pane = container(sango_ui::scroll_memory::remember_scroll(
        ("replays-export", &path),
        scrollable(sango_ui::widgets::scroll_snap(sections)).style(widgets::chunky_scrollable).height(Fill),
    ))
        .width(Length::Fixed(SETTINGS_W))
        .height(Fill)
        .style(widgets::pane)
        .round_clip();

    // The bottom bar: what the video comes out as, then Render, or the
    // render's progress or outcome in its place.
    let any_round = rounds.is_empty() || rounds.iter().any(|b| *b);
    let action: Element<'a, Message> = match state.job(&path) {
        Some(job) => job_status(
            lang,
            job,
            &path,
            job.result.is_some().then(|| {
                render_button(
                    lang,
                    Icon::RefreshCw,
                    t!(lang, "replays-export-render-again"),
                    &path,
                    any_round,
                    export_blocked,
                )
            }),
        ),
        None => render_button(
            lang,
            Icon::Upload,
            t!(lang, "replays-export-render"),
            &path,
            any_round,
            export_blocked,
        ),
    };
    let bar = container(
        row![
            text(bar_summary(
                lang,
                (video.width, video.height),
                length,
                settings.scale == 0
            ))
            .size(TEXT_BODY),
            container(action)
                .width(Fill)
                .align_x(iced::alignment::Horizontal::Right),
        ]
        .spacing(16)
        .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding([8.0, style::PANE_PADDING])
    .style(widgets::pane);

    let page = column![
        header,
        row![preview_pane, settings_pane].spacing(style::PANE_GAP).height(Fill),
        bar,
    ]
    .spacing(style::PANE_GAP)
    .padding(style::PANE_GAP)
    .height(Fill);
    // Esc goes back as the Back button does, once nothing on the page
    // (an open dropdown, a focused size field) has taken it.
    crate::platform::input_capture::InputCapture::new(page, |input| {
        use crate::platform::input_capture::Input;
        use iced::keyboard::{key::Code, key::Physical, Event as K};
        match input {
            Input::Keyboard(K::KeyPressed {
                physical_key: Physical::Code(Code::Escape),
                ..
            }) => Some(Message::Export(ExportMessage::Back)),
            _ => None,
        }
    })
    .into()
}

/// One folding settings section: its header (a chevron and `title`),
/// then, unless folded away, its rows.
fn section<'a>(
    state: &ReplaysState,
    which: ExportSection,
    title: String,
    body: impl FnOnce() -> Element<'a, Message>,
) -> Element<'a, Message> {
    let open = !state.export_closed.contains(&which);
    let header = button(
        row![
            (if open { Icon::ChevronDown } else { Icon::ChevronRight })
                .widget()
                .size(14.0),
            text(title).size(TEXT_BODY),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding([4, 6])
    .style(widgets::flat)
    .on_press(Message::Export(ExportMessage::ToggleSection(which)));
    let mut col = column![header].spacing(8);
    if open {
        col = col.push(container(body()).padding(iced::Padding {
            left: 6.0,
            ..Default::default()
        }));
    }
    col.into()
}

/// The Render button (and Render again): the Save As dialog, then the
/// render. Off when no round is picked, and during netplay, with a
/// tooltip saying why (the label can't).
fn render_button<'a>(
    lang: &'a LanguageIdentifier,
    icon: Icon,
    label: String,
    replay_path: &std::path::Path,
    any_round: bool,
    netplay_blocked: bool,
) -> Element<'a, Message> {
    let enabled = any_round && !netplay_blocked;
    let btn = widgets::labeled_icon_button_maybe(
        icon,
        label,
        enabled.then(|| Message::Export(ExportMessage::SaveAs(replay_path.to_path_buf()))),
        STANDARD_PADDING,
        if enabled {
            widgets::primary_button
        } else {
            widgets::neutral
        },
    );
    if netplay_blocked {
        iced::widget::tooltip(
            btn,
            widgets::tooltip_bubble(t!(lang, "replays-export-netplay")),
            iced::widget::tooltip::Position::Top,
        )
        .gap(4)
        .into()
    } else {
        btn
    }
}

/// A render's status on one line: running, its caption and file, bar,
/// percentage with speed and time left, and Cancel; finished, the outcome with Open
/// render, then `trailing` (the page's Render again, the detail's ✕).
pub(super) fn job_status<'a>(
    lang: &'a LanguageIdentifier,
    job: &'a ExportJob,
    replay_path: &std::path::Path,
    trailing: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    match &job.result {
        None => {
            // Off once clicked: the render still has to wind down its
            // current tick and delete its unfinished file, and a second
            // click shouldn't queue anything.
            let cancel = widgets::icon_button_styled(
                Icon::X,
                t!(lang, "replays-export-cancel"),
                (!job.canceller.is_cancelled())
                    .then(|| Message::Export(ExportMessage::Cancel(replay_path.to_path_buf()))),
                [4.0, 6.0],
                widgets::flat,
            );
            // The file it goes to, folder and all: the Save As dialog
            // may have put it anywhere.
            let name = job.output.display().to_string();
            row![
                text(job.caption(lang))
                    .size(TEXT_CAPTION)
                    .style(widgets::muted_text_style),
                output_path(name),
                // Long and thin: the bar takes the room left.
                iced::widget::progress_bar(0.0..=1.0, job.fraction())
                    .girth(Length::Fixed(4.0))
                    .style(widgets::slim_progress_bar),
                text(job.progress_text(lang))
                    .size(TEXT_CAPTION)
                    .style(widgets::muted_text_style),
                cancel,
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into()
        }
        Some(Ok(path)) => {
            let name = path.display().to_string();
            let line = row![
                text(t!(lang, "replays-export-success"))
                    .size(TEXT_CAPTION)
                    .style(widgets::success_text_style),
                output_path(name),
                horizontal_space(),
                widgets::labeled_icon_button(
                    Icon::Play,
                    t!(lang, "replays-export-open"),
                    Message::Export(ExportMessage::OpenFile(path.clone())),
                    [4.0, 10.0],
                    widgets::neutral,
                ),
            ]
            .push(trailing)
            .spacing(8)
            .align_y(Alignment::Center);
            let mut col = column![line].spacing(4);
            if job.software_fallback {
                col = col.push(
                    row![
                        Icon::TriangleAlert.widget().size(14.0).style(warning_text_style),
                        text(t!(lang, "replays-export-software-fallback"))
                            .size(TEXT_CAPTION)
                            .style(warning_text_style),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                );
            }
            col.into()
        }
        Some(Err(e)) => row![container(
            text(t!(lang, "replays-export-error", error = e.describe(lang)))
                .size(TEXT_CAPTION)
                .style(widgets::danger_text_style)
        )
        .width(Fill),]
        .push(trailing)
        .spacing(8)
        .align_y(Alignment::Center)
        .into(),
    }
}

/// A render's output file, folder and all, on as many lines as it takes
/// past [`PATH_MAX_W`], so a long path leaves the progress bar and the
/// buttons beside it their room.
fn output_path<'a>(path: String) -> Element<'a, Message> {
    container(text(path).size(TEXT_CAPTION)).max_width(PATH_MAX_W).into()
}

/// The widest a render's output path runs on one line.
const PATH_MAX_W: f32 = 360.0;

/// The export's layout after the screens editor over the preview gave
/// `display` for `scene` (laid out in a video of `area`): the editor
/// works on the scene's settings, which stand Auto in as Emphasize top,
/// take the export's Hybrid layout as melonDS's and put a
/// picture-in-picture where it shows; only what the drag changed is
/// kept, and a picture-in-picture moved here is sized in this video.
fn edited(
    layout: config::ReplayExportLayout,
    scene: &crate::ui::layout_editor::Scene,
    mut display: config::DsDisplay,
    area: (f32, f32),
) -> config::ReplayExportLayout {
    let old = layout.display;
    let mut out = layout;
    if display.pip != scene.display.pip {
        out.pip_made_in = Some(area);
    } else {
        display.pip = old.pip;
    }
    if old.sizing == ds_layout::Sizing::Auto && display.sizing == scene.display.sizing {
        display.sizing = old.sizing;
    }
    // The export's Hybrid layout made Custom keeps its large copies.
    if old.layout == ds_layout::LayoutType::Hybrid && display.layout == ds_layout::LayoutType::Custom {
        display.hybrid = true;
    } else if display.layout != ds_layout::LayoutType::Custom {
        display.hybrid = old.hybrid;
    }
    out.display = display;
    out
}

/// The strip under the preview: the rounds to render (the setup section
/// first when the recording opens on one), and how long they run. The
/// rounds wrap onto more lines when the preview's pane is narrow, so
/// they never run into the settings beside it.
fn range_strip<'a>(
    lang: &'a LanguageIdentifier,
    rounds: &[bool],
    has_setup: bool,
    // The match analysis is still finding the rounds.
    pending: bool,
    length: Option<u32>,
) -> Element<'a, Message> {
    let mut picks = row![].spacing(8).align_y(Alignment::Center);
    if pending {
        // Where the rounds fall is the match analysis's answer, and it
        // hasn't finished. Say so rather than leaving a gap the user
        // reads as "this replay has one round": rendering right now
        // renders the whole match as a single chapter.
        picks = picks.push(form_label(t!(lang, "replays-export-rounds-analyzing")));
    } else if rounds.len() > 1 {
        picks = picks.push(form_label(t!(lang, "replays-export-rounds")));
        for (i, picked) in rounds.iter().enumerate() {
            let section_label = if has_setup && i == 0 {
                t!(lang, "replays-export-setup")
            } else {
                format!("{}", i + 1 - has_setup as usize)
            };
            picks = picks.push(
                iced::widget::checkbox(*picked)
                    .label(section_label)
                    .text_size(TEXT_CAPTION)
                    .style(widgets::chunky_checkbox)
                    .on_toggle(move |v| Message::Export(ExportMessage::ToggleRound(i, v))),
            );
        }
    }
    let mut strip = row![container(picks.wrap().vertical_spacing(6)).width(Fill)]
        .spacing(8)
        .align_y(Alignment::Center);
    if let Some(ticks) = length {
        strip = strip
            .push(form_label(t!(lang, "replays-duration")))
            .push(text(crate::session::format_tick(ticks)).size(TEXT_CAPTION));
    }
    strip.into()
}

/// How long the picked sections of a recording `total` ticks long run,
/// cut at the analysis's `marks` (one mask slot per section). `None`
/// when that can't be told: no length known, or a mask that doesn't
/// match the marks. No mask, or a single section, is the whole replay.
pub(super) fn selected_ticks(marks: &[u32], rounds: &[bool], total: Option<u32>) -> Option<u32> {
    let total = total?;
    if rounds.len() <= 1 {
        return Some(total);
    }
    if rounds.len() != marks.len() + 1 {
        return None;
    }
    let bounds: Vec<u32> = std::iter::once(0)
        .chain(marks.iter().copied())
        .chain(std::iter::once(total))
        .collect();
    Some(
        rounds
            .iter()
            .zip(bounds.windows(2))
            .filter(|(picked, _)| **picked)
            .map(|(_, w)| w[1].saturating_sub(w[0]))
            .sum(),
    )
}

/// The bottom bar's summary: "→ 1920×1080 | 3:24 | MP4", the length
/// left out when it isn't known; a raw render says so by the Format
/// picker's own name for it.
pub(super) fn bar_summary(lang: &LanguageIdentifier, (w, h): (u32, u32), ticks: Option<u32>, raw: bool) -> String {
    let mut parts = vec![format!("{w}×{h}")];
    if let Some(ticks) = ticks {
        parts.push(crate::session::format_tick(ticks));
    }
    parts.push(if raw {
        t!(lang, "replays-export-scale-raw")
    } else {
        "MP4".to_string()
    });
    format!("→ {}", parts.join(" | "))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The picked rounds' lengths add up from the marks; no mask or one
    /// section is the whole replay; a mask that doesn't match the marks
    /// says nothing.
    #[test]
    fn the_selection_runs_as_long_as_its_rounds() {
        let marks = [600, 1500];
        assert_eq!(selected_ticks(&marks, &[true, true, true], Some(2000)), Some(2000));
        assert_eq!(selected_ticks(&marks, &[false, true, false], Some(2000)), Some(900));
        assert_eq!(selected_ticks(&marks, &[true, false, true], Some(2000)), Some(1100));
        assert_eq!(selected_ticks(&marks, &[false, false, false], Some(2000)), Some(0));
        assert_eq!(selected_ticks(&[], &[], Some(2000)), Some(2000));
        assert_eq!(selected_ticks(&[], &[true], Some(2000)), Some(2000));
        assert_eq!(selected_ticks(&marks, &[true, true], Some(2000)), None);
        assert_eq!(selected_ticks(&marks, &[true, true, true], None), None);
    }

    /// The bar says the size, the length when known, and the format.
    #[test]
    fn the_bar_sums_the_video_up() {
        let lang: LanguageIdentifier = "en-US".parse().unwrap();
        assert_eq!(
            bar_summary(&lang, (1920, 1080), Some(204 * 60), false),
            "→ 1920×1080 | 3:24 | MP4"
        );
        assert_eq!(bar_summary(&lang, (768, 1152), None, true), "→ 768×1152 | raw");
    }

    /// The Export page opens for a replay and Back leaves it; another
    /// replay's selection doesn't open on it; sections fold and unfold.
    #[test]
    fn the_page_opens_goes_back_and_folds() {
        let config = crate::config::Config::default();
        let mut state = ReplaysState::default();
        let a = std::path::PathBuf::from("a.sangoreplay");
        state.update_export(ExportMessage::OpenPage(a.clone()), &config);
        assert_eq!(state.export_page.as_ref(), Some(&a));
        state.update_export(ExportMessage::Back, &config);
        assert_eq!(state.export_page, None);
        state.update_export(ExportMessage::ToggleSection(ExportSection::Audio), &config);
        assert!(state.export_closed.contains(&ExportSection::Audio));
        state.update_export(ExportMessage::ToggleSection(ExportSection::Audio), &config);
        assert!(state.export_closed.is_empty());
    }
}
