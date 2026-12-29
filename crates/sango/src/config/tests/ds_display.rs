use super::*;
use crate::platform::video::ds_layout;

/// Splitting the settings model into a library half and a frontend
/// half must not change what lands on disk: a full config loads into
/// the two halves and writes back out as the same flat object, key
/// for key and value for value.
#[test]
fn smart_default_at_1440p_is_six_and_three() {
    // The new-setup DS arrangement: side by side, an 8 px gap.
    let display = Config::default().ds_display;
    assert_eq!(smart_custom_sizes(2560.0, 1440.0, &display), Some((6.0, 3.0)));
    // Emphasize top's 5 and 2 is within 2.5x: kept.
    assert_eq!(smart_custom_sizes(1920.0, 1080.0, &display), None);
}

/// Playing's 1440p default (Custom 6 and 3) on a fresh config.
fn smart_1440p() -> Config {
    let mut c = Config::default();
    c.ds_display.sizing = ds_layout::Sizing::Custom;
    c.ds_display.custom_top = 6.0;
    c.ds_display.custom_bottom = 3.0;
    c
}

#[test]
fn both_consoles_default_to_emphasize_top() {
    let c = smart_1440p();
    let playing = c.ds_display;
    for context in [DsLayoutContext::Replays, DsLayoutContext::Spectating] {
        let both = c.display(DsLayoutKey::both(context));
        assert_eq!(both.sizing, ds_layout::Sizing::EmphasizeTop);
        // Everything else still Playing's.
        assert_eq!(DsDisplay { sizing: playing.sizing, ..both }, playing);
        // One console (and so the picture-in-picture) keeps Playing's.
        assert_eq!(c.display(DsLayoutKey::one(context)), playing);
    }
    // Both top screens as one console's two: even.
    let both_hidden = DsLayoutKey::both(DsLayoutContext::Spectating).with_hidden(true);
    assert_eq!(c.display(both_hidden).sizing, ds_layout::Sizing::Even);
    assert_eq!(c.display(DsLayoutKey::one(DsLayoutContext::Spectating).with_hidden(true)), playing);
    // Nothing is written while they follow.
    let json = serde_json::to_value(&c).unwrap();
    assert_eq!(json["ds_display_for"], serde_json::json!([null, null, null, null]));
}

/// An older build's Hybrid layout reads as Natural with Hybrid mode
/// on, and is written back as it was until changed.
#[test]
fn a_stored_hybrid_layout_reads_as_hybrid_mode() {
    let mut every = every_key();
    assert_eq!(every["ds_display"]["layout"], serde_json::json!("Hybrid"));
    every["ds_display_for"][0]["layout"] = serde_json::json!("Hybrid");
    let c: Config = serde_json::from_value(every.clone()).unwrap();
    for key in DsLayoutKey::ALL {
        let d = c.display(key);
        assert_ne!(d.layout, ds_layout::LayoutType::Hybrid, "{key:?}");
    }
    let playing = c.display(DsLayoutKey::one(DsLayoutContext::Matches));
    assert_eq!((playing.layout, playing.hybrid), (ds_layout::LayoutType::Natural, true));
    let replays = c.display(DsLayoutKey::one(DsLayoutContext::Replays));
    assert_eq!((replays.layout, replays.hybrid), (ds_layout::LayoutType::Natural, true));
    assert_eq!(serde_json::to_value(&c).unwrap(), every);
    // Hybrid mode is written only when on.
    let mut d = DsDisplay::default();
    assert!(serde_json::to_value(d).unwrap().get("hybrid").is_none());
    d.hybrid = true;
    assert_eq!(serde_json::to_value(d).unwrap()["hybrid"], serde_json::json!(true));
    let back: DsDisplay = serde_json::from_value(serde_json::to_value(d).unwrap()).unwrap();
    assert_eq!(back, d);
}

/// A large copy's place kept from before is no place while Hybrid
/// mode is off: "Swap screens" trades the two screens' spots again,
/// and the copy isn't kept.
#[test]
fn a_kept_large_copy_is_left_out_while_hybrid_mode_is_off() {
    let key = DsLayoutKey::one(DsLayoutContext::Matches);
    let at = |x, y| ds_layout::ScreenPlace { x, y, scale: 2.0 };
    let three = ds_layout::Placement {
        hybrid: Some(at(0.5, 0.5)),
        ..ds_layout::Placement::new(at(0.0, 0.0), at(1.0, 1.0))
    };
    let mut d = DsDisplay {
        layout: ds_layout::LayoutType::Custom,
        hybrid: true,
        ..DsDisplay::default()
    };
    d.set_placements(key, Some(&[three]));
    d.swap = true;
    // On: "Swap screens" picks the copy's screen, the spots kept.
    assert_eq!(d.placement(key, 0), Some(three));
    // Off: two screens, their spots traded.
    d.hybrid = false;
    let p = d.placement(key, 0).unwrap();
    assert_eq!(p.hybrid, None);
    assert_eq!(((p.top.x, p.top.y), (p.bottom.x, p.bottom.y)), ((1.0, 1.0), (0.0, 0.0)));
    assert_eq!(d.placements_of(key), Some(vec![p]));
    // Kept so, the copy left out.
    d.set_placements(key, Some(&[p]));
    assert_eq!(d.placements.get(key, 0).unwrap().hybrid, None);
    assert_eq!(d.placement(key, 0), Some(p));
}

#[test]
fn joint_default_is_even_natural() {
    let mut c = smart_1440p();
    let both = DsLayoutKey::both(DsLayoutContext::Spectating);
    let mut d = c.display(both);
    d.layout = ds_layout::LayoutType::Hybrid;
    d.swap = true;
    d.swap_emphasis = true;
    d.gap = 12;
    d.aspect_top = ds_layout::Aspect::Wide16x9;
    d.custom_top = 4.0;
    c.set_display(both, d);
    let joint = both.with_hidden(true);
    let one_hidden = DsLayoutKey::one(DsLayoutContext::Spectating).with_hidden(true);
    assert!(joint.joint() && !both.joint() && !one_hidden.joint());
    let j = c.display(joint);
    assert_eq!(j.layout, ds_layout::LayoutType::Natural);
    assert_eq!(j.sizing, ds_layout::Sizing::Even);
    assert!(!j.swap && !j.swap_emphasis);
    // The rest followed: one aspect and size for both top screens.
    assert_eq!(j.gap, 12);
    assert_eq!((j.aspect_top, j.aspect_bottom), (ds_layout::Aspect::Wide16x9, ds_layout::Aspect::Wide16x9));
    assert_eq!((j.custom_top, j.custom_bottom), (4.0, 4.0));
    // Nothing written for it while it follows.
    assert_eq!(c.ds_display_hidden, [None; 2]);
    assert_eq!(c.ds_display_joint, None);
    // Its own, saved apart from where older builds kept theirs.
    let mut own = j;
    own.sizing = ds_layout::Sizing::EmphasizeBottom;
    own.swap = true;
    c.set_display(joint, own);
    assert_eq!(c.ds_display_hidden, [None; 2]);
    assert_eq!(c.display(joint), own);
    let back: Config = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
    assert_eq!(back.display(joint), own);
}

/// An older build's own settings for both bottom screens hidden are
/// a copy of those with them shown: what meant nothing there (each
/// console drew its own top screen in its half) doesn't now lay the
/// two top screens out uneven, swapped or in a fixed stacking.
#[test]
fn an_older_joint_copy_starts_as_a_new_one() {
    let mut c = smart_1440p();
    let joint = DsLayoutKey::both(DsLayoutContext::Spectating).with_hidden(true);
    let older = DsDisplay {
        layout: ds_layout::LayoutType::Vertical,
        sizing: ds_layout::Sizing::Custom,
        swap: true,
        swap_emphasis: true,
        gap: 12,
        aspect_top: ds_layout::Aspect::Wide16x9,
        ..c.ds_display
    };
    c.ds_display_hidden[1] = Some(older);
    let j = c.display(joint);
    assert_eq!(j.layout, ds_layout::LayoutType::Natural);
    assert_eq!(j.sizing, ds_layout::Sizing::Even);
    assert!(!j.swap && !j.swap_emphasis);
    // What it set that still means the same stays.
    assert_eq!(j.gap, 12);
    assert_eq!((j.aspect_top, j.aspect_bottom), (ds_layout::Aspect::Wide16x9, ds_layout::Aspect::Wide16x9));
    // Top only (all older builds offered) is even too.
    c.ds_display_hidden[1] = Some(DsDisplay {
        sizing: ds_layout::Sizing::TopOnly,
        ..older
    });
    assert_eq!(c.display(joint).sizing, ds_layout::Sizing::Even);
    // A Custom layout keeps its places: each console's top screen's.
    let at = |x: f32| ds_layout::ScreenPlace { x, y: 0.5, scale: 2.0 };
    let mut custom = DsDisplay {
        layout: ds_layout::LayoutType::Custom,
        ..older
    };
    let one = |x: f32| ds_layout::Placement::new(at(x), at(x));
    custom.placements.spectating_both_hidden = Some([one(0.0), one(1.0)]);
    c.ds_display_hidden[1] = Some(custom);
    let j = c.display(joint);
    assert_eq!(j.layout, ds_layout::LayoutType::Custom);
    assert_eq!(j.placement(joint, 0).map(|p| (p.top.x, p.bottom.x)), Some((0.0, 1.0)));
    // Once changed here, its own is read, the older copy left as it
    // was for older builds.
    let mut own = j;
    own.sizing = ds_layout::Sizing::EmphasizeTop;
    c.set_display(joint, own);
    assert_eq!(c.display(joint).sizing, ds_layout::Sizing::EmphasizeTop);
    assert_eq!(c.ds_display_hidden[1], Some(custom));
}

#[test]
fn joint_places_round_trip_and_swap() {
    use ds_layout::{Placement, ScreenPlace};
    let joint = DsLayoutKey::both(DsLayoutContext::Spectating).with_hidden(true);
    let at = |x: f32, scale: f32| ScreenPlace { x, y: 0.5, scale };
    let j = Placement {
        top: at(0.0, 3.0),
        bottom: at(1.0, 2.0),
        made_in: Some((1920.0, 1080.0)),
        hybrid: None,
    };
    let mut d = DsDisplay::default();
    d.set_placements(joint, Some(&[j]));
    // Kept as each console's top screen, as older builds read them.
    let [a, b] = d.placements.spectating_both_hidden.unwrap();
    assert_eq!((a.top, b.top), (j.top, j.bottom));
    assert_eq!((a.made_in, b.made_in), (j.made_in, j.made_in));
    assert_eq!(d.placement(joint, 0), Some(j));
    assert_eq!(d.placement(joint, 1), None);
    assert_eq!(d.placements_of(joint), Some(vec![j]));
    // Swaps trade the consoles' spots and sizes; set as drawn, they
    // read back the same.
    d.swap = true;
    d.swap_emphasis = true;
    let drawn = d.placement(joint, 0).unwrap();
    assert_eq!((drawn.top.x, drawn.top.scale), (1.0, 2.0));
    assert_eq!((drawn.bottom.x, drawn.bottom.scale), (0.0, 3.0));
    d.set_placements(joint, Some(&[drawn]));
    assert_eq!(d.placements.joint(), Some(j));
    d.set_placements(joint, None);
    assert_eq!(d.placements.spectating_both_hidden, None);
}

#[test]
fn a_playing_change_freezes_both_at_emphasize_top() {
    let mut c = smart_1440p();
    let matches = DsLayoutKey::one(DsLayoutContext::Matches);
    let mut m = c.display(matches);
    m.gap = 16;
    c.set_display(matches, m);
    for i in [1, 3] {
        let kept = c.ds_display_for[i].expect("frozen when Playing's changed");
        assert_eq!(kept.sizing, ds_layout::Sizing::EmphasizeTop);
        assert_eq!(kept.gap, 8);
    }
    assert_eq!(c.ds_display_for[0].map(|d| d.sizing), Some(ds_layout::Sizing::Custom));
    assert_eq!(c.display(DsLayoutKey::both(DsLayoutContext::Replays)).gap, 8);
}

#[test]
fn a_both_configuration_of_its_own_keeps_its_sizing() {
    let mut c = smart_1440p();
    let replays_both = DsLayoutKey::both(DsLayoutContext::Replays);
    let mut d = c.display(replays_both);
    d.sizing = ds_layout::Sizing::Custom;
    c.set_display(replays_both, d);
    assert_eq!(c.display(replays_both).sizing, ds_layout::Sizing::Custom);
    // A saved one (older configs' too) is read as it is.
    let back: Config = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
    assert_eq!(back.display(replays_both).sizing, ds_layout::Sizing::Custom);
}

/// Why: in half a 1440p pane side by side, Playing's 6 and 3 shrink
/// to an even 2 and 2; Emphasize top keeps the top screen large.
#[test]
fn emphasize_top_fits_half_a_1440p_pane() {
    let display = Config::default().ds_display;
    let scales = |sizing, custom| {
        let laid = ds_layout::setup(
            1270.0,
            1300.0,
            ds_layout::Params {
                layout: display.layout,
                rotation: display.rotation,
                sizing,
                gap: display.gap,
                integer: true,
                swap: display.swap,
                aspect_top: display.aspect_top,
                aspect_bottom: display.aspect_bottom,
                custom,
                placement: None,
                hybrid: false,
            },
        );
        (
            laid.screen_scale(ds_layout::Screen::Top).unwrap(),
            laid.screen_scale(ds_layout::Screen::Bottom).unwrap(),
        )
    };
    assert_eq!(scales(ds_layout::Sizing::Custom, Some((6.0, 3.0))), (2.0, 2.0));
    assert_eq!(scales(ds_layout::Sizing::EmphasizeTop, None), (3.0, 1.0));
}

#[test]
fn ds_multiplier_whole_unless_fractional() {
    assert_eq!(parse_ds_multiplier(" 6 ", false), Some(6.0));
    assert_eq!(parse_ds_multiplier("2.5", false), None);
    assert_eq!(parse_ds_multiplier("2.5", true), Some(2.5));
    assert_eq!(parse_ds_multiplier("0", true), None);
    assert_eq!(parse_ds_multiplier("x", true), None);
}

/// Settings' Interactive mode picks no configuration: its Bilinear
/// filtering is all of them's, and changes nothing else in any.
#[test]
fn bilinear_filtering_everywhere() {
    for mut c in [Config::default(), smart_1440p()] {
        let replays = DsLayoutKey::one(DsLayoutContext::Replays);
        let mut d = c.display(replays);
        d.gap = 16;
        d.filter = true;
        c.set_display(replays, d);
        c.ds_display.filter = false;
        assert!(!c.filtered_everywhere());
        let before = DsLayoutKey::ALL.map(|k| c.display(k));
        let own = c.ds_display_for.map(|d| d.is_some());
        for on in [true, false] {
            c.set_filter_everywhere(on);
            assert_eq!(c.filtered_everywhere(), on);
            for (k, was) in DsLayoutKey::ALL.into_iter().zip(before) {
                assert_eq!(c.display(k), DsDisplay { filter: on, ..was });
            }
        }
        assert_eq!(c.ds_display_for.map(|d| d.is_some()), own);
    }
}

/// A new setup sets its screens up in the screens editor; a saved choice
/// stays.
#[test]
fn screen_setup_starts_interactive() {
    assert_eq!(Config::default().ds_edit_mode, DsEditMode::Interactive);
    let saved: Config = serde_json::from_value(serde_json::json!({"ds_edit_mode": "Manual"})).unwrap();
    assert_eq!(saved.ds_edit_mode, DsEditMode::Manual);
}
