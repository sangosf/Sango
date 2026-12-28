//! The choices of the editor's pickers (and Settings' own), and the
//! settings a Screen sizing gives.

use crate::config::{DsDisplay, DsLayoutContext, DsLayoutKey};
use crate::platform::video::ds_layout::{self, LayoutType, Screen, Sizing};
use crate::ui::screen_layout::{key_params, lay_out, place_rect, Scene};

/// `scene`'s settings with a Screen sizing picked: laid out as it lays
/// them out. In the Custom layout, each screen takes the size it would
/// have in Natural with that sizing, staying centered where it is.
pub fn sized(scene: &Scene, sizing: Sizing) -> DsDisplay {
    let mut out = scene.display;
    out.sizing = sizing;
    if scene.display.layout != LayoutType::Custom
        || matches!(sizing, Sizing::TopOnly | Sizing::BottomOnly | Sizing::Custom)
    {
        return out;
    }
    let mut places = scene.places();
    // The two screens take the sizing's sizes (Hybrid mode's large copy
    // keeps its own).
    let natural = DsDisplay {
        layout: LayoutType::Natural,
        sizing: if sizing == Sizing::Auto { Sizing::Even } else { sizing },
        hybrid: false,
        ..scene.display
    };
    let params = key_params(natural, scene.key, scene.view, !scene.params.integer);
    // The panes Natural would lay each console out in.
    let panes: Vec<(f32, f32)> = Scene {
        display: natural,
        params,
        ..*scene
    }
    .panes()
    .iter()
    .map(|pane| pane.size)
    .collect();
    for (console, p) in places.iter_mut().enumerate() {
        let pane = panes.get(console).or(panes.first()).copied().unwrap_or(scene.area);
        let laid = lay_out(scene.key, pane.0, pane.1, params);
        for screen in [Screen::Top, Screen::Bottom] {
            let Some(want) = laid.screen_scale(screen) else {
                continue;
            };
            let (x0, y0, x1, y1) = place_rect(scene, screen, p.get(screen));
            let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            let mut new = p.get(screen);
            new.scale = want;
            let (a0, b0, a1, b1) = place_rect(scene, screen, new);
            let (w, h) = (a1 - a0, b1 - b0);
            new.x = ds_layout::share_of_room((cx - w / 2.0).clamp(0.0, (scene.area.0 - w).max(0.0)), scene.area.0 - w);
            new.y = ds_layout::share_of_room((cy - h / 2.0).clamp(0.0, (scene.area.1 - h).max(0.0)), scene.area.1 - h);
            *p.get_mut(screen) = new;
        }
    }
    out.set_placements(scene.key, Some(&places));
    out
}

/// The Screen sizing picker's choices, each with the settings it gives.
pub fn sizing_choices(lang: &unic_langid::LanguageIdentifier, scene: &Scene) -> Vec<(Sizing, String, DsDisplay)> {
    use crate::i18n::t;
    // Both top screens laid out as one console's two: either console's
    // emphasized, or Custom's sizes.
    if scene.key.joint() {
        return [
            (Sizing::Even, "settings-ds-sizing-even"),
            (Sizing::EmphasizeTop, "settings-ds-sizing-emphasize-console-1"),
            (Sizing::EmphasizeBottom, "settings-ds-sizing-emphasize-console-2"),
            (Sizing::Custom, "settings-ds-sizing-custom"),
        ]
        .into_iter()
        .map(|(s, label)| (s, t(lang, label), sized(scene, s)))
        .collect();
    }
    // One console's top screen alone.
    if scene.key.hidden {
        return vec![(Sizing::TopOnly, t(lang, "settings-ds-sizing-top-only"), scene.display)];
    }
    [
        (Sizing::Even, "settings-ds-sizing-even"),
        (Sizing::EmphasizeTop, "settings-ds-sizing-emphasize-top"),
        (Sizing::EmphasizeBottom, "settings-ds-sizing-emphasize-bottom"),
        (Sizing::Auto, "settings-ds-sizing-auto"),
        (Sizing::TopOnly, "settings-ds-sizing-top-only"),
        (Sizing::BottomOnly, "settings-ds-sizing-bottom-only"),
        (Sizing::Custom, "settings-ds-sizing-custom"),
    ]
    .into_iter()
    .map(|(s, label)| (s, t(lang, label), sized(scene, s)))
    .collect()
}

/// The Layout picker's choices (Hybrid is Hybrid mode's tick).
pub fn layout_options(lang: &unic_langid::LanguageIdentifier) -> Vec<(LayoutType, String)> {
    use crate::i18n::t;
    vec![
        (LayoutType::Natural, t(lang, "settings-ds-layout-natural")),
        (LayoutType::Vertical, t(lang, "settings-ds-layout-vertical")),
        (LayoutType::Horizontal, t(lang, "settings-ds-layout-horizontal")),
        (LayoutType::Custom, t(lang, "settings-ds-layout-custom")),
    ]
}

/// The Layout picker's choices for a configuration: one console's top
/// screen alone is centered or placed (Custom); both top screens laid
/// out as one console's have Natural follow the stacking.
pub fn layout_options_for(lang: &unic_langid::LanguageIdentifier, key: DsLayoutKey) -> Vec<(LayoutType, String)> {
    use crate::i18n::t;
    if key.hidden && !key.both {
        return vec![
            (LayoutType::Natural, t(lang, "settings-ds-layout-centered")),
            (LayoutType::Custom, t(lang, "settings-ds-layout-custom")),
        ];
    }
    let mut options = layout_options(lang);
    if key.joint() {
        options[0].1 = t(lang, "settings-ds-layout-natural-stacking");
    }
    options
}

/// The layout a configuration's picker shows: one console's top screen
/// alone is centered (Natural) in every layout but Custom.
pub fn shown_layout(key: DsLayoutKey, layout: LayoutType) -> LayoutType {
    if key.hidden && !key.both && layout != LayoutType::Custom {
        LayoutType::Natural
    } else {
        layout
    }
}

/// The swap ticks' names for a configuration: both top screens laid out
/// as one console's trade the consoles.
pub fn swap_labels(lang: &unic_langid::LanguageIdentifier, key: DsLayoutKey) -> (String, String) {
    use crate::i18n::t;
    if key.joint() {
        (t(lang, "settings-ds-swap-consoles"), t(lang, "settings-ds-swap-console-emphasis"))
    } else {
        (t(lang, "settings-ds-swap"), t(lang, "settings-ds-swap-emphasis"))
    }
}

/// The Rotation picker's choices.
pub fn rotation_options() -> Vec<(ds_layout::Rotation, String)> {
    use ds_layout::Rotation;
    vec![
        (Rotation::Deg0, "0°".into()),
        (Rotation::Deg90, "90°".into()),
        (Rotation::Deg180, "180°".into()),
        (Rotation::Deg270, "270°".into()),
    ]
}

/// The aspect pickers' choices.
pub fn aspect_options(lang: &unic_langid::LanguageIdentifier) -> Vec<(ds_layout::Aspect, String)> {
    use crate::i18n::t;
    use ds_layout::Aspect;
    vec![
        (Aspect::Native, t(lang, "settings-ds-aspect-native")),
        (Aspect::Ds3, t(lang, "settings-ds-aspect-3ds")),
        (Aspect::Wide16x9, "16:9".into()),
        (Aspect::Wide21x9, "21:9".into()),
        (Aspect::Window, t(lang, "settings-ds-aspect-window")),
    ]
}

/// The name a Custom layout goes by in the settings. `hide_spectating`:
/// live spectating kept a secret for trailer footage (Debug tab).
pub fn key_label(lang: &unic_langid::LanguageIdentifier, key: DsLayoutKey, hide_spectating: bool) -> String {
    use crate::i18n::t;
    let context = match key.context {
        DsLayoutContext::Matches => t(lang, "layout-editor-matches"),
        DsLayoutContext::Replays => t(lang, "layout-editor-replays"),
        DsLayoutContext::Spectating if hide_spectating => "???? ??????????".to_string(),
        DsLayoutContext::Spectating => t(lang, "layout-editor-spectating"),
    };
    let label = if key.both {
        crate::t!(lang, "layout-editor-both-consoles-of", context = context)
    } else {
        context
    };
    if key.hidden {
        crate::t!(lang, "layout-editor-hidden-of", context = label)
    } else {
        label
    }
}

/// The Video Filter picker's choices, by `config.video_filter` key: "None"
/// for the pass-through, the others by their own names.
pub fn video_filter_options(lang: &unic_langid::LanguageIdentifier) -> Vec<crate::ui::widgets::Choice<String>> {
    crate::platform::video::effects::EFFECTS
        .iter()
        .map(|effect| {
            let label = if effect.id.is_empty() {
                crate::i18n::t(lang, "settings-video-filter-none")
            } else {
                effect.name.to_string()
            };
            crate::ui::widgets::Choice::new(effect.id.into(), label)
        })
        .collect()
}

#[cfg(test)]
mod key_label_tests {
    use super::*;

    #[test]
    fn live_spectating_can_be_hidden() {
        let lang: unic_langid::LanguageIdentifier = "en-US".parse().unwrap();
        for key in DsLayoutKey::ALL {
            let (shown, hidden) = (key_label(&lang, key, false), key_label(&lang, key, true));
            if key.context == DsLayoutContext::Spectating {
                assert!(hidden.starts_with("???? ??????????"), "{hidden}");
                assert!(!hidden.to_lowercase().contains("spectat"), "{hidden}");
            } else {
                assert_eq!(shown, hidden);
            }
        }
    }
}
