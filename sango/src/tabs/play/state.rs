//! The Play tab's [`State`] and how it handles its messages.

use super::*;

// ---------- Play tab state ----------

pub struct State {
    pub(super) link_code: String,
    /// Inline state for the save-management actions (rename / delete).
    pub(super) save_action: SaveAction,
    /// Entrance glide for the whole save-view pane under the selector
    /// strip, played by the App when the *family* changes — a family
    /// switch replaces the entire bottom of the tab. A save switch
    /// within the family plays the smaller entrance the save view
    /// itself owns instead, which only moves the panes under its
    /// sub-tab strip.
    pub(super) save_body_enter: crate::ui::anim::Enter,
    /// Fade-through swap for the save-action row: the picker row
    /// morphs into whichever rename / delete / create form opens
    /// ([`State::save_action`]) and back.
    pub(super) save_form: crate::ui::anim::Transition,
    /// The form that was open before `save_action` reset to
    /// `None`, frozen so the swap's exit half has something to
    /// render (the live form — including the rename draft — is
    /// already gone).
    pub(super) save_action_exit: SaveAction,
    /// Why the last Mods & Patches pick was refused, until the next one.
    pub(super) mods_error: Option<crate::library::mods::Error>,
    /// The Patches Selection screen is showing in the save view's place.
    pub(super) patches_open: bool,
    /// The logo was clicked 7 times: the next Search of "debug" shows or
    /// hides the Debug tab instead of searching.
    pub(super) debug_armed: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            link_code: String::new(),
            save_action: SaveAction::None,
            save_body_enter: crate::ui::anim::Enter::default(),
            save_form: crate::ui::anim::Transition::swap(false),
            save_action_exit: SaveAction::None,
            mods_error: None,
            patches_open: false,
            debug_armed: false,
        }
    }
}

impl State {
    /// Open or close the Patches Selection screen.
    pub fn toggle_patches_screen(&mut self) {
        self.patches_open = !self.patches_open;
        self.mods_error = None;
    }

    /// Record why a Mods & Patches pick was refused (`None` once one
    /// goes through).
    pub fn set_mods_error(&mut self, error: Option<crate::library::mods::Error>) {
        self.mods_error = error;
    }

    /// Apply a tab message. See [`crate::tabs::replays::Effect`]
    /// for the side-effect surface convention.
    pub fn update(
        &mut self,
        msg: Message,
        scanners: &Catalog,
        config: &config::Config,
        loaded: Option<&mut selection::LoadedSave>,
        loadout: &Selection,
    ) -> Option<Effect> {
        let action_before = self.save_action.clone();
        let effect = self.update_inner(msg, scanners, config, loaded, loadout);
        let now = iced::time::Instant::now();
        // Freeze the closing form (with its draft) for the
        // save-action swap's exit half to render.
        if self.save_action == SaveAction::None && action_before != SaveAction::None {
            self.save_action_exit = action_before;
        }
        self.save_form.set(self.save_action != SaveAction::None, now);
        effect
    }

    pub(super) fn search_link_ident(&self) -> Option<crate::netplay::LinkIdent> {
        let code = self.link_code.trim();
        let code = if code.is_empty() { "sango" } else { code };
        crate::netplay::LinkIdent::parse(code)
    }

    /// Arm the Debug tab switch (the logo was clicked 7 times).
    pub fn arm_debug(&mut self) {
        self.debug_armed = true;
    }

    /// Search would show or hide the Debug tab instead of searching.
    pub(super) fn debug_search(&self) -> bool {
        self.debug_armed && self.link_code.trim() == "debug"
    }

    /// Prefill the link-code input from an external source — the CLI
    /// `Join <code>` argument or a Discord join secret.
    pub fn adopt_link_code(&mut self, code: String) {
        self.link_code = code;
    }

    /// Play the family-switch entrance: a family change replaces the
    /// entire bottom of the tab, so the whole save-view pane under the
    /// selector strip glides in.
    pub fn animate_family_switch(&mut self, now: iced::time::Instant) {
        self.save_body_enter.start(now);
    }

    fn update_inner(
        &mut self,
        msg: Message,
        scanners: &Catalog,
        config: &config::Config,
        loaded: Option<&mut selection::LoadedSave>,
        loadout: &Selection,
    ) -> Option<Effect> {
        match msg {
            // Routed to the shared Selection at App level before this
            // dispatch is reached.
            Message::Loadout(_) => None,
            // A play link pasted whole (`sango://play/...` or its
            // https://sango.f-00.xyz/play/... page): its link code.
            Message::LinkCodeChanged(s) if crate::spectate_link::parse_play(&s).is_some() => {
                self.link_code = crate::spectate_link::parse_play(&s).unwrap_or_default();
                None
            }
            Message::LinkCodeChanged(s) => {
                // Direct-TCP commands (/host, /connect) need slashes,
                // spaces, dots, colons, brackets — pass them through.
                // Link codes are lowercased as typed: matchmaking is
                // case-sensitive, so this keeps a code read aloud or
                // retyped from a screenshot from missing its lobby.
                // Codes stop at MAX_LINK_CODE_LEN; a command keeps the
                // room an address needs.
                self.link_code = if s.starts_with('/') {
                    s.chars().take(100).collect()
                } else {
                    s.chars()
                        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
                        .map(|c| c.to_ascii_lowercase())
                        .take(crate::spectate_link::MAX_LINK_CODE_LEN)
                        .collect()
                };
                None
            }
            Message::CopyText(s) => {
                // The lobby's copy-link-code button is the only
                // sender — light its "Copied!" flash as the text
                // heads for the clipboard.
                crate::ui::copy_feedback::flash(lobby::LINK_CODE_FLASH_KEY);
                Some(Effect::CopyText(s))
            }
            Message::SearchPressed if self.debug_search() => {
                self.debug_armed = false;
                self.link_code.clear();
                Some(Effect::ToggleDebugTab)
            }
            Message::SearchPressed => self.search_link_ident().map(Effect::Connect),
            Message::Noop => None,
            Message::Disconnect => Some(Effect::Disconnect),
            Message::SetMatchType(mt) => Some(Effect::SetMatchType(mt)),
            Message::SetFrameDelay(d) => Some(Effect::SetFrameDelay(d)),
            Message::SetBlindSetup(v) => Some(Effect::SetBlindSetup(v)),
            Message::SetDontAllowSpectators(v) => Some(Effect::SetDontAllowSpectators(v)),
            Message::Ready => Some(Effect::ReadyWithSave),
            Message::Unready => Some(Effect::Unready),
            Message::SaveEditor(msg) => {
                // `ui.update` folds the message into save-view state —
                // staging edits straight into the loaded data — and
                // hands back what's left for the App: clipboard copies,
                // launches, the committed SRAM. Everything else flows
                // through as a generic save-view-internal task.
                let data = loaded?;
                let (sv_task, outcome) = data.editor.update(&config.language, data, &*msg);
                match outcome {
                    Some(sango_gamesupport::SaveEditorEvent::CopyText(s)) => Some(Effect::CopyText(s)),
                    Some(sango_gamesupport::SaveEditorEvent::CopyHtml { text, html }) => {
                        Some(Effect::CopyHtml { text, html })
                    }
                    Some(sango_gamesupport::SaveEditorEvent::CopyImage(img)) => Some(Effect::CopyImage(img)),
                    Some(sango_gamesupport::SaveEditorEvent::Play) => Some(Effect::StartSinglePlayer),
                    Some(sango_gamesupport::SaveEditorEvent::Training) => Some(Effect::StartTraining),
                    Some(sango_gamesupport::SaveEditorEvent::Commit { sram }) => Some(Effect::SaveEditCommit { sram }),
                    Some(sango_gamesupport::SaveEditorEvent::Cancel) => Some(Effect::SaveEditCancel),
                    // The Play tab renders no widen button.
                    Some(sango_gamesupport::SaveEditorEvent::Widen) => None,
                    None => Some(Effect::SaveEditorTask(sv_task.map(Message::SaveEditor))),
                }
            }
            m @ (Message::SaveOpenFolder
            | Message::OpenSavesFolder(_)
            | Message::SaveDuplicateStart
            | Message::SaveDuplicateDraftChanged(_)
            | Message::SaveDuplicateConfirm
            | Message::SaveConvertStart
            | Message::SaveConvertConfirm
            | Message::SaveRenameStart
            | Message::SaveRenameDraftChanged(_)
            | Message::SaveRenameConfirm
            | Message::SaveDeleteStart
            | Message::SaveDeleteConfirm
            | Message::SaveDeleteFileStart(_)
            | Message::SaveDeleteFileConfirm
            | Message::SaveCopyFileStart(_)
            | Message::SaveCopyFileSavePicked(_)
            | Message::SaveCopyFileSlotPicked(_)
            | Message::SaveCopyFileConfirm
            | Message::SaveActionCancel
            | Message::SaveNewStart
            | Message::SaveNewDraftChanged(_)
            | Message::SaveNewTemplateSelected(..)
            | Message::SaveNewConfirm) => self.update_save_manage(m, scanners, config, loadout),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netplay::{DirectRole, LinkIdent};

    #[test]
    fn search_uses_shared_code_only_for_blank_input() {
        let mut state = State::default();
        let catalog = Catalog::default();
        let config = config::Config::default();
        let loadout = Selection::default();
        let mut search = |input: &str| {
            state.adopt_link_code(input.to_owned());
            state.update(Message::SearchPressed, &catalog, &config, None, &loadout)
        };

        for (input, expected) in [("", "sango"), (" \t\u{2003}", "sango"), (" friend-code ", "friend-code")] {
            assert!(matches!(
                search(input),
                Some(Effect::Connect(LinkIdent::Matchmaking(code))) if code == expected
            ));
        }
        assert!(matches!(
            search(" /host 1234 "),
            Some(Effect::Connect(LinkIdent::Direct(DirectRole::Host { port: 1234 })))
        ));
        assert!(matches!(
            search("/connect [::1]:1234"),
            Some(Effect::Connect(LinkIdent::Direct(DirectRole::Connect { addr }))) if addr == "[::1]:1234"
        ));
        assert!(search("/host nope").is_none());
    }

    #[test]
    fn leaving_a_search_preserves_lobby_indicators() {
        use crate::netplay::{LobbyState, Phase, ReadyView};
        use iced::advanced::widget::{tree::Tag, Tree};
        use iced::widget::tooltip;

        fn count_tooltips(tree: &Tree, tooltip_tag: Tag) -> usize {
            let children = tree.children.iter().map(|child| count_tooltips(child, tooltip_tag));
            usize::from(tree.tag == tooltip_tag) + children.sum::<usize>()
        }

        let tooltip: Element<'_, Message> = tooltip(text(""), text(""), tooltip::Position::Top).into();
        let tooltip_tag = tooltip.as_widget().tag();
        let state = State::default();
        let lang = "en-US".parse().unwrap();
        let catalog = Catalog::default();
        let loadout = Selection::default();
        let config = config::Config::default();
        let downloads = crate::library::download::Downloads::default();
        let searching = Phase::Connecting {
            ident: LinkIdent::Matchmaking("sango".into()),
            waiting_for_opponent: true,
        };
        let ready = ReadyView::default();
        let reset_lobby = LobbyState::default();
        let count = |blind_setup, hidden, leaving: bool| {
            let mut swap = crate::ui::anim::Transition::swap(true);
            let mut lobby = LobbyState {
                blind_setup,
                ..LobbyState::default()
            };
            lobby.spectators.hidden = hidden;
            let snapshot = (searching.clone(), lobby, ready);
            swap.set(!leaving, iced::time::Instant::now());
            let band = LobbyBandCtx {
                phase: if leaving { &Phase::Idle } else { &searching },
                lobby: if leaving { &reset_lobby } else { &snapshot.1 },
                ready,
                handoff_pending: false,
                swap: &swap,
                exit_snapshot: leaving.then_some(&snapshot),
            };
            let view = state.view(&lang, &catalog, &loadout, None, false, false, &config, &downloads, true, band);
            count_tooltips(&Tree::new(view.as_widget()), tooltip_tag)
        };
        let baseline = count(true, false, false);
        let cases = [(true, false, 0), (true, true, 1), (false, false, 1), (false, true, 2)];
        for (blind_setup, hidden, expected) in cases {
            assert_eq!(count(blind_setup, hidden, false), baseline + expected);
            assert_eq!(count(blind_setup, hidden, true), baseline + expected);
        }
    }
}
