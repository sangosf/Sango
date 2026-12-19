//! The editor's tabs: their icons and labels, which ones a save has,
//! and how the standard ones draw and copy.

use super::*;

/// Per-tab Lucide icon glyph used by the tab strip in [`view`] (and
/// Star Force 3's Overview section heads).
pub fn tab_icon(tab: Tab) -> lucide_icons::Icon {
    use lucide_icons::Icon;
    match tab {
        Tab::Cover => Icon::Eye,
        Tab::Overview => Icon::LayoutDashboard,
        Tab::Folder => Icon::FolderOpen,
        Tab::Abilities => Icon::FileText,
        Tab::NoiseCards => Icon::PlayingCardsFan,
        Tab::Brothers => Icon::Users,
        Tab::Purpose => Icon::PlayingCards,
        Tab::WhiteCards => Icon::LayoutGrid,
        Tab::BrotherFolders => Icon::FolderUsers,
        Tab::Miscellaneous => Icon::SlidersHorizontal,
    }
}

/// Whether the save's errors keep it from being saved: not while the
/// Debug tab's "Ignore editor limits" is on.
/// A tab's name on the tab strip.
pub fn tab_label(lang: &LanguageIdentifier, tab: Tab) -> String {
    match tab {
        Tab::Cover => t!(lang, "save-tab-cover"),
        Tab::Overview => t!(lang, "save-tab-overview"),
        Tab::Folder => t!(lang, "save-tab-folder"),
        Tab::Abilities => t!(lang, "save-tab-abilities"),
        Tab::NoiseCards => t!(lang, "save-tab-noise-cards"),
        Tab::Brothers => t!(lang, "save-tab-brothers"),
        Tab::Purpose => t!(lang, "save-tab-purpose"),
        Tab::WhiteCards => t!(lang, "save-tab-white-cards"),
        Tab::BrotherFolders => t!(lang, "save-tab-brother-folders"),
        Tab::Miscellaneous => t!(lang, "save-tab-miscellaneous"),
    }
}

/// The tab list for this save: only the game's data sections (via its
/// [`crate::editor::GameSaveEditor`]). Streamer mode's Cover is a full-view
/// privacy gate rendered before this list, never a tab inside it.
pub fn available_tabs(loaded: &OpenSave, _streamer_mode: bool) -> Vec<Tab> {
    loaded.save_editor.tabs(loaded)
}

/// The standard section tabs, in display order, for whichever of the
/// shared views `save` hands out with the ROM's `assets` — the default
/// [`crate::editor::GameSaveEditor::tabs`].
pub fn standard_tabs(save: &dyn crate::dataview::save::Save, assets: &dyn crate::dataview::rom::Assets) -> Vec<Tab> {
    let mut tabs = vec![];
    if save.view_chips(assets).is_some() {
        tabs.push(Tab::Folder);
    }
    tabs
}

/// Read-only body for one of the standard tabs; anything else (and a
/// standard tab whose view the save lacks) is the empty placeholder.
/// The default [`crate::editor::GameSaveEditor::render`], and the
/// fallback arm of a game that adds tabs of its own.
pub fn render_standard<'a>(
    lang: &'a LanguageIdentifier,
    tab: Tab,
    loaded: &'a OpenSave,
    opts: RenderOpts,
) -> Element<'a, Action> {
    match tab {
        Tab::Cover => cover::render_cover(lang, loaded),
        Tab::Folder => folder::render_folder(lang, loaded, opts),
        _ => placeholder(t!(lang, "save-empty")),
    }
}

/// Editor body for one of the standard tabs — the default
/// [`crate::editor::GameSaveEditor::render_edit`]. Whether a tab gets
/// here at all is [`crate::editor::GameSaveEditor::tab_editable`]'s call.
pub fn render_standard_edit<'a>(
    lang: &'a LanguageIdentifier,
    tab: Tab,
    loaded: &'a OpenSave,
    state: &'a State,
) -> Element<'a, Action> {
    match tab {
        Tab::Folder => folder::render_folder_edit(lang, loaded, state, |_, _| None, vec![], false),
        _ => placeholder(t!(lang, "save-empty")),
    }
}

/// Clipboard text for one of the standard tabs — the default
/// [`crate::editor::GameSaveEditor::tab_as_text`].
pub fn standard_as_text(_lang: &LanguageIdentifier, tab: Tab, loaded: &OpenSave, opts: RenderOpts) -> Option<String> {
    match tab {
        Tab::Folder => folder::as_text(loaded, opts),
        _ => None,
    }
}

/// Clipboard image for one of the standard tabs (none has one) — the
/// default [`crate::editor::GameSaveEditor::tab_as_image`].
pub fn standard_as_image(tab: Tab, loaded: &OpenSave) -> Option<image::RgbaImage> {
    let _ = (tab, loaded);
    None
}

/// Stable copy-feedback key for a tab's copy buttons — shared between
/// the view (which renders the "Copied!" flash) and the host tabs'
/// update paths (which fire it once the copy actually lands on the
/// clipboard). See [`crate::copy_feedback`].
pub fn copy_flash_key(tab: Tab, image: bool) -> String {
    format!("save-view-copy-{}-{}", if image { "image" } else { "text" }, tab as u8)
}

/// A save-view tab as TSV text for clipboard "copy as text", or `None` for
/// tabs without a text form — the game's own [`crate::editor::GameSaveEditor`]
/// decides.
pub fn tab_as_text(lang: &LanguageIdentifier, tab: Tab, loaded: &OpenSave, opts: RenderOpts) -> Option<String> {
    loaded.save_editor.tab_as_text(lang, tab, loaded, opts)
}

/// Render a save-view tab to an RGBA image for clipboard "copy as image",
/// or `None` for tabs without an image form.
pub fn tab_as_image(tab: Tab, loaded: &OpenSave) -> Option<image::RgbaImage> {
    loaded.save_editor.tab_as_image(tab, loaded)
}
