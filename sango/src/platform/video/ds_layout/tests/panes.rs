use super::*;

/// Two consoles one over the other, as [`stacked_panes`] lays them
/// out: each console's layout moved into the area.
fn stacked(w: f32, h: f32, p: Params, margin: f32, extra: f32) -> [Layout; 2] {
    stacked_panes(w, h, p, margin, extra).map(|(offset, (pw, ph))| setup(pw, ph, p).translated(offset))
}

/// A layout's top and bottom edges.
fn span_y(l: &Layout) -> (f32, f32) {
    let (_, y0, _, y1) = bounds(l);
    (y0, y1)
}

#[test]
fn stacked_consoles_touch_without_a_gap_and_sit_centered() {
    let p = Params { integer: true, ..params() };
    let [a, b] = stacked(1000.0, 1000.0, p, 12.0, 0.0);
    let ((a0, a1), (b0, b1)) = (span_y(&a), span_y(&b));
    assert_eq!(a1, b0);
    // 1x (488 / 384) each: 768 between the margins' 976, 104 above
    // and below.
    assert_eq!((a0, b1), (116.0, 884.0));
    // As big as in the halves, and laid out alike.
    let halves = setup(1000.0, 488.0, p);
    assert_eq!(a.screen_scale(Screen::Top), halves.screen_scale(Screen::Top));
    assert_eq!(rect(&a, 0).0, rect(&halves, 0).0);
    assert_eq!(rect(&a, 0).0, rect(&b, 0).0);
}

#[test]
fn stacked_consoles_are_the_screen_gap_apart() {
    // 2x (835 / 392): 16 pixels between the two consoles' facing
    // screens, as between a console's own two.
    let p = Params { integer: true, gap: 8, ..params() };
    let margin = 12.0 * 1.25;
    let [a, b] = stacked(1000.0, 1700.0, p, margin, 0.0);
    assert_eq!(a.screen_scale(Screen::Bottom), Some(2.0));
    let ((a0, a1), (b0, b1)) = (span_y(&a), span_y(&b));
    assert_eq!(b0 - a1, 16.0);
    assert_eq!(rect(&a, 1).1 - rect(&a, 0).3, 16.0);
    // Centered between the margins (on a whole pixel).
    assert!(((a0 - margin) - (1700.0 - margin - b1)).abs() <= 1.0, "{a0} {b1}");
    // Rotated a quarter turn: the screens side by side, the gap
    // between the consoles still at their scale.
    let p = Params { rotation: Rotation::Deg90, ..p };
    let [a, b] = stacked(1000.0, 1400.0, p, 0.0, 0.0);
    assert_eq!(a.screen_scale(Screen::Top), Some(2.0));
    let ((_, a1), (b0, _)) = (span_y(&a), span_y(&b));
    assert_eq!(b0 - a1, 16.0);
    assert_eq!(a1 - span_y(&a).0, 512.0);
}

#[test]
fn stacked_consoles_filling_their_halves_keep_the_gap() {
    // Fractional: each console fills its half, so the screens give
    // up just what the gap between the consoles needs.
    let p = Params { gap: 8, ..params() };
    let [a, b] = stacked(1000.0, 1700.0, p, 12.0, 96.0);
    let halves = setup(1000.0, 838.0, p).screen_scale(Screen::Top).unwrap();
    let s = a.screen_scale(Screen::Top).unwrap();
    // 2 * 392s + 8s = 1676.
    assert!((s - 1676.0 / 792.0).abs() < 0.001, "{s} vs {halves}");
    assert!(s < halves && s > halves * 0.98, "{s} vs {halves}");
    let ((a0, a1), (b0, b1)) = (span_y(&a), span_y(&b));
    assert!((b0 - a1 - 8.0 * s).abs() < 0.05, "{a1} {b0}");
    assert!(a0 >= 11.99 && b1 <= 1688.01, "{a0} {b1}");
    // Whole sizes: a whole step down would cost far more, so the gap
    // gives way.
    let p = Params { integer: true, ..p };
    let [a, b] = stacked(1000.0, 808.0, p, 12.0, 96.0);
    assert_eq!(a.screen_scale(Screen::Top), Some(1.0));
    assert_eq!(span_y(&b).0, span_y(&a).1);
    // Whole sizes the strip doesn't reach: as in the halves, packed.
    let [a, b] = stacked(1000.0, 1000.0, p, 12.0, 96.0);
    assert_eq!(a.screen_scale(Screen::Top), Some(1.0));
    assert_eq!(span_y(&b).0 - span_y(&a).1, 8.0);
}

#[test]
fn stacked_window_aspect_turned_a_quarter_is_never_shrunk() {
    // Stretched along their height by the pane's width over its
    // height: a taller pane would draw them shorter, so the strip is
    // left alone.
    let p = Params {
        rotation: Rotation::Deg90,
        aspect_top: Aspect::Window,
        aspect_bottom: Aspect::Window,
        ..params()
    };
    let panes = stacked_panes(1000.0, 1624.0, p, 12.0, 96.0);
    assert_eq!(panes[0].1, (1000.0, 800.0));
    let [a, _] = stacked(1000.0, 1624.0, p, 12.0, 96.0);
    let halves = setup(1000.0, 800.0, p);
    let ((a0, a1), (h0, h1)) = (span_y(&a), span_y(&halves));
    assert!(((a1 - a0) - (h1 - h0)).abs() < 0.01, "{} vs {}", a1 - a0, h1 - h0);
    assert!((h1 - h0 - 625.0).abs() < 0.5, "{}", h1 - h0);
    // Both top screens as one console's two, likewise.
    assert_eq!(joint_pane(1000.0, 1624.0, p, 96.0).1, (1000.0, 1624.0));
}

#[test]
fn a_game_pane_is_laid_out_for_the_sizes_asked() {
    // Whole sizes, top 3x wanted: in the pane grown for 1x screens it
    // would fit, but the pair at 3x doesn't, so it is drawn at 2x.
    let one = Params {
        integer: true,
        sizing: Sizing::Custom,
        custom: Some((1.0, 1.0)),
        ..params()
    };
    let three = Params { custom: Some((3.0, 1.0)), ..one };
    let area = GamePane::Stacked {
        area: (1000.0, 1504.0),
        margin: 12.0,
        extra: 96.0,
    };
    assert_eq!(area.size(one), (1000.0, 788.0));
    let (w, h) = area.size(three);
    assert_eq!(setup(w, h, three).screen_scale(Screen::Top), Some(2.0));
    let [drawn, _] = stacked(1000.0, 1504.0, three, 12.0, 96.0);
    assert_eq!(drawn.screen_scale(Screen::Top), Some(2.0));
    assert_eq!(setup(1000.0, 788.0, three).screen_scale(Screen::Top), Some(3.0));
    assert_eq!(GamePane::Whole((640.0, 480.0)).size(three), (640.0, 480.0));
}

#[test]
fn stacked_consoles_grow_into_the_strip_where_they_still_fit() {
    // Side by side screens stretched to the pane's shape: a taller
    // pane draws them bigger, and the pair still fits the area.
    let p = Params {
        layout: LayoutType::Horizontal,
        aspect_top: Aspect::Window,
        aspect_bottom: Aspect::Window,
        ..params()
    };
    let halves = setup(1600.0, 488.0, p).screen_scale(Screen::Top).unwrap();
    let [a, b] = stacked(1600.0, 1000.0, p, 12.0, 100.0);
    let s = a.screen_scale(Screen::Top).unwrap();
    assert!(s > halves * 1.05, "{s} vs {halves}");
    assert!((s - 538.0 / 384.0).abs() < 0.001, "{s}");
    let ((a0, a1), (b0, b1)) = (span_y(&a), span_y(&b));
    assert!((a1 - b0).abs() < 0.01);
    assert!(a0 >= 12.0 && b1 <= 988.0, "{a0} {b1}");
    // Centered as if the strip were part of the area, else as low as
    // staying above it lets it.
    let pair = b1 - a0;
    let want = 12.0 + ((976.0 + 100.0 - pair) / 2.0).min(976.0 - pair);
    assert!((a0 - want).abs() < 0.01, "{a0} vs {want}");
}

#[test]
fn the_joint_pane_grows_into_the_strip_where_it_still_fits() {
    let p = Params {
        layout: LayoutType::Horizontal,
        aspect_top: Aspect::Window,
        aspect_bottom: Aspect::Window,
        ..params()
    };
    assert_eq!(joint_pane(1600.0, 600.0, p, 0.0), ((0.0, 0.0), (1600.0, 600.0)));
    let (offset, (pw, ph)) = joint_pane(1600.0, 600.0, p, 100.0);
    assert_eq!((pw, ph), (1600.0, 700.0));
    let laid = setup_joint(pw, ph, p).translated(offset);
    let before = setup_joint(1600.0, 600.0, p).screen_scale(Screen::Top).unwrap();
    assert!(laid.screen_scale(Screen::Top).unwrap() > before * 1.1);
    let (y0, y1) = span_y(&laid);
    assert!(y0 >= 0.0 && y1 <= 600.0, "{y0} {y1}");
    // Centered as if the strip were there too, else as low as it
    // can go above it.
    let centered = (700.0 - (y1 - y0)) / 2.0;
    assert!((y0 - centered.min(600.0 - (y1 - y0))).abs() < 0.01, "{y0} {y1}");
    // Content that fills the area already stays as it was.
    let over = Params { layout: LayoutType::Vertical, ..params() };
    assert_eq!(joint_pane(1600.0, 600.0, over, 100.0), ((0.0, 0.0), (1600.0, 600.0)));
    // Content with room to spare sits where it would with no bar.
    let small = Params { integer: true, ..params() };
    let (offset, (pw, ph)) = joint_pane(1600.0, 600.0, small, 100.0);
    let (y0, y1) = span_y(&setup_joint(pw, ph, small).translated(offset));
    let (n0, n1) = span_y(&setup_joint(1600.0, 700.0, small));
    assert!((y0 - n0).abs() <= 1.0 && (y1 - n1).abs() <= 1.0, "{y0} {y1} vs {n0} {n1}");
}

#[test]
fn stacked_consoles_sit_where_they_would_with_no_bar() {
    // Width-bound 1x consoles (768 tall as a pair) in a 1000 area
    // with a 100 strip under it: centered on the 1100, as with no
    // bar, so not moved up at all.
    let p = Params { integer: true, ..params() };
    let [a, b] = stacked(1000.0, 1000.0, p, 12.0, 100.0);
    let ((a0, _), (_, b1)) = (span_y(&a), span_y(&b));
    assert_eq!((a0, b1), (166.0, 934.0));
    // Taller pair: only as far up as staying above the strip needs.
    let [a, b] = stacked(1000.0, 800.0, p, 12.0, 100.0);
    let ((a0, a1), (b0, b1)) = (span_y(&a), span_y(&b));
    assert_eq!(a1, b0);
    assert!(b1 <= 788.0 && a0 >= 12.0, "{a0} {b1}");
}
