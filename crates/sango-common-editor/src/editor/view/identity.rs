use super::*;
use sweeten::widget::row;

/// The strip above the tab body, around whatever card identifies the save
/// (a game's own, from
/// [`GameSaveEditor::identity_strip`](crate::editor::GameSaveEditor::identity_strip)).
/// Everything that isn't the card lives here, so an overriding game inherits
/// the chrome instead of rebuilding it — and every save's strip is the same
/// strip.
///
/// `card` carries its own `[4, 6]` inset (so its content sits at 12px
/// horizontal / 10px vertical off the pane's edges) rather than being padded
/// here, so a card that is a press target keeps that room inside its hover
/// highlight. It must not wrap, or the strip grows when it
/// runs out of room.
///
/// `lead` is the embedder's own control at the strip's left edge, ahead of
/// the card (the replay viewer's widen button); it never clips.
pub fn render_identity_strip<'a>(
    lead: Option<Element<'a, Action>>,
    card: Element<'a, Action>,
    actions: Element<'a, Action>,
) -> Element<'a, Action> {
    identity_strip(lead, card, actions)
}

/// [`render_identity_strip`] whose card wraps instead of being cut off:
/// the card (a [`wrap_bar`](super::wrap_bar) of its controls, usually)
/// takes the width the lead and actions leave and wraps inside it; once
/// that is under `card_min_width`, the actions move to a line of their
/// own, at the right, and the card has the whole first line.
pub fn render_identity_strip_wrapping<'a>(
    lead: Option<Element<'a, Action>>,
    card: Element<'a, Action>,
    actions: Element<'a, Action>,
    card_min_width: f32,
) -> Element<'a, Action> {
    container(
        super::wrap_bar()
            .spacing(0.0)
            .push_maybe(lead.map(|lead| container(lead).padding([0.0, 4.0])))
            .push_stretch(card, card_min_width)
            .push_end(container(actions).padding([0.0, 4.0])),
    )
    .padding(6.0)
    .width(Fill)
    .style(crate::widgets::pane)
    .into()
}

fn identity_strip<'a>(
    lead: Option<Element<'a, Action>>,
    card: Element<'a, Action>,
    actions: Element<'a, Action>,
) -> Element<'a, Action> {
    // A little horizontal breathing room for the actions cluster (none
    // vertically — the row centers it).
    let actions = container(actions).padding([0.0, 4.0]);
    // The card takes the Fill slot (which is what pushed the actions to the
    // right edge before) and clips: when the strip runs out of room the card
    // is what gets cut off, so Edit / Play stay reachable no matter how far
    // in the drawer is dragged. Its content doesn't wrap, so the cut lands
    // mid-name or mid-stats rather than reflowing into a taller strip.
    container(
        row![]
            .push(lead.map(|lead| container(lead).padding([0.0, 4.0])))
            .push(container(card).width(Fill).clip(true))
            .push(actions)
            .align_y(Alignment::Center)
            .width(Fill),
    )
    .padding(6.0)
    .width(Fill)
    .style(crate::widgets::pane)
    .into()
}
