//! Rendering for the application shell.
//!
//! Keeping view composition separate from state construction and message
//! reduction makes the top-level app module an orchestrator instead of a
//! second home for every screen's presentation details.

use super::{App, EnterScope, LibraryScan, Message, Tab, ROOT_SLIDE};
use crate::i18n::t;
use crate::session;
use crate::tabs;
use crate::ui::theme::theme_for;
use crate::ui::{anim, widgets};
use iced::widget::container;
use iced::widget::space::horizontal as horizontal_space;
use iced::{Alignment, Element, Fill, Theme};
use sweeten::widget::{column, row};
use unic_langid::LanguageIdentifier;

impl App {
    pub fn view(&self, id: iced::window::Id) -> Element<'_, Message> {
        if id != self.main_window {
            // A game window, or one closing: black meanwhile.
            return self.game_window_content(id).unwrap_or_else(|| {
                iced::widget::container(iced::widget::Space::new())
                    .style(|_| iced::widget::container::Style {
                        background: Some(iced::Color::BLACK.into()),
                        ..Default::default()
                    })
                    .width(Fill)
                    .height(Fill)
                    .into()
            });
        }
        // Building the window's widgets; a slow build freezes it too.
        let watch = super::dispatch::SlowWatch::named("the window");
        let started = std::time::Instant::now();
        let element = crate::ui::widgets::frame_meter(self.view_inner());
        crate::ui::widgets::switch_trace::note("view", started.elapsed());
        watch.check("laying out");
        element
    }

    fn view_inner(&self) -> Element<'_, Message> {
        let lang = &self.config.language;

        // Live entrance glide, `Some(progress)` while mid-flight.
        // Sampled once here; the branches below wrap whatever they
        // return (whole window or just the tab body, per
        // `screen_enter_scope`).
        let now = iced::time::Instant::now();
        let enter = self.screen_enter.progress(now);

        if self.shows_welcome() {
            let roms_path = self.config.roms_path();
            let roms = self.rom_checklist();
            let saves = {
                let saves = self.scanners.saves.read();
                let count = |variant: u8| {
                    saves
                        .iter()
                        .filter(|(g, _)| matches!(g.family.id, "sf3" | "rnr3") && g.variant == variant)
                        .map(|(_, list)| list.len())
                        .sum()
                };
                tabs::welcome::SaveCounts {
                    black_ace: count(1),
                    red_joker: count(0),
                }
            };
            let saves_path = self.config.saves_path();
            let welcome = iced::widget::responsive(move |window| {
                tabs::welcome::view(
                    lang,
                    &self.welcome,
                    window,
                    roms.clone(),
                    !self.config.shows_first_launch(),
                    &roms_path,
                    saves,
                    &saves_path,
                    self.is_rescanning(),
                    !self.rom_actions.is_empty(),
                    self.config.ui_scale,
                    self.config.firmware_color,
                    self.config.show_debug_tab,
                )
                .map(Message::Welcome)
            });
            return anim::slide_in_opt(
                iced::widget::stack![widgets::cyber_backdrop(), welcome]
                    .width(Fill)
                    .height(Fill),
                enter,
                iced::Vector::new(0.0, ROOT_SLIDE),
            );
        }

        // The screens editor takes the whole window; a running session
        // keeps its input.
        // Esc closes it (in a session too: it never reaches the session's
        // hold-to-quit, whose countdown isn't shown here).
        if let Some(ui) = self.layout_editor {
            use crate::platform::input_capture::Input;
            let editor = self.screen_editor_view(ui);
            let session_keys = self.session.is_active().then(|| {
                session_input(
                    self.session
                        .active_as::<session::replay::ReplaySession>()
                        // A replay shown as a match takes no replay keys.
                        .filter(|_| self.session.match_look.is_none())
                        .map(|replay| replay.speed()),
                )
            });
            return crate::platform::input_capture::InputCapture::new(editor, move |input: Input<'_>| {
                use iced::keyboard::{key::Code, key::Physical, Event as K};
                if let Input::Keyboard(kb) = &input {
                    match kb {
                        K::KeyPressed {
                            physical_key: Physical::Code(Code::Escape),
                            ..
                        } => return Some(Message::LayoutEditor(crate::ui::layout_editor::Message::Done)),
                        K::KeyReleased {
                            physical_key: Physical::Code(Code::Escape),
                            ..
                        } => return None,
                        _ => {}
                    }
                }
                session_keys.as_ref().and_then(|keys| keys(input))
            })
            .into();
        }

        if self.session.is_active() {
            // Deliver keyboard + gamepad input through the
            // synchronous widget path so each event reaches
            // `program.update()` on the same winit iteration it
            // arrived in. Going through subscriptions would
            // round-trip through an `mpsc::try_send` and cost ~1
            // winit iteration of input lag per event.
            let session_view = session::view::view(self.session_ctx())
            .map(Message::Session);
            // In-session settings modal: floats centered over the
            // running session with a dimmed click-to-dismiss
            // backdrop. The emulator keeps running underneath.
            // Rendered while the open/close transition is in
            // flight too, so the panel eases in and out.
            let composed: Element<'_, Message> = if self.session.settings.visible(now) {
                let progress = self.session.settings.progress(now);
                // The session's own InputCapture wrapper + vblank pump
                // already track every key/button in `input_held`, so the
                // input pane's live binding highlight reads from that
                // instead of pumping its own.
                let body = tabs::settings::view(
                    lang,
                    &self.config,
                    &self.settings,
                    self.updater.status_blocking(),
                    Some(&self.session.input_held),
                )
                .map(Message::Settings);
                // Top header row carrying the X close button. The
                // close is the only affordance for dismissing the
                // modal — the backdrop is inert. Inline (not a
                // floating overlay) so the body lays out beneath.
                // Same chrome as the fullscreen top bar's app-close
                // X — both are window-dismissal affordances, so
                // they share the quiet-at-rest / red-on-hover look.
                let close_btn = widgets::icon_button_styled(
                    lucide_icons::Icon::X,
                    t!(lang, "playback-close"),
                    Some(Message::Session(session::Message::CloseSettings)),
                    [4.0, 8.0],
                    widgets::window_close,
                );
                let heading = iced::widget::text(t!(lang, "tab-settings")).size(crate::ui::style::TEXT_HEADING);
                let header = iced::widget::container(
                    row![heading, iced::widget::space::horizontal(), close_btn]
                        .padding(iced::Padding {
                            top: 8.0,
                            right: 8.0,
                            bottom: 0.0,
                            left: 14.0,
                        })
                        .align_y(iced::Alignment::Center),
                )
                .width(Fill);
                let modal_panel = iced::widget::container(column![header, body].spacing(0).width(Fill).height(Fill))
                    .width(iced::Length::Fixed(820.0))
                    .height(iced::Length::Fixed(560.0))
                    .style(widgets::panel);
                // Dim wash + click-swallow + centered placement come
                // from the shared scaffolding; the dismiss handler is
                // only armed while the modal is actually open so a
                // click mid-fade-out can't re-fire the close.
                let modal = widgets::modal_layer(
                    anim::pop(modal_panel, progress, 12.0),
                    0.45 * progress,
                    Message::NoOp,
                    self.session
                        .settings
                        .shown()
                        .then_some(Message::Session(session::Message::CloseSettings)),
                );
                iced::widget::stack![Element::from(session_view), modal].into()
            } else {
                session_view
            };
            // This player's spectator settings over a match: the Spectate
            // tab's, as the settings modal shows Settings.
            let composed: Element<'_, Message> = if self.session.spectator_settings.visible(now) {
                let progress = self.session.spectator_settings.progress(now);
                let settings = iced::widget::container(
                    tabs::spectate::State::settings_body(lang, &self.config).map(Message::Spectate),
                )
                .padding(crate::ui::style::PANE_PADDING)
                .width(Fill);
                let pane = iced::widget::container(
                    // The Spectate tab's Settings, so scrolled as they are.
                    sango_ui::scroll_memory::remember_scroll(
                        tabs::spectate::Section::Settings.scroll_key(),
                        iced::widget::scrollable(sango_ui::widgets::scroll_snap(settings))
                            .style(widgets::chunky_scrollable)
                            .width(Fill)
                            .height(Fill),
                    ),
                )
                .width(Fill)
                .height(Fill)
                .clip(true)
                .style(widgets::pane);
                let body = iced::widget::container(pane)
                    .padding(crate::ui::style::PANE_GAP)
                    .width(Fill)
                    .height(Fill);
                let close_btn = widgets::icon_button_styled(
                    lucide_icons::Icon::X,
                    t!(lang, "playback-close"),
                    Some(Message::Session(session::Message::CloseSpectatorSettings)),
                    [4.0, 8.0],
                    widgets::window_close,
                );
                let heading = iced::widget::text(t!(lang, "spectate-tab-settings")).size(crate::ui::style::TEXT_HEADING);
                let header = iced::widget::container(
                    row![heading, iced::widget::space::horizontal(), close_btn]
                        .padding(iced::Padding {
                            top: 8.0,
                            right: 8.0,
                            bottom: 0.0,
                            left: 14.0,
                        })
                        .align_y(iced::Alignment::Center),
                )
                .width(Fill);
                let modal_panel = iced::widget::container(column![header, body].spacing(0).width(Fill).height(Fill))
                    .width(iced::Length::Fixed(1000.0))
                    .height(iced::Length::Fixed(640.0))
                    .style(widgets::panel);
                let modal = widgets::modal_layer(
                    anim::pop(modal_panel, progress, 12.0),
                    0.45 * progress,
                    Message::NoOp,
                    self.session
                        .spectator_settings
                        .shown()
                        .then_some(Message::Session(session::Message::CloseSpectatorSettings)),
                );
                iced::widget::stack![composed, modal].into()
            } else {
                composed
            };
            // Session entry rises into place; the scope's dy also
            // covers the way back out (the menu descends — see the
            // screen-swap match in `update`).
            let composed = match (enter, self.screen_enter_scope) {
                (Some(p), EnterScope::Root { dy }) => anim::slide_in(composed, p, iced::Vector::new(0.0, dy)),
                _ => composed,
            };
            // Snapshot the replay's current rate into the input callback.
            // Shortcut messages rebuild the view after dispatch, so each
            // repeated Shift+, / Shift+. press steps from the freshly
            // selected preset.
            let replay_speed = self
                .session
                .active_as::<session::replay::ReplaySession>()
                // A replay shown as a match takes no replay keys.
                .filter(|_| self.session.match_look.is_none())
                .map(|replay| replay.speed());
            return crate::platform::input_capture::InputCapture::new(composed, session_input(replay_speed))
            .into();
        }

        // Post-match results: a full-screen moment between the session and
        // the tabs — same chrome-less cyberworld composition as the welcome
        // screen. The ScreenKey change animates the swap in both directions.
        if let Some(results) = self.session.results.as_ref() {
            let results_view =
                session::view::results_view(lang, results).map(|m| Message::Session(session::Message::Results(m)));
            let composed: Element<'_, Message> = iced::widget::stack![widgets::cyber_backdrop(), results_view]
                .width(Fill)
                .height(Fill)
                .into();
            let composed = match (enter, self.screen_enter_scope) {
                (Some(p), EnterScope::Root { dy }) => anim::slide_in(composed, p, iced::Vector::new(0.0, dy)),
                _ => composed,
            };
            // Esc dismisses — through the same synchronous capture wrapper
            // the session uses, so it works without any widget focused.
            return crate::platform::input_capture::InputCapture::new(composed, |input| {
                if let crate::platform::input_capture::Input::Keyboard(iced::keyboard::Event::KeyPressed {
                    physical_key,
                    ..
                }) = &input
                {
                    if matches!(
                        physical_key,
                        iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Escape)
                    ) {
                        return Some(Message::Session(session::Message::Results(
                            session::view::results::Message::Dismiss,
                        )));
                    }
                }
                None
            })
            .into();
        }

        let body: Element<'_, Message> = match self.tab {
            Tab::Play => {
                let main = self
                    .play
                    .view(
                        lang,
                        &self.scanners,
                        &self.loadout,
                        self.loaded.as_ref(),
                        self.preview_loads.is_pending(),
                        self.config.streamer_mode,
                        &self.config,
                        self.downloads.entries(),
                        self.library_scan == LibraryScan::Pending,
                        tabs::play::LobbyBandCtx {
                            phase: &self.netplay.phase,
                            lobby: &self.netplay.lobby,
                            ready: self.netplay.ready_view(),
                            handoff_pending: self.netplay.handoff_pending(),
                            swap: &self.lobby_swap,
                            exit_snapshot: self.lobby_exit_snapshot.as_ref(),
                        },
                    )
                    .map(Message::Play);
                let main: Element<'_, Message> = container(main).width(Fill).height(Fill).into();
                match self.package_note_layer(lang) {
                    Some(note) => iced::widget::stack![main, note].into(),
                    None => main,
                }
            }
            Tab::Replays => self
                .replays
                .view(
                    lang,
                    &self.scanners,
                    &self.config,
                    &self.netplay.phase,
                    self.downloads.entries(),
                    !self.replays_scanned,
                )
                .map(Message::Replays),
            Tab::Patches => self
                .patches
                .view(
                    lang,
                    &self.config,
                    self.downloads.entries(),
                    self.library_scan == LibraryScan::Pending,
                )
                .map(Message::Patches),
            Tab::Debug if self.debug_backdrop_only => {
                // The backdrop alone: an empty layer that a click or
                // Esc takes away again.
                let empty = iced::widget::mouse_area(container(horizontal_space()).width(Fill).height(Fill))
                    .on_press(Message::DebugBackdropOnly(false));
                crate::platform::input_capture::InputCapture::new(empty, |input| {
                    if let crate::platform::input_capture::Input::Keyboard(iced::keyboard::Event::KeyPressed {
                        physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Escape),
                        ..
                    }) = &input
                    {
                        return Some(Message::DebugBackdropOnly(false));
                    }
                    None
                })
                .into()
            }
            Tab::Debug => {
                let page = debug_view(
                    lang,
                    self.debug_gallery,
                    self.config.net_sim_tester,
                    self.config.replay_as_match,
                    &self.debug_playback,
                    self.config.hide_spectate_name,
                    self.config.game_window,
                    self.picked_mod().map(|(_, p)| p.manifest.title.clone()),
                    crate::updater::fake_update_on(),
                );
                // The popup previewed from here shows over this tab.
                match self.package_note_layer(lang) {
                    Some(note) => iced::widget::stack![page, note].into(),
                    None => page,
                }
            }
            Tab::Spectate => self.spectate.view(lang, &self.config).map(Message::Spectate),
            Tab::Settings => {
                let status = if crate::updater::fake_update_on() {
                    crate::updater::Status::ReadyToUpdate { release: crate::updater::fake_release() }
                } else {
                    self.updater.status_blocking()
                };
                tabs::settings::view(lang, &self.config, &self.settings, status, None).map(Message::Settings)
            }
        };

        // Body content rides on the drawn cyberworld backdrop (the
        // Legacy Collection's ring-and-hex PET screen). The content
        // container itself paints no background, and the backdrop
        // sits in a layer underneath — so tab switches slide just
        // the content sideways while the cyberworld stays fixed
        // (the top bar stays put too); welcome/session swaps glide
        // the whole window up.
        // An update ready to install, over whichever tab is open.
        let body = match self.update_note_layer(lang) {
            Some(note) => iced::widget::stack![body, note].into(),
            None => body,
        };
        let mut body_content: Element<'_, Message> = container(body)
            .width(Fill)
            .height(Fill)
            .style(widgets::body_surface)
            .into();
        if let (Some(p), EnterScope::Body { dx }) = (enter, self.screen_enter_scope) {
            // In place, not floating: the top bar's tooltips stay above it.
            body_content = anim::slide_in_place(body_content, p, iced::Vector::new(dx, 0.0));
        }
        let body_surface: Element<'_, Message> = iced::widget::stack![widgets::cyber_backdrop(), body_content]
            .width(Fill)
            .height(Fill)
            .into();
        // While a lobby is live and the user is on another tab, the
        // Play tab's nav pill carries a small attention dot so the
        // open lobby isn't forgotten behind a tab switch.
        let lobby_badge = self.lobby_on_screen() && self.tab != Tab::Play;
        let root: Element<'_, Message> = column![
            top_bar(
                lang,
                self.tab,
                lobby_badge,
                self.spectate_badge(),
                self.config.hide_spectate_name,
                self.config.fullscreen,
                self.config.show_debug_tab,
            ),
            widgets::hud_scanline_top(),
            body_surface,
        ]
        .spacing(0)
        .width(Fill)
        .height(Fill)
        .into();
        match (enter, self.screen_enter_scope) {
            (Some(p), EnterScope::Root { dy }) => anim::slide_in(root, p, iced::Vector::new(0.0, dy)),
            _ => root,
        }
    }

    /// What a session's views need from the app.
    pub(super) fn session_ctx(&self) -> session::view::Ctx<'_> {
        let lang = &self.config.language;
        // The watched replay's export job (whole-replay or clip
        // alike), digested for the transport bar's clip strip —
        // the job itself stays owned by the replays tab.
        let clip_job = self
            .session
            .replay_path
            .as_ref()
            .and_then(|p| self.replays.job(p))
            .map(|j| session::view::ClipJob {
                fraction: j.fraction(),
                finalizing: j.finalizing,
                rate: j.rate,
                result: j.result.as_ref().map(|r| r.as_ref().map(|_| ())),
                cancelling: j.canceller.is_cancelled() && j.result.is_none(),
            });
        session::view::Ctx {
            lang,
            state: &self.session,
            fractional_scaling: self.config.fractional_scaling,
            netgraph_moves_screen: self.config.netgraph_moves_screen,
            hide_netgraph: self.config.hide_netgraph,
            net_sim_tester: self.config.net_sim_tester,
            show_fps: self.config.show_fps,
            show_replay_inputs: self.config.show_replay_inputs,
            show_replay_pov: self.config.show_replay_pov,
            replay_pov_place: self.config.replay_pov_place,
            // A live match being watched has a view of its own.
            opponent_view: if let Some(live) = self.session.live.as_ref() {
                session::view::live_opponent_view(
                    &self.session,
                    self.config.live_opponent_view,
                    live.view_picked,
                    &|key| self.config.display(key),
                    self.config.replay_view_rendering.display_renderer(),
                    !self.config.fractional_scaling,
                )
            } else if self.session.match_look.is_some() {
                // A replay shown as a match: this side's console alone.
                crate::config::OpponentView::Off
            } else {
                self.config.opponent_view
            },
            ds_displays: self.config.ds_displays(),
            // A replay (a live match being watched too) is drawn
            // with the player's own renderer setting, apart from the
            // one matches use.
            ds_renderer: if (self.session.replay_path.is_some() && self.session.match_look.is_none())
                || self.session.live.is_some()
            {
                self.config.replay_view_rendering.display_renderer()
            } else {
                self.config.ds_rendering.display_renderer()
            },
            replay_rendering: self.config.replay_view_rendering,
            replay_input_pads: self.config.replay_input_pads,
            replay_input_players: self.config.replay_input_players,
            pad_colors: crate::replay_inputs::Colors::of(&self.theme(self.main_window)),
            clip_export: session::view::ClipExport {
                scale: self.replays.export_settings.scale_pick(),
                summary: self.replays.export_settings.summary(),
            },
            clip_job,
            queued: self.replays.queue.len(),
            autoplay_queue: self.config.replay_autoplay_queue,
            effect: crate::platform::video::effects::effect_for(&self.config.video_filter),
            // Drawn in windows of its own instead (see `game_window`).
            game_elsewhere: self.game_elsewhere(),
        }
    }

    pub fn theme(&self, _id: iced::window::Id) -> Theme {
        // Single source of truth — anything else that needs the
        // active palette (markdown link colors etc.) calls this
        // free fn too so we never drift.
        theme_for(&self.config)
    }

    /// Global UI scale multiplier — fed to `iced::application().scale_factor`.
    /// Sourced from the user's pick in graphics settings; multiplies on
    /// top of the OS DPI scale.
    pub fn scale_factor(&self, id: iced::window::Id) -> f32 {
        // A game window draws the game only: the UI scale is no use there.
        if id == self.main_window {
            self.config.ui_scale
        } else {
            1.0
        }
    }
}

fn top_bar(
    lang: &LanguageIdentifier,
    active: Tab,
    lobby_badge: bool,
    spectate_badge: bool,
    hide_spectate_name: bool,
    fullscreen: bool,
    show_debug: bool,
) -> Element<'_, Message> {
    use iced::widget::image::{Handle, Image};
    use lucide_icons::Icon;
    use std::sync::LazyLock;

    // Small Sango logo at the left edge of the nav strip: `icon.png`
    // (the standalone logo mark; the emblem is the About page's long
    // banner). The GPU samples a picture without mipmaps, so the 512 px
    // icon drawn at 28 UI pixels came out jagged; it is shrunk here,
    // once per screen size, to exactly the pixels it covers, with a
    // smooth filter on premultiplied colours (no dark fringe).
    const LOGO_SIZE: f32 = 28.0;
    static ICON: LazyLock<Option<image::RgbaImage>> = LazyLock::new(|| {
        let mut img = image::load_from_memory(crate::ICON_PNG).ok()?.into_rgba8();
        for p in img.pixels_mut() {
            let a = p[3] as u32;
            for c in 0..3 {
                p[c] = ((p[c] as u32 * a + 127) / 255) as u8;
            }
        }
        Some(img)
    });
    static LOGO: std::sync::Mutex<Option<(u32, Handle)>> = std::sync::Mutex::new(None);
    let logo = {
        let px = (LOGO_SIZE * widgets::pixel_scale()).round().clamp(8.0, 512.0) as u32;
        let mut cached = LOGO.lock().unwrap();
        match &*cached {
            Some((size, handle)) if *size == px => handle.clone(),
            _ => {
                let handle = match &*ICON {
                    Some(icon) => {
                        let mut small = image::imageops::resize(icon, px, px, image::imageops::FilterType::Lanczos3);
                        for p in small.pixels_mut() {
                            let a = p[3] as u32;
                            if a > 0 {
                                for c in 0..3 {
                                    p[c] = ((p[c] as u32 * 255 + a / 2) / a).min(255) as u8;
                                }
                            }
                        }
                        Handle::from_rgba(px, px, small.into_raw())
                    }
                    None => Handle::from_bytes(crate::ICON_PNG),
                };
                *cached = Some((px, handle.clone()));
                handle
            }
        }
    };

    let tab =
        |icon, label, target: Tab| widgets::nav_tab_button(icon, label, Message::TabSelected(target), target == active);
    let mut bar = row![
        // Clicked 7 times in a row, it arms the Debug tab switch.
        iced::widget::mouse_area(
            iced::widget::container(
                Image::new(logo)
                    .width(iced::Length::Fixed(LOGO_SIZE))
                    .height(iced::Length::Fixed(LOGO_SIZE))
                    .content_fit(iced::ContentFit::Contain),
            )
            .padding([2, 8]),
        )
        .on_press(Message::LogoClicked),
        widgets::nav_tab_button_badged(
            Icon::Gamepad,
            t!(lang, "tab-play"),
            Message::TabSelected(Tab::Play),
            Tab::Play == active,
            lobby_badge,
        ),
        // A match being played that wasn't there when the tab was last
        // shown, the same dot.
        widgets::nav_tab_button_badged(
            Icon::MonitorPlay,
            // Kept a secret for trailer footage (Debug tab).
            if hide_spectate_name { "????????".to_string() } else { t!(lang, "tab-spectate") },
            Message::TabSelected(Tab::Spectate),
            Tab::Spectate == active,
            spectate_badge,
        ),
        tab(Icon::Film, t!(lang, "tab-replays"), Tab::Replays),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    // Hidden unless turned on (logo clicked 7 times, then "debug"
    // searched in the Play tab).
    if show_debug {
        bar = bar.push(tab(Icon::Bug, t!(lang, "debug-tab"), Tab::Debug));
    }
    bar = bar.extend([
        horizontal_space().into(),
        // Decorative Brother Band chain, trailing off ahead of
        // the utility tabs. Sized just shy of the chips so it
        // fills the band.
        widgets::brother_band(32.0).into(),
        // Patches + Settings = low-emphasis utility tabs.
        // Patch management is an occasional maintenance chore,
        // not a destination, so it doesn't get equal billing
        // with Play/Replays — icon-only on the right, with the
        // label exposed as a hover tooltip.
        widgets::nav_icon_tab_button(
            Icon::Puzzle,
            t!(lang, "tab-patches"),
            Message::TabSelected(Tab::Patches),
            Tab::Patches == active,
        )
        .into(),
        widgets::nav_icon_tab_button(
            Icon::Settings,
            t!(lang, "tab-settings"),
            Message::TabSelected(Tab::Settings),
            Tab::Settings == active,
        )
        .into(),
    ]);
    if fullscreen {
        // Fullscreen is borderless — no OS title bar, so no native
        // X. Stand in for it at the same screen corner, in the
        // titlebar-close mood (quiet at rest, red on hover).
        bar = bar.push(widgets::icon_button_styled(
            Icon::X,
            t!(lang, "window-quit"),
            Some(Message::Quit),
            [8.0, 12.0],
            widgets::window_close,
        ));
    }
    container(bar.padding([10, 8]))
        .width(Fill)
        .style(widgets::hud_bar)
        .into()
}

/// The Debug tab's menu redraw test: log the window's redraws, and cap
/// the redraws of animations and dragged lists. Off at every launch.
fn frame_test_ticks<'a>(lang: &'a LanguageIdentifier) -> Element<'a, Message> {
    use iced::widget::{checkbox, text};
    let cap = FRAME_CAP.load(std::sync::atomic::Ordering::Relaxed);
    let tick = |hz: u32, label: String| {
        checkbox(cap == hz)
            .label(label)
            .on_toggle(move |on| Message::DebugFrameCap(if on { hz } else { 0 }))
    };
    column![
        checkbox(crate::ui::widgets::FRAME_METER.load(std::sync::atomic::Ordering::Relaxed))
            .label(t!(lang, "debug-frame-meter"))
            .on_toggle(Message::DebugFrameMeter),
        tick(144, t!(lang, "debug-frame-cap-144")),
        tick(60, t!(lang, "debug-frame-cap-60")),
        text(t!(lang, "debug-frame-test-tip")).size(13),
        checkbox(sango_ui::widgets::switch_trace_on())
            .label(t!(lang, "debug-switch-trace"))
            .on_toggle(Message::DebugSwitchTrace),
        text(t!(lang, "debug-switch-trace-tip")).size(13),
    ]
    .spacing(8)
    .into()
}

/// The Debug tab's redraw cap (0: none), see [`frame_test_ticks`].
pub(super) static FRAME_CAP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// One of the Debug tab's look sliders: its name, the slider, and the
/// value with the shipped one in brackets.
fn look_slider<'a>(
    label: String,
    (lo, hi, step): (f32, f32, f32),
    v: f32,
    default: f32,
    on_change: impl Fn(f32) -> Message + 'a,
) -> Element<'a, Message> {
    use iced::widget::text;
    row![
        container(text(label)).width(iced::Length::Fixed(170.0)),
        container(
            iced::widget::slider(lo..=hi, v, on_change)
                .step(step)
                .style(widgets::chunky_slider),
        )
        .width(iced::Length::Fixed(220.0)),
        text(format!("{v:.2} ({default:.2})")),
    ]
    .spacing(12)
    .align_y(Alignment::Center)
    .into()
}

/// Debug tab: the save editor's testing switches, then netplay, Mods,
/// run-ahead and game-window testing, then look-testing for drawn art: a
/// strip of controls, then every SF1 boss constellation in a grid, drawn
/// exactly as the backdrop draws them; hide the grid to see the backdrop
/// alone.
fn debug_view<'a>(
    lang: &'a LanguageIdentifier,
    gallery: bool,
    net_sim: bool,
    replay_as_match: bool,
    playback: &'a super::debug_playback::DebugPlayback,
    hide_spectate_name: bool,
    game_window: crate::config::GameWindow,
    picked_mod: Option<String>,
    fake_update: bool,
) -> Element<'a, Message> {
    use iced::widget::{checkbox, scrollable, text};
    use lucide_icons::Icon;
    use widgets::constellations::{picks, ALL};

    let on_backdrop: Vec<&str> = picks(5).into_iter().map(|i| ALL[i].name).collect();
    let controls = container(
        column![
            text(t!(lang, "debug-backdrop")).size(18),
            text(t!(lang, "debug-active-constellations", constellations = on_backdrop.join(", "))).size(13),
            row![
                sango_ui::widgets::labeled_icon_button(
                    Icon::Shuffle,
                    t!(lang, "debug-reroll"),
                    Message::DebugReroll,
                    [6.0, 12.0],
                    sango_ui::widgets::primary_button,
                ),
                checkbox(gallery).label(t!(lang, "debug-show-all")).on_toggle(Message::DebugGallery),
                sango_ui::widgets::labeled_icon_button(
                    Icon::Eye,
                    t!(lang, "debug-backdrop-only"),
                    Message::DebugBackdropOnly(true),
                    [6.0, 12.0],
                    sango_ui::widgets::primary_button,
                ),
            ]
            .spacing(16)
            .align_y(Alignment::Center),
            text(t!(lang, "debug-backdrop-only-tip")).size(13),
            {
                use widgets::PanelLook;
                let mut sliders = iced::widget::Column::new().spacing(6);
                for which in PanelLook::ALL {
                    let label = match which {
                        PanelLook::Glow => t!(lang, "debug-panel-glow"),
                        PanelLook::GlowSize => t!(lang, "debug-panel-glow-size"),
                        PanelLook::Border => t!(lang, "debug-panel-border"),
                        PanelLook::BorderWidth => t!(lang, "debug-panel-border-width"),
                    };
                    sliders = sliders.push(look_slider(label, which.range(), which.get(), which.default_value(), move |x| {
                        Message::DebugPanelLook(which, x)
                    }));
                }
                sliders.push(sango_ui::widgets::labeled_icon_button(
                    Icon::RotateCcw,
                    t!(lang, "debug-panel-reset"),
                    Message::DebugPanelLookReset,
                    [6.0, 12.0],
                    sango_ui::widgets::primary_button,
                ))
            },
            text(t!(lang, "debug-panel-glow-tip")).size(13),
            {
                use widgets::TabLook;
                let mut sliders = iced::widget::Column::new().spacing(6);
                for which in TabLook::ALL {
                    let label = match which {
                        TabLook::Glow => t!(lang, "debug-tab-glow"),
                        TabLook::GlowSize => t!(lang, "debug-tab-glow-size"),
                    };
                    sliders = sliders.push(look_slider(label, which.range(), which.get(), which.default_value(), move |x| {
                        Message::DebugTabLook(which, x)
                    }));
                }
                sliders.push(sango_ui::widgets::labeled_icon_button(
                    Icon::RotateCcw,
                    t!(lang, "debug-tab-glow-reset"),
                    Message::DebugTabLookReset,
                    [6.0, 12.0],
                    sango_ui::widgets::primary_button,
                ))
            },
            text(t!(lang, "debug-tab-glow-tip")).size(13),
            checkbox(hide_spectate_name)
                .label(t!(lang, "debug-hide-spectate-name"))
                .on_toggle(Message::DebugHideSpectateName),
            text(t!(lang, "debug-hide-spectate-name-tip")).size(13),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Fill)
    .style(widgets::panel);

    // Off at every launch: a save that breaks the game's rules is for
    // testing only.
    let editor = container(
        column![
            text(t!(lang, "debug-save-editor")).size(18),
            checkbox(sango_ui::widgets::ignore_editor_limits())
                .label(t!(lang, "debug-ignore-editor-limits"))
                .on_toggle(Message::DebugIgnoreLimits),
            text(t!(lang, "debug-ignore-editor-limits-tip"))
            .size(13),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Fill)
    .style(widgets::panel);

    let netplay = container(
        column![
            text(t!(lang, "debug-netplay")).size(18),
            checkbox(net_sim)
                .label(t!(lang, "debug-net-sim"))
                .on_toggle(Message::DebugNetSim),
            text(t!(lang, "debug-net-sim-tip")).size(13),
            checkbox(replay_as_match)
                .label(t!(lang, "debug-replay-as-match"))
                .on_toggle(Message::DebugReplayAsMatch),
            text(t!(lang, "debug-replay-as-match-tip")).size(13),
            playback.view(lang),
            text(t!(lang, "debug-shown-depth")).size(14),
            {
                use crate::session::update::pvp::{SHOWN_DEPTH, SHOWN_DEPTH_MAX};
                use widgets::Choice;
                let shown = SHOWN_DEPTH.load(std::sync::atomic::Ordering::Relaxed);
                let options: Vec<Choice<u8>> = std::iter::once(Choice::new(0u8, t!(lang, "debug-shown-depth-real")))
                    .chain((1..=SHOWN_DEPTH_MAX).map(|n| Choice::new(n, n.to_string())))
                    .collect();
                let selected = options.iter().find(|c| u32::from(c.value) == shown).cloned();
                widgets::picker(options, selected, |c: Choice<u8>| Message::DebugShownDepth(c.value))
            },
            text(t!(lang, "debug-shown-depth-tip")).size(13),
            text(t!(lang, "debug-sound-gaps")).size(14),
            {
                use widgets::Choice;
                let mode = sango_session::audio::edges::GAP_MODE.load(std::sync::atomic::Ordering::Relaxed);
                let options = vec![
                    Choice::new(0u8, t!(lang, "debug-sound-gaps-cut")),
                    Choice::new(1u8, t!(lang, "debug-sound-gaps-fade")),
                    Choice::new(3u8, t!(lang, "debug-sound-gaps-extend")),
                ];
                let selected = options.iter().find(|c| c.value == mode).cloned();
                widgets::picker(options, selected, |c: Choice<u8>| Message::DebugGapMode(c.value))
            },
            text(t!(lang, "debug-sound-gaps-tip")).size(13),
            checkbox(sango_session::audio::record::recording())
                .label(t!(lang, "debug-record-sound"))
                .on_toggle(Message::DebugRecordSound),
            text(t!(lang, "debug-record-sound-tip")).size(13),
            frame_test_ticks(lang),
            checkbox(sango_session::pvp::SNAPSHOT_TEST.load(std::sync::atomic::Ordering::Relaxed))
                .label(t!(lang, "debug-snapshot-test"))
                .on_toggle(Message::DebugSnapshotTest),
            text(t!(lang, "debug-snapshot-test-tip")).size(13),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Fill)
    .style(widgets::panel);

    // Kept for testing, off at every launch: it only reaches single
    // player, where it can't stand in for a match's frame delay.
    let run_ahead = sango_session::singleplayer::RUN_AHEAD.load(std::sync::atomic::Ordering::Relaxed) as u8;
    let run_ahead = container(
        column![
            text(t!(lang, "settings-run-ahead")).size(18),
            {
                use widgets::Choice;
                let options = vec![
                    Choice::new(0u8, t!(lang, "settings-run-ahead-off")),
                    Choice::new(1u8, t!(lang, "settings-run-ahead-1")),
                    Choice::new(2u8, t!(lang, "settings-run-ahead-2")),
                ];
                let selected = options.iter().find(|c| c.value == run_ahead).cloned();
                widgets::picker(options, selected, |c: Choice<u8>| Message::DebugRunAhead(c.value))
            },
            text(t!(lang, "settings-run-ahead-note")).size(13),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Fill)
    .style(widgets::panel);

    let mods = container(
        column![
            text(t!(lang, "debug-mods")).size(18),
            sango_ui::widgets::labeled_icon_button(
                Icon::RotateCcw,
                t!(lang, "debug-reset-package-notes"),
                Message::DebugResetPackageNotes,
                [6.0, 12.0],
                sango_ui::widgets::primary_button,
            ),
            text(t!(lang, "debug-reset-package-notes-tip")).size(13),
            row![
                sango_ui::widgets::labeled_icon_button_maybe(
                    Icon::RefreshCw,
                    t!(lang, "debug-package-note-update"),
                    picked_mod.is_some().then_some(Message::DebugPackageNote(true)),
                    [6.0, 12.0],
                    sango_ui::widgets::primary_button,
                ),
                sango_ui::widgets::labeled_icon_button_maybe(
                    Icon::BookOpen,
                    t!(lang, "debug-package-note-readme"),
                    picked_mod.is_some().then_some(Message::DebugPackageNote(false)),
                    [6.0, 12.0],
                    sango_ui::widgets::primary_button,
                ),
            ]
            .spacing(12),
            text(match &picked_mod {
                Some(title) => t!(lang, "debug-package-note-tip", title = title.as_str()),
                None => t!(lang, "debug-package-note-none"),
            })
            .size(13),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Fill)
    .style(widgets::panel);

    // Kept for later work, and only here: it did not help frame
    // generation, and with two windows each frame cost more. Applies
    // only while this tab is shown.
    let game_window = container(
        column![
            text(t!(lang, "settings-game-window")).size(18),
            {
                use crate::config::GameWindow as G;
                use widgets::Choice;
                let options: Vec<Choice<G>> = [
                    (G::Main, "settings-game-window-main"),
                    (G::OneWindow, "settings-game-window-one"),
                    (G::TwoWindows, "settings-game-window-two"),
                ]
                .into_iter()
                .map(|(v, key)| Choice::new(v, crate::i18n::t(lang, key)))
                .collect();
                let selected = options.iter().find(|c| c.value == game_window).cloned();
                widgets::picker(options, selected, |c: Choice<G>| {
                    Message::Settings(tabs::settings::Message::GameWindowChanged(c.value))
                })
            },
            text(t!(lang, "settings-game-window-note")).size(13),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Fill)
    .style(widgets::panel);

    let updates = container(
        column![
            text(t!(lang, "debug-updates")).size(18),
            checkbox(fake_update)
                .label(t!(lang, "debug-fake-update"))
                .on_toggle(Message::DebugFakeUpdate),
            sango_ui::widgets::labeled_icon_button(
                Icon::Download,
                t!(lang, "debug-update-note"),
                Message::DebugUpdateNote,
                [6.0, 12.0],
                sango_ui::widgets::primary_button,
            ),
            text(t!(lang, "debug-update-tip")).size(13),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Fill)
    .style(widgets::panel);

    let mut page = column![editor, netplay, mods, updates, run_ahead, game_window, controls]
        .spacing(14)
        .padding(16);
    if gallery {
        let mut grid = column![].spacing(12);
        for chunk in (0..ALL.len()).collect::<Vec<_>>().chunks(5) {
            let mut r = row![].spacing(12);
            for &i in chunk {
                r = r.push(
                    container(
                        column![
                            container(widgets::constellation_preview(i, 1.6)).width(Fill).height(170),
                            text(ALL[i].name).size(13),
                        ]
                        .spacing(6)
                        .align_x(Alignment::Center),
                    )
                    .padding(10)
                    .width(Fill)
                    .style(widgets::panel),
                );
            }
            // Pad the last row so its cards keep the same width.
            for _ in chunk.len()..5 {
                r = r.push(iced::widget::space::horizontal());
            }
            grid = grid.push(r);
        }
        page = page.push(grid);
    }
    sango_ui::scroll_memory::remember_scroll(
        "debug",
        scrollable(sango_ui::widgets::scroll_snap(page)).height(Fill),
    )
}

/// A session's keyboard and gamepad input, as the window showing it
/// passes it on (the main window, and any window the game has of its own).
pub(super) fn session_input(
    replay_speed: Option<f32>,
) -> impl Fn(crate::platform::input_capture::Input<'_>) -> Option<Message> + 'static {
    move |input| {
        // Esc is reserved as the in-session escape/menu key —
        // it never reaches the joyflag pipeline so the user
        // can't accidentally hide it behind a mapping. Both
        // edges are routed: press peels overlays and arms
        // hold-to-quit, release disarms it.
        let is_escape = |k: &iced::keyboard::key::Physical| {
            matches!(
                k,
                iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Escape)
            )
        };
        if let crate::platform::input_capture::Input::Keyboard(kb) = &input {
            match kb {
                iced::keyboard::Event::KeyPressed { physical_key, .. } if is_escape(physical_key) => {
                    return Some(Message::Session(session::Message::EscPressed));
                }
                iced::keyboard::Event::KeyReleased { physical_key, .. } if is_escape(physical_key) => {
                    return Some(Message::Session(session::Message::EscReleased));
                }
                _ => {}
            }
        }
        // Give the replay view its raw keyboard event before
        // `to_event` strips modifiers and repeat state. It returns the
        // same messages as its on-screen controls; opponent view
        // therefore also follows the App's normal persistence path.
        if let (Some(speed), crate::platform::input_capture::Input::Keyboard(kb)) = (replay_speed, &input) {
            if let Some(shortcut) = session::update::replay::keyboard_shortcut(kb, speed) {
                return Some(Message::Session(session::Message::Replay(shortcut)));
            }
        }
        input.to_event().map(|ev| Message::Session(session::Message::Input(ev)))
    }
}

impl App {
    /// The configuration the screens editor shows, and how its consoles
    /// show: the running session's, else the kind of session picked in
    /// it with its opponent view setting.
    pub(super) fn editor_key(
        &self,
        ui: crate::ui::layout_editor::EditorUi,
    ) -> (crate::config::DsLayoutKey, crate::config::OpponentView) {
        use crate::config::{DsLayoutContext as C, OpponentView as V};
        // The running session's own configuration shows it live; any
        // other is picked as outside a session.
        if self.is_live_editor(ui) {
            let view = self.session_ctx().opponent_view;
            return (session::view::layout_key(&self.session, view), view);
        }
        let view = match ui.context {
            C::Replays => self.config.opponent_view,
            C::Spectating => self.config.live_opponent_view,
            C::Matches => V::Off,
        };
        (
            crate::config::DsLayoutKey::new(ui.context, matches!(view, V::StackHorizontally | V::StackVertically))
                .with_hidden(ui.hidden),
            view,
        )
    }

    /// The screens editor shows the running session's own configuration
    /// (its screens live), not another one picked in it.
    fn is_live_editor(&self, ui: crate::ui::layout_editor::EditorUi) -> bool {
        self.session.is_active()
            && ui.context == session::view::layout_context(&self.session)
            && (ui.hidden && ui.context == crate::config::DsLayoutContext::Spectating)
                == session::view::live_custom_screens_hidden(&self.session)
    }

    /// The screens editor, over the whole window: the game area of the
    /// running session (its screens live) or of the kind of session
    /// picked in it (its screens as labeled boxes), at the size it was
    /// last drawn, with the options along the top.
    fn screen_editor_view(&self, ui: crate::ui::layout_editor::EditorUi) -> Element<'_, Message> {
        use crate::platform::video::ds_layout;
        use crate::platform::video::framebuffer::{self, DsPresent, PipProgram, Program};
        use crate::ui::layout_editor;
        let lang = &self.config.language;
        let fractional = self.config.fractional_scaling;
        // A running session's screens, live, laid out as it shows them.
        let live = self
            .session
            .is_active()
            .then(|| self.is_live_editor(ui))
            .filter(|on| *on)
            .and_then(|_| session::view::editor_frames(self.session_ctx()));
        let (key, view) = self.editor_key(ui);
        let display = self.config.display(key);
        let shown = self.config.display(key.with_hidden(false));
        let split_placement = layout_editor::split_placement(&self.config, key);
        let settings_scene = layout_editor::scene_for(&self.config, key);
        let bar = layout_editor::options_bar(
            lang,
            display,
            fractional,
            &self.config.video_filter,
            layout_editor::sizing_choices(lang, &settings_scene),
            key,
            Some(view),
            ui.collapsed,
            layout_editor::hybrid_applies(key).then(|| layout_editor::with_hybrid(&settings_scene, !display.hybrid)),
            self.config.hide_spectate_name,
        )
        .map(Message::LayoutEditor);
        let (top_label, bottom_label) = (t(lang, "layout-editor-top-screen"), t(lang, "layout-editor-bottom-screen"));
        let labels = [
            top_label.clone(),
            bottom_label.clone(),
            t(lang, "layout-editor-console-1"),
            t(lang, "layout-editor-console-2"),
            crate::t!(lang, "layout-editor-large-screen", screen = top_label),
            crate::t!(lang, "layout-editor-large-screen", screen = bottom_label),
        ];
        let mut params = layout_editor::key_params(display, key, view, fractional);
        if let Some((_, _, _, shown)) = &live {
            params.sizing = shown.sizing;
            params.custom = shown.custom;
        }
        let frames = live.map(|(main, other, _, _)| (main, other));
        let published = self.session.ds_published.clone();
        let filter = display.filter;
        let area_view = iced::widget::responsive(move |size| {
            // Physical pixels per logical one.
            let scale = layout_editor::pixel_scale();
            let window = (size.width * scale, size.height * scale);
            // The game area as last drawn (split as it was then), no
            // bigger than the window.
            let (area, split) = match ds_layout::game_area(key.index()) {
                Some((area, split)) => (area, framebuffer::AreaOf::from_code(split)),
                None => (
                    layout_editor::fallback_area(window, key, display, view, scale),
                    framebuffer::AreaOf::Whole,
                ),
            };
            let area = (area.0.min(window.0).max(1.0), area.1.min(window.1).max(1.0));
            let scene = layout_editor::Scene {
                display,
                shown,
                key,
                params,
                area,
                scale,
                split: match split {
                    framebuffer::AreaOf::Whole => layout_editor::split_of(view),
                    s => s,
                },
                pip: !key.both
                    && key.context != crate::config::DsLayoutContext::Matches
                    && view == crate::config::OpponentView::PictureInPicture,
                view,
                split_placement,
                video: false,
            };
            let (lw, lh) = (area.0 / scale, area.1 / scale);
            let mut layers: Vec<Element<'_, Message>> = Vec::new();
            if let (Some((main, other)), true) = (frames.as_ref(), key.joint() || scene.packed()) {
                // Both top screens laid out as one console's two, or two
                // consoles packed one over the other: each console's
                // widget covers the area, drawing its own as the session
                // does.
                let params = scene.panes()[0].params;
                let joint = key.joint();
                let ds = |i: usize| DsPresent {
                    params,
                    smooth: filter,
                    published: published[i].clone(),
                    game_view: false,
                    area: None,
                    joint: joint.then_some(i),
                    stacked: (!joint).then_some(i),
                    extra: scene.extra() / scale,
                };
                layers.push(
                    iced::widget::shader::Shader::new(Program::ds(main.clone(), ds(0)))
                        .width(iced::Length::Fixed(lw))
                        .height(iced::Length::Fixed(lh))
                        .into(),
                );
                if let Some(other) = other {
                    layers.push(
                        iced::widget::shader::Shader::new(PipProgram::ds(other.clone(), ds(1)))
                            .width(iced::Length::Fixed(lw))
                            .height(iced::Length::Fixed(lh))
                            .into(),
                    );
                }
            } else if let Some((main, other)) = frames.as_ref() {
                for (i, pane) in scene.panes().into_iter().enumerate() {
                    let ds = DsPresent {
                        params: pane.params,
                        smooth: filter,
                        // The session's own: its readback size follows
                        // the screens as they are edited.
                        published: published[i.min(1)].clone(),
                        game_view: false,
                        area: None,
                        joint: None,
                        stacked: None,
                        extra: 0.0,
                    };
                    let (w, h) = (pane.size.0 / scale, pane.size.1 / scale);
                    let fb: Element<'_, Message> = match (i, other) {
                        (0, _) => iced::widget::shader::Shader::new(Program::ds(main.clone(), ds))
                            .width(iced::Length::Fixed(w))
                            .height(iced::Length::Fixed(h))
                            .into(),
                        (_, Some(other)) => iced::widget::shader::Shader::new(PipProgram::ds(other.clone(), ds))
                            .width(iced::Length::Fixed(w))
                            .height(iced::Length::Fixed(h))
                            .into(),
                        _ => continue,
                    };
                    layers.push(
                        container(fb)
                            .padding(iced::Padding {
                                top: pane.offset.1 / scale,
                                left: pane.offset.0 / scale,
                                right: 0.0,
                                bottom: 0.0,
                            })
                            .width(iced::Length::Fixed(lw))
                            .height(iced::Length::Fixed(lh))
                            .into(),
                    );
                }
            }
            // The other console's picture-in-picture, live.
            if let (Some((_, Some(other))), Some(((x0, y0, x1, y1), _))) = (frames.as_ref(), scene.pip_rect(scale)) {
                let ds = DsPresent {
                    params: ds_layout::pip_params(scene.panes()[0].params),
                    smooth: filter,
                    published: published[1].clone(),
                    game_view: false,
                    area: None,
                    joint: None,
                    stacked: None,
                    extra: 0.0,
                };
                layers.push(
                    container(
                        iced::widget::shader::Shader::new(PipProgram::ds(other.clone(), ds))
                            .width(iced::Length::Fixed((x1 - x0) / scale))
                            .height(iced::Length::Fixed((y1 - y0) / scale)),
                    )
                    .padding(iced::Padding {
                        top: y0 / scale,
                        left: x0 / scale,
                        right: 0.0,
                        bottom: 0.0,
                    })
                    .width(iced::Length::Fixed(lw))
                    .height(iced::Length::Fixed(lh))
                    .into(),
                );
            }
            let stand_in = frames.is_none();
            layers.push(
                iced::widget::canvas(layout_editor::Editor {
                    scene,
                    stand_in,
                    labels: labels.clone(),
                    accents: None,
                    on_change: Box::new(|d| Message::LayoutEditor(layout_editor::Message::Display(d))),
                })
                .width(iced::Length::Fixed(lw))
                .height(iced::Length::Fixed(lh))
                .into(),
            );
            container(iced::widget::Stack::with_children(layers))
                .center(Fill)
                .into()
        });
        let black = container(area_view)
            .width(Fill)
            .height(Fill)
            .style(|_: &Theme| iced::widget::container::Style {
                background: Some(iced::Color::BLACK.into()),
                ..Default::default()
            });
        // Presses on the bar never reach the screens under it.
        let bar = container(iced::widget::opaque(bar))
            .width(Fill)
            .padding(8)
            .align_x(iced::alignment::Horizontal::Center);
        iced::widget::stack![black, bar].width(Fill).height(Fill).into()
    }
}
