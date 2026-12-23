//! The adapter between the public `sango_gamesupport::SaveEditor`
//! embedding API and this crate's [`GameSaveEditor`] implementations:
//! the generic [`SaveEditorShell`], the opaque-envelope plumbing (the
//! marker-trait impls for `Action` / `State` / `OpenSave` and the
//! upcast helpers that reopen them — the only downcasts anywhere), and
//! the free functions the app drives game-independent state with.

use crate::editor::loaded::{self, OpenSave};
use crate::editor::view::{Action, Outcome, State};
use crate::editor::GameSaveEditor;
use sango_gamesupport::LoadedSave;
use unic_langid::LanguageIdentifier;

/// What each game registers as its editor: its
/// [`GameSaveEditor`] wrapped in the one implementation of the public
/// `sango_gamesupport::SaveEditor`. The public trait speaks opaque marker
/// traits ([`SaveEditorMessage`](sango_gamesupport::SaveEditorMessage) et al.);
/// this crate's [`Action`], [`State`] and [`OpenSave`] are the types
/// behind them, recovered by the upcast helpers below.
pub struct SaveEditorShell<G>(pub G);

impl sango_gamesupport::SaveEditorMessage for Action {}
impl sango_gamesupport::SaveEditorState for State {}
impl sango_gamesupport::LoadedSavePayload for OpenSave {
    fn snapshot_sram(&self) -> Vec<u8> {
        crate::model::session_sram(self.save.as_ref())
    }
}

fn view_state(state: &dyn sango_gamesupport::SaveEditorState) -> &State {
    (state as &dyn std::any::Any)
        .downcast_ref::<State>()
        .expect("SaveEditorState must be this crate's State")
}

fn view_state_mut(state: &mut dyn sango_gamesupport::SaveEditorState) -> &mut State {
    (state as &mut dyn std::any::Any)
        .downcast_mut::<State>()
        .expect("SaveEditorState must be this crate's State")
}

fn wrap(action: Action) -> std::sync::Arc<dyn sango_gamesupport::SaveEditorMessage> {
    std::sync::Arc::new(action)
}

#[derive(Debug)]
struct Warnings(Vec<sango_gamesupport::OpaqueBuildWarnings>);

impl sango_gamesupport::BuildWarnings for Warnings {
    fn format(&self, lang: &LanguageIdentifier) -> Vec<String> {
        self.0.iter().flat_map(|warnings| warnings.format(lang)).collect()
    }
}

impl<G: GameSaveEditor + 'static> sango_gamesupport::SaveEditor for SaveEditorShell<G> {
    fn build_warnings(
        &self,
        prepared: &sango_gamesupport::PreparedSave,
        validation: &dyn sango_gamesupport::Validation,
    ) -> Option<sango_gamesupport::OpaqueBuildWarnings> {
        let save = crate::dataview::save_ref(prepared.save.as_ref());
        let assets = crate::dataview::assets_ref(prepared.assets.as_ref());
        let validation = (validation as &dyn std::any::Any)
            .downcast_ref::<crate::dataview::legality::Validation>()
            .expect("validation must belong to the dataview model");
        let warnings = self.0.build_warnings(save, assets, validation);
        (!warnings.is_empty())
            .then(|| std::sync::Arc::new(Warnings(warnings)) as sango_gamesupport::OpaqueBuildWarnings)
    }

    fn load_ahead(&'static self, prepared: sango_gamesupport::PreparedSave) {
        crate::editor::loaded::bake_ahead(&crate::model::from_prepared(prepared));
    }

    fn load(&'static self, prepared: sango_gamesupport::PreparedSave) -> LoadedSave {
        let model = crate::model::from_prepared(prepared);
        let game = model.game;
        let save_path = model.save_path.clone();
        let open = crate::editor::loaded::from_model(model, &self.0);
        LoadedSave {
            editor: self,
            game,
            chips: crate::editor::loaded::chip_display_table(&open),
            save_path,
            state: Box::new(State::new()),
            payload: Box::new(open),
        }
    }

    fn view<'a>(
        &self,
        lang: &'a LanguageIdentifier,
        data: &'a LoadedSave,
        streamer_mode: bool,
        play_button: Option<bool>,
        widen_button: Option<bool>,
        inline_actions: bool,
        editable: bool,
    ) -> iced::Element<'a, std::sync::Arc<dyn sango_gamesupport::SaveEditorMessage>> {
        let state = view_state(&*data.state);
        let view = crate::editor::view::view(
            lang,
            loaded::open(data),
            state,
            streamer_mode,
            play_button,
            widen_button,
            inline_actions,
            editable,
        );
        // The Play tab's editor (the only editable one) comes back from
        // the Patches Selection screen and from the other tabs scrolled
        // as it was left. The scroll id is this state's own, so a save
        // loaded meanwhile starts at the top.
        let view = if editable {
            crate::editor::view::keep_state(view, state.body_scroll_id.clone())
        } else {
            view
        };
        view.map(wrap)
    }

    fn update(
        &self,
        lang: &LanguageIdentifier,
        data: &mut LoadedSave,
        msg: &dyn sango_gamesupport::SaveEditorMessage,
    ) -> (
        iced::Task<std::sync::Arc<dyn sango_gamesupport::SaveEditorMessage>>,
        Option<sango_gamesupport::SaveEditorEvent>,
    ) {
        use sango_gamesupport::SaveEditorEvent as Out;

        let Some(action) = (msg as &dyn std::any::Any).downcast_ref::<Action>() else {
            return (iced::Task::none(), None);
        };
        // Disjoint fields of the same save: the view state folds the
        // action, the bundle behind the payload backs it.
        let state = view_state_mut(&mut *data.state);
        let open = loaded::open_mut(&mut *data.payload);

        let (task, outcome) = state.apply(lang, action, Some(&*open));
        let outcome = match outcome {
            // Staged edits land in the loaded bundle right here — the
            // app never sees them, it just keeps rendering.
            Some(Outcome::Edit(edit)) => {
                // One line per staged edit, so a save that comes back
                // different from what was edited can be traced. Cut short:
                // an emblem or pasted Brother carries its bytes.
                let line = format!("{edit:?}");
                let cut = line.char_indices().nth(200).map_or(line.len(), |(i, _)| i);
                log::info!("save edit: {}{}", &line[..cut], if cut < line.len() { " ..." } else { "" });
                let _ = crate::model::apply_edit(&mut open.model, edit);
                None
            }
            Some(Outcome::Commit { box_order }) => {
                let model = &mut open.model;
                if let (Some(order), Some(mut chips_view)) = (box_order, model.save.view_chips_mut(&*model.assets)) {
                    chips_view.arrange_box(&order);
                }
                // Every staged edit already kept its derived caches in
                // sync; commit recomputes the whole-SRAM checksum and
                // hands the app the bytes to write.
                open.save.rebuild_checksum();
                log::info!("save edit: commit");
                Some(Out::Commit {
                    sram: open.save.to_sram_dump(),
                })
            }
            Some(Outcome::Cancel) => Some(Out::Cancel),
            Some(Outcome::CopyText(s)) => Some(Out::CopyText(s)),
            Some(Outcome::CopyHtml { text, html }) => Some(Out::CopyHtml { text, html }),
            Some(Outcome::CopyImage(img)) => Some(Out::CopyImage(img)),
            Some(Outcome::Play) => Some(Out::Play),
            Some(Outcome::Training) => Some(Out::Training),
            Some(Outcome::Widen) => Some(Out::Widen),
            None => None,
        };
        (task.map(wrap), outcome)
    }

    fn carry_view_position(
        &self,
        from: &dyn sango_gamesupport::SaveEditorState,
        into: &mut dyn sango_gamesupport::SaveEditorState,
    ) {
        let from = view_state(from);
        view_state_mut(into).carry_position_from(from);
    }

    fn adopt_session(&self, from: LoadedSave, into: &mut LoadedSave) {
        let LoadedSave { state, payload, .. } = from;
        let old = (payload as Box<dyn std::any::Any>)
            .downcast::<OpenSave>()
            .expect("LoadedSavePayload must be this crate's OpenSave");
        let open = loaded::open_mut(&mut *into.payload);
        // The save is the ROM-independent half: the edited copy goes
        // across as it is, and the new ROM's assets stay.
        open.model.save = old.model.save;
        open.model.editability = old.model.editability;
        into.state = state;
    }

    fn revert_save(&self, data: &mut LoadedSave, save: sango_gamesupport::BoxedSave) -> bool {
        // The art is all the ROM's (the save never feeds it), so only
        // the save and what it can edit change.
        let open = loaded::open_mut(&mut *data.payload);
        let mut save = crate::dataview::unwrap_save(save);
        open.model.editability = crate::model::probe_editability(&mut *save, &*open.model.assets);
        open.model.save = save;
        true
    }

    fn restart_view_entrance(&self, state: &mut dyn sango_gamesupport::SaveEditorState) {
        view_state_mut(state).restart_entrance();
    }

    fn blocking_errors(&self, lang: &LanguageIdentifier, data: &LoadedSave) -> Vec<String> {
        crate::editor::view::blocking_errors(lang, loaded::open(data))
    }
}
