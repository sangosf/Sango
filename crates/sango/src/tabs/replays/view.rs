//! The Replays tab's view: the list on the left, the selected replay's
//! detail on the right.

use super::*;
use sweeten::widget::column;

impl ReplaysState {
    pub fn view<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        scanners: &'a Catalog,
        config: &'a config::Config,
        netplay_phase: &'a crate::netplay::Phase,
        downloads: &'a crate::library::download::Downloads,
        // The startup scan hasn't landed yet; until it does, an empty
        // list means "not read yet", not "no replays".
        scanning: bool,
    ) -> Element<'a, Message> {
        // Replay playback spawns an emulator session that would
        // conflict with an active netplay session. Disable the
        // Watch button anywhere the netplay phase isn't Idle —
        // user has to disconnect / dismiss the lobby first.
        let netplay_active = !matches!(netplay_phase, crate::netplay::Phase::Idle);
        // A match itself takes the window over, so only the lobby side
        // can show here; the App checks the match again when a render
        // starts.
        let export_blocked = export::netplay_blocks_export(netplay_phase, false);
        let replays_path = config.replays_path();
        // Read before the items, so cached row text is never tagged
        // with a newer scan than the one it was built from.
        let generation = scanners.replays.generation();
        let replays = scanners.replays.read();

        // The selected replay's Export page takes the tab's whole area,
        // in place of the filters, the list and the detail.
        if let Some(r) = self
            .export_page
            .as_ref()
            .filter(|p| self.selected.as_ref() == Some(*p))
            .and_then(|p| replays.iter().find(|r| &r.path == p))
        {
            return page::export_page(lang, r, self, config, export_blocked);
        }

        let top = self.filter_strip(lang, &replays);

        // Left list — AND of game + search + completeness filters.
        self.refresh_row_texts(lang, &replays_path, generation);
        let query = self.search.trim().to_lowercase();
        let filtered: Vec<&replays::ScannedReplay> = replays
            .iter()
            .filter(|r| self.matches_filters(lang, &replays_path, &query, r))
            .collect();
        let mut list = column![].spacing(2).padding([8, 0]);
        for (idx, r) in filtered.iter().enumerate() {
            list = list.push(self.replay_list_row(lang, r, idx));
        }
        // Say so where the rows would be: an empty pane here is
        // indistinguishable from a library with no replays in it, and
        // the scan is exactly the part that can take a while on a big
        // collection. Gated on the scan rather than on the list being
        // empty — the four scan phases publish as they finish, so a
        // half-scanned list is no more trustworthy than an empty one.
        let left_body: Element<'_, Message> = if scanning {
            container(
                text(t!(lang, "replays-scanning"))
                    .size(TEXT_BODY)
                    .style(widgets::muted_text_style),
            )
            .center(Fill)
            .into()
        } else {
            sango_ui::scroll_memory::remember_scroll(
                "replays-list",
                scrollable(sango_ui::widgets::scroll_snap(list)).style(widgets::chunky_scrollable).height(Fill),
            )
        };
        let list_pane = container(left_body).width(Fill).height(Fill).style(widgets::pane).round_clip();
        // The queue is its own pane under the list it was built from, and
        // only exists when something is in it — an empty bar would be a
        // standing reminder of a feature most sessions never touch.
        let left: Element<'_, Message> = match self.queue_strip(lang, &replays, netplay_active) {
            Some(strip) => column![list_pane, strip]
                .spacing(style::PANE_GAP)
                .width(Length::Fixed(360.0))
                .height(Fill)
                .into(),
            None => container(list_pane).width(Length::Fixed(360.0)).height(Fill).into(),
        };

        // Right panel: replay_detail returns a column of panes
        // when something is selected; the empty-state collapses to
        // a single centered pane. Widened (with a save to show), the
        // detail takes the list in and lays out the whole area below
        // the filter strip itself.
        let selected = self
            .selected
            .as_ref()
            .and_then(|sel_path| filtered.iter().find(|r| &r.path == sel_path));
        let wide = self.build_wide && (self.loaded.is_some() || self.opponent_loaded.is_some());
        let enter = self.detail_enter.progress(iced::time::Instant::now());
        let right: Element<'_, Message> = match selected {
            Some(r) if wide => {
                let detail = replay_detail(
                    lang,
                    r,
                    &replays_path,
                    self,
                    scanners,
                    netplay_active,
                    config.streamer_mode,
                    downloads,
                    Some(left),
                    enter,
                );
                return column![top, detail]
                    .spacing(style::PANE_GAP)
                    .padding(style::PANE_GAP)
                    .height(Fill)
                    .into();
            }
            Some(r) => replay_detail(
                lang,
                r,
                &replays_path,
                self,
                scanners,
                netplay_active,
                config.streamer_mode,
                downloads,
                None,
                enter,
            ),
            None => widgets::pane_prompt(t!(lang, "replays-select-prompt")),
        };

        widgets::top_split_pane(top, left, right)
    }
}
