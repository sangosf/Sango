use super::*;

/// Top only has no bottom screen to size the inset by: it takes the
/// one Emphasize top would show, not 1x.
#[test]
fn the_picture_in_picture_default_with_the_top_screen_alone() {
    let area = (1920.0, 1080.0);
    // Side by side, where the bottom screen gets more than 1x.
    let top = Params {
        layout: LayoutType::Horizontal,
        sizing: Sizing::EmphasizeTop,
        integer: true,
        ..params()
    };
    let emphasized = pip_default_scale(area, top);
    assert!(emphasized > 1.0);
    assert_eq!(pip_default_scale(area, Params { sizing: Sizing::TopOnly, ..top }), emphasized);
    // A Custom layout with no places lays out as Natural.
    let natural = Params { layout: LayoutType::Natural, ..top };
    let custom = Params {
        sizing: Sizing::TopOnly,
        layout: LayoutType::Custom,
        ..top
    };
    assert_eq!(pip_default_scale(area, custom), pip_default_scale(area, natural));
}

#[test]
fn the_picture_in_picture_sits_on_whole_pixels_at_a_whole_size() {
    let place = ScreenPlace { x: 0.337, y: 0.611, scale: 2.6 };
    for (area, place) in [((1918.75, 1003.75), Some(place)), ((1918.75, 1003.75), None)] {
        let ((x0, y0, x1, y1), scale) = pip_rect(area, params(), place, 3.4, (18.75, 73.75));
        assert_eq!(scale, scale.floor());
        assert_eq!((x0, y0), (x0.round(), y0.round()));
        assert_eq!((x1 - x0, y1 - y0), (256.0 * scale, 192.0 * scale));
        assert!(x1 <= area.0 && y1 <= area.1);
    }
}

#[test]
fn the_picture_in_picture_sits_beside_the_top_screen_by_default() {
    // The owner's 1080p setup: Horizontal, Emphasize top, gap 8, whole
    // sizes. The top screen is 5x at (50, 60)-(1330, 1020), the bottom
    // one 2x at (1358, 348)-(1870, 732).
    let p = Params { layout: LayoutType::Horizontal, sizing: Sizing::EmphasizeTop, gap: 8, integer: true, ..params() };
    let area = (1920.0, 1080.0);
    // 2x would run into the bottom screen: 1x, 8 * (5 + 1) / 2 = 24
    // right of the top screen, tops lined up.
    let (r, scale) = pip_rect(area, p, None, pip_default_scale(area, p), (20.0, 75.0));
    assert_eq!((r, scale), ((1354.0, 60.0, 1610.0, 252.0), 1.0));
    // Bottom screens hidden: the top screen alone, centered.
    let top = Params { sizing: Sizing::TopOnly, ..p };
    let (r, scale) = pip_rect(area, top, None, 2.0, (20.0, 75.0));
    assert_eq!((r, scale), ((1624.0, 60.0, 1880.0, 252.0), 1.0));
    // No room beside it: the corner, as before.
    let wide = Params { layout: LayoutType::Natural, sizing: Sizing::Even, ..params() };
    let full = setup(1024.0, 768.0, Params { layout: LayoutType::Horizontal, ..wide });
    assert!(full.screens.iter().any(|(_, m)| screen_bounds(m).2 > 1000.0));
    let (r, _) = pip_rect((1024.0, 768.0), Params { layout: LayoutType::Horizontal, ..wide }, None, 1.0, (20.0, 75.0));
    assert_eq!((r.0, r.1), (1024.0 - 256.0 - 20.0, 75.0));
}
