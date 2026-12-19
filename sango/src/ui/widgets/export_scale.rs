//! The replay export's scale and its picker.

use super::*;

/// The replay export's scale as its picker shows it (see
/// [`replay_export_scale_picker`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExportScale {
    /// `0` is raw output, `1..=10` an MP4 at that whole upscale.
    pub scale: u8,
    /// The video has a set size, which the scale doesn't change: only
    /// whether it is raw or MP4 is left to pick, so the picker is the
    /// Format one.
    pub format_only: bool,
}

impl ExportScale {
    /// The scale an MP4 pick in the Format picker sets: the one in use,
    /// or, coming from raw, a new install's (so a later switch back to
    /// "Fit the screens" has a sensible size).
    pub fn mp4(self) -> u8 {
        if self.scale == 0 {
            crate::config::default_replay_export_scale()
        } else {
            self.scale
        }
    }
}

/// The replay renderer's shared quality/scale picker. Full replay
/// exports and marked clips both edit the same setting, so they use
/// this one control too: `0` is raw output at native resolution and
/// `1..=10` is a lossy integer upscale. With a set video size it is a
/// Format picker instead, MP4 or raw (see [`ExportScale::format_only`]).
pub fn replay_export_scale_picker<'a, M: Clone + 'a>(
    lang: &'a unic_langid::LanguageIdentifier,
    pick: ExportScale,
    on_select: impl Fn(u8) -> M,
    on_toggle: Option<fn(bool) -> M>,
) -> Element<'a, M> {
    let scale = pick.scale.min(10);
    let raw_label = || crate::i18n::t!(lang, "replays-export-scale-raw").to_string();
    let value_label = |scale: u8| {
        if scale == 0 {
            raw_label()
        } else if pick.format_only {
            "MP4".to_string()
        } else {
            format!("{scale}×")
        }
    };
    let current_label = value_label(scale);
    let (icon, title, items) = if pick.format_only {
        let items = vec![
            MenuItem::toggle("MP4".to_string(), on_select(pick.mp4()), scale != 0),
            MenuItem::toggle(raw_label(), on_select(0), scale == 0),
        ];
        (Icon::Clapperboard, crate::i18n::t!(lang, "replays-export-format"), items)
    } else {
        let items = (0..=10)
            .map(|candidate| MenuItem::toggle(value_label(candidate), on_select(candidate), candidate == scale))
            .collect();
        (Icon::Scaling, crate::i18n::t!(lang, "replays-export-scale"), items)
    };
    let mut picker = MenuButton::new(
        row![
            icon.widget().size(14.0),
            text(format!("{title}: {current_label}")).size(TEXT_CAPTION),
            Icon::ChevronDown.widget().size(12.0),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
        items,
        true,
        [4.0, 8.0],
        crate::ui::style::STANDARD_PADDING,
        neutral,
    )
    .menu_width(144.0);
    if let Some(on_toggle) = on_toggle {
        picker = picker.on_toggle(on_toggle);
    }
    // No tooltip: the label already says it, and a bubble above the
    // picker covers whatever sits there.
    picker.into()
}
