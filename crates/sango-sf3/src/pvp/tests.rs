use sango_backend_melonds::GameSupport;

/// The registration follows the setting, and its sim version with it,
/// so the lobby keeps players on different settings apart; the fixed
/// ones don't move.
#[test]
fn the_sim_version_follows_the_direct_input_setting() {
    let read_back = || super::settings_of(super::US_RJ.sim_version());
    super::set_direct_input(false);
    assert_eq!(super::US_RJ.sim_version(), 8);
    assert_eq!(read_back(), Some((false, None)));
    super::set_direct_input(true);
    // Sim 15 (the longer slices) by default, never 11 or 13 any more.
    assert_eq!(super::US_RJ.sim_version(), 15);
    assert_eq!(read_back(), Some((true, Some(true))));
    assert_eq!(super::US_RJ_DIRECT.sim_version(), 15);
    assert_eq!(super::US_RJ_DATASHARING.sim_version(), 8);
    // The Netplay setting: sim 14.
    super::set_long_slices(false);
    assert_eq!(super::US_RJ.sim_version(), 14);
    assert_eq!(read_back(), Some((true, Some(false))));
    // Another build's: no setting of ours explains it.
    assert_eq!(super::settings_of(12), None);
    super::set_long_slices(true);
    assert_eq!(super::US_RJ.sim_version(), 15);
}

/// Recordings from before the Custom Screen timer still replay, each
/// with the feed it was made with and no timer.
#[test]
fn older_recordings_keep_their_rules() {
    let rules = |sim| super::rules::Rules::of(sim).map(|r| (r.direct, r.wifi_timer, r.whole_all, r.aligned));
    assert_eq!(rules(1), Some((false, false, false, false)));
    assert_eq!(rules(6), Some((true, false, false, false)));
    assert_eq!(rules(7), Some((true, true, false, false)));
    assert_eq!(rules(8), Some((false, true, false, false)));
    assert_eq!(rules(9), Some((true, true, true, false)));
    assert_eq!(rules(10), Some((true, true, true, true)));
    assert_eq!(rules(11), Some((true, true, true, true)));
    assert_eq!(super::rules::Rules::of(11).map(|r| r.slice), Some(1024));
    assert_eq!(rules(12), Some((true, true, true, true)));
    assert_eq!(super::rules::Rules::of(12).map(|r| (r.slice, r.pad_reset, r.opening_whole)), Some((256, true, true)));
    for old in [1, 6, 7, 8, 9, 10, 11] {
        let r = super::rules::Rules::of(old).unwrap();
        assert!(!r.pad_reset && !r.opening_whole);
    }
    assert_eq!(super::rules::Rules::of(13).map(|r| (r.slice, r.pad_reset, r.opening_whole)), Some((1024, true, true)));
    for old in [1, 6, 7, 8, 9, 10, 11, 12, 13] {
        assert!(!super::rules::Rules::of(old).unwrap().set_lockstep);
    }
    assert_eq!(super::rules::Rules::of(14).map(|r| (r.slice, r.pad_reset, r.opening_whole, r.set_lockstep)), Some((256, true, true, true)));
    assert_eq!(super::rules::Rules::of(15).map(|r| (r.slice, r.pad_reset, r.opening_whole, r.set_lockstep)), Some((1024, true, true, true)));
    for gone in [0, 2, 3, 4, 5, 16] {
        assert_eq!(rules(gone), None);
    }
    assert!(super::US_RJ.replays(6) && super::US_RJ.replays(1));
    assert!(!super::US_RJ.replays(5));
}
