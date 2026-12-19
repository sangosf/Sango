//! The save editors' staged-edit types ([`ChipEdit`] & friends) and
//! their in-memory appliers: resolve against the ROM assets, write
//! through the dataview's mutable views, and rebuild any derived
//! mirrors (the anti-cheat folder/library)
//! so they stay in sync. No disk I/O — the commit path only checksums
//! and writes.
//!
//! [`apply`] keeps everything the *model* derives in step by itself. A
//! frontend's own derived state — anything it baked out of the assets
//! for drawing — it cannot know about, so `apply` reports what it
//! invalidated and leaves the re-deriving to the caller. See
//! [`Invalidation`].

use crate::model::SaveModel;

/// A single folder edit staged by the folder editor. Applied to the
/// save save in memory; not persisted to disk until the user hits
/// Save (the host's save-edit commit).
#[derive(Debug, Clone)]
pub enum ChipEdit {
    /// Put card `chip_id` in the first empty folder slot.
    AddChip { chip_id: usize },
    /// Fill empty slots with card `chip_id` until the folder holds
    /// `copies` of it or has no empty slot left.
    AddChipCopies { chip_id: usize, copies: usize },
    /// Empty `slot`.
    RemoveChip { slot: usize },
    /// Empty every slot in `slots` (each in place, as [`RemoveChip`]).
    ///
    /// [`RemoveChip`]: ChipEdit::RemoveChip
    RemoveChips { slots: Vec<usize> },
    /// Reorder: move the card at `from` to `to` (an ordered move that shifts
    /// the slots in between; a gap moves like any card). REG/TAG slot
    /// pointers follow the moved cards.
    MoveChip { from: usize, to: usize },
    /// Re-order the whole folder: slot `i` takes what slot `order[i]` held.
    /// `order` names every slot once. REG/TAG slot pointers follow the chips.
    ArrangeChips { order: Vec<usize> },
    /// Empty every folder slot (and clear REG/TAG).
    ClearFolder,
    /// Toggle `slot` as the folder's Regular chip (clear if already set).
    ToggleRegular { slot: usize },
    /// Set (or clear, with `None`) the folder's Tag chip pair.
    SetTags(Option<[usize; 2]>),
}

/// A game's own staged edit — the extension point for save sections
/// whose model lives in the game's crates rather than here. The game's
/// editor crate defines the edit type and its application; it reaches the
/// concrete save through [`crate::save::AsAny`]. Applications follow the same
/// contract as the shared appliers: mutate the in-memory save (keeping
/// any anti-cheat mirror in sync), no disk I/O.
pub trait GameEdit: std::fmt::Debug + Send + Sync {
    #[must_use = "an edit can invalidate frontend-derived art; see Invalidation"]
    fn apply(&self, save: &mut SaveModel) -> Invalidation;
}

/// One staged edit to the save save, unifying the per-editor edit
/// types so hosts can route every editor through a single effect.
#[derive(Debug, Clone)]
pub enum Edit {
    /// A folder edit, to the folder given (`None` the equipped one).
    Chips(Option<usize>, ChipEdit),
    /// A game's own edit (anything without a shared model) — see
    /// [`GameEdit`]. `Arc` so `Edit` stays `Clone`.
    Game(std::sync::Arc<dyn GameEdit>),
}

/// What an applied edit invalidated in state the *frontend* derived from
/// this save, and which only it can rebuild. The model's own derived
/// caches (the anti-cheat folder/library mirror) are kept in step by the
/// appliers themselves and never appear here. No edit invalidates
/// anything today; the type stays so [`GameEdit`] keeps its contract.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Invalidation {}

/// Apply one staged edit to the in-memory save save. A frontend reads
/// `save.save` directly, so the change shows immediately; nothing is
/// written to disk until the host's save-edit commit.
///
/// Act on the returned [`Invalidation`] to keep frontend-side derived
/// art in step.
#[must_use = "an edit can invalidate frontend-derived art; see Invalidation"]
pub fn apply_edit(save: &mut SaveModel, edit: Edit) -> Invalidation {
    match edit {
        Edit::Chips(folder, e) => {
            apply_chip_edit(save, folder, e);
            Invalidation::default()
        }
        Edit::Game(e) => e.apply(save),
    }
}

/// Apply one staged [`ChipEdit`] to a save save's folder `folder`
/// (`None` the equipped one), in memory. Guards that need the ROM assets
/// (folder limits) resolve against `save` first; the edit itself then
/// reads and writes through one [`ChipsViewMut`] and rebuilds the
/// anti-cheat folder/library mirror so it stays in sync with the edit.
/// No disk I/O — the commit path only checksums and writes.
pub fn apply_chip_edit(save: &mut SaveModel, folder: Option<usize>, edit: ChipEdit) {
    use crate::save::Chip;

    /// Rewrite the whole folder: every chip slot plus the REG/TAG pointers.
    fn write_folder(
        chips: &mut (dyn crate::save::ChipsViewMut + '_),
        folder_idx: usize,
        new_chips: &[Option<Chip>],
        regular: Option<usize>,
        tags: Option<[usize; 2]>,
    ) {
        for (slot, chip) in new_chips.iter().enumerate() {
            match chip {
                Some(chip) => {
                    chips.set_chip(folder_idx, slot, chip.clone());
                }
                None => {
                    chips.clear_chip(folder_idx, slot);
                }
            }
        }
        chips.set_regular_chip_index(folder_idx, regular);
        chips.set_tag_chip_indexes(folder_idx, tags);
    }

    /// Whether the chip in `slot` passes `rule` (for games where only
    /// Standard chips, and package card types that allow it, can be the
    /// Regular or a Tag chip).
    fn slot_may(save: &SaveModel, folder_idx: usize, slot: usize, rule: fn(&dyn crate::rom::Chip) -> bool) -> bool {
        save.save
            .view_chips(&*save.assets)
            .and_then(|v| v.chip(folder_idx, slot))
            .and_then(|c| save.assets.chip(c.id))
            .is_some_and(|c| rule(c.as_ref()))
    }

    let folder_idx = match save.save.view_chips(&*save.assets) {
        Some(v) => crate::save::shown_folder(&*v, folder),
        None => return,
    };

    // Guards that read the ROM assets, resolved before the mutable chips view
    // is taken. Folder class/copy limits are intentionally not guards: the
    // editor warns about them but still permits the addition.
    match &edit {
        ChipEdit::ToggleRegular { slot } => {
            // Setting a new Regular needs a Standard card where the folder
            // asks for one (the editor greys the toggle out otherwise).
            // Clearing is free.
            let current = save
                .save
                .view_chips(&*save.assets)
                .and_then(|v| v.regular_chip_index(folder_idx))
                .flatten();
            if current != Some(*slot) {
                let limits = crate::legality::folder_limits(save.save.as_ref(), &*save.assets, folder_idx);
                if limits.reg_tag_standard_only && !slot_may(save, folder_idx, *slot, crate::rom::may_be_regular) {
                    return;
                }
            }
        }
        ChipEdit::SetTags(Some([a, b])) => {
            // Reject a pair that isn't two Standard cards where the folder
            // asks for that (the editor greys out the toggle that would
            // form it, so this is a backstop). `None` clears the pair and
            // is always allowed.
            let limits = crate::legality::folder_limits(save.save.as_ref(), &*save.assets, folder_idx);
            if limits.reg_tag_standard_only
                && !(slot_may(save, folder_idx, *a, crate::rom::may_be_tag)
                    && slot_may(save, folder_idx, *b, crate::rom::may_be_tag))
            {
                return;
            }
        }
        _ => {}
    }

    let Some(mut chips) = save.save.view_chips_mut(&*save.assets) else {
        return;
    };
    let folder_size = chips.folder_size();
    let folder: Vec<Option<Chip>> = (0..folder_size).map(|i| chips.chip(folder_idx, i)).collect();
    let regular = chips.regular_chip_index(folder_idx).flatten();
    let tags = chips.tag_chip_indexes(folder_idx).flatten();

    match edit {
        ChipEdit::AddChip { chip_id } => {
            // The first empty slot takes the card; nothing else moves. No-op
            // if the folder is full.
            let Some(gap) = (0..folder_size).find(|&i| folder[i].is_none()) else {
                return;
            };
            chips.set_chip(folder_idx, gap, Chip { id: chip_id });
            return;
        }
        ChipEdit::AddChipCopies { chip_id, copies } => {
            let held = folder.iter().flatten().filter(|c| c.id == chip_id).count();
            let gaps = (0..folder_size).filter(|&i| folder[i].is_none());
            for slot in gaps.take(copies.saturating_sub(held)) {
                chips.set_chip(folder_idx, slot, Chip { id: chip_id });
            }
        }
        ChipEdit::RemoveChip { slot } => {
            // The slot empties in place; nothing else moves.
            if slot >= folder_size || folder[slot].is_none() {
                return;
            }
            chips.clear_chip(folder_idx, slot);
            if regular == Some(slot) {
                chips.set_regular_chip_index(folder_idx, None);
            }
            if tags.is_some_and(|t| t.contains(&slot)) {
                chips.set_tag_chip_indexes(folder_idx, None);
            }
            return;
        }
        ChipEdit::RemoveChips { slots } => {
            for slot in slots.into_iter().filter(|&s| s < folder_size && folder[s].is_some()) {
                chips.clear_chip(folder_idx, slot);
                if regular == Some(slot) {
                    chips.set_regular_chip_index(folder_idx, None);
                }
                if tags.is_some_and(|t| t.contains(&slot)) {
                    chips.set_tag_chip_indexes(folder_idx, None);
                }
            }
            return;
        }
        ChipEdit::MoveChip { from, to } => {
            // Ordered move (remove at `from`, insert at `to`); a gap keeps
            // its place in line like a card. REG/TAG slot pointers follow
            // the permutation.
            if from == to || from >= folder_size || to >= folder_size {
                return;
            }
            let mut new_chips = folder;
            let moved = new_chips.remove(from);
            new_chips.insert(to, moved);

            let remap = |i: usize| crate::model::rules::reorder_index(i, from, to);
            write_folder(
                &mut *chips,
                folder_idx,
                &new_chips,
                regular.map(remap),
                tags.map(|[a, b]| [remap(a), remap(b)]),
            );
        }
        ChipEdit::ArrangeChips { order } => {
            if order.len() != folder_size || (0..folder_size).any(|slot| !order.contains(&slot)) {
                return;
            }
            let new_chips: Vec<Option<Chip>> = order.iter().map(|&slot| folder[slot].clone()).collect();
            let remap = |slot: usize| order.iter().position(|&from| from == slot).unwrap_or(slot);
            write_folder(
                &mut *chips,
                folder_idx,
                &new_chips,
                regular.map(remap),
                tags.map(|[a, b]| [remap(a), remap(b)]),
            );
        }
        ChipEdit::ClearFolder => {
            write_folder(&mut *chips, folder_idx, &vec![None; folder_size], None, None);
        }
        ChipEdit::ToggleRegular { slot } => {
            // Clicking the regular chip again clears it; otherwise set it.
            chips.set_regular_chip_index(folder_idx, if regular == Some(slot) { None } else { Some(slot) });
        }
        ChipEdit::SetTags(pair) => {
            chips.set_tag_chip_indexes(folder_idx, pair);
        }
    }

    // Keep the anti-cheat folder/library mirror in sync with the edit, so
    // commit only has to checksum + write (see SaveEditCommit).
    chips.rebuild_anticheat();
}
