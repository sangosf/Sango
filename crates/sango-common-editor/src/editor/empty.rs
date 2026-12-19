//! The editor of a game with no save model behind it.

use super::*;

/// The editor of a game that models nothing behind its save (netplay
/// only): no section tabs, nothing editable. The shell renders its
/// empty state — which still carries the identity strip and its Play
/// button — so such a game reaches a session through the same editor
/// path as every other one instead of needing an editor-less one.
pub struct EmptyEditor;

/// Editor registered for a game with no editable save model.
pub static EMPTY_SAVE_EDITOR: SaveEditorShell<EmptyEditor> = SaveEditorShell(EmptyEditor);

impl GameSaveEditor for EmptyEditor {
    fn tabs(&self, _loaded: &OpenSave) -> Vec<Tab> {
        vec![]
    }

    // With no tabs the shell never asks for a body; the placeholder is
    // what any game answers for a tab it doesn't render.
    fn render<'a>(
        &self,
        lang: &'a LanguageIdentifier,
        _tab: Tab,
        _loaded: &'a OpenSave,
        _opts: RenderOpts,
    ) -> Element<'a, Action> {
        crate::editor::view::placeholder(crate::t!(lang, "save-empty"))
    }

    fn render_edit<'a>(
        &self,
        lang: &'a LanguageIdentifier,
        _tab: Tab,
        _loaded: &'a OpenSave,
        _state: &'a State,
    ) -> Element<'a, Action> {
        crate::editor::view::placeholder(crate::t!(lang, "save-empty"))
    }

    fn tab_as_text(
        &self,
        _lang: &LanguageIdentifier,
        _tab: Tab,
        _loaded: &OpenSave,
        _opts: RenderOpts,
    ) -> Option<String> {
        None
    }

    fn tab_as_image(&self, _tab: Tab, _loaded: &OpenSave) -> Option<image::RgbaImage> {
        None
    }
}
