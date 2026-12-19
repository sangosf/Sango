use super::*;

fn near(a: &M23, b: &M23) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
}

#[test]
fn custom_from_a_layout_draws_that_layout_again() {
    // Every rotation and a stretched screen: the Custom layout
    // started from what is on screen puts each screen back exactly,
    // and touches land on the same pixels.
    for rotation in [Rotation::Deg0, Rotation::Deg90, Rotation::Deg180, Rotation::Deg270] {
        for layout in [LayoutType::Natural, LayoutType::Horizontal] {
            let p = Params {
                rotation,
                layout,
                integer: true,
                gap: 8,
                aspect_bottom: Aspect::Wide16x9,
                ..params()
            };
            let (w, h) = (1500.0, 1100.0);
            let laid = setup(w, h, p);
            let placement = Placement::from_layout(&laid, w, h);
            let custom = setup(
                w,
                h,
                Params {
                    layout: LayoutType::Custom,
                    placement: Some(placement),
                    ..p
                },
            );
            assert_eq!(custom.screens.len(), 2);
            for (screen, m) in &laid.screens {
                let (_, c) = custom.screens.iter().find(|(s, _)| s == screen).unwrap();
                assert!(near(m, c), "{rotation:?} {layout:?} {screen:?}: {m:?} vs {c:?}");
            }
            for spot in [(3, 4), (128, 96), (250, 190)] {
                let at = laid.touch_spot(spot).unwrap();
                assert_eq!(custom.touch(at, false), laid.touch(at, false), "{rotation:?} {layout:?}");
            }
        }
    }
}

#[test]
fn custom_keeps_a_screen_against_its_edge_and_shrinks_to_fit() {
    let placement = Placement::new(
        ScreenPlace { x: 1.0, y: 0.0, scale: 3.0 },
        ScreenPlace { x: 0.0, y: 1.0, scale: 9.0 },
    );
    let p = Params {
        layout: LayoutType::Custom,
        placement: Some(placement),
        integer: true,
        ..params()
    };
    let l = setup(1000.0, 800.0, p);
    // Top: 3x against the top-right corner.
    assert_eq!(rect(&l, 0), (232.0, 0.0, 1000.0, 576.0));
    // Bottom: 9x doesn't fit, so the most whole size that does (3x),
    // against the bottom-left corner.
    assert_eq!(rect(&l, 1), (0.0, 224.0, 768.0, 800.0));
    // Without a placement, Custom lays out as Natural.
    let natural = setup(1000.0, 800.0, Params { placement: None, ..p });
    assert_eq!(natural, setup(1000.0, 800.0, Params { layout: LayoutType::Natural, ..p }));
}

#[test]
fn custom_draws_one_screen_for_the_one_screen_sizings() {
    let placement = Placement::new(
        ScreenPlace { x: 0.0, y: 0.0, scale: 1.0 },
        ScreenPlace { x: 1.0, y: 1.0, scale: 1.0 },
    );
    let p = Params {
        layout: LayoutType::Custom,
        placement: Some(placement),
        sizing: Sizing::TopOnly,
        ..params()
    };
    let l = setup(600.0, 600.0, p);
    assert_eq!(l.screens.len(), 1);
    assert_eq!(l.screens[0].0, Screen::Top);
    assert_eq!(l.touch((500.0, 500.0), false), None);
    let l = setup(600.0, 600.0, Params { sizing: Sizing::BottomOnly, ..p });
    assert_eq!(l.screens[0].0, Screen::Bottom);
    assert_eq!(l.touch((344.0 + 10.0, 408.0 + 8.0), false), Some((10, 8)));
}

/// Custom with Hybrid mode: the large copy at its own place, drawn
/// last; swapped, the bottom screen's, which takes touches too.
#[test]
fn hybrid_mode_in_custom_draws_the_large_copy_at_its_place() {
    let placement = Placement {
        hybrid: Some(ScreenPlace { x: 0.0, y: 0.0, scale: 4.0 }),
        ..Placement::new(ScreenPlace { x: 1.0, y: 0.0, scale: 2.0 }, ScreenPlace { x: 1.0, y: 1.0, scale: 2.0 })
    };
    let p = Params {
        layout: LayoutType::Custom,
        placement: Some(placement),
        integer: true,
        hybrid: true,
        ..params()
    };
    let l = setup(1600.0, 800.0, p);
    assert_eq!(l.screens.len(), 3);
    assert_eq!(l.screens.iter().map(|(s, _)| *s).collect::<Vec<_>>(), [Screen::Top, Screen::Bottom, Screen::Top]);
    assert_eq!(rect(&l, 0), (1088.0, 0.0, 1600.0, 384.0));
    assert_eq!(rect(&l, 1), (1088.0, 416.0, 1600.0, 800.0));
    assert_eq!(rect(&l, 2), (0.0, 0.0, 1024.0, 768.0));
    assert_eq!(l.spot(Spot::Large), Some(l.screens[2].1));
    // Nothing on the copy of the top screen is a touch.
    assert_eq!(l.touch((512.0, 384.0), false), None);
    assert_eq!(l.touch((1088.0 + 20.0, 416.0 + 10.0), false), Some((10, 5)));
    // Swapped: the bottom screen's copy, and the two keep their places.
    let swapped = setup(1600.0, 800.0, Params { swap: true, ..p });
    assert_eq!(swapped.screens[2].0, Screen::Bottom);
    assert_eq!((rect(&swapped, 0), rect(&swapped, 1)), (rect(&l, 0), rect(&l, 1)));
    assert_eq!(swapped.touch((4.0 * 3.5, 4.0 * 4.5), false), Some((3, 4)));
    assert_eq!(swapped.touch((1088.0 + 20.0, 416.0 + 10.0), false), Some((10, 5)));
    assert_eq!(placement.swapped(true, false), placement);
    // Hybrid mode off: the two screens alone.
    assert_eq!(setup(1600.0, 800.0, Params { hybrid: false, ..p }).screens.len(), 2);
    // Started from Hybrid's own layout: every screen where it was.
    let hybrid = Params { layout: LayoutType::Natural, placement: None, ..p };
    let laid = setup(1600.0, 800.0, hybrid);
    let from = Placement::from_layout(&laid, 1600.0, 800.0);
    assert!(from.hybrid.is_some());
    let again = setup(1600.0, 800.0, Params { placement: Some(from), ..p });
    for ((a, b), (c, d)) in laid.screens.iter().zip(&again.screens) {
        assert_eq!(a, c);
        assert!(near(b, d), "{b:?} vs {d:?}");
    }
}

fn spot_rect(l: &Layout, spot: Spot) -> (f32, f32, f32, f32) {
    screen_bounds(&l.spot(spot).unwrap())
}

/// Hybrid mode's places made in one pane keep the large copy beside
/// the pair, the screen gap apart, in a pane of another size.
#[test]
fn hybrid_mode_in_custom_keeps_the_large_copy_beside_the_pair_elsewhere() {
    for (gap, integer) in [(0, false), (8, false), (0, true), (8, true)] {
        let hybrid = Params { hybrid: true, gap, integer, ..params() };
        let made = (1280.0, 720.0);
        let laid = setup(made.0, made.1, hybrid);
        let placement = Placement {
            made_in: Some(made),
            ..Placement::from_layout(&laid, made.0, made.1)
        };
        let p = Params {
            layout: LayoutType::Custom,
            placement: Some(placement),
            ..hybrid
        };
        let pair = |l: &Layout| {
            let (t, b) = (spot_rect(l, Spot::Top), spot_rect(l, Spot::Bottom));
            (t.0.min(b.0), t.1.min(b.1), t.2.max(b.2), t.3.max(b.3))
        };
        let made_big = spot_rect(&laid, Spot::Large);
        let made_pair = pair(&laid);
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1080.0), (1600.0, 1080.0), (1280.0, 900.0)] {
            let l = setup(w, h, p);
            let (big, pair) = (spot_rect(&l, Spot::Large), pair(&l));
            let s = l.screen_scale(Screen::Top).unwrap();
            let at = format!("gap {gap} integer {integer} in {w}x{h}");
            assert!((pair.0 - big.2 - gap as f32 * s).abs() < 0.01, "{at}: {big:?} {pair:?}");
            // Lined up down the pane as made.
            assert!(((pair.1 - big.1) - (made_pair.1 - made_big.1)).abs() <= 1.0, "{at}: {big:?} {pair:?}");
            assert!(big.0 >= -0.01 && pair.2 <= w + 0.01, "{at}: {big:?} {pair:?}");
        }
    }
}

/// Hybrid mode draws every screen 4:3, Custom's places too, so a
/// Custom layout started from it draws it again whatever the aspects.
#[test]
fn hybrid_mode_in_custom_draws_every_screen_at_4_3() {
    for aspect in [Aspect::Wide16x9, Aspect::Window, Aspect::Ds3] {
        let hybrid = Params {
            hybrid: true,
            aspect_top: aspect,
            aspect_bottom: Aspect::Wide21x9,
            ..params()
        };
        for (w, h) in [(1280.0, 720.0), (1920.0, 1080.0)] {
            let laid = setup(w, h, hybrid);
            let from = Placement::from_layout(&laid, w, h);
            let custom = Params {
                layout: LayoutType::Custom,
                placement: Some(from),
                ..hybrid
            };
            let again = setup(w, h, custom);
            for spot in [Spot::Top, Spot::Bottom, Spot::Large] {
                let (a, b) = (spot_rect(&laid, spot), spot_rect(&again, spot));
                assert!(near_rect(a, b), "{aspect:?} {spot:?}: {a:?} vs {b:?}");
            }
            // Without Hybrid mode the aspects apply again.
            let off = setup(w, h, Params { hybrid: false, ..custom });
            let top = spot_rect(&off, Spot::Top);
            assert!(top.2 - top.0 > (top.3 - top.1) * 4.0 / 3.0 + 1.0, "{aspect:?}: {top:?}");
        }
    }
}

/// The screen drawn last under a point takes the touch: Hybrid mode's
/// large copy over the small bottom screen.
#[test]
fn a_large_copy_over_the_bottom_screen_takes_its_touches() {
    let placement = Placement {
        hybrid: Some(ScreenPlace { x: 0.0, y: 0.0, scale: 4.0 }),
        ..Placement::new(ScreenPlace { x: 1.0, y: 0.0, scale: 2.0 }, ScreenPlace { x: 0.0, y: 1.0, scale: 2.0 })
    };
    let p = Params {
        layout: LayoutType::Custom,
        placement: Some(placement),
        integer: true,
        hybrid: true,
        ..params()
    };
    // Copy 1024x768 at 0,0; the bottom screen 512x384 at 0,416 under it.
    let l = setup(1600.0, 800.0, p);
    assert_eq!(rect(&l, 1), (0.0, 416.0, 512.0, 800.0));
    assert_eq!(l.spot(Spot::Large).map(|m| screen_bounds(&m)), Some((0.0, 0.0, 1024.0, 768.0)));
    // The top screen's copy covers it there: no touch.
    assert_eq!(l.touch((100.0, 500.0), false), None);
    // Below the copy, the bottom screen.
    assert_eq!(l.touch((100.0, 790.0), false), Some((50, 187)));
    // Swapped, the copy is the bottom screen's: touched where it shows.
    let swapped = setup(1600.0, 800.0, Params { swap: true, ..p });
    assert_eq!(swapped.touch((100.0, 500.0), false), Some((25, 125)));
    assert_eq!(swapped.touch((100.0, 790.0), false), Some((50, 187)));
    // melonDS's own layouts never overlap: as before.
    let natural = setup(256.0, 384.0, params());
    assert_eq!(natural.touch((10.0, 100.0), false), None);
    assert_eq!(natural.touch((10.0, 200.0), false), Some((10, 8)));
}

/// A Custom layout without places, or whose places have no large
/// copy, still draws Hybrid mode's: as melonDS's Hybrid, or the copy
/// where Hybrid draws it.
#[test]
fn hybrid_mode_in_custom_without_a_copy_draws_hybrids() {
    let hybrid = Params { hybrid: true, ..params() };
    assert!(hybrid.draws_as_hybrid());
    assert!(Params { layout: LayoutType::Hybrid, ..params() }.draws_as_hybrid());
    assert!(!params().draws_as_hybrid());
    let unplaced = Params {
        layout: LayoutType::Custom,
        sizing: Sizing::TopOnly,
        ..hybrid
    };
    assert!(unplaced.draws_as_hybrid());
    assert_eq!(setup(1280.0, 720.0, unplaced).screens.len(), 3);
    let two = Placement::new(ScreenPlace { x: 1.0, y: 0.0, scale: 1.0 }, ScreenPlace { x: 1.0, y: 1.0, scale: 1.0 });
    let placed = Params {
        placement: Some(two),
        sizing: Sizing::Even,
        ..unplaced
    };
    assert!(!placed.draws_as_hybrid());
    let l = setup(1280.0, 720.0, placed);
    assert_eq!(l.screens.len(), 3);
    let laid = setup(1280.0, 720.0, hybrid);
    assert!(near(&l.spot(Spot::Large).unwrap(), &laid.spot(Spot::Large).unwrap()));
    let plain = setup(1280.0, 720.0, Params { hybrid: false, ..placed });
    assert_eq!((rect(&l, 0), rect(&l, 1)), (rect(&plain, 0), rect(&plain, 1)));
}
