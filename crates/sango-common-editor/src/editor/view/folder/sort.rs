//! The library's and the folder's sort orders ([`LibrarySort`]).

use std::cmp::Ordering;

use super::super::*;

/// Localized label for a [`LibrarySort`] picker entry. A free function
/// (not a method) because the enum is save-view *state*, public API in
/// sango-gamesupport, while the strings live in this crate's bundle.
pub fn library_sort_label(sort: LibrarySort, lang: &LanguageIdentifier) -> String {
    match sort {
        LibrarySort::Id => t!(lang, "folder-sort-id"),
        LibrarySort::Name => t!(lang, "folder-sort-name"),
        LibrarySort::Attack => t!(lang, "folder-sort-attack"),
        LibrarySort::Element => t!(lang, "folder-sort-element"),
        LibrarySort::Hex => t!(lang, "folder-sort-hex"),
        LibrarySort::Abcd => t!(lang, "folder-sort-abcd"),
        LibrarySort::Color => t!(lang, "folder-sort-color"),
        LibrarySort::Number => t!(lang, "folder-sort-number"),
    }
}

/// The library's chip IDs in `sort` order, high to low when `descending`.
pub(crate) fn library_order(loaded: &OpenSave, sort: LibrarySort, descending: bool) -> Vec<usize> {
    sorted_library_entries(loaded, &|id| loaded.chip_is_legal(id), sort, descending)
        .into_iter()
        .map(|(id, _)| id)
        .collect()
}

/// What a [`LibrarySort`] compares cards by.
struct SortEntry {
    id: usize,
    /// The game's own "ID" order, where the ROM gives one.
    order: usize,
    name_order: usize,
    name: String,
    atk: u32,
    elem: usize,
    /// The color's slot (see `CardType::color_slot`), then the package
    /// card type: a type shares its cards' in-game color (Example Type is
    /// Mega's), so without its own slot its cards would only part from
    /// that class by the ID tiebreak, which no order flips.
    color: (usize, Option<String>),
    count: usize,
}

impl SortEntry {
    fn new(id: usize, info: &dyn crate::dataview::rom::Chip, name: String, count: usize) -> Self {
        SortEntry {
            id,
            order: info.library_sort_order().unwrap_or(id),
            name_order: info.library_name_order().unwrap_or(id),
            name,
            atk: info.library_attack(),
            elem: info.element(),
            // A type that keeps its class sorts with the class unless it
            // names its own place.
            color: match info.card_type().filter(|t| t.separate_class || t.color_slot.is_some()) {
                Some(t) => (t.color_slot.unwrap_or(info.library_color() * 2 + 2), Some(t.name.clone())),
                None => (info.library_color() * 2 + 1, None),
            },
            count,
        }
    }
}

/// Sort cards by `sort`, high to low when `descending`. All ties fall back
/// to the game's ID order, then the ID, so the order stays stable. Like
/// the game's, they stay that way round when `descending`.
fn sort_entries<T>(entries: &mut [T], entry: impl Fn(&T) -> &SortEntry, sort: LibrarySort, descending: bool) {
    type E = SortEntry;
    let cmp: fn(&E, &E) -> Ordering = match sort {
        LibrarySort::Id => |a, b| a.order.cmp(&b.order),
        LibrarySort::Name => |a, b| a.name.cmp(&b.name),
        LibrarySort::Attack => |a, b| a.atk.cmp(&b.atk),
        LibrarySort::Element => |a, b| a.elem.cmp(&b.elem),
        LibrarySort::Hex => |a, b| a.id.cmp(&b.id),
        LibrarySort::Abcd => |a, b| a.name_order.cmp(&b.name_order),
        LibrarySort::Color => |a, b| a.color.cmp(&b.color),
        LibrarySort::Number => |a, b| a.count.cmp(&b.count),
    };
    entries.sort_by(|a, b| {
        let (a, b) = (entry(a), entry(b));
        let ordered = if descending { cmp(b, a) } else { cmp(a, b) };
        ordered.then(a.order.cmp(&b.order)).then(a.id.cmp(&b.id))
    });
}

/// The shown folder's slots in `sort` order, the empty ones last. Number
/// is the copies in this folder (`func_ov112_021671e4`).
pub(crate) fn folder_order(
    loaded: &OpenSave,
    folder: Option<usize>,
    sort: LibrarySort,
    descending: bool,
) -> Vec<usize> {
    let Some(chips_view) = loaded.save.view_chips(loaded.assets.as_ref()) else {
        return Vec::new();
    };
    let folder_idx = crate::dataview::save::shown_folder(&*chips_view, folder);
    let chips: Vec<_> = (0..chips_view.folder_size())
        .map(|slot| chips_view.chip(folder_idx, slot))
        .collect();
    let mut rows: Vec<(usize, SortEntry)> = Vec::new();
    for (slot, chip) in chips.iter().enumerate() {
        let Some(chip) = chip else { continue };
        let Some(info) = loaded.assets.chip(chip.id) else { continue };
        let copies = chips.iter().flatten().filter(|c| c.id == chip.id).count();
        let name = info.name().unwrap_or_default();
        rows.push((slot, SortEntry::new(chip.id, &*info, name, copies)));
    }
    sort_entries(&mut rows, |(_, entry)| entry, sort, descending);
    let mut order: Vec<usize> = rows.into_iter().map(|(slot, _)| slot).collect();
    let rest: Vec<usize> = (0..chips.len()).filter(|slot| !order.contains(slot)).collect();
    order.extend(rest);
    order
}

/// The library's rows of the IDs `legal` lets in, in `sort` order, high
/// to low when `descending`.
pub(super) fn sorted_library_entries(
    loaded: &OpenSave,
    legal: &dyn Fn(usize) -> bool,
    sort: LibrarySort,
    descending: bool,
) -> Vec<(usize, String)> {
    let assets = loaded.assets.as_ref();
    let box_counts = match (sort, loaded.save.view_chips(loaded.assets.as_ref())) {
        (LibrarySort::Number, Some(chips_view)) => chips_view.box_counts(),
        _ => Vec::new(),
    };
    let mut rows: Vec<SortEntry> = Vec::new();
    for id in 0..assets.num_chips() {
        if !legal(id) {
            continue;
        }
        let Some(info) = assets.chip(id) else { continue };
        let Some(name) = info.name() else { continue };
        // The game/patch legality ranges decide which card IDs are offered;
        // inventory counts do not constrain the editor's library.
        let count = box_counts.get(id).copied().unwrap_or(0);
        rows.push(SortEntry::new(id, &*info, name, count));
    }
    sort_entries(&mut rows, |entry| entry, sort, descending);
    rows.into_iter().map(|e| (e.id, e.name)).collect()
}
