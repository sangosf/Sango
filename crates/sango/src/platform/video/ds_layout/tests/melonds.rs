use super::*;

#[test]
fn natural_stacks_top_over_bottom_at_native_size() {
    let l = setup(256.0, 384.0, params());
    assert_eq!(l.screens[0].0, Screen::Top);
    assert_eq!(rect(&l, 0), (0.0, 0.0, 256.0, 192.0));
    assert_eq!(rect(&l, 1), (0.0, 192.0, 256.0, 384.0));
    assert_eq!(l.touch((10.0, 200.0), false), Some((10, 8)));
    assert_eq!(l.touch((10.0, 100.0), false), None);
}

#[test]
fn integer_scaling_floors_the_scale_and_centers() {
    let l = setup(
        700.0,
        900.0,
        Params {
            integer: true,
            ..params()
        },
    );
    // min(700/256, 900/384) = 2.34 -> 2: 512 x 768, centered.
    assert_eq!(rect(&l, 0), (94.0, 66.0, 606.0, 450.0));
    assert_eq!(rect(&l, 1), (94.0, 450.0, 606.0, 834.0));
}

#[test]
fn joint_part_splits_the_two_top_screens() {
    let p = Params {
        layout: LayoutType::Horizontal,
        gap: 8,
        integer: true,
        ..params()
    };
    let laid = setup_joint(1100.0, 400.0, p);
    let (a, b) = (laid.joint_part(0), laid.joint_part(1));
    assert_eq!((a.screens.len(), b.screens.len()), (1, 1));
    assert!(a.screens.iter().chain(&b.screens).all(|(s, _)| *s == Screen::Top));
    assert_eq!((a.screen_scale(Screen::Top), b.screen_scale(Screen::Top)), (Some(2.0), Some(2.0)));
    let (ra, rb) = (rect(&a, 0), rect(&b, 0));
    // Console 1's on the left, the gap (at their scale) between.
    assert_eq!(rb.0 - ra.2, 16.0);
    assert_eq!(a.touch((ra.0 + 10.0, ra.1 + 10.0), true), None);
    assert_eq!(b.touch_spot((10, 10)), None);
    // Swapped, console 2's on the left.
    let swapped = setup_joint(1100.0, 400.0, Params { swap: true, ..p });
    assert_eq!(rect(&swapped.joint_part(1), 0).0, ra.0);
    // Hybrid: console 1's big, and small beside console 2's.
    let hybrid = setup_joint(1100.0, 400.0, Params { layout: LayoutType::Hybrid, ..p });
    assert_eq!((hybrid.joint_part(0).screens.len(), hybrid.joint_part(1).screens.len()), (2, 1));
}

#[test]
fn joint_keeps_both_top_screens_where_whole_sizes_would_drop_one() {
    let p = Params {
        layout: LayoutType::Vertical,
        sizing: Sizing::EmphasizeTop,
        integer: true,
        ..params()
    };
    assert_eq!(setup(256.0, 300.0, p).screens.len(), 1);
    let laid = setup_joint(256.0, 300.0, p);
    assert_eq!((laid.joint_part(0).screens.len(), laid.joint_part(1).screens.len()), (1, 1));
}

#[test]
fn a_gap_and_a_swap_move_the_screens() {
    let l = setup(
        256.0,
        400.0,
        Params {
            gap: 16,
            swap: true,
            ..params()
        },
    );
    assert_eq!(rect(&l, 0), (0.0, 208.0, 256.0, 400.0));
    assert_eq!(rect(&l, 1), (0.0, 0.0, 256.0, 192.0));
}

#[test]
fn rotation_by_90_puts_the_screens_side_by_side() {
    let l = setup(
        384.0,
        256.0,
        Params {
            rotation: Rotation::Deg90,
            ..params()
        },
    );
    // Natural at 90°: the top screen is on the right.
    assert_eq!(rect(&l, 0), (192.0, 0.0, 384.0, 256.0));
    assert_eq!(rect(&l, 1), (0.0, 0.0, 192.0, 256.0));
    // The touch screen's own (0, 0) is at its top-right corner.
    let p = l.touch((191.5, 0.5), false).unwrap();
    assert_eq!(p, (0, 0));
}

#[test]
fn only_one_screen_and_aspect_stretch() {
    let l = setup(
        1000.0,
        400.0,
        Params {
            sizing: Sizing::TopOnly,
            aspect_top: Aspect::Wide16x9,
            ..params()
        },
    );
    assert_eq!(l.screens.len(), 1);
    let (x0, y0, x1, y1) = rect(&l, 0);
    assert!((y1 - y0 - 400.0).abs() < 0.01);
    assert!(((x1 - x0) / (y1 - y0) - 16.0 / 9.0).abs() < 0.01);
    assert_eq!(l.touch((500.0, 200.0), false), None);
}

#[test]
fn emphasize_top_gives_the_top_screen_the_room() {
    let l = setup(
        512.0,
        600.0,
        Params {
            sizing: Sizing::EmphasizeTop,
            ..params()
        },
    );
    let (_, _, tw, _) = {
        let r = rect(&l, 0);
        (r.0, r.1, r.2 - r.0, r.3 - r.1)
    };
    let r = rect(&l, 1);
    assert!(tw > r.2 - r.0);
}

#[test]
fn custom_sizes_each_screen_and_shrinks_only_as_needed() {
    let custom = |t: f32, b: f32, w: f32, h: f32| {
        let l = setup(
            w,
            h,
            Params { layout: LayoutType::Vertical, sizing: Sizing::Custom, custom: Some((t, b)), integer: true, ..params() },
        );
        (l.screen_scale(Screen::Top).unwrap(), l.screen_scale(Screen::Bottom).unwrap())
    };
    // Room for both: exactly as asked.
    assert_eq!(custom(3.0, 2.0, 1920.0, 1000.0), (3.0, 2.0));
    assert_eq!(custom(2.0, 3.0, 1920.0, 1000.0), (2.0, 3.0));
    // The larger one gives way first: the bottom keeps its 2.
    assert_eq!(custom(5.0, 2.0, 1920.0, 1000.0), (3.0, 2.0));
    // Not even room for that: both shrink together.
    assert_eq!(custom(6.0, 4.0, 1920.0, 1000.0), (2.0, 2.0));
    // Equal: Even, capped.
    assert_eq!(custom(2.0, 2.0, 1920.0, 1000.0), (2.0, 2.0));
}

#[test]
fn hybrid_draws_three_screens_and_touch_hits_both_bottoms() {
    let l = setup(
        1200.0,
        600.0,
        Params {
            layout: LayoutType::Hybrid,
            swap: true,
            ..params()
        },
    );
    assert_eq!(l.screens.len(), 3);
    assert_eq!(l.screens[2].0, Screen::Bottom);
    let small = rect(&l, 1);
    let big = rect(&l, 2);
    let center = |r: (f32, f32, f32, f32)| ((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0);
    assert_eq!(l.touch(center(small), false), Some((128, 96)));
    assert_eq!(l.touch(center(big), false), Some((128, 96)));
}

fn hybrid(w: f32, h: f32, rotation: Rotation, gap: u32, integer: bool, swap: bool) -> Layout {
    setup(
        w,
        h,
        Params {
            layout: LayoutType::Hybrid,
            rotation,
            gap,
            integer,
            swap,
            ..params()
        },
    )
}

#[test]
fn hybrid_without_a_gap_lays_out_as_melonds() {
    // 1200 / 768 = 600 / 384: small 1.5625×, big twice that.
    let l = hybrid(1200.0, 600.0, Rotation::Deg0, 0, false, false);
    assert_eq!(l.screens[2].0, Screen::Top);
    assert!(near_rect(rect(&l, 2), (0.0, 0.0, 800.0, 600.0)));
    assert!(near_rect(rect(&l, 0), (800.0, 0.0, 1200.0, 300.0)));
    assert!(near_rect(rect(&l, 1), (800.0, 300.0, 1200.0, 600.0)));
}

#[test]
fn hybrid_keeps_the_screen_gap_between_the_big_screen_and_the_pair() {
    let l = hybrid(1600.0, 900.0, Rotation::Deg0, 16, false, false);
    let (top, bottom, big) = (rect(&l, 0), rect(&l, 1), rect(&l, 2));
    let s = (top.2 - top.0) / 256.0;
    assert!((top.0 - big.2 - 16.0 * s).abs() < 0.01);
    assert!((bottom.1 - top.3 - 16.0 * s).abs() < 0.01);
    // As long as the pair, its gap included.
    assert!(((big.3 - big.1) - (bottom.3 - top.1)).abs() < 0.01);
    assert!(big.0 >= -0.01 && bottom.2 <= 1600.01);
}

#[test]
fn hybrid_integer_scales_every_screen_whole() {
    let mut checked = 0;
    for rotation in [Rotation::Deg0, Rotation::Deg90, Rotation::Deg180, Rotation::Deg270] {
        for gap in [0, 5, 8, 16, 90] {
            for (w, h) in [
                (1920.0, 1080.0),
                (1280.0, 720.0),
                (2560.0, 1440.0),
                (1366.0, 768.0),
                (1080.0, 1920.0),
                (720.0, 1280.0),
            ] {
                for swap in [false, true] {
                    let l = hybrid(w, h, rotation, gap, true, swap);
                    if l.screens.len() != 3 {
                        // Too small for a whole pair: the top screen alone.
                        assert_eq!(l.screens.len(), 1);
                        assert_eq!(l.screens[0].0, Screen::Top);
                        assert!(l.screens[0].1[0].hypot(l.screens[0].1[1]) >= 1.0);
                        continue;
                    }
                    checked += 1;
                    let case = format!("{rotation:?} gap {gap} {w}x{h} swap {swap}");
                    assert_eq!(l.screens[2].0, if swap { Screen::Bottom } else { Screen::Top }, "{case}");
                    for (_, m) in &l.screens {
                        for v in [m[0].hypot(m[1]), m[2].hypot(m[3])] {
                            assert!((v - v.round()).abs() < 1e-4 && v >= 1.0, "{case}: scale {v}");
                        }
                    }
                    let s = l.screens[0].1[0].hypot(l.screens[0].1[1]);
                    let (top, bottom, big) = (rect(&l, 0), rect(&l, 1), rect(&l, 2));
                    let pair = (top.0.min(bottom.0), top.1.min(bottom.1), top.2.max(bottom.2), top.3.max(bottom.3));
                    // The pair lies along x when rotated a quarter turn.
                    let across_x = matches!(rotation, Rotation::Deg0 | Rotation::Deg180);
                    let span = |r: (f32, f32, f32, f32), x: bool| if x { (r.0, r.2) } else { (r.1, r.3) };
                    let ((p0, p1), (b0, b1)) = (span(pair, across_x), span(big, across_x));
                    let apart = (p0 - b1).max(b0 - p1);
                    assert!((apart - gap as f32 * s).abs() < 0.01, "{case}: {apart} apart");
                    let ((t0, t1), (u0, u1)) = (span(top, !across_x), span(bottom, !across_x));
                    assert!(((t0 - u1).max(u0 - t1) - gap as f32 * s).abs() < 0.01, "{case}");
                    let ((p0, p1), (b0, b1)) = (span(pair, !across_x), span(big, !across_x));
                    assert!(b0 >= p0 - 0.01 && b1 <= p1 + 0.01, "{case}: big outside the pair");
                    assert!(((b0 - p0) - (p1 - b1)).abs() <= 1.0, "{case}: big off centre");
                    for r in [top, bottom, big] {
                        let inside = r.0 >= -0.01 && r.1 >= -0.01 && r.2 <= w + 0.01 && r.3 <= h + 0.01;
                        assert!(inside, "{case}: {r:?}");
                    }
                }
            }
        }
    }
    assert!(checked >= 150, "{checked}");

    // melonDS gave the big screen 2 × 392 / 192 = 4.083×; now 4×,
    // 8 px short of the pair at each end.
    let l = hybrid(1920.0, 1080.0, Rotation::Deg0, 8, true, false);
    let (top, bottom, big) = (rect(&l, 0), rect(&l, 1), rect(&l, 2));
    assert_eq!(big.2 - big.0, 1024.0);
    assert_eq!(top.2 - top.0, 512.0);
    assert_eq!((big.1 - top.1, bottom.3 - big.3), (8.0, 8.0));
    assert_eq!(top.0 - big.2, 16.0);
}

#[test]
fn hybrid_touch_lands_on_both_bottoms_with_a_gap() {
    let center = |r: (f32, f32, f32, f32)| ((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0);
    for rotation in [Rotation::Deg0, Rotation::Deg90, Rotation::Deg180, Rotation::Deg270] {
        let (w, h) = if matches!(rotation, Rotation::Deg0 | Rotation::Deg180) {
            (1920.0, 1080.0)
        } else {
            (1080.0, 1920.0)
        };
        let l = hybrid(w, h, rotation, 8, true, true);
        assert_eq!(l.screens[2].0, Screen::Bottom);
        let (small, big) = (rect(&l, 1), rect(&l, 2));
        assert_eq!(l.touch(center(small), false), Some((128, 96)), "{rotation:?}");
        assert_eq!(l.touch(center(big), false), Some((128, 96)), "{rotation:?}");
        let big_m = l.screens[2].1;
        assert_eq!(l.touch(transform(&big_m, (3.5, 4.5)), false), Some((3, 4)), "{rotation:?}");
        let small_m = l.screens[1].1;
        assert_eq!(l.touch(transform(&small_m, (250.5, 2.5)), false), Some((250, 2)), "{rotation:?}");
        // Midway between the big screen and the pair: neither.
        let top = rect(&l, 0);
        let pair = (top.0.min(small.0), top.1.min(small.1), top.2.max(small.2), top.3.max(small.3));
        let mid = if matches!(rotation, Rotation::Deg0 | Rotation::Deg180) {
            let x = if pair.0 > big.2 { (pair.0 + big.2) / 2.0 } else { (big.0 + pair.2) / 2.0 };
            (x, center(pair).1)
        } else {
            let y = if pair.1 > big.3 { (pair.1 + big.3) / 2.0 } else { (big.1 + pair.3) / 2.0 };
            (center(pair).0, y)
        };
        assert_eq!(l.touch(mid, false), None, "{rotation:?}");
    }
}

#[test]
fn hybrid_integer_takes_the_step_a_whole_big_screen_frees() {
    // 1560 / (256 + 256 × 392 / 192 + 8) = 1.98, floored to 1; but at
    // 2× the big screen is a whole 4×: 1024 + 16 + 512 = 1552 fits.
    let l = hybrid(1560.0, 2000.0, Rotation::Deg0, 8, true, false);
    let (top, big) = (rect(&l, 0), rect(&l, 2));
    assert_eq!(top.2 - top.0, 512.0);
    assert_eq!(big.2 - big.0, 1024.0);
    assert!(big.0 >= 0.0 && top.2 <= 1560.0);
}

#[test]
fn auto_follows_the_3d_screen() {
    assert_eq!(auto_sizing([true, true, true]), Sizing::EmphasizeTop);
    assert_eq!(auto_sizing([false, false, false]), Sizing::EmphasizeBottom);
    assert_eq!(auto_sizing([true, false, true]), Sizing::Even);
}

#[test]
fn a_moved_layout_keeps_its_touch() {
    let l = setup(256.0, 384.0, params()).translated((100.0, 50.0));
    assert_eq!(rect(&l, 1), (100.0, 242.0, 356.0, 434.0));
    assert_eq!(l.touch((110.0, 250.0), false), Some((10, 8)));
    assert_eq!(l.touch((110.0, 150.0), false), None);
    assert_eq!(l.touch(l.touch_spot((10, 8)).unwrap(), false), Some((10, 8)));
    // Hybrid's big bottom screen too.
    let h = hybrid(1080.0, 1920.0, Rotation::Deg90, 8, true, true).translated((-30.0, 70.0));
    let center = |r: (f32, f32, f32, f32)| ((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0);
    assert_eq!(h.touch(center(rect(&h, 2)), false), Some((128, 96)));
    assert_eq!(h.touch(center(rect(&h, 1)), false), Some((128, 96)));
}

/// Hybrid mode with melonDS's own layouts draws exactly its Hybrid.
#[test]
fn hybrid_mode_lays_melonds_layouts_out_as_hybrid() {
    for layout in [LayoutType::Natural, LayoutType::Vertical, LayoutType::Horizontal] {
        for (gap, integer) in [(0, false), (8, false), (0, true), (8, true)] {
            for swap in [false, true] {
                let p = Params { layout, gap, integer, swap, hybrid: true, ..params() };
                let hybrid = Params { layout: LayoutType::Hybrid, hybrid: false, ..p };
                for (w, h) in [(1920.0, 1080.0), (1000.0, 1400.0)] {
                    let laid = setup(w, h, p);
                    assert_eq!(laid, setup(w, h, hybrid), "{layout:?} gap {gap} integer {integer} swap {swap}");
                    assert_eq!(laid.screens.len(), 3);
                    assert_eq!(laid.spots().last().map(|(s, _, _)| s), Some(Spot::Large));
                }
            }
        }
    }
    // Without it, the layout as picked.
    let natural = Params { hybrid: false, ..params() };
    assert_eq!(setup(1920.0, 1080.0, natural).screens.len(), 2);
}
