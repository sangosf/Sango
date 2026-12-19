//! The controls around the tab strip: the edit mode's Save / Cancel
//! pair, the strip's tail (the Folder tabs' tick, the copy buttons), and
//! what keeps a save from being saved.

use super::*;

/// What keeps the save from being saved (and played), one line each,
/// "<tab>: <problem>", in tab order; empty when nothing does or the
/// Debug tab's "Ignore editor limits" is on.
pub fn blocking_errors(lang: &LanguageIdentifier, loaded: &OpenSave) -> Vec<String> {
    if sango_ui::widgets::ignore_editor_limits() {
        return vec![];
    }
    let report = loaded.save_editor.build_report(loaded);
    available_tabs(loaded, false)
        .into_iter()
        .filter(|tab| report.error_tabs.contains(tab))
        .flat_map(|tab| {
            let name = tab_label(lang, tab);
            loaded
                .save_editor
                .tab_errors(lang, tab, loaded)
                .into_iter()
                .map(move |e| format!("{name}: {e}"))
        })
        .collect()
}

pub(super) fn loaded_save_has_build_issue(loaded: &OpenSave) -> bool {
    !sango_ui::widgets::ignore_editor_limits() && loaded.save_editor.build_report(loaded).has_errors()
}

/// The global edit mode's Save / Cancel pair, shown at the identity
/// strip's right edge while edit mode is on (or sliding out). One
/// pair for the whole save: they commit / discard the edits on *all*
/// tabs at once. Any save-editor error disables Save until it is resolved.
pub(super) fn edit_buttons(lang: &LanguageIdentifier, can_save: bool) -> Element<'_, Action> {
    use crate::widgets;
    use lucide_icons::Icon;
    row![
        widgets::labeled_icon_button(
            Icon::X,
            t!(lang, "save-edit-cancel"),
            Action::CancelEdit,
            style::CONTROL_PADDING,
            widgets::neutral,
        ),
        widgets::labeled_icon_button_maybe(
            Icon::Check,
            t!(lang, "save-edit-save"),
            can_save.then_some(Action::SaveEdit),
            style::CONTROL_PADDING,
            widgets::primary_button,
        ),
    ]
    .spacing(6)
    .align_y(iced::Alignment::Center)
    .into()
}

/// One control in the tab strip's tail. Identified per-kind (not
/// per-row) so the view can keep a control that exists on both
/// the previous and current sub-tab anchored in place instead of
/// re-animating it — the copy button lives on most tabs and only
/// its target changes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ExtraKind {
    /// Folder-only: the group-by-identity toggle.
    FolderGroup,
    /// Copy the tab as text — present on every tab except Cover.
    Copy,
}

/// The tail controls `tab` shows, in display order. The Edit
/// affordance is tracked separately — see [`tab_has_edit`].
pub(super) fn extra_kinds(tab: Tab) -> Vec<ExtraKind> {
    match tab {
        Tab::Folder | Tab::BrotherFolders => vec![ExtraKind::FolderGroup, ExtraKind::Copy],
        Tab::Overview
        | Tab::Abilities
        | Tab::NoiseCards
        | Tab::Brothers
        | Tab::Purpose
        | Tab::WhiteCards => vec![ExtraKind::Copy],
        Tab::Miscellaneous | Tab::Cover => vec![],
    }
}

/// The Folder tabs' "Group by card" tick, ticked when `grouped`: the tab strip's tail draws it, or a game's own
/// controls (see [`crate::editor::GameSaveEditor::folder_group_in_controls`]).
pub fn folder_group_tick<'a>(lang: &LanguageIdentifier, grouped: bool) -> Element<'a, Action> {
    iced::widget::checkbox(grouped)
        .label(t!(lang, "folder-group-cards"))
        .on_toggle(Action::ToggleFolderGrouped)
        .size(TEXT_BODY)
        .text_size(12)
        .style(crate::widgets::chunky_checkbox)
        .into()
}

/// Build one tail control. `tab` parameterizes the copy actions'
/// target.
pub(super) fn render_extra<'a>(
    lang: &'a LanguageIdentifier,
    state: &'a State,
    tab: Tab,
    kind: ExtraKind,
) -> Element<'a, Action> {
    use crate::widgets;
    use lucide_icons::Icon;
    match kind {
        ExtraKind::FolderGroup => folder_group_tick(lang, state.folder_grouped),
        ExtraKind::Copy => widgets::copy_icon_button(
            &copy_flash_key(tab, false),
            Icon::ClipboardCopy,
            TEXT_BODY,
            t!(lang, "save-copy"),
            t!(lang, "copied"),
            Some(Action::CopyTab(tab)),
            [4.0, 10.0],
        ),
    }
}
