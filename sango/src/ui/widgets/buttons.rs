//! The ⋮ "more actions" button and the nav tab pills.

use super::*;

/// A ⋮ "more actions" button: [`icon_button`] chrome on the trigger,
/// the standard dropdown overlay for the actions. `label` is the
/// hover tooltip; each item's message fires on selection (the
/// dropdown closes itself, on selection or click-away). Disabled
/// (greyed, won't open) when `enabled` is false — for rows whose
/// actions all need a selection to act on.
pub fn menu_button<'a, M: Clone + 'a>(
    icon: Icon,
    label: String,
    items: Vec<MenuItem<M>>,
    enabled: bool,
    padding: [f32; 2],
) -> Element<'a, M> {
    let btn = menu_button::MenuButton::new(
        icon.widget(),
        items,
        enabled,
        padding,
        crate::ui::style::STANDARD_PADDING,
        neutral,
    );
    // Tooltip above, not below — below is where the dropdown lands,
    // and the bubble lingers while the cursor rests on the trigger.
    tooltip(btn, tooltip_bubble(label), tooltip::Position::Top)
        .gap(4)
        .into()
}

/// Larger pill for the global top nav (Play / Replays).
/// TEXT_HEADING-sized icon + label so the chrome reads as the
/// primary navigation for the whole app.
pub fn nav_tab_button<'a, M: Clone + 'a>(icon: Icon, label: String, msg: M, active: bool) -> Element<'a, M> {
    pill_tab(icon, Some(label), msg, active, true)
}

/// [`nav_tab_button`] with an attention dot: a small primary-glow pip
/// floated over the pill's top-right corner, for "something is live
/// on this tab while you're looking at another" (e.g. an open lobby).
/// The pip is an overlay, not row content — it takes no layout space,
/// so the pill is exactly [`nav_tab_button`]-sized whether the dot is
/// lit, unlit, or never there, and the tab strip never shifts.
pub fn nav_tab_button_badged<'a, M: Clone + 'a>(
    icon: Icon,
    label: String,
    msg: M,
    active: bool,
    badge: bool,
) -> Element<'a, M> {
    let pill = pill_tab(icon, Some(label), msg, active, true);
    if !badge {
        return pill;
    }
    pill_tab_badge(pill, |theme| theme.palette().primary)
}

/// Icon-only variant of [`nav_tab_button`] for the right-aligned
/// utility tabs (Patches, Settings).
pub fn nav_icon_tab_button<'a, M: Clone + 'a>(
    icon: Icon,
    tooltip_label: String,
    msg: M,
    active: bool,
) -> Element<'a, M> {
    let stacked = pill_tab(icon, None, msg, active, true);
    tooltip(stacked, tooltip_bubble(tooltip_label), tooltip::Position::Bottom)
        .gap(4)
        .into()
}
