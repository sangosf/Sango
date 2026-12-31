//! Save-file management for the Play tab: the duplicate / rename /
//! delete / create-from-template flows — their inline-form state
//! ([`SaveAction`]), message handling, and form views. The naming rules
//! and file operations themselves are [`sango_library::save`]'s; the
//! App runs those for the resulting Effects. Nothing here touches
//! netplay or the save view.

use super::loadout_strip::STRIP_PADDING;
use super::*;
use crate::library::save;

#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub enum SaveAction {
    #[default]
    None,
    Renaming {
        draft: String,
    },
    /// Duplicating the selected save. `draft` is the new file's name,
    /// prefilled with the next free "<stem> (copy)" suggestion so a
    /// plain Enter behaves like the old one-click duplicate.
    Duplicating {
        draft: String,
    },
    /// Making the selected save the other version's, in place.
    ConfirmConvert,
    ConfirmDelete,
    /// Erasing one file (DATA01 / DATA02) of the selected save.
    ConfirmDeleteFile(u8),
    /// Copying file `file` of the selected save over file `slot` of
    /// `save`, one of `saves` (worked out once, when the form opens).
    CopyFile {
        file: u8,
        saves: Vec<CopySave>,
        save: Option<CopySave>,
        slot: u8,
    },
    /// Creating a new save. `template` is the template name (empty
    /// string is the default unnamed template); `draft` is the user's
    /// chosen filename. `game` is the concrete variant the save is
    /// created for — chosen together with the template, since within a
    /// family the same template name exists per color (White/Blue), and
    /// the new file must carry the right variant signature.
    /// `template`/`game` stay `None` until the user picks (auto-selected
    /// when only one option exists). The Confirm button is disabled in
    /// that state — there's no "default" template to fall back on.
    NewSave {
        draft: String,
        game: Option<rom::GameRef>,
        template: Option<String>,
        /// The auto-generated default we last wrote into `draft`. While
        /// the user hasn't typed over it, switching templates regenerates
        /// the suggestion; once they edit it, this is `None` and we leave
        /// their value alone.
        auto_default: Option<String>,
    },
}

/// A save a file can be copied into: the selected save itself, or
/// another save of the same game and version, any region.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CopySave {
    pub path: std::path::PathBuf,
    /// The game it was scanned under, to find it in the scan again.
    game: rom::GameRef,
    /// How many files it holds, and whether its cart is Japanese (how
    /// they are named).
    files: u8,
    japanese: bool,
    label: String,
}

impl std::fmt::Display for CopySave {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// Every save the selected save's files can be copied into: the
/// selected save first, then the others by name.
fn copy_saves(loadout: &Selection, scanners: &Catalog) -> Vec<CopySave> {
    let (Some(game), Some(path)) = (loadout.game(), loadout.save()) else {
        return vec![];
    };
    let saves = scanners.saves.read();
    let Some(src) = saves.get(&game).and_then(|v| v.iter().find(|s| s.path == path)) else {
        return vec![];
    };
    let mut dsts: Vec<(rom::GameRef, &save::ScannedSave)> = saves
        .iter()
        .flat_map(|(g, v)| v.iter().map(move |s| (*g, s)))
        .filter(|(_, s)| src.save.can_copy_into(s.save.as_ref()) && s.save.files().len() > 1)
        .collect();
    dsts.sort_by(|a, b| {
        (a.1.path != path, a.1.path.file_stem(), &a.1.path).cmp(&(b.1.path != path, b.1.path.file_stem(), &b.1.path))
    });
    // A US and a JP cart of a version read the same saves, so the scan
    // files each save under both: one entry per file. Its DATA slots are
    // named the way the selected save's cart names them.
    dsts.dedup_by(|a, b| a.1.path == b.1.path);
    let japanese = game.region() == sango_gamesupport::Region::JP;
    dsts.into_iter()
        .map(|(game, dst)| CopySave {
            path: dst.path.clone(),
            game,
            files: dst.save.files().len() as u8,
            japanese,
            label: dst.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        })
        .collect()
}

/// The Copy form's target save picker: each save led by the picture the
/// save picker draws for it, for the DATA slot picked beside it (so
/// switching the slot shows each save's picture for that slot; empty
/// where the save has none there).
fn copy_save_picker<'a>(
    lang: &LanguageIdentifier,
    loadout: &Selection,
    scanners: &Catalog,
    saves: &[CopySave],
    save: Option<&CopySave>,
    slot: u8,
) -> Element<'a, Message> {
    let icon = |s: &CopySave| loadout_strip::save_file_icon(loadout, scanners, s.game, &s.path, slot as usize);
    let selected = save.map(|s| (icon(s), s.label.clone()));
    let lines = saves
        .iter()
        .map(|s| widgets::IconLine {
            icon: icon(s),
            label: s.label.clone(),
            on_select: Some(Message::SaveCopyFileSavePicked(s.clone())),
        })
        .collect();
    widgets::icon_pick_list(
        lines,
        selected,
        t!(lang, "save-copy-file-pick"),
        loadout_strip::save_file_icon_size(),
        STRIP_PADDING,
    )
}

/// The game the selected save can be converted to: the family's other
/// variant, when the save's game knows how.
fn convert_target(loadout: &Selection, scanners: &Catalog) -> Option<rom::GameRef> {
    let (game, path) = (loadout.game()?, loadout.save()?);
    let saves = scanners.saves.read();
    let save = saves.get(&game)?.iter().find(|s| s.path == path)?;
    save.save.can_convert().then_some(())?;
    game::other_variant(game)
}

impl State {
    /// Apply one of the save-management messages (duplicate / rename /
    /// delete / create + the folder-opening conveniences). Routed here
    /// from [`State::update`]'s dispatch so the tab shell stays about
    /// netplay + the save view.
    pub(super) fn update_save_manage(
        &mut self,
        msg: Message,
        scanners: &Catalog,
        config: &config::Config,
        loadout: &Selection,
    ) -> Option<Effect> {
        match msg {
            Message::SaveOpenFolder => loadout.save().map(|p| Effect::RevealPath(p.to_path_buf())),
            Message::OpenSavesFolder(path) => Some(Effect::OpenPath(path)),
            Message::SaveDuplicateStart => {
                // Prefill with the next free "<stem> (copy)" name so a
                // plain Enter behaves like the old one-click duplicate.
                let copy = t!(&config.language, "save-copy-suffix");
                let draft = loadout
                    .save()
                    .map(|p| save::suggest_duplicate_stem(crate::library::storage(), p, &copy))
                    .unwrap_or_default();
                self.save_action = SaveAction::Duplicating { draft };
                None
            }
            Message::SaveDuplicateDraftChanged(s) => {
                if let SaveAction::Duplicating { draft } = &mut self.save_action {
                    *draft = s;
                }
                None
            }
            Message::SaveDuplicateConfirm => {
                let new_stem = if let SaveAction::Duplicating { draft } = &self.save_action {
                    draft.trim().to_string()
                } else {
                    String::new()
                };
                self.save_action = SaveAction::None;
                if new_stem.is_empty() {
                    None
                } else {
                    Some(Effect::SaveDuplicate { new_stem })
                }
            }
            Message::SaveConvertStart => {
                self.save_action = SaveAction::ConfirmConvert;
                None
            }
            Message::SaveConvertConfirm => {
                self.save_action = SaveAction::None;
                Some(Effect::SaveConvert)
            }
            Message::SaveRenameStart => {
                let draft = loadout
                    .save()
                    .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
                    .unwrap_or_default();
                self.save_action = SaveAction::Renaming { draft };
                None
            }
            Message::SaveRenameDraftChanged(s) => {
                if let SaveAction::Renaming { draft } = &mut self.save_action {
                    *draft = s;
                }
                None
            }
            Message::SaveRenameConfirm => {
                let new_stem = if let SaveAction::Renaming { draft } = &self.save_action {
                    draft.trim().to_string()
                } else {
                    String::new()
                };
                self.save_action = SaveAction::None;
                if new_stem.is_empty() {
                    None
                } else {
                    Some(Effect::SaveRename { new_stem })
                }
            }
            Message::SaveDeleteStart => {
                self.save_action = SaveAction::ConfirmDelete;
                None
            }
            Message::SaveDeleteConfirm => {
                self.save_action = SaveAction::None;
                Some(Effect::SaveDelete)
            }
            Message::SaveDeleteFileStart(file) => {
                self.save_action = SaveAction::ConfirmDeleteFile(file);
                None
            }
            Message::SaveDeleteFileConfirm => {
                let action = std::mem::take(&mut self.save_action);
                match action {
                    SaveAction::ConfirmDeleteFile(file) => Some(Effect::SaveDeleteFile(file)),
                    _ => None,
                }
            }
            Message::SaveCopyFileStart(file) => {
                let saves = copy_saves(loadout, scanners);
                // The same save's other file is the likely pick.
                let save = saves.first().cloned();
                let slot = if file == 0 { 1 } else { 0 };
                self.save_action = SaveAction::CopyFile { file, saves, save, slot };
                None
            }
            Message::SaveCopyFileSavePicked(picked) => {
                if let SaveAction::CopyFile { save, slot, .. } = &mut self.save_action {
                    if *slot >= picked.files {
                        *slot = 0;
                    }
                    *save = Some(picked);
                }
                None
            }
            Message::SaveCopyFileSlotPicked(picked) => {
                if let SaveAction::CopyFile { slot, .. } = &mut self.save_action {
                    *slot = picked.file;
                }
                None
            }
            Message::SaveCopyFileConfirm => match std::mem::take(&mut self.save_action) {
                SaveAction::CopyFile {
                    file,
                    save: Some(target),
                    slot,
                    ..
                } if !(Some(target.path.as_path()) == loadout.save() && slot == file) => Some(Effect::SaveCopyFile {
                    file,
                    dst: target.path,
                    dst_file: slot,
                }),
                other => {
                    self.save_action = other;
                    None
                }
            },
            Message::SaveActionCancel => {
                self.save_action = SaveAction::None;
                None
            }
            Message::SaveNewStart => {
                let saves_dir = config.saves_path();
                // Candidate (variant, template) options span every
                // owned-ROM variant in the family — so you can bootstrap
                // the first save of an empty family, and a dual-ROM owner
                // can pick which color to create. Auto-select only when
                // there's exactly one option; otherwise force an explicit
                // pick (Confirm stays disabled until they do).
                let options = creation_template_options(&config.language, loadout, scanners);
                // With no saves yet, the owner's sample build to start
                // from (owner, 2026-12-31); otherwise the default template
                // when there is one, else the only one.
                let no_saves = {
                    let saves = scanners.saves.read();
                    saves.values().all(|v| v.is_empty())
                };
                let names: Vec<&str> = options.iter().map(|o| o.choice.value.1.as_str()).collect();
                let preselected = preselected_template(&names, no_saves).map(|i| &options[i]);
                let (game, template) = match preselected {
                    Some(o) => {
                        let (game, raw) = o.choice.value.clone();
                        (Some(game), Some(raw))
                    }
                    None => (None, None),
                };
                let storage = crate::library::storage();
                let draft = match game {
                    Some(g) => save::free_name(
                        storage,
                        &saves_dir,
                        &suggest_save_name(&config.language, g, template.as_deref()),
                    ),
                    // No single default yet — seed the field with the
                    // variant-neutral family name so it isn't empty (and
                    // doesn't presume a color) while the user picks a
                    // template.
                    None => loadout
                        .family()
                        .map(|f| {
                            save::free_name(
                                storage,
                                &saves_dir,
                                &save::sanitize_filename(&game::family_display_name(&config.language, f)),
                            )
                        })
                        .unwrap_or_else(|| t!(&config.language, "save-new")),
                };
                self.save_action = SaveAction::NewSave {
                    auto_default: Some(draft.clone()),
                    draft,
                    game,
                    template,
                };
                None
            }
            Message::SaveNewDraftChanged(s) => {
                if let SaveAction::NewSave {
                    draft, auto_default, ..
                } = &mut self.save_action
                {
                    if auto_default.as_deref() != Some(s.as_str()) {
                        *auto_default = None;
                    }
                    *draft = s;
                }
                None
            }
            Message::SaveNewTemplateSelected(sel_game, name) => {
                if let SaveAction::NewSave {
                    draft,
                    game,
                    template,
                    auto_default,
                } = &mut self.save_action
                {
                    *game = Some(sel_game);
                    *template = Some(name);
                    if auto_default.as_deref() == Some(draft.as_str()) {
                        let new_draft = save::free_name(
                            crate::library::storage(),
                            &config.saves_path(),
                            &suggest_save_name(&config.language, sel_game, template.as_deref()),
                        );
                        *draft = new_draft.clone();
                        *auto_default = Some(new_draft);
                    }
                }
                None
            }
            Message::SaveNewConfirm => {
                let SaveAction::NewSave {
                    draft,
                    game: Some(game),
                    template: Some(template),
                    ..
                } = &self.save_action
                else {
                    return None;
                };
                let game = *game;
                let name = draft.trim().to_string();
                let template = template.clone();
                self.save_action = SaveAction::None;
                if name.is_empty() {
                    None
                } else {
                    Some(Effect::SaveNew { name, template, game })
                }
            }
            // Only the Save* family is routed here.
            _ => None,
        }
    }
}

impl State {
    /// The strip's second row: the save picker + action buttons at
    /// rest, or whichever rename / delete / create-from-template form
    /// is in flight ([`SaveAction`]).
    pub(super) fn save_action_row<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        scanners: &'a Catalog,
        loadout: &'a Selection,
        config: &'a config::Config,
        save_picker: Element<'a, Message>,
    ) -> Element<'a, Message> {
        // The picker row fade-through morphs into whichever form
        // opens and back — the swap hides the row's reflow at its
        // fully-dissolved midpoint. While the form is on its way
        // out it has already been reset to `None`, so the exit
        // half renders the frozen copy.
        let now = iced::time::Instant::now();
        let (render_form, form_swap) = crate::ui::anim::swap_phase(&self.save_form, now);
        let action = if render_form && self.save_action == SaveAction::None {
            &self.save_action_exit
        } else {
            &self.save_action
        };
        let mut row_el: Element<'a, Message> =
            self.save_action_row_inner(lang, scanners, loadout, config, save_picker, render_form, action);
        if let Some(phase) = form_swap {
            row_el = crate::ui::anim::swap_transform(row_el, phase, iced::Vector::new(24.0, 0.0), widgets::plate_color);
        }
        row_el
    }

    fn save_action_row_inner<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        scanners: &'a Catalog,
        loadout: &'a Selection,
        config: &'a config::Config,
        save_picker: Element<'a, Message>,
        render_form: bool,
        action: &'a SaveAction,
    ) -> Element<'a, Message> {
        if !render_form {
            return row![
                self.new_save_button(lang, scanners, loadout),
                save_picker,
                save_actions_menu(lang, loadout, scanners, config),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into();
        }
        match action {
            SaveAction::None => {
                // Form side with nothing recorded (shouldn't happen
                // — the exit snapshot is always set before the swap
                // starts) — degrade to the picker row.
                row![
                    self.new_save_button(lang, scanners, loadout),
                    save_picker,
                    save_actions_menu(lang, loadout, scanners, config),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
            }
            // Every form ends [× cancel][confirm] — cancel before
            // confirm, same order as the edit-mode Save / Cancel pair
            // and the modal dialogs, so the primary action always
            // sits at the row's end. Confirm buttons repeat the icon
            // of the toolbar action that opened the form, so the form
            // visibly answers the button that started it.
            SaveAction::Renaming { draft } => row![
                save_name_input(lang, draft, Message::SaveRenameDraftChanged, Message::SaveRenameConfirm),
                save_action_cancel_button(lang),
                widgets::labeled_icon_button(
                    Icon::PencilLine,
                    t!(lang, "save-rename-confirm"),
                    Message::SaveRenameConfirm,
                    STRIP_PADDING,
                    widgets::primary_button,
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
            SaveAction::Duplicating { draft } => row![
                save_name_input(
                    lang,
                    draft,
                    Message::SaveDuplicateDraftChanged,
                    Message::SaveDuplicateConfirm
                ),
                save_action_cancel_button(lang),
                widgets::labeled_icon_button(
                    Icon::Files,
                    t!(lang, "save-duplicate"),
                    Message::SaveDuplicateConfirm,
                    STRIP_PADDING,
                    widgets::primary_button,
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center)
            .into(),
            SaveAction::ConfirmConvert => {
                let name = loadout
                    .save()
                    .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
                    .unwrap_or_default();
                let version = convert_target(loadout, scanners)
                    .map(|g| game::variant_short_name(lang, g))
                    .unwrap_or_default();
                row![
                    text(t!(lang, "save-convert-prompt", name = name, version = version))
                        .style(widgets::muted_text_style)
                        .width(Length::Fill),
                    save_action_cancel_button(lang),
                    widgets::labeled_icon_button(
                        Icon::Files,
                        t!(lang, "save-convert-confirm"),
                        Message::SaveConvertConfirm,
                        STRIP_PADDING,
                        widgets::primary_button,
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
            }
            SaveAction::ConfirmDelete => {
                // Name the target — "Delete BN3 White?" reads as a
                // decision; "Delete this save?" reads as a riddle
                // about what's currently selected.
                let name = loadout
                    .save()
                    .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
                    .unwrap_or_default();
                row![
                    text(t!(lang, "save-delete-prompt", name = name))
                        .style(widgets::muted_text_style)
                        .width(Length::Fill),
                    save_action_cancel_button(lang),
                    widgets::labeled_icon_button(
                        Icon::Trash,
                        t!(lang, "save-delete-confirm"),
                        Message::SaveDeleteConfirm,
                        STRIP_PADDING,
                        widgets::danger_button,
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
            }
            SaveAction::ConfirmDeleteFile(file) => {
                let name = loadout
                    .save()
                    .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
                    .unwrap_or_default();
                let japanese = loadout_strip::data_files(loadout, scanners, config).is_some_and(|f| f.japanese);
                let data = loadout_strip::DataFileOption { file: *file, japanese }.to_string();
                row![
                    text(t!(lang, "save-delete-file-prompt", data = data, name = name))
                        .style(widgets::muted_text_style)
                        .width(Length::Fill),
                    save_action_cancel_button(lang),
                    widgets::labeled_icon_button(
                        Icon::Trash,
                        t!(lang, "save-delete-confirm"),
                        Message::SaveDeleteFileConfirm,
                        STRIP_PADDING,
                        widgets::danger_button,
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
            }
            SaveAction::CopyFile {
                file,
                saves,
                save,
                slot,
            } => {
                let japanese = loadout_strip::data_files(loadout, scanners, config).is_some_and(|f| f.japanese);
                let data = loadout_strip::DataFileOption { file: *file, japanese }.to_string();
                // A file can't go over itself.
                let onto_itself = save.as_ref().is_some_and(|t| Some(t.path.as_path()) == loadout.save()) && slot == file;
                // Same look as Duplicate's confirm; the tip says what it
                // overwrites.
                let confirm = iced::widget::tooltip(
                    widgets::labeled_icon_button_maybe(
                        Icon::Files,
                        t!(lang, "save-copy-confirm"),
                        (save.is_some() && !onto_itself).then_some(Message::SaveCopyFileConfirm),
                        STRIP_PADDING,
                        widgets::primary_button,
                    ),
                    widgets::tooltip_bubble(t!(lang, "save-copy-overwrites")),
                    iced::widget::tooltip::Position::Top,
                )
                .gap(4);
                let slots: Vec<loadout_strip::DataFileOption> = save
                    .as_ref()
                    .map(|t| {
                        (0..t.files)
                            .map(|f| loadout_strip::DataFileOption {
                                file: f,
                                japanese: t.japanese,
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let picked_slot = slots.iter().find(|o| o.file == *slot).copied();
                row![
                    text(t!(lang, "save-copy-file-to", data = data)).style(widgets::muted_text_style),
                    copy_save_picker(lang, loadout, scanners, saves, save.as_ref(), *slot),
                    widgets::picker(slots, picked_slot, Message::SaveCopyFileSlotPicked).padding(STRIP_PADDING),
                    save_action_cancel_button(lang),
                    confirm,
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
            }
            SaveAction::NewSave {
                draft, game, template, ..
            } => {
                // One option per (owned-ROM variant × template). Each
                // carries the raw name plus a locale-aware label; when the
                // family has more than one owned variant the label is
                // prefixed with the game name ("White – Heat Guts") so the
                // user picks color + template in one go.
                let options = creation_template_options(lang, loadout, scanners);
                let selected = match (game, template) {
                    (Some(g), Some(t)) => options
                        .iter()
                        .find(|o| o.choice.value.0 == *g && &o.choice.value.1 == t)
                        .map(|o| (o.icon.clone(), o.choice.label.clone())),
                    _ => None,
                };
                let can_confirm = game.is_some() && template.is_some() && !draft.trim().is_empty();
                let confirm_btn = if can_confirm {
                    widgets::labeled_icon_button(
                        Icon::FilePlus,
                        t!(lang, "save-new-confirm"),
                        Message::SaveNewConfirm,
                        STRIP_PADDING,
                        widgets::primary_button,
                    )
                } else {
                    widgets::labeled_icon_button_maybe(
                        Icon::FilePlus,
                        t!(lang, "save-new-confirm"),
                        None,
                        STRIP_PADDING,
                        widgets::neutral,
                    )
                };
                // Each template leads with the card the save picker would
                // show for it, and the picker takes two fifths of the row
                // so the sample saves' longer names fit.
                let lines = options
                    .into_iter()
                    .map(|o| {
                        let (g, raw) = o.choice.value;
                        widgets::IconLine {
                            icon: o.icon,
                            label: o.choice.label,
                            on_select: Some(Message::SaveNewTemplateSelected(g, raw)),
                        }
                    })
                    .collect();
                let picker = widgets::icon_pick_list(
                    lines,
                    selected,
                    t!(lang, "save-template-pick"),
                    loadout_strip::save_file_icon_size(),
                    STRIP_PADDING,
                );
                row![
                    container(picker).width(Length::FillPortion(2)),
                    container(save_name_input(lang, draft, Message::SaveNewDraftChanged, Message::SaveNewConfirm))
                        .width(Length::FillPortion(3)),
                    save_action_cancel_button(lang),
                    confirm_btn,
                ]
                .spacing(8)
                .align_y(Alignment::Center)
                .into()
            }
        }
    }

    /// The "new save" button, leading the row from the picker's left —
    /// creation stands apart from the manage-what's-there actions on
    /// the picker's right. Enabled whenever the selected family has an
    /// owned-ROM variant that ships save templates
    /// — independent of whether a save is currently selected, so the
    /// first save of an empty family can still be created.
    fn new_save_button<'a>(
        &'a self,
        lang: &'a LanguageIdentifier,
        scanners: &'a Catalog,
        loadout: &'a Selection,
    ) -> Element<'a, Message> {
        let games = creation_games(loadout, scanners);
        let can_new = games.into_iter().any(|g| !save::templates(g).is_empty());
        widgets::icon_button_maybe(
            Icon::FilePlus,
            t!(lang, "save-new"),
            can_new.then_some(Message::SaveNewStart),
            STRIP_PADDING,
        )
    }
}

/// The ⋮ menu of manage-what's-there actions (open folder /
/// duplicate / rename / delete), collapsed behind one trigger so
/// the picker row stays [New save][picker][⋮]. Every action needs
/// a selected save to act on, so the whole trigger disables when
/// there isn't one. Each row wears the icon its standalone button
/// used to, Delete in danger red — and its inline confirm still
/// stands between the click and the file.
fn save_actions_menu<'a>(
    lang: &LanguageIdentifier,
    loadout: &Selection,
    scanners: &Catalog,
    config: &config::Config,
) -> Element<'a, Message> {
    let mut items = vec![
        widgets::MenuItem::new(Icon::FolderOpen, t!(lang, "save-open-folder"), Message::SaveOpenFolder),
        widgets::MenuItem::new(Icon::Files, t!(lang, "save-duplicate"), Message::SaveDuplicateStart),
        widgets::MenuItem::new(Icon::PencilLine, t!(lang, "save-rename"), Message::SaveRenameStart),
        widgets::MenuItem::danger(Icon::Trash, t!(lang, "save-delete"), Message::SaveDeleteStart),
    ];
    // A save the family's other variant can take (Star Force 3: Red
    // Joker and Black Ace), made into a new file.
    if let Some(target) = convert_target(loadout, scanners) {
        items.push(widgets::MenuItem::new(
            Icon::Files,
            t!(lang, "save-convert", version = game::variant_short_name(lang, target)),
            Message::SaveConvertStart,
        ));
    }
    // A dump of several files (DATA01 / DATA02): copy or erase the one
    // picked, when it has anything in it.
    if let Some(files) = loadout_strip::data_files(loadout, scanners, config).filter(|f| f.picked_reads()) {
        let data = files.option(files.picked).to_string();
        items.push(widgets::MenuItem::new(
            Icon::Files,
            t!(lang, "save-copy-file", data = data.clone()),
            Message::SaveCopyFileStart(files.picked),
        ));
        items.push(widgets::MenuItem::danger(
            Icon::Trash,
            t!(lang, "save-delete-file", data = data),
            Message::SaveDeleteFileStart(files.picked),
        ));
    }
    widgets::menu_button(
        Icon::EllipsisVertical,
        t!(lang, "save-actions"),
        items,
        loadout.save().is_some(),
        STRIP_PADDING,
    )
}

/// The "× Cancel" button every save-action form has before its confirm,
/// labeled like the save editor's.
fn save_action_cancel_button<'a>(lang: &LanguageIdentifier) -> Element<'a, Message> {
    widgets::labeled_icon_button(
        Icon::X,
        t!(lang, "save-action-cancel"),
        Message::SaveActionCancel,
        STRIP_PADDING,
        widgets::neutral,
    )
}

/// The save-name text field shared by the rename / duplicate / new-save forms,
/// differing only in the draft-changed and submit messages it emits.
fn save_name_input<'a>(
    lang: &LanguageIdentifier,
    draft: &'a str,
    on_input: impl Fn(String) -> Message + 'a,
    on_submit: Message,
) -> Element<'a, Message> {
    text_input(&t!(lang, "save-name-placeholder"), draft)
        .on_input(on_input)
        .on_submit(on_submit)
        .style(widgets::chunky_text_input)
        .padding(STRIP_PADDING)
        .width(Length::Fill)
        .into()
}

// ---------- New-save template helpers ----------

/// Localized "<game-variant> - <template-display>" (or just
/// "<game-variant>" when no template is chosen yet), safe to drop
/// straight into the new-save text field. Uses the full variant-aware
/// display name so multi-version games like BN6 Gregar/Falzar get
/// disambiguated.
fn suggest_save_name(lang: &unic_langid::LanguageIdentifier, game: rom::GameRef, template: Option<&str>) -> String {
    let game_name = crate::library::game::display_name(lang, game);
    let label = template.map(|raw| template_label(lang, game.family_and_variant().0, raw));
    save::suggest_name(&game_name, label.as_deref())
}

/// The target for creating a new save: the picked version (it is picked
/// even before any save of it exists), when its ROM is owned. Empty
/// otherwise.
/// The template New save leads with while there are no saves at all.
/// A version without it leads with its default template.
const FIRST_SAVE_TEMPLATE: &str = "Virgo Panel Format Bushido [f-00.xyz]";

/// Which of the New save dialog's templates (by name) it starts on:
/// [`FIRST_SAVE_TEMPLATE`] while there are no saves, else the default
/// template, else the only one.
fn preselected_template(names: &[&str], no_saves: bool) -> Option<usize> {
    names
        .iter()
        .position(|n| no_saves && *n == FIRST_SAVE_TEMPLATE)
        .or_else(|| names.iter().position(|n| n.is_empty()))
        .or((names.len() == 1).then_some(0))
}

fn creation_games(loadout: &Selection, scanners: &Catalog) -> Vec<rom::GameRef> {
    let Some(game) = loadout.game() else {
        return Vec::new();
    };
    let owned = scanners.roms.read().contains_key(&game);
    if owned { vec![game] } else { Vec::new() }
}

/// One new-save template: its pick and the picture the save picker
/// would lead with for it.
struct TemplateOption {
    choice: widgets::Choice<(rom::GameRef, String)>,
    icon: Option<iced::widget::image::Handle>,
}

/// Picker entries for the new-save dialog: the picked version's
/// templates.
fn creation_template_options(
    lang: &unic_langid::LanguageIdentifier,
    loadout: &Selection,
    scanners: &Catalog,
) -> Vec<TemplateOption> {
    let games = creation_games(loadout, scanners);
    let mut out = Vec::new();
    for g in games {
        for (name, template) in save::templates(g) {
            out.push(TemplateOption {
                choice: save_template_choice(lang, g, &name),
                icon: loadout_strip::save_data_icon(loadout, scanners, g, template.as_ref()),
            });
        }
    }
    out
}

/// Bare localized template label (e.g. "Heat Guts"), without any
/// variant prefix. Empty `raw` is an unnamed default template; the
/// `.save-megaman` attr usually carries the right label for it.
fn template_label(lang: &unic_langid::LanguageIdentifier, family: &str, raw: &str) -> String {
    save::template_label(lang, family, raw).unwrap_or_else(|| {
        if raw.is_empty() {
            t!(lang, "save-template-default")
        } else {
            raw.to_string()
        }
    })
}

/// One entry in the "new save" template pick_list: a concrete variant
/// plus a raw template name, with a display label resolved via
/// `game-<family>.save-<name>`. No version tag: only the picked
/// version's templates are offered. The value is `(variant, raw
/// template name)` — the two together pick a unique creation target.
fn save_template_choice(
    lang: &unic_langid::LanguageIdentifier,
    game: rom::GameRef,
    raw: &str,
) -> widgets::Choice<(rom::GameRef, String)> {
    let label = template_label(lang, game.family_and_variant().0, raw);
    widgets::Choice::new((game, raw.to_string()), label)
}

// ---------- "Commit to a match" CTA chrome ----------
//
// Shared between the bottom strip's Fight button and the lobby's
// Ready toggle — both are the same "slam this to fight" affordance,
// so they wear the same chrome.

#[cfg(test)]
mod first_save_tests {
    use super::*;

    #[test]
    fn new_save_starts_on_the_sample_build_only_while_there_are_no_saves() {
        for (family, variant) in [("sf3", 0), ("rnr3", 0)] {
            let red_joker = crate::library::game::find_by_family_and_variant(family, variant).unwrap();
            let templates = save::templates(red_joker);
            let names: Vec<&str> = templates.iter().map(|(n, _)| n.as_str()).collect();
            let sample = names.iter().position(|n| *n == FIRST_SAVE_TEMPLATE).expect("Red Joker has the sample");
            assert_eq!(preselected_template(&names, true), Some(sample));
            assert_eq!(names[preselected_template(&names, false).unwrap()], "");
        }
        // Black Ace has no sample: its default template.
        for (family, variant) in [("sf3", 1), ("rnr3", 1)] {
            let black_ace = crate::library::game::find_by_family_and_variant(family, variant).unwrap();
            let templates = save::templates(black_ace);
            let names: Vec<&str> = templates.iter().map(|(n, _)| n.as_str()).collect();
            assert_eq!(names[preselected_template(&names, true).unwrap()], "");
        }
        assert_eq!(preselected_template(&[], true), None);
    }
}
