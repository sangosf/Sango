use super::*;
use crate::platform::video::ds_layout;

/// Each Custom Screen is cut from the delay after it opens to the
/// lead before it closes; one too short for both is left whole.
#[test]
fn skip_custom_screen_cuts_between_the_delay_and_the_lead() {
    let skip = SkipCustomScreen {
        on: true,
        delay: 1.0,
        lead: 0.5,
        first_delay: 2.0,
        wait_ok: false,
    };
    // The round's first one waits the first delay; a later round's
    // first one too.
    assert_eq!(
        skip.cuts(&[(100, 1000), (1100, 2000), (2100, 2180), (5000, 6000)], &[0, 4000]),
        vec![(100, 220, 970), (1100, 1160, 1970), (5000, 5120, 5970)]
    );
    assert!(SkipCustomScreen { on: false, ..skip }.cuts(&[(100, 1000)], &[0]).is_empty());
}

/// The export scale is remembered, and a config from before it was
/// starts at the even 4x.
#[test]
fn replay_export_scale_is_kept_and_defaults_to_4() {
    let config: Config = serde_json::from_value(serde_json::json!({})).unwrap();
    assert_eq!(config.replay_export_scale, 4);
    assert_eq!(Config::default().replay_export_scale, 4);
    let config: Config = serde_json::from_value(serde_json::json!({ "replay_export_scale": 0 })).unwrap();
    assert_eq!(config.replay_export_scale, 0);
}

/// An export layout from before the picture-in-picture's area was
/// kept reads with none, and none isn't written.
#[test]
fn replay_export_pip_area_defaults_to_none() {
    let config: Config =
        serde_json::from_value(serde_json::json!({ "replay_export_layout": { "opponent": "PictureInPicture" } }))
            .unwrap();
    assert_eq!(config.replay_export_layout.pip_made_in, None);
    assert_eq!(config.replay_export_layout.opponent, OpponentView::PictureInPicture);
    let json = serde_json::to_value(ReplayExportLayout::default()).unwrap();
    assert!(json.get("pip_made_in").is_none());
}

/// "Match the replay viewer" takes the opponent view and, one
/// console shown, the Replays settings with their picture-in-picture
/// place and the area it was set in; the video size stays.
#[test]
fn matching_the_viewer_takes_one_console_and_its_pip() {
    let mut c = Config::default();
    c.opponent_view = OpponentView::PictureInPicture;
    let one = DsLayoutKey::one(DsLayoutContext::Replays);
    let mut d = c.display(one);
    d.layout = ds_layout::LayoutType::Horizontal;
    d.gap = 8;
    d.pip = Some(ds_layout::ScreenPlace {
        x: 1.0,
        y: 0.0,
        scale: 3.0,
    });
    c.set_display(one, d);
    c.fractional_scaling = true;
    let mut l = ReplayExportLayout {
        size: Some((1280, 720)),
        ..Default::default()
    };
    assert_eq!(l.match_viewer(&c, (1920.0, 1000.0), c.opponent_view), vec![]);
    assert_eq!(l.size, Some((1280, 720)));
    assert_eq!(l.opponent, OpponentView::PictureInPicture);
    assert_eq!(l.display, d);
    assert!(!l.integer);
    assert_eq!(l.pip_made_in, Some((1920.0, 1000.0)));
}

/// With both consoles one over the other, the both-consoles settings
/// come over with the one-console places the viewer's split panes
/// use; four-screen places and the upscale algorithm are said to be
/// left out.
#[test]
fn matching_the_viewer_takes_both_consoles_and_says_what_it_leaves() {
    let mut c = Config::default();
    c.opponent_view = OpponentView::StackVertically;
    c.video_filter = "hq2x".into();
    let one = DsLayoutKey::one(DsLayoutContext::Replays);
    let both = DsLayoutKey::both(DsLayoutContext::Replays);
    let place = |x| {
        ds_layout::Placement::new(
            ds_layout::ScreenPlace { x, y: 0.0, scale: 2.0 },
            ds_layout::ScreenPlace { x, y: 1.0, scale: 2.0 },
        )
    };
    let mut d1 = c.display(one);
    d1.layout = ds_layout::LayoutType::Custom;
    d1.set_placements(one, Some(&[place(0.25)]));
    c.set_display(one, d1);
    let mut d2 = c.display(both);
    d2.layout = ds_layout::LayoutType::Custom;
    d2.sizing = ds_layout::Sizing::EmphasizeBottom;
    d2.swap = true;
    c.set_display(both, d2);
    let mut l = ReplayExportLayout::default();
    // No four-screen places: the split panes' one-console places.
    assert_eq!(l.match_viewer(&c, (1920.0, 1000.0), c.opponent_view), vec![ViewerGap::Effect]);
    assert_eq!(l.opponent, OpponentView::StackVertically);
    assert_eq!(l.display.sizing, ds_layout::Sizing::EmphasizeBottom);
    assert_eq!(l.display.placement(one, 0), d1.placement(one, 0));
    assert_eq!(l.pip_made_in, None);
    d2.set_placements(both, Some(&[place(0.0), place(1.0)]));
    c.set_display(both, d2);
    c.video_filter.clear();
    assert_eq!(l.match_viewer(&c, (1920.0, 1000.0), c.opponent_view), vec![ViewerGap::FourScreens]);
    assert_eq!(l.display.placement(one, 0), d1.placement(one, 0));
}

/// The export's own opponent view picks which of the viewer's
/// settings come over, and stays.
#[test]
fn matching_the_viewer_keeps_the_exports_opponent_view() {
    let mut c = Config::default();
    c.opponent_view = OpponentView::Off;
    let one = DsLayoutKey::one(DsLayoutContext::Replays);
    let both = DsLayoutKey::both(DsLayoutContext::Replays);
    let mut d1 = c.display(one);
    d1.layout = ds_layout::LayoutType::Vertical;
    c.set_display(one, d1);
    let mut d2 = c.display(both);
    d2.layout = ds_layout::LayoutType::Horizontal;
    d2.gap = 24;
    c.set_display(both, d2);
    let mut l = ReplayExportLayout {
        opponent: OpponentView::StackVertically,
        ..Default::default()
    };
    l.match_viewer(&c, (1920.0, 1000.0), l.opponent);
    assert_eq!(l.opponent, OpponentView::StackVertically);
    assert_eq!(l.display.layout, ds_layout::LayoutType::Horizontal);
    assert_eq!(l.display.gap, 24);
    l.opponent = OpponentView::Off;
    l.match_viewer(&c, (1920.0, 1000.0), l.opponent);
    assert_eq!(l.opponent, OpponentView::Off);
    assert_eq!(l.display.layout, ds_layout::LayoutType::Vertical);
}

/// The encoder choices are remembered; a config from before them,
/// or one missing a part, gets what renders always used (Standard,
/// Balanced) with share-safe colour.
#[test]
fn replay_export_encoding_is_kept_and_defaults_to_standard() {
    use sango_replay_renderer::{ColorMode, Encoding, Quality, Speed};
    let config: Config = serde_json::from_value(serde_json::json!({})).unwrap();
    assert_eq!(config.replay_export_encoding, Encoding::default());
    assert_eq!(
        Encoding::default(),
        Encoding {
            quality: Quality::Standard,
            speed: Speed::Balanced,
            color: ColorMode::ShareSafe,
            sharp_colors: true,
        }
    );
    let config: Config =
        serde_json::from_value(serde_json::json!({ "replay_export_encoding": { "quality": "High" } })).unwrap();
    assert_eq!(
        config.replay_export_encoding,
        Encoding {
            quality: Quality::High,
            ..Encoding::default()
        }
    );
}

/// The export's sound is remembered; a config from before it gets
/// the shown player's console alone.
#[test]
fn replay_export_audio_is_kept_and_defaults_to_the_shown_player() {
    use sango_replay_renderer::ExportAudio;
    let config: Config = serde_json::from_value(serde_json::json!({})).unwrap();
    assert_eq!(config.replay_export_audio, ExportAudio::ShownPlayer);
    let config: Config = serde_json::from_value(serde_json::json!({ "replay_export_audio": "BothMixed" })).unwrap();
    assert_eq!(config.replay_export_audio, ExportAudio::BothMixed);
}
