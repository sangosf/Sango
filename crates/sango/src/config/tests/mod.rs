//! The config's tests, by topic, and the full `config.json` they share.

use super::*;
use sango_library::config::DEFAULT_MATCHMAKING_ENDPOINT;

mod ds_display;
mod replay_export;

/// A `config.json` as the single-struct config wrote it, every key
/// present and every value off its default, so a key either half
/// stops reading shows up as a changed value on the way back out.
fn every_key() -> serde_json::Value {
    // Apart: one macro this deep overflows its recursion limit.
    let placements = serde_json::json!({
        "matches": {"top": {"x": 0.0, "y": 0.5, "scale": 2.0}, "bottom": {"x": 1.0, "y": 1.0, "scale": 1.5}},
        "replays": null,
        "spectating": null,
        "replays_both": [
            {"top": {"x": 0.0, "y": 0.0, "scale": 2.0}, "bottom": {"x": 0.0, "y": 1.0, "scale": 2.0}},
            {"top": {"x": 1.0, "y": 0.0, "scale": 2.0}, "bottom": {"x": 1.0, "y": 1.0, "scale": 2.0}},
        ],
        "spectating_both": null,
    });
    let mut every = serde_json::json!({
        "nickname": "someone",
        "show_first_launch": true,
        "language": "ja-JP",
        "streamer_mode": true,
        "theme": "Light",
        "accent": "RollPink",
        "firmware_color": 13,
        "data_path": "/home/someone/Tango",
        "matchmaking_endpoint": "wss://example.invalid/mm",
        "spectate_endpoint": "wss://example.invalid/spectate",
        "spectate_noise_ranges": true,
        "spectate_public_shown": 1023,
        "mod_list": "",
        "main_mod_list": "off",
        "enable_patch_autoupdate": false,
        "video_filter": "hq3x",
        "fractional_scaling": true,
        "ds_display": {
            "layout": "Hybrid",
            "rotation": "Deg90",
            "gap": 8,
            "sizing": "EmphasizeBottom",
            "swap": true,
            "swap_emphasis": true,
            "aspect_top": "Wide16x9",
            "aspect_bottom": "Ds3",
            "filter": true,
            "custom_top": 3.0,
            "custom_bottom": 2.0,
        },
        "ds_custom_top": "3",
        "ds_custom_bottom": "2",
        "ds_rendering": {
            "renderer": "OpenGlCompute",
            "scale": 5,
            "hires_coordinates": false,
            "better_polygons": true,
        },
        "replay_view_rendering": {
            "renderer": "OpenGl",
            "scale": 3,
            "hires_coordinates": true,
            "better_polygons": false,
        },
        "replay_export_rendering": {
            "renderer": "OpenGlCompute",
            "scale": 4,
            "hires_coordinates": true,
            "better_polygons": false,
        },
        "replay_export_layout": {
            "size": [1920, 1080],
            "display": {
                "layout": "Horizontal",
                "rotation": "Deg0",
                "gap": 2,
                "sizing": "Auto",
                "swap": false,
                "swap_emphasis": false,
                "aspect_top": "Native",
                "aspect_bottom": "Native",
                "filter": true,
                "custom_top": 3.0,
                "custom_bottom": 2.0,
            },
            "integer": false,
            "opponent": "PictureInPicture",
            "pip_made_in": [1920.0, 1000.0],
        },
        "replay_export_scale": 2,
        "replay_export_encoding": {
            "quality": "Lossless",
            "speed": "SmallerFile",
            "color": "Editing",
            "sharp_colors": false,
        },
        "replay_export_inputs": true,
        "replay_export_input_players": [false, true],
        "replay_export_custom_speedup": true,
        "replay_export_no_battle_music": true,
        "replay_export_advanced": true,
        "replay_export_skip_custom": { "on": true, "delay": 0.25, "lead": 2.5, "first_delay": 3.0, "wait_ok": true },
        "replay_export_pov": true,
        "replay_export_pads": [null, { "x": 0.25, "y": 0.75, "scale": 1.5 }],
        "replay_export_pov_place": { "x": 0.5, "y": 0.0, "scale": 1.0 },
        "replay_export_audio": "SeparateTracks",
        "replay_input_pads": [{ "x": 0.25, "y": 0.5, "scale": 1.5 }, null],
        "replay_input_players": [true, false],
        "vsync": true,
        "netgraph_moves_screen": true,
        "hide_netgraph": true,
        "hide_mouse": false,
        "hide_mouse_seconds": 1.5,
        "show_fps": true,
        "game_window": "TwoWindows",
        "game_window_places": [{ "position": [-1900.0, 40.0], "size": [800.0, 600.0], "fullscreen": true }, { "position": null, "size": null, "fullscreen": false }],
        "net_sim_tester": true,
        "hide_spectate_name": true,
        "replay_as_match": true,
        "sf3_sim14": true,
        "hold_guessed_frames": true,
        "fast_vsync": true,
        "show_replay_inputs": true,
        "show_replay_pov": false,
        "replay_pov_place": { "x": 0.5, "y": 0.25, "scale": 1.0 },
        "opponent_view": "StackVertically",
        "live_opponent_view": "PictureInPicture",
        "pvp_setup_pane_widths": [300.0, 512.5],
        "enable_updater": false,
        "allow_prerelease_upgrades": true,
        "last_game": ["sf3", 1],
        "last_family": "sf3",
        "last_save_per_family": { "sf3": "saves/black_ace.sav" },
        "last_save_per_version": { "sf3/0": "saves/red_joker.sav", "sf3/1": "saves/black_ace.sav" },
        "last_mods_per_version": { "sf3/1": [["sf3_jp_sound", "1.0.0"]] },
        "save_file_per_save": { "saves/black_ace.sav": 1 },
        "last_match_type_per_family": { "sf3": [1, 0] },
        "favorite_patches": ["sf3_pvp"],
        "last_window_size": [1280.0, 720.0],
        "last_window_maximized": true,
        "window_geometry_unverified": true,
        "last_window_position": [-1920.0, 0.0],
        "fullscreen": true,
        "ui_scale": 1.25,
        "volume": 0.5,
        "keep_audio_pitch": false,
        "low_latency_audio": true,
        "sf3_no_battle_music": true,
        "frame_delay": 7,
        "relay_mode": "Never",
        "last_blind_setup": true,
        "spectate_dont_allow": true,
        "spectate_public_preset": "ShowHand",
        "spectate_password_preset": "ShowEverything",
        "spectate_password_shown": null,
        "spectate_hidden_noise": null,
        "show_opponent_setup": true,
        "sf3_direct_input": false,
        "sf3_solo_input": false,
        "input_mapping": serde_json::to_value(crate::platform::input::Mapping::default()).unwrap(),
        "replay_custom_screen_speedup": true,
        "replay_autoplay_queue": false,
        "show_debug_tab": true,
        "package_notes": { "sf3_pvp": { "seen": "1.1.0", "silenced": true } },
    });
    every["ds_display"]["placements"] = placements;
    every["ds_edit_mode"] = serde_json::json!("Manual");
    let mut replays = every["ds_display"].clone();
    replays["layout"] = serde_json::json!("Custom");
    replays["pip"] = serde_json::json!({"x": 0.25, "y": 0.75, "scale": 2.0});
    every["ds_display_for"] = serde_json::json!([replays.clone(), null, null, null]);
    every["ds_display_hidden"] = serde_json::json!([null, replays]);
    every
}

#[test]
fn a_full_config_round_trips_unchanged() {
    let raw = every_key();
    let config: Config = serde_json::from_value(raw.clone()).unwrap();
    assert_eq!(serde_json::to_value(&config).unwrap(), raw);
}

/// A fresh config writes exactly the keys the single-struct config
/// did: the library half isn't nested under a `library` key, and
/// `cache_dir` (a host location, resolved per launch) stays out.
#[test]
fn a_default_config_writes_the_same_keys() {
    let keys = |v: &serde_json::Value| {
        v.as_object()
            .expect("config serializes as one object")
            .keys()
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(
        keys(&serde_json::to_value(Config::default()).unwrap()),
        keys(&every_key())
    );
}

/// Sim 15 was a setting before it was the default: whatever a config
/// from then says, it starts on the default now.
#[test]
fn the_old_sim_15_setting_does_not_carry_over() {
    for old in [true, false] {
        let config: Config = serde_json::from_value(serde_json::json!({ "sf3_sim15": old })).unwrap();
        assert!(!config.sf3_sim14);
        assert!(serde_json::to_value(&config).unwrap().get("sf3_sim15").is_none());
    }
}

/// An older build's "everything" (0x3ff, before the setup was an item)
/// reads as everything; the same number saved since reads as everything
/// but the setup.
#[test]
fn everything_but_the_setup_stays_unticked() {
    use sango_match::spectator::{EVERYTHING, SETUP};
    let mut c = Config::default();
    c.spectate_public_shown = Some(0x3ff);
    assert_eq!(c.spectate_shown(), EVERYTHING);
    c.spectate_public_shown = Some(0x3ff | crate::config::SHOWN_SAVED);
    assert_eq!(c.spectate_shown(), EVERYTHING & !SETUP);
}

/// A config file from an older build — missing keys added since —
/// still loads, with unset fields on both halves at their defaults.
#[test]
fn an_old_config_missing_keys_still_loads() {
    let raw = r#"{
        "nickname": "someone",
        "streamer_mode": true,
        "patch_repo": "https://example.invalid/patches",
        "frame_delay": 7,
        "input_mapping": { "keyboard": {} }
    }"#;
    let config: Config = serde_json::from_str(raw).unwrap();
    assert_eq!(config.nickname.as_deref(), Some("someone"));
    assert!(config.streamer_mode);
    assert_eq!(config.frame_delay, 7);
    assert_eq!(config.matchmaking_endpoint, DEFAULT_MATCHMAKING_ENDPOINT);
    assert!(config.enable_patch_autoupdate);
    assert!(config.enable_updater);
    assert!(!config.hide_netgraph);
    assert!(config.hide_mouse);
    assert_eq!(config.hide_mouse_seconds, 2.0);
    assert_eq!(config.ui_scale, 1.0);
    assert_eq!(config.volume, 1.0);
    assert_eq!(config.pvp_setup_pane_widths, [0.0; 2]);
    assert_eq!(config.language, sango_library::lang::FALLBACK_LANG);
    assert_eq!(config.opponent_view, OpponentView::Off);
}

/// A config.json with no keys at all loads as a fresh install: a
/// missing key takes [`Config::default`]'s value, never its type's
/// (a field-level `#[serde(default)]` would give `false` for
/// fullscreen and the setup drawer, and Natural with no gap for the
/// screens). The fit to the monitor is the one thing only a new
/// setup gets ([`Config::defaults`]).
#[test]
fn an_empty_config_loads_as_a_fresh_install() {
    let loaded = serde_json::to_value(serde_json::from_str::<Config>("{}").unwrap()).unwrap();
    let fresh = serde_json::to_value(Config::default()).unwrap();
    let (serde_json::Value::Object(loaded), serde_json::Value::Object(fresh)) = (loaded, fresh) else {
        panic!("a config serializes to an object");
    };
    let differ: Vec<&String> = fresh.keys().filter(|k| loaded.get(*k) != fresh.get(*k)).collect();
    assert!(differ.is_empty(), "{differ:?} load differently than a fresh install");
    assert_eq!(loaded.len(), fresh.len());
}

#[test]
fn legacy_names_still_load() {
    let config: Config =
        serde_json::from_value(serde_json::json!({ "show_opponent_pip": true, "accent": "BassGold" })).unwrap();
    assert_eq!(config.opponent_view, OpponentView::PictureInPicture);
    assert_eq!(config.accent, AccentColor::BassPurple);

    let off: Config = serde_json::from_value(serde_json::json!({ "show_opponent_pip": false })).unwrap();
    assert_eq!(off.opponent_view, OpponentView::Off);

    let json = serde_json::to_value(config).unwrap();
    assert_eq!(json.get("opponent_view"), Some(&serde_json::json!("PictureInPicture")));
    assert!(json.get("show_opponent_pip").is_none());
}

#[test]
fn firmware_color_is_picked_once_for_existing_profiles() {
    let mut config: Config = serde_json::from_str("{}").unwrap();
    assert!(config.pick_default_firmware_color());
    let color = config.firmware_color.unwrap();
    assert_eq!(sango_net_protocol::control::ds_firmware_color(color), Some(color));
    let mut reloaded: Config = serde_json::from_value(serde_json::to_value(config).unwrap()).unwrap();
    assert!(!reloaded.pick_default_firmware_color());
    assert_eq!(reloaded.firmware_color, Some(color));
}

#[test]
fn nickname_limit_counts_unicode_characters() {
    let name = "星".repeat(24);
    assert_eq!(nickname_overflow(&name), None);
    assert_eq!(nickname_overflow(&format!("{name}光")), Some(name.len()));
}

#[test]
fn a_long_saved_nickname_is_shortened_on_load() {
    let name = "星".repeat(24);
    let config: Config = serde_json::from_value(serde_json::json!({ "nickname": format!("{name}光") })).unwrap();
    assert_eq!(config.nickname.as_deref(), Some(name.as_str()));
}

#[test]
fn an_out_of_range_frame_delay_is_clamped_on_load() {
    let config: Config = serde_json::from_value(serde_json::json!({ "frame_delay": 99 })).unwrap();
    assert_eq!(config.frame_delay, crate::session::pvp::MAX_FRAME_DELAY);
}

#[test]
fn opponent_views_are_saved_by_name_not_by_place() {
    // The menus list Stack vertically first; a saved value keeps its meaning.
    for view in OpponentView::ORDER {
        let json = serde_json::to_string(&view).unwrap();
        assert_eq!(serde_json::from_str::<OpponentView>(&json).unwrap(), view);
    }
    assert_eq!(serde_json::to_string(&OpponentView::StackVertically).unwrap(), "\"StackVertically\"");
    assert_eq!(
        serde_json::from_str::<OpponentView>("\"StackHorizontally\"").unwrap(),
        OpponentView::StackHorizontally
    );
    let config: Config = serde_json::from_value(serde_json::json!({
        "opponent_view": "StackHorizontally",
        "live_opponent_view": "StackVertically",
    }))
    .unwrap();
    assert_eq!(config.opponent_view, OpponentView::StackHorizontally);
    assert_eq!(config.live_opponent_view, OpponentView::StackVertically);
}
