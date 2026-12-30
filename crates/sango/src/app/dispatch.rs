//! Central message dispatch and screen transition bookkeeping.

use super::{App, EnterScope, Message, RomAction, ScreenKey, Tab, PANE_SLIDE, ROOT_SLIDE};
use crate::tabs;

/// Logs a window message (or a draw) that held the window for more than
/// 100 ms, which shows as a freeze.
pub(super) struct SlowWatch {
    started: std::time::Instant,
    what: Option<String>,
}

impl SlowWatch {
    pub(super) const LIMIT: std::time::Duration = std::time::Duration::from_millis(100);

    pub(super) fn start(message: &Message) -> Self {
        Self {
            started: std::time::Instant::now(),
            what: Some(name_of(message)),
        }
    }

    pub(super) fn named(what: &str) -> Self {
        Self {
            started: std::time::Instant::now(),
            what: Some(what.to_string()),
        }
    }

    pub(super) fn check(self, doing: &str) {
        let took = self.started.elapsed();
        if took > Self::LIMIT {
            log::warn!("window: {doing} {} took {took:.1?} (the window doesn't answer meanwhile)", self.what.unwrap_or_default());
        }
    }
}

/// A message's variant and its first fields, for a log line: its Debug
/// form cut at 80 characters (the formatting stops there, so a message
/// carrying a big buffer costs no more than a small one).
fn name_of(message: &Message) -> String {
    struct Capped(String);
    impl std::fmt::Write for Capped {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            let room = 80usize.saturating_sub(self.0.len());
            let cut = s.char_indices().nth(room).map(|(i, _)| i).unwrap_or(s.len());
            self.0.push_str(&s[..cut]);
            if cut < s.len() {
                Err(std::fmt::Error)
            } else {
                Ok(())
            }
        }
    }
    let mut out = Capped(String::new());
    let _ = std::fmt::Write::write_fmt(&mut out, format_args!("{message:?}"));
    out.0
}

impl App {
    pub fn update(&mut self, message: Message) -> iced::Task<Message> {
        let screen_before = self.screen_key();
        let settings_window_before = self.session.settings.shown();
        let ui_scale_before = self.config.ui_scale;
        let family_before = self.loadout.family();
        let save_before = self.loadout.save().map(std::path::Path::to_path_buf);
        // Candidate snapshot for the lobby's exit animation — taken
        // before dispatch (the handler about to run may reset the
        // phase/lobby), kept only if the lobby actually left.
        let lobby_live = self.lobby_on_screen().then(|| {
            (
                self.netplay.phase.clone(),
                self.netplay.lobby.clone(),
                self.netplay.ready_view(),
            )
        });
        // A window that doesn't answer for a while: which message held it.
        let what = SlowWatch::start(&message);
        let traced_name = {
            use crate::ui::widgets::switch_trace;
            if matches!(message, Message::Play(tabs::play::Message::Loadout(_))) {
                switch_trace::start(&name_of(&message));
            }
            switch_trace::on().then(|| (name_of(&message), std::time::Instant::now()))
        };
        let task = if self.needs_rom_preflight(&message) {
            self.verify_roms_then(RomAction::Dispatch(Box::new(message)))
        } else {
            self.update_inner(message)
        };
        let task = if self.package_updates.is_empty() {
            task
        } else {
            iced::Task::batch([task, self.finish_package_updates()])
        };
        what.check("handling");
        if let Some((name, started)) = traced_name {
            crate::ui::widgets::switch_trace::note(&format!("handling {name}"), started.elapsed());
        }
        let now = iced::time::Instant::now();
        let screen_after = self.screen_key();
        // A session starting or ending closes the screens editor: it was
        // showing the other one's screens.
        if screen_before != screen_after && (screen_before == ScreenKey::Session || screen_after == ScreenKey::Session) {
            self.layout_editor = None;
        }
        let settings_window = (settings_window_before, self.session.settings.shown());
        if ScreenKey::opens_settings(screen_before, screen_after, settings_window) {
            self.settings.reopen();
        }
        if screen_before != screen_after {
            self.screen_enter.start(now);
            self.screen_enter_scope = match (screen_before, screen_after) {
                (ScreenKey::Tabs(t1), ScreenKey::Tabs(t2)) => {
                    // The nav strip lays the tabs out in declaration
                    // order, so the discriminants double as nav
                    // positions: moving right brings the new pane in
                    // from the right, moving left from the left.
                    let dx = if (t2 as u8) > (t1 as u8) {
                        PANE_SLIDE
                    } else {
                        -PANE_SLIDE
                    };
                    EnterScope::Body { dx }
                }
                // Closing a session descends — the menu comes back
                // in from above, mirroring the rise that brought
                // the session up.
                (ScreenKey::Session, _) => EnterScope::Root { dy: -ROOT_SLIDE },
                _ => EnterScope::Root { dy: ROOT_SLIDE },
            };
        }
        // The Play tab's band swap follows the netplay phase: the
        // view morphs the link-code strip into the lobby (and back)
        // off this transition. When the lobby leaves, freeze its last
        // live state for the exit half to render from.
        let lobby_after = self.lobby_on_screen();
        if let (Some(snap), false) = (lobby_live, lobby_after) {
            self.lobby_exit_snapshot = Some(snap);
        }
        self.lobby_swap.set(lobby_after, now);
        // A different family swaps the entire bottom of the tab —
        // rise the whole save-view pane in. A different game or save
        // within the family only re-renders the save's content, and
        // that entrance rides in with the reloaded save itself: its
        // view state is minted by the load and starts its own rise.
        // The same save in the other SF3 region (US and Japanese share
        // saves) is a save-level change: only the save view's own
        // entrance plays, as for a switch between saves.
        let same_save = save_before.is_some() && save_before.as_deref() == self.loadout.save();
        if family_before != self.loadout.family() && !same_save {
            self.family_enter_waits_on_preview = self.preview_loads.is_pending();
            if !self.family_enter_waits_on_preview {
                self.play.animate_family_switch(now);
            }
        }
        // A play link that waited for the pick's save to be built
        // searches once it's in, however the build ended.
        let play_link = if self.play_link_waits_on_preview && !self.preview_loads.is_pending() {
            self.start_pending_play_link()
        } else {
            iced::Task::none()
        };
        // The window's minimum follows the session (a match may shrink
        // to one DS screen, the menus may not) and the UI scale.
        let min_size = if (screen_before == ScreenKey::Session) != (screen_after == ScreenKey::Session)
            || ui_scale_before != self.config.ui_scale
        {
            self.sync_min_size()
        } else {
            iced::Task::none()
        };
        // The game's own windows follow the session and the setting.
        iced::Task::batch([task, play_link, min_size, self.sync_game_windows(), self.sync_save_pictures()])
    }

    pub(super) fn update_inner(&mut self, message: Message) -> iced::Task<Message> {
        if !self.main_ready() && !allowed_in_setup(&message) {
            return self.hold_for_setup(message);
        }
        match message {
            Message::NoOp => iced::Task::none(),
            Message::AnimTick => iced::Task::none(),
            Message::SavePicturesBuilt { game, mods, finished } => self.save_pictures_built(game, mods, finished),
            Message::SavePreviewBuilt(token, built) => self.finish_save_preview(token, built),
            Message::RegionAssetsWarmed => {
                self.region_warm = None;
                iced::Task::none()
            }
            Message::Quit => self.quit(),
            Message::Exit => iced::exit(),
            Message::GameWindowFullscreen(id) => self.toggle_game_window_fullscreen(id),
            Message::DebugReroll => {
                crate::ui::widgets::constellations::reroll();
                iced::Task::none()
            }
            Message::DebugGallery(on) => {
                self.debug_gallery = on;
                iced::Task::none()
            }
            Message::DebugBackdropOnly(on) => {
                self.debug_backdrop_only = on;
                iced::Task::none()
            }
            Message::DebugPanelLook(which, v) => {
                which.set(v);
                iced::Task::none()
            }
            Message::DebugTabLook(which, v) => {
                which.set(v);
                iced::Task::none()
            }
            Message::DebugTabLookReset => {
                for which in crate::ui::widgets::TabLook::ALL {
                    which.set(which.default_value());
                }
                iced::Task::none()
            }
            Message::DebugPanelLookReset => {
                for which in crate::ui::widgets::PanelLook::ALL {
                    which.set(which.default_value());
                }
                iced::Task::none()
            }
            Message::DebugIgnoreLimits(on) => {
                sango_ui::widgets::set_ignore_editor_limits(on);
                iced::Task::none()
            }
            Message::DebugRecordSound(on) => {
                if on {
                    sango_session::audio::record::start();
                } else {
                    // Tens of MB: written off the UI thread.
                    std::thread::spawn(sango_session::audio::record::stop);
                }
                iced::Task::none()
            }
            Message::DebugGapMode(m) => {
                sango_session::audio::edges::GAP_MODE.store(m, std::sync::atomic::Ordering::Relaxed);
                iced::Task::none()
            }
            Message::DebugShownDepth(n) => {
                crate::session::update::pvp::SHOWN_DEPTH.store(n.into(), std::sync::atomic::Ordering::Relaxed);
                iced::Task::none()
            }
            Message::DebugRunAhead(n) => {
                let n = u32::from(n).min(sango_session::singleplayer::RUN_AHEAD_MAX);
                sango_session::singleplayer::RUN_AHEAD.store(n, std::sync::atomic::Ordering::Relaxed);
                iced::Task::none()
            }
            Message::DebugResetPackageNotes => {
                self.config.package_notes.clear();
                self.persist_config();
                iced::Task::none()
            }
            Message::DebugPackageNote(changes) => {
                self.debug_package_note(changes);
                iced::Task::none()
            }
            Message::DebugFakeUpdate(on) => {
                crate::updater::set_fake_update(on);
                iced::Task::none()
            }
            Message::DebugUpdateNote => {
                self.show_update_note(crate::updater::fake_release());
                iced::Task::none()
            }
            Message::UpdateNote(m) => self.update_update_note(m),
            Message::DebugSnapshotTest(on) => {
                sango_session::pvp::SNAPSHOT_TEST.store(on, std::sync::atomic::Ordering::Relaxed);
                iced::Task::none()
            }
            Message::DebugSwitchTrace(on) => {
                sango_ui::widgets::set_switch_trace(on);
                iced::Task::none()
            }
            Message::DebugFrameMeter(on) => {
                crate::ui::widgets::FRAME_METER.store(on, std::sync::atomic::Ordering::Relaxed);
                iced::Task::none()
            }
            Message::DebugFrameCap(hz) => {
                super::view::FRAME_CAP.store(hz, std::sync::atomic::Ordering::Relaxed);
                crate::ui::anim::cap_frame_rate((hz != 0).then_some(hz));
                iced::Task::none()
            }
            Message::DebugReplayAsMatch(on) => {
                // From the next replay opened.
                self.config.replay_as_match = on;
                self.persist_config();
                iced::Task::none()
            }
            Message::DebugPlayback(msg) => {
                let replays = self.config.replays_path();
                self.debug_playback.update(msg, replays)
            }
            Message::DebugHideSpectateName(on) => {
                self.config.hide_spectate_name = on;
                self.persist_config();
                iced::Task::none()
            }
            Message::DebugNetSim(on) => {
                self.config.net_sim_tester = on;
                self.persist_config();
                if !on {
                    // Hiding the tester takes its conditions with it, so
                    // nothing simulated is left running unseen.
                    sango_net::netsim::reset();
                    sango_net::netsim::reset_counts();
                    self.session.net_sim_control = crate::ui::anim::Overlay::new(false);
                }
                iced::Task::none()
            }
            Message::LayoutEditor(m) => {
                use crate::ui::layout_editor::Message as M;
                match m {
                    M::Display(d) => {
                        self.settings.place_drafts.clear();
                        if let Some(ui) = self.layout_editor {
                            let (key, _) = self.editor_key(ui);
                            self.set_ds_display(key, d);
                        }
                    }
                    M::Reset => {
                        self.settings.place_drafts.clear();
                        if let Some(ui) = self.layout_editor {
                            let (key, _) = self.editor_key(ui);
                            let default =
                                crate::config::Config::default_display(key, crate::platform::primary_monitor_size());
                            self.set_ds_display(key, crate::ui::layout_editor::reset(self.config.display(key), key, default));
                        }
                    }
                    M::Fractional(b) => self.config.fractional_scaling = b,
                    M::VideoFilter(s) => self.config.video_filter = s,
                    M::Consoles(v) => match self.layout_editor.map(|ui| ui.context) {
                        Some(crate::config::DsLayoutContext::Replays) => self.config.opponent_view = v,
                        Some(crate::config::DsLayoutContext::Spectating) => self.config.live_opponent_view = v,
                        _ => {}
                    },
                    M::Context(c) => {
                        if let Some(ui) = self.layout_editor.as_mut() {
                            ui.context = c;
                        }
                        return iced::Task::none();
                    }
                    M::Hidden(b) => {
                        if let Some(ui) = self.layout_editor.as_mut() {
                            ui.hidden = b;
                        }
                        return iced::Task::none();
                    }
                    M::Collapse(b) => {
                        if let Some(ui) = self.layout_editor.as_mut() {
                            ui.collapsed = b;
                        }
                        return iced::Task::none();
                    }
                    M::Done => {
                        self.layout_editor = None;
                        return iced::Task::none();
                    }
                }
                self.persist_config();
                iced::Task::none()
            }
            Message::LogoClicked => {
                let now = std::time::Instant::now();
                let (count, last) = self.logo_clicks;
                let count = match last {
                    Some(last) if now.duration_since(last) <= super::LOGO_CLICK_GAP => count + 1,
                    _ => 1,
                };
                self.logo_clicks = if count >= 7 {
                    self.play.arm_debug();
                    (0, None)
                } else {
                    (count, Some(now))
                };
                iced::Task::none()
            }
            Message::TabSelected(t) => {
                let from = self.tab;
                self.tab = t;
                self.debug_backdrop_only = false;
                // A tab switch unmounts the input settings pane's capture
                // wrapper, so key/button releases stop arriving — drop the
                // held set rather than show stale-lit binding chips on the
                // way back.
                self.settings.held = Default::default();
                // Clicking a scanner-backed tab re-runs the scan in the
                // background — there are no Rescan buttons; this is how
                // new files on disk get noticed. Cheap when nothing
                // changed (stat-fingerprint gated, see Catalog::rescan).
                // Deliberately not limited to *entering* the tab: pressing
                // the tab you are already on is what a user reaches for
                // when they have just dropped a file in, and it is the
                // only gesture left that means "look again".
                // A click on Play while already on Play additionally
                // throws away the loaded bundle after the scan, even when
                // the selected paths did not change: the click is an
                // explicit reload from disk, including discarding staged
                // edits and rebuilding ROM/patch assets. Coming back to
                // Play from another tab only re-validates it, so the save
                // viewer/editor stays as it was left.
                // Settings doesn't read the scanners, so skip it there.
                // The Spectate tab fetches its list on the way in.
                if t == Tab::Spectate {
                    self.mark_live_matches_seen();
                    return self.refresh_live_list();
                }
                if !self.is_rescanning() {
                    if let Some(followup) = t.rescan_followup(from) {
                        return self.rescan_off_thread(followup);
                    }
                }
                iced::Task::none()
            }
            // Loadout strip interactions route to the shared
            // App-level Loadout — the tab never sees them.
            // Every dispatch below is followed by a Settings resend —
            // the netplay handler dedupes against the last-sent value
            // via `Settings: Eq`, so unchanged dispatches are free.
            Message::Play(tabs::play::Message::Loadout(m)) => {
                let task = self.update_loadout(m);
                iced::Task::batch([task, self.resend_settings_if_lobby()])
            }
            Message::StackChecked { seq, game, pick, revert, result } => {
                let result = result.lock().unwrap_or_else(|e| e.into_inner()).take();
                let task = self.finish_stack_check(seq, game, *pick, revert, result);
                iced::Task::batch([task, self.resend_settings_if_lobby()])
            }
            Message::Play(m) => {
                let task = self.update_play(m);
                iced::Task::batch([task, self.resend_settings_if_lobby()])
            }
            Message::Spectate(m) => {
                use tabs::spectate::Effect as E;
                match self.spectate.update(m) {
                    Some(E::Watch(code)) => return self.start_watch(code, String::new()),
                    Some(E::Refresh) => return self.refresh_live_list(),
                    Some(E::Copy(s)) => return iced::clipboard::write(s),
                    Some(E::SetDontAllow(v)) => self.config.spectate_dont_allow = v,
                    Some(E::SetPreset { with_password, preset }) => {
                        if with_password {
                            self.config.spectate_password_preset = preset;
                            self.config.spectate_password_shown = Some(crate::config::preset_shown(preset));
                        } else {
                            // A preset sets every toggle.
                            self.config.spectate_public_preset = preset;
                            self.config.spectate_public_shown =
                                Some(crate::config::preset_shown(preset) | crate::config::SHOWN_SAVED);
                        }
                    }
                    Some(E::SetHiddenNoise(v)) => {
                        self.config.spectate_hidden_noise = Some(v);
                        // A match being watched changes at once.
                        if let Some(follow) = self.live_follow.as_ref() {
                            follow.hiding.set_hidden_noise(v);
                        }
                    }
                    Some(E::SetShown { with_password, item, on }) => {
                        let shown = if with_password { self.config.spectate_password_shown() } else { self.config.spectate_shown() };
                        let shown = sango_match::spectator::normalize(if on { shown | item } else { shown & !item });
                        if with_password {
                            self.config.spectate_password_shown = Some(shown);
                        } else {
                            self.config.spectate_public_shown = Some(shown | crate::config::SHOWN_SAVED);
                        }
                    }
                    None => return iced::Task::none(),
                }
                self.persist_config();
                // A match being played: to its spectators, at once.
                self.send_spectator_settings_mid_match();
                // A lobby that is up sends the change to the peer.
                self.netplay.lobby.spectators = self.spectators_from_config();
                self.resend_settings_if_lobby()
            }
            Message::LiveTick => self.live_tick(false),
            Message::OpenSpectateLink(code) => {
                self.spectate.open_link(&code);
                self.tab = Tab::Spectate;
                // Not over a match being played or watched.
                if self.session.is_active() || self.pending_watch.is_some() {
                    return iced::Task::none();
                }
                let task = self.start_watch(code, String::new());
                iced::Task::batch([task, self.refresh_live_list()])
            }
            Message::OpenPlayLink(code) => self.open_play_link(code),
            Message::SpectateList(result) => self.take_live_list(result),
            Message::SpectatePortraits(portraits, hud) => {
                if let Some(portraits) = portraits {
                    self.spectate.set_portraits(portraits);
                }
                if let Some(hud) = hud {
                    self.spectate.set_hud(hud);
                }
                iced::Task::none()
            }
            Message::Patches(m) => self.update_patches(m),
            Message::PackageNote(m) => self.update_package_note(m),
            Message::Download(event) => {
                if self.downloads.apply(&event) {
                    self.update_patches(event.message)
                } else {
                    iced::Task::none()
                }
            }
            Message::DiscordTick => {
                self.handle_discord_tick();
                self.offer_update();
                iced::Task::none()
            }
            Message::Window(id, ev) => self.update_window(id, ev),
            Message::WindowScaleQueried { id, scale } => {
                sango_ui::widgets::set_window_scale(scale);
                // Cap how big the window can get dragged. A surface is
                // the window size in *physical* pixels, so on a wide
                // enough desktop a drag-resize can walk it past what
                // the GPU will configure — and that isn't an error the
                // app gets to handle, it's a panic from inside wgpu.
                // iced converts this cap back to physical with the
                // same `scale × ui_scale` it reports sizes with, so
                // what winit ends up enforcing is exactly
                // `MAX_SURFACE_SIZE` physical pixels — which stays the
                // right cap even if either scale changes later.
                let (min_w, min_h) = crate::window::min_size(true, self.config.ui_scale);
                let scale = (scale * self.config.ui_scale).max(0.01);
                let cap = crate::MAX_SURFACE_SIZE / scale;
                let max = iced::Size::new(cap.max(min_w), cap.max(min_h));
                iced::window::set_max_size(id, Some(max))
            }
            Message::WindowMaximizedQueried { size, maximized } => {
                if !maximized {
                    self.config.last_window_size = Some((size.width, size.height));
                }
                self.config.last_window_maximized = maximized;
                self.persist_config();
                iced::Task::none()
            }
            Message::Replays(m) => self.update_replays(m),
            Message::Settings(m) => self.update_settings(m),
            Message::Welcome(m) if self.shows_welcome() => self.update_welcome(m),
            Message::Welcome(_) => iced::Task::none(),
            Message::Session(m) => self.update_session(m),
            Message::Netplay(delivery) => self.update_netplay(delivery),
            Message::PvpSessionBuilt(ticket, slot) => {
                let Some(result) = slot.lock().unwrap().take() else {
                    return iced::Task::none();
                };
                self.finish_pvp_handoff(ticket, result)
            }
            // A package a lobby opponent uses may have just come in: the
            // verdict is looked at again (a no-op outside a lobby).
            Message::Rescanned(followup, succeeded) => {
                let task = self.finish_rescan(followup, succeeded);
                iced::Task::batch([task, self.resend_settings_if_lobby(), self.start_package_updates()])
            }
            Message::AutoScan => self.auto_scan(),
            Message::AutoScanned(succeeded, roms) => self.finish_auto_scan(succeeded, roms),
            Message::RefreshModList => self.refresh_mod_list(),
            Message::ModListRefreshed => {
                self.mod_list_refresh_in_flight = false;
                self.start_package_updates()
            }
            Message::RomCheckFinished(root, ready) => self.finish_rom_check(root, ready),
        }
    }

    fn needs_rom_preflight(&self, message: &Message) -> bool {
        use tabs::play::{loadout_strip::Message as L, Message as P};
        use tabs::replays::{ExportMessage as E, Message as R};
        use tabs::welcome::{Message as W, Page};
        if self.shows_welcome() {
            return self.config.shows_first_launch()
                && self.sf3_roms_ready()
                && self.rom_actions.is_empty()
                && !self.is_rescanning()
                && matches!(
                    (self.welcome.page, message),
                    (Page::Roms, Message::Welcome(W::Next))
                        | (Page::Nickname, Message::Welcome(W::Continue)),
                );
        }
        // A reorder of the stack already taken needs no new look at the
        // ROMs: waiting for one left the dropped row back in its old
        // place until the check came back.
        if let Message::Play(P::Loadout(L::SangoPatchPicked(stack))) = message {
            let mut next = stack.clone();
            let mut now = self.loadout.mods().to_vec();
            next.sort();
            now.sort();
            if next == now {
                return false;
            }
        }
        self.main_ready() && matches!(
            message,
            Message::Play(
                P::SearchPressed | P::Ready
                | P::Loadout(L::FamilySelected(_) | L::VersionSelected(_) | L::SaveSelected(_)
                    | L::DataFileSelected(_) | L::ModsChanged(_) | L::SangoPatchPicked(_))
            )
                | Message::Replays(R::Selected(_) | R::BuildSelected(_)
                    | R::Export(E::OpenPage(_) | E::Start { .. } | E::StartClip { .. }))
        )
    }
}

fn allowed_in_setup(message: &Message) -> bool {
    use tabs::replays::{ExportMessage as E, Message as R};
    matches!(
        message,
        Message::NoOp | Message::AnimTick | Message::SavePicturesBuilt { .. } | Message::SavePreviewBuilt(..) | Message::RegionAssetsWarmed | Message::Welcome(_) | Message::Rescanned(..)
            | Message::AutoScan | Message::AutoScanned(..) | Message::RefreshModList | Message::ModListRefreshed | Message::RomCheckFinished(..) | Message::Quit | Message::Exit
            | Message::Window(..) | Message::WindowMaximizedQueried { .. } | Message::WindowScaleQueried { .. }
            // The list fetched at start, for the Spectate tab's dot: it
            // can come back before the library scan is done.
            | Message::SpectateList(..)
            // And the portraits it started reading: dropped, they'd
            // never be read again.
            | Message::SpectatePortraits(..)
            // Answers to work started on the main screen before it went
            // (the first launch screen ticked on again, another data
            // folder picked): dropped, a download, an export or a
            // replay's numbers would show as under way for good.
            | Message::Download(..)
            | Message::Replays(
                R::StatsLoaded(..) | R::HpStatsPartial(..) | R::HpStatsLoaded(..) | R::PreviewLoaded(..)
                    | R::Export(E::Started { .. } | E::Progress { .. } | E::Finalizing(..) | E::Finished { .. })
            )
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hard_gate_blocks_tabs_and_deep_links_but_allows_rom_repair() {
        assert!(!allowed_in_setup(&Message::TabSelected(Tab::Settings)));
        assert!(!allowed_in_setup(&Message::TabSelected(Tab::Patches)));
        assert!(!allowed_in_setup(&Message::TabSelected(Tab::Replays)));
        assert!(!allowed_in_setup(&Message::OpenPlayLink("test".to_owned())));
        assert!(!allowed_in_setup(&Message::OpenSpectateLink("test".to_owned())));
        assert!(allowed_in_setup(&Message::Welcome(tabs::welcome::Message::RescanRoms)));
        assert!(allowed_in_setup(&Message::Welcome(tabs::welcome::Message::OpenRomsFolder)));
    }
}
