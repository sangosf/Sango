//! The Play tab's view: the selector strip, the save viewer and editor,
//! and the netplay band at the bottom.

use super::*;
use sweeten::widget::column;

/// The netplay-side inputs the Play tab needs to render its bottom
/// band, bundled so [`State::view`] doesn't take the App's netplay
/// internals as loose positional arguments.
pub struct LobbyBandCtx<'a> {
    pub phase: &'a crate::netplay::Phase,
    pub lobby: &'a crate::netplay::LobbyState,
    /// Derived ready-ladder projection (who's committed / match
    /// starting), same per-frame vintage as `lobby`.
    pub ready: crate::netplay::ReadyView,
    /// True between "both sides exchanged StartMatch" and the PvP
    /// session taking over: the selector strip goes inert and the
    /// lobby shows its "Starting match…" chrome.
    pub handoff_pending: bool,
    /// Two-phase swap between the bottom bands (link-code strip ↔
    /// lobby), driven by the App (which sees the netplay phase
    /// flip): first half sinks + dissolves the outgoing band,
    /// second half rises the incoming one out of the page surface.
    pub swap: &'a crate::ui::anim::Transition,
    /// The lobby's last live state, frozen by the App on the
    /// frame the band left — the exiting band renders from
    /// this so the verdict (e.g. the failure banner) doesn't
    /// flash to the idle handshake line mid-dissolve.
    pub exit_snapshot: Option<&'a (
        crate::netplay::Phase,
        crate::netplay::LobbyState,
        crate::netplay::ReadyView,
    )>,
}

impl State {
    pub fn view<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        scanners: &'a Catalog,
        loadout: &'a Selection,
        loaded: Option<&'a selection::LoadedSave>,
        // The pick's save is still being built: `loaded` is an earlier
        // pick's (or none), so nothing plays it.
        save_loading: bool,
        streamer_mode: bool,
        config: &'a config::Config,
        downloads: &'a crate::library::download::Downloads,
        // The startup scan hasn't landed yet, so empty scanners mean
        // "not read yet" rather than "nothing installed".
        scanning: bool,
        band: LobbyBandCtx<'a>,
    ) -> Element<'a, Message> {
        let now = iced::time::Instant::now();
        let mut save_body = self.body(
            lang,
            scanners,
            loadout,
            loaded,
            save_loading,
            streamer_mode,
            config,
            downloads,
            scanning,
            band.phase,
        );
        // A family switch replaces the entire bottom of the tab, so
        // the whole pane glides in (the App starts `save_body_enter`
        // when `loadout.family()` flips); save switches within the
        // family animate inside the save view instead.
        if let Some(p) = self.save_body_enter.progress(now) {
            save_body = crate::ui::anim::slide_in(save_body, p, iced::Vector::new(0.0, 20.0));
        }

        // Selector strip + save-view body live inside a single
        // PANE_GAP-padded column so every pane in that area shares
        // the same inset from the window edges and gap from one
        // another. The hud_scanline_bottom + bottom band sit OUTSIDE
        // that padding so they remain edge-to-edge bottom bars.
        // The strip goes inert during the handoff window: the PvP
        // session is being built from the committed state and
        // selection changes would only confuse.
        //
        // It's absent entirely until the startup scan lands: there is
        // nothing to select from yet, so the pickers would offer empty
        // lists and then have the restored selection replace them under
        // the user. The scanning card holds the pane on its own.
        let mut inner = column![].spacing(style::PANE_GAP).padding(style::PANE_GAP).height(Fill);
        if !scanning {
            inner = inner.push(self.selector_strip(lang, scanners, loadout, config, band.handoff_pending));
        }
        let inner = inner.push(save_body);

        let mut col = column![].width(Fill).height(Fill);
        col = col.push(inner);
        // While a netplay attempt is in flight (Connecting /
        // Negotiating / Lobby, sticky Failed, handoff) the lobby IS
        // the bottom band — it carries the versus cards, match
        // settings, and the verdict/cancel/ready chrome, while the
        // save view above stays visible. Otherwise the normal bottom
        // strip handles the link code and Search button.
        //
        // The swap between them is a two-phase morph on
        // `bottom_swap`'s unified timeline: the outgoing band sinks
        // while dissolving into the page surface, then the incoming
        // one rises out of it — so the code strip reads as turning
        // into the lobby and back, rather than one vanishing and the
        // other arriving. The bottom HUD scanline is grouped into the
        // moving band so it rides the motion instead of staying
        // pinned above it.
        let (render_lobby, swap) = crate::ui::anim::swap_phase(band.swap, now);
        let bottom: Element<'a, Message> = if render_lobby {
            // While the band is on its way OUT, the live phase has
            // already gone Idle (and the lobby may be wiped) — use
            // the snapshot the App froze on the band's last live
            // frame so the verdict doesn't flash mid-dissolve.
            let (band_phase, band_lobby, band_ready) = if !band.swap.shown() {
                band.exit_snapshot
                    .map(|(p, l, r)| (p, l, *r))
                    .unwrap_or((band.phase, band.lobby, band.ready))
            } else {
                (band.phase, band.lobby, band.ready)
            };
            // Synthesize the local side's Settings from the current
            // loadout so the "You" slot fills in immediately —
            // pre-Lobby phases haven't populated `lobby.local` yet,
            // but everything it needs is already on hand locally.
            // Use the same lobby state as the cards, including the exit
            // snapshot, so the indicators stay stable through the swap.
            let local_fallback = loadout_strip::local_settings(loadout, config, band_lobby);
            lobby::Lobby {
                lang,
                state: band_lobby,
                ready: band_ready,
                phase: band_phase,
                local_game: loadout.game(),
                scanners,
                has_save: loadout.is_playable() && !save_loading,
                local_fallback,
                streamer_mode,
                handoff_pending: band.handoff_pending,
                frame_delay: config.frame_delay,
                sf3_direct_input: config.sf3_direct_input,
                downloads,
            }
            .view()
        } else {
            // What keeps the save from being saved keeps it from a
            // match too (the game wouldn't start with it).
            let blocking = loaded.map(|l| l.editor.blocking_errors(lang, l)).unwrap_or_default();
            // Matches need both versions of the region (either player
            // may pick either one): without the other, say which and
            // where it goes.
            let pair_missing = loadout.game().and_then(|game| scanners.region_partner_missing(game)).map(|other| {
                t!(
                    lang,
                    "play-search-pair-missing",
                    game = crate::library::game::display_name(lang, other),
                    folder = config.roms_path().display().to_string()
                )
            });
            self.bottom_strip(lang, streamer_mode, blocking, pair_missing, save_loading)
        };
        let mut group: Element<'a, Message> = column![widgets::hud_scanline_bottom(), bottom].width(Fill).into();
        if let Some(phase) = swap {
            let dist = if render_lobby { 48.0 } else { 24.0 };
            group =
                crate::ui::anim::swap_transform(group, phase, iced::Vector::new(0.0, dist), |theme: &iced::Theme| {
                    theme.palette().background
                });
        }
        col = col.push(group);
        col.into()
    }

    /// Picks between the save view, an empty-state hint, or a "pick a
    /// save" hint based on what the user has installed and selected.
    fn body<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        scanners: &'a Catalog,
        loadout: &'a Selection,
        loaded: Option<&'a selection::LoadedSave>,
        save_loading: bool,
        streamer_mode: bool,
        config: &'a config::Config,
        downloads: &'a crate::library::download::Downloads,
        scanning: bool,
        netplay_phase: &'a crate::netplay::Phase,
    ) -> Element<'a, Message> {
        // The startup scan is still running. Gated on the scan itself,
        // not on any one scanner being empty: the four phases publish as
        // they finish, so between ROMs landing and saves landing an
        // emptiness test reads as "you own games but no saves" — and
        // with the strip hidden there'd be nothing on screen to fix it
        // with. One state until the whole scan is in. Same card shape as
        // the empty states below, so landing on the real one doesn't
        // move anything.
        if scanning {
            return empty_state_card(
                t!(lang, "empty-scanning-title"),
                vec![t!(lang, "empty-scanning-body")],
                None,
            );
        }
        // No ROMs at all: explain where to put them.
        if scanners.roms.read().is_empty() {
            let roms_path = config.roms_path();
            return empty_state_card(
                t!(lang, "empty-no-roms-title"),
                vec![t!(lang, "empty-no-roms-body"), roms_path.display().to_string()],
                Some((t!(lang, "save-open-folder"), roms_path)),
            );
        }
        // Family selected but no save files anywhere in it.
        if let Some(family) = loadout.family() {
            let saves = scanners.saves.read();
            let has_saves =
                game::games_in_family(family).any(|g| saves.get(&g).map(|v| !v.is_empty()).unwrap_or(false));
            if !has_saves && loadout.save().is_none() {
                let saves_path = config.saves_path();
                return empty_state_card(
                    t!(lang, "empty-no-saves-title"),
                    vec![t!(lang, "empty-no-saves-body"), saves_path.display().to_string()],
                    Some((t!(lang, "save-open-folder"), saves_path)),
                );
            }
        }
        // The Patches Selection screen takes the save view's place.
        if self.patches_open && loadout.game().is_some() {
            return patches_screen::view(loadout, lang, self.mods_error.as_ref(), downloads).map(Message::Loadout);
        }
        // The picked DATA file of the save is empty: nothing to show.
        if loaded.is_none() {
            if let Some(files) = loadout_strip::data_files(loadout, scanners, config).filter(|f| !f.picked_reads()) {
                return empty_state_card(
                    t!(lang, "empty-data-slot-title", data = files.option(files.picked).to_string()),
                    vec![t!(lang, "empty-data-slot-body")],
                    None,
                );
            }
        }
        self.save_editor(lang, loaded, save_loading, streamer_mode, netplay_phase)
    }

    fn selector_strip<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        scanners: &'a Catalog,
        loadout: &'a Selection,
        config: &'a config::Config,
        inert: bool,
    ) -> Element<'a, Message> {
        // Inert during the PvP handoff window — the loadout pickers
        // reroute to Noop so a mid-spawn selection change can't
        // contradict the committed state, without the strip changing
        // shape.
        let gate = move |m: loadout_strip::Message| if inert { Message::Noop } else { Message::Loadout(m) };
        let game_row: Element<'a, Message> =
            loadout_strip::game_row(loadout, lang, scanners, config, self.patches_open).map(gate);
        // Why the last Mod or Patch pick was refused, or why the current
        // stack no longer builds.
        let mods_problem: Option<Element<'a, Message>> = self
            .mods_error
            .as_ref()
            .map(|error| mods_problem_text(lang, error))
            .or_else(|| {
                loadout.game().and_then(|game| crate::library::mods::problem(game, loadout.mods()))
                    .map(|error| mods_problem_text(lang, &error))
            })
            .map(|problem| {
                row![
                    lucide_icons::Icon::AlertTriangle
                        .widget()
                        .size(crate::ui::style::TEXT_CAPTION)
                        .style(widgets::danger_text_style),
                    text(problem)
                        .size(crate::ui::style::TEXT_CAPTION)
                        .style(widgets::danger_text_style),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into()
            });
        let mut save_picker: Element<'a, Message> =
            loadout_strip::save_picker(loadout, lang, scanners, config).map(gate);
        // A dump with more than one file gets its file picker beside it.
        if let Some(files) = loadout_strip::data_file_picker(loadout, scanners, config) {
            save_picker = row![save_picker, files.map(gate)]
                .spacing(8)
                .width(Length::Fill)
                .align_y(Alignment::Center)
                .into();
        }
        let save_row = self.save_action_row(lang, scanners, loadout, config, save_picker);

        container(column![game_row].push_maybe(mods_problem).push(save_row).spacing(6))
            .padding(style::PANE_PADDING)
            .width(Fill)
            .style(widgets::pane)
            .into()
    }

    fn save_editor<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        loaded: Option<&'a selection::LoadedSave>,
        save_loading: bool,
        streamer_mode: bool,
        netplay_phase: &'a crate::netplay::Phase,
    ) -> Element<'a, Message> {
        let playable = matches!(netplay_phase, crate::netplay::Phase::Idle);
        let Some(loaded) = loaded else {
            // The first save comes in a moment: nothing in its place.
            if save_loading {
                return container(text("")).center(Fill).into();
            }
            return container(text(t!(lang, "play-no-selection")).size(TEXT_BODY))
                .center(Fill)
                .into();
        };
        // Play button is the singleplayer entry point — disabled
        // whenever a netplay attempt is anywhere in flight so it
        // can't fight with the lobby for the same save/emulator slot,
        // and while the editor shown is an earlier pick's.
        let play_button = Some(playable && !save_loading);
        loaded
            .editor
            .view(
                lang,
                loaded,
                streamer_mode,
                play_button,
                None,
                true,
                // The save editor is always available (no longer experimental).
                true,
            )
            .map(Message::SaveEditor)
    }

    /// The idle bottom band with the link-code input and Search button.
    /// An empty input searches with the shared code. Streamer mode masks
    /// the input so typed and pasted codes stay hidden.
    ///
    /// `blocking` is what keeps the loaded save from being saved (see
    /// `SaveEditor::blocking_errors`): while there is any, Search is
    /// greyed out and hovering it lists why. It's greyed out too while
    /// the pick's save is still being built (`save_loading`), as what
    /// keeps it from a match isn't known yet.
    fn bottom_strip<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        streamer_mode: bool,
        blocking: Vec<String>,
        pair_missing: Option<String>,
        save_loading: bool,
    ) -> Element<'a, Message> {
        const BOTTOM_SIZE: f32 = 15.0;
        const BOTTOM_PAD: [f32; 2] = [10.0, 16.0];
        const BOTTOM_CTA_PAD: [f32; 2] = [10.0, 22.0];
        let can_submit = self.debug_search()
            || (blocking.is_empty() && pair_missing.is_none() && !save_loading && self.search_link_ident().is_some());
        let search_button: Element<'a, Message> = {
            let label = row![
                Icon::UserSearch.widget().size(BOTTOM_SIZE),
                text(t!(lang, "play-search")).size(BOTTOM_SIZE),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            let mut btn = button(label)
                .padding(BOTTOM_CTA_PAD)
                .height(Length::Fixed(crate::ui::style::BAR_CONTROL_HEIGHT))
                .style(|theme: &iced::Theme, status| ready_button_style(theme, status, ReadyPalette::Idle));
            if can_submit {
                btn = btn.on_press(Message::SearchPressed);
            }
            if self.debug_search() || (blocking.is_empty() && pair_missing.is_none()) {
                btn.into()
            } else {
                let mut reasons = Vec::new();
                if let Some(why) = pair_missing {
                    reasons.push(why);
                }
                if !blocking.is_empty() {
                    reasons.push(t!(lang, "play-fight-blocked"));
                    reasons.extend(blocking.iter().map(|e| format!("• {e}")));
                }
                iced::widget::tooltip(
                    btn,
                    widgets::tooltip_bubble(reasons.join("\n")),
                    iced::widget::tooltip::Position::Top,
                )
                .gap(4)
                .into()
            }
        };
        // Link-code input fills all the slack to the left of the
        // Search button. text_input doesn't expose a `.height()` method,
        // so we wrap it in a fixed-height container to match the
        // surrounding controls.
        let link_input: Element<'a, Message> = container(
            text_input(&t!(lang, "play-link-code"), &self.link_code)
                .secure(streamer_mode)
                .on_input(Message::LinkCodeChanged)
                .on_submit_maybe(can_submit.then_some(Message::SearchPressed))
                .size(BOTTOM_SIZE)
                .padding(BOTTOM_PAD)
                .width(Length::Fill)
                .style(widgets::chunky_text_input),
        )
        .height(Length::Fixed(crate::ui::style::BAR_CONTROL_HEIGHT))
        .width(Length::Fill)
        .into();

        container(
            row![link_input, search_button]
                .spacing(10)
                .align_y(Alignment::Center)
                .padding([10, 8]),
        )
        .width(Fill)
        .style(widgets::hud_bar)
        .into()
    }
}

// ---------- Save-action form helpers ----------

/// Centered card used for the no-roms / no-saves hints. Title is
/// rendered larger, body lines stack underneath in muted text.
/// When `folder` is provided, appends an "Open Folder" button —
/// usually the same path as the body's last line, so the user
/// can click straight through instead of copy-pasting it into
/// their file manager.
fn empty_state_card(
    title: String,
    body_lines: Vec<String>,
    open_folder: Option<(String, std::path::PathBuf)>,
) -> Element<'static, Message> {
    let mut col = column![
        // Lucide "info" glyph sized up so the card has a clear
        // visual anchor — without it the empty state was just a
        // floating title + paragraph, which read as a flash of
        // text rather than a deliberate placeholder.
        Icon::Info.widget().size(28.0),
        text(title).size(TEXT_TITLE),
    ]
    .spacing(10)
    .align_x(Alignment::Center);
    for line in body_lines {
        col = col.push(text(line).size(TEXT_CAPTION).style(widgets::muted_text_style));
    }
    if let Some((label, path)) = open_folder {
        col = col.push(Space::new().height(4)).push(widgets::labeled_icon_button(
            Icon::Folder,
            label,
            Message::OpenSavesFolder(path),
            STANDARD_PADDING,
            widgets::neutral,
        ));
    }
    container(container(col.padding(28).max_width(520)).style(widgets::panel))
        .padding(24)
        .center(Fill)
        .into()
}
