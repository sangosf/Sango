//! How the Replays tab handles its messages: filters, selection, and
//! the preview, stats and builds as they arrive.

use super::*;

impl ReplaysState {
    /// Apply a tab message. Pure UI-state mutations happen
    /// in-place; anything that needs the App's collaborators
    /// (clipboard, file dialog, session host, …) is bubbled up
    /// as a single optional [`Effect`].
    pub fn update(&mut self, msg: Message, config: &config::Config) -> Option<Effect> {
        match msg {
            Message::GameFilterSelected(pair) => {
                self.game_filter = pair;
                // Filter change can hide the current selection;
                // drop the cached OpenSave so the next interaction
                // doesn't show a now-filtered-out detail panel.
                self.clear_selection();
                None
            }
            Message::DateFilterSelected(d) => {
                self.date_filter = d;
                // Same rule as the game dropdown: a coarse filter
                // change drops the selection.
                self.clear_selection();
                None
            }
            Message::SearchChanged(s) => {
                // Don't clear the selection on every keystroke —
                // the user might be refining the search while
                // keeping a replay open. The view simply omits
                // the detail panel when the selected path no
                // longer matches the current filtered list.
                self.search = s;
                None
            }
            Message::ShowIncompleteToggled(v) => {
                // Same rule as the search box: don't clear the
                // selection — the user might have an incomplete
                // replay open while toggling. The detail panel
                // re-checks membership itself, so a now-filtered-
                // out selection just hides the right column.
                self.show_incomplete = v;
                None
            }
            Message::RevealChart => {
                self.revealed = self.selected.clone();
                None
            }
            Message::Enqueue(p) => {
                self.queue.push(p);
                None
            }
            Message::Dequeue(i) => {
                if i < self.queue.len() {
                    self.queue.remove(i);
                }
                None
            }
            Message::ClearQueue => {
                self.queue.clear();
                None
            }
            Message::PlayQueue => {
                // Popping here (rather than letting the App do it) keeps the
                // queue meaning "after this one" no matter which way playback
                // started.
                if self.queue.is_empty() {
                    None
                } else {
                    Some(Effect::Watch(self.queue.remove(0)))
                }
            }
            Message::Selected(p) => {
                let builds = self.loaded_cache_path.as_ref() != Some(&p);
                let stats = !self.hp_charts.contains_key(&p) && !self.hp_pending.contains(&p);
                if !builds && !stats {
                    self.pending_selection = None;
                    return self.select(
                        p,
                        ReplayPreview {
                            builds: None,
                            stats: None,
                        },
                    );
                }
                self.pending_selection = Some(p.clone());
                Some(Effect::LoadPreview { replay: p, builds })
            }
            Message::PreviewLoaded(p, slot) => {
                // A newer click, or a filter change, has moved on.
                if self.pending_selection.as_ref() != Some(&p) {
                    return None;
                }
                self.pending_selection = None;
                let preview = slot.lock().unwrap().take().unwrap_or(ReplayPreview {
                    builds: Some(Err(anyhow::anyhow!("replay preview worker failed"))),
                    stats: None,
                });
                self.select(p, preview)
            }
            Message::BuildSelected(side) => {
                let available = match side {
                    BuildSide::You => self.loaded.is_some(),
                    BuildSide::Opponent => self.opponent_loaded.is_some(),
                };
                if available && self.viewed_build != side {
                    self.viewed_build = side;
                    let data = match side {
                        BuildSide::You => self.loaded.as_mut(),
                        BuildSide::Opponent => self.opponent_loaded.as_mut(),
                    }
                    .expect("availability checked above");
                    data.editor.restart_view_entrance(data.state.as_mut());
                }
                None
            }
            Message::ToggleHpGraph => {
                self.hp_hidden = !self.hp_hidden;
                None
            }
            Message::RevealReplay(p) => Some(Effect::RevealPath(p)),
            Message::Watch(p) => Some(Effect::Watch(p)),
            Message::CancelDownload(key) => Some(Effect::CancelDownload(key)),
            Message::SaveEditor(side, msg) => {
                // Clipboard outcomes need the App's clipboard collaborator
                // — bubble them up as Effects. Anything else gets folded
                // into save_editor-internal state and surfaces as a generic
                // SaveEditorTask (currently used for the scroll-to-top snap
                // on a tab change). Edit/Play outcomes can't fire here:
                // the replay save view renders read-only.
                let data = match side {
                    BuildSide::You => self.loaded.as_mut(),
                    BuildSide::Opponent => self.opponent_loaded.as_mut(),
                }?;
                let (sv_task, outcome) = data.editor.update(&config.language, data, &*msg);
                match outcome {
                    Some(sango_gamesupport::SaveEditorEvent::CopyText(s)) => Some(Effect::CopyText(s)),
                    Some(sango_gamesupport::SaveEditorEvent::CopyHtml { text, html }) => {
                        Some(Effect::CopyHtml { text, html })
                    }
                    Some(sango_gamesupport::SaveEditorEvent::CopyImage(img)) => Some(Effect::CopyImage(img)),
                    Some(sango_gamesupport::SaveEditorEvent::Widen) => {
                        self.build_wide = !self.build_wide;
                        None
                    }
                    Some(_) => None,
                    None => Some(Effect::SaveEditorTask(
                        sv_task.map(move |msg| Message::SaveEditor(side, msg)),
                    )),
                }
            }
            Message::Export(m) => self.update_export(m, config),
            Message::StatsLoaded(path, s) => {
                self.stats.insert(path, s);
                None
            }
            Message::HpStatsPartial(path, partial) => {
                // Live preview: the in-flight analysis renders as a chart
                // that gains a round each time the fold crosses a
                // boundary. Selected-only, like `HpStatsLoaded` — chip
                // names resolve through the selected replay's OpenSave.
                if self.selected.as_ref() == Some(&path) {
                    self.adopt_stats(path, &partial, false);
                }
                None
            }
            Message::HpStatsLoaded(path, stats) => {
                self.hp_pending.remove(&path);
                // The round count is the analysis's to report, and the
                // list row was built before there was one — so fill it
                // in whatever the selection has moved on to, or the
                // caption stays short until the next rescan.
                if let (Some(stats), Some(row)) = (stats.as_ref(), self.stats.get_mut(&path)) {
                    row.round_count = Some(stats.rounds.len() as u32);
                }
                match stats {
                    // Chip beads bake names through the selected replay's
                    // OpenSave; if the user has moved on to another replay by
                    // the time the analysis lands, drop the result rather
                    // than resolving through the wrong game's chip table —
                    // the analysis already wrote the sidecar, so
                    // re-selecting rebuilds the chart straight from disk.
                    Some(stats) if self.selected.as_ref() == Some(&path) => {
                        self.adopt_stats(path, &stats, true);
                    }
                    // Deselected or failed: also drop any live-preview chart
                    // so a later focus rebuilds from the sidecar (or retries
                    // the analysis) instead of showing a stale partial.
                    _ => {
                        self.hp_charts.remove(&path);
                    }
                }
                None
            }
            Message::NoOp => None,
        }
    }

    fn clear_selection(&mut self) {
        self.selected = None;
        self.export_page = None;
        self.pending_selection = None;
        self.loaded = None;
        self.opponent_loaded = None;
        self.viewed_build = BuildSide::You;
        self.loaded_cache_path = None;
        self.loaded_total_ticks = None;
        self.sweep_idle_entries();
    }

    /// Move the selection to `p`, with whatever its [`ReplayPreview`]
    /// loaded.
    fn select(&mut self, p: std::path::PathBuf, preview: ReplayPreview) -> Option<Effect> {
        if self.selected.as_ref() != Some(&p) {
            self.detail_enter.start(iced::time::Instant::now());
            // The Export page is the replay's own; another replay's
            // selection opens on its detail.
            self.export_page = None;
            self.viewed_build = BuildSide::You;
            // Moving off a replay re-masks it, so coming back to one
            // that was unmasked earlier doesn't put its chart straight
            // back on the stream.
            self.revealed = None;
        }
        self.selected = Some(p.clone());
        if let Some(builds) = preview.builds {
            self.adopt_builds(&p, builds);
        }
        self.sweep_idle_entries();
        // A chart from earlier in the session is kept as it is —
        // but the fresh selection cleared this replay's export
        // mask, so re-seat it from what that chart's analysis
        // found. Without this a second visit would silently lose
        // the round selector.
        if let Some(rounds) = self.hp_charts.get(&p).filter(|c| c.complete).map(|c| c.rounds.len()) {
            self.per.entry(p.clone()).or_default().rounds = vec![true; rounds.max(1)];
        }
        // First focus builds the replay's match stats: take the
        // sidecar (cheap; e.g. written at match teardown, or by a
        // previous focus), and only re-simulate when there isn't
        // one. Failures clear `hp_pending` via the result message,
        // so a later focus retries.
        if !self.hp_charts.contains_key(&p) && !self.hp_pending.contains(&p) {
            if let Some(stats) = preview.stats {
                // The builds above already point at this replay, so
                // chip beads get the right names.
                self.adopt_stats(p.clone(), &stats, true);
            } else {
                // Seed an empty chart so the pane has its frame
                // from the start; the analysis fills it in a
                // round at a time.
                self.adopt_stats(p.clone(), &Default::default(), false);
                self.hp_pending.insert(p.clone());
                return Some(Effect::AnalyzeReplay(p));
            }
        }
        None
    }

    /// Take a replay's stats: cook them into the chart, and — only once
    /// the analysis is `complete` — size that replay's export round mask
    /// from them.
    ///
    /// The mask waits because it decides what gets written: sizing it
    /// from a fold that has found two of three rounds would offer "round
    /// 2" as a checkbox and then render rounds 2 AND 3 under it, with
    /// nothing on screen saying so. The chart has no such problem — a
    /// missing round is a missing segment — so it draws throughout.
    fn adopt_stats(&mut self, path: std::path::PathBuf, stats: &sango_match::analysis::MatchStats, complete: bool) {
        if complete {
            // One mask slot per export section: the rounds, plus the
            // setup section when the recording opens on one.
            let sections = (stats.rounds.len() + stats.has_setup() as usize).max(1);
            self.per.entry(path.clone()).or_default().rounds = vec![true; sections];
            // The lazy stats worker ran before this analysis existed, so
            // its row has no round count. Fill it in now rather than
            // leaving the caption short until the next rescan.
            if let Some(row) = self.stats.get_mut(&path) {
                row.round_count = Some(stats.rounds.len() as u32);
            }
        }
        self.hp_charts.insert(
            path,
            HpChart::new(
                stats,
                [self.loaded.as_ref(), self.opponent_loaded.as_ref()],
                self.loaded_total_ticks,
                complete,
            ),
        );
    }

    /// Take the selected replay's freshly loaded builds. Cache only once
    /// both sides are available; a side whose ROM arrives after a rescan
    /// can then be retried by reselecting it.
    fn adopt_builds(&mut self, path: &std::path::Path, builds: anyhow::Result<ReplayBuilds>) {
        match builds {
            Ok(builds) => {
                self.loaded = builds.local;
                self.opponent_loaded = builds.opponent;
                if self.loaded.is_none() && self.opponent_loaded.is_some() {
                    self.viewed_build = BuildSide::Opponent;
                }
                self.loaded_cache_path =
                    (self.loaded.is_some() && self.opponent_loaded.is_some()).then(|| path.to_path_buf());
                self.loaded_total_ticks = Some(builds.total_ticks);
            }
            Err(e) => {
                log::warn!("replay save preview failed: {e}");
                self.loaded = None;
                self.opponent_loaded = None;
                self.loaded_cache_path = None;
                self.loaded_total_ticks = None;
            }
        }
        // The rounds are the analysis's to say, not the file's: a fresh
        // selection starts with no mask, and `adopt_stats` fills one in
        // when this replay's stats land.
        self.per.entry(path.to_path_buf()).or_default().rounds.clear();
    }
}
