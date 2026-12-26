use super::drag::*;
use super::*;
use crate::config::{DsDisplay, DsLayoutContext, DsLayoutKey, OpponentView};
use crate::platform::video::ds_layout::{self, LayoutType, Placement, Screen, Sizing, Spot};
use crate::ui::screen_layout::test_scenes::*;
use iced::Point;

#[test]
fn the_line_sits_between_stacked_screens() {
    let s = scene(LayoutType::Natural, (512.0, 768.0), MATCHES);
    let screens = s.screens();
    let l = line(&screens, 0).unwrap();
    assert!(l.vertical);
    assert_eq!(l.first, Screen::Top);
    assert_eq!(l.at, 384.0);
    assert_eq!(hit(&s, &screens, (100.0, 388.0), 8.0, 12.0), Some(Grab::Line(0, l)));
    assert_eq!(hit(&s, &screens, (100.0, 300.0), 8.0, 12.0), Some(Grab::Move(0, Spot::Top)));
    let across = scene(LayoutType::Horizontal, (1024.0, 384.0), MATCHES);
    let l = line(&across.screens(), 0).unwrap();
    assert!(!l.vertical);
    assert_eq!(l.at, 512.0);
}

#[test]
fn dragging_the_line_trades_size_between_the_screens() {
    let s = scene(LayoutType::Natural, (1024.0, 1152.0), MATCHES);
    let screens = s.screens();
    // Even: both 3x (1152 / 384), the line at 576.
    let l = line(&screens, 0).unwrap();
    assert_eq!(l.at, 576.0);
    let d = line_dragged(&s, 0, l, 768.0, true);
    assert_eq!(d.sizing, Sizing::Custom);
    assert_eq!((d.custom_top, d.custom_bottom), (4.0, 2.0));
    // And back again, to every pair that fills the room.
    let after = Scene { display: d, params: base_params(d, false), ..s };
    let l2 = line(&after.screens(), 0).unwrap();
    let back = line_dragged(&after, 0, l2, 576.0, true);
    assert_eq!((back.custom_top, back.custom_bottom), (3.0, 3.0));
    let up = line_dragged(&after, 0, l2, 384.0, true);
    assert_eq!((up.custom_top, up.custom_bottom), (2.0, 4.0));
    let mut swapped = s;
    swapped.display.swap_emphasis = true;
    let d = line_dragged(&swapped, 0, l, 768.0, true);
    assert_eq!((d.custom_top, d.custom_bottom), (2.0, 4.0));
    // As far as the room goes (4x is the widest that fits).
    let d = line_dragged(&s, 0, l, 2000.0, true);
    assert_eq!((d.custom_top, d.custom_bottom), (4.0, 2.0));
    // Fractional: to the pixel.
    let mut f = s;
    f.params.integer = false;
    let d = line_dragged(&f, 0, l, 672.0, false);
    assert_eq!((d.custom_top, d.custom_bottom), (3.5, 2.5));
}

#[test]
fn a_moved_screen_snaps_to_edges_and_stays_inside() {
    let start = [Placement::new(place(0.0, 0.0, 2.0), place(1.0, 1.0, 1.0))];
    let area = (1000.0, 800.0);
    let s = custom(&start, area, MATCHES);
    let screens = s.screens();
    // Top (512x384 at 0,0) dragged near the right edge: pulled on.
    let p = moved(&start, &screens, area, (0, Screen::Top), (480.0, 3.0), 8.0, 0);
    assert_eq!((p[0].top.x, p[0].top.y), (1.0, 0.0));
    // Dragged way off: kept inside.
    let p = moved(&start, &screens, area, (0, Screen::Top), (-500.0, 5000.0), 8.0, 0);
    assert_eq!((p[0].top.x, p[0].top.y), (0.0, 1.0));
    // Bottom (256x192 at 744,608) dragged so its right edge nears the
    // top screen's right edge (512): lined up with it.
    let p = moved(&start, &screens, area, (0, Screen::Bottom), (-491.0, -200.0), 8.0, 0);
    let after = custom(&p, area, MATCHES).screens();
    assert_eq!(find(&after, 0, Screen::Bottom).unwrap().rect.2, 512.0);
    assert_eq!(p[0].top, start[0].top);
}

#[test]
fn side_by_side_screens_keep_the_screen_gap() {
    let start = [Placement::new(place(0.0, 0.0, 2.0), place(1.0, 1.0, 2.0))];
    let area = (1200.0, 800.0);
    let mut s = custom(&start, area, MATCHES);
    s.display.gap = 8;
    let screens = s.screens();
    // Bottom (512x384 at 688,416) dragged up and left so its top edge
    // nears the top screen's bottom edge (384): 8 native pixels at 2x
    // below it.
    let p = moved(&start, &screens, area, (0, Screen::Bottom), (-300.0, -20.0), 8.0, 8);
    let mut after = custom(&p, area, MATCHES);
    after.display.gap = 8;
    let r = find(&after.screens(), 0, Screen::Bottom).unwrap().rect;
    assert_eq!(r.1, 384.0 + 16.0);
}

#[test]
fn the_snap_gap_scales_with_both_screens_as_in_melonds() {
    // Top at 3x, bottom at 1x: 8 DS pixels is 4 x 3 + 4 x 1 = 16
    // pixels between them, as melonDS draws it.
    let start = [Placement::new(place(0.0, 0.0, 3.0), place(1.0, 1.0, 1.0))];
    let area = (1200.0, 800.0);
    let mut s = custom(&start, area, MATCHES);
    s.display.gap = 8;
    let screens = s.screens();
    // Bottom (256x192 at 944,608) dragged up so its top edge is at
    // 596, 4 below the gap's 592 (and 12 below 584, 8 at its size).
    let p = moved(&start, &screens, area, (0, Screen::Bottom), (-300.0, -12.0), 8.0, 8);
    let r = find(&custom(&p, area, MATCHES).screens(), 0, Screen::Bottom).unwrap().rect;
    assert_eq!(r.1, 576.0 + 16.0);
}

#[test]
fn the_corner_handle_resizes_in_whole_steps() {
    let start = [Placement::new(place(0.0, 0.0, 2.0), place(1.0, 1.0, 1.0))];
    let area = (1000.0, 800.0);
    let s = custom(&start, area, MATCHES);
    let screens = s.screens();
    assert_eq!(hit(&s, &screens, (510.0, 380.0), 8.0, 12.0), Some(Grab::Resize(0, Spot::Top)));
    assert_eq!(hit(&s, &screens, (100.0, 100.0), 8.0, 12.0), Some(Grab::Move(0, Spot::Top)));
    let r = resized(&start, &screens, area, (0, Screen::Top), (200.0, 0.0), true, 0.0, 0);
    assert_eq!(r[0].top.scale, 3.0);
    assert_eq!((r[0].top.x, r[0].top.y), (0.0, 0.0));
    // Huge: the most whole size the area holds (4x is 1024 wide: 3x).
    let r = resized(&start, &screens, area, (0, Screen::Top), (5000.0, 5000.0), true, 0.0, 0);
    assert_eq!(r[0].top.scale, 3.0);
    // Shrinking never goes below 1x.
    let r = resized(&start, &screens, area, (0, Screen::Top), (-5000.0, -5000.0), true, 0.0, 0);
    assert_eq!(r[0].top.scale, 1.0);
}

#[test]
fn both_consoles_split_then_place_all_four_screens() {
    // Side by side: two panes of 500x800 (no margin at scale 0).
    let mut s = scene(LayoutType::Natural, (1000.0, 800.0), REPLAYS_BOTH);
    s.scale = 0.0;
    let screens = s.screens();
    assert_eq!(screens.len(), 4);
    let right = find(&screens, 1, Screen::Top).unwrap().rect;
    assert!(right.0 >= 500.0, "{right:?}");
    // Dragging the other console's top screen switches to Custom with
    // every screen where it was.
    let places = s.places();
    assert_eq!(places.len(), 2);
    let p = moved(&places, &screens, s.area, (1, Screen::Top), (0.0, 0.0), 0.0, 0);
    let mut d = s.display;
    d.layout = LayoutType::Custom;
    d.set_placements(REPLAYS_BOTH, Some(&p));
    let after = Scene { display: d, params: base_params(d, false), ..s };
    assert!(after.four_screens());
    for (a, b) in screens.iter().zip(after.screens()) {
        for (x, y) in [(a.rect.0, b.rect.0), (a.rect.1, b.rect.1), (a.rect.2, b.rect.2), (a.rect.3, b.rect.3)] {
            assert!((x - y).abs() < 0.01, "{a:?} vs {b:?}");
        }
    }
}

/// Consoles one over the other in a replay: the editor shows them
/// where the session draws them, packed the screen gap apart, and
/// placing them by hand starts from there.
#[test]
fn packed_consoles_are_where_the_session_draws_them() {
    use crate::platform::video::framebuffer::{present_layout, DsPresent};
    let scale = 1.25;
    let display = DsDisplay {
        gap: 8,
        layout: LayoutType::Horizontal,
        sizing: Sizing::EmphasizeTop,
        ..DsDisplay::default()
    };
    let view = OpponentView::StackVertically;
    let params = key_params(display, REPLAYS_BOTH, view, false);
    let s = Scene {
        display,
        shown: display,
        key: REPLAYS_BOTH,
        params,
        area: (2400.0, 1230.0),
        scale,
        split: split_of(view),
        pip: false,
        view,
        split_placement: None,
        video: false,
    };
    assert_eq!(s.extra(), 96.0 * 1.25);
    assert!(s.packed());
    let screens = s.screens();
    for console in 0..2 {
        let ds = DsPresent {
            params: s.panes()[console].params,
            smooth: false,
            published: Default::default(),
            game_view: false,
            area: None,
            joint: None,
            stacked: Some(console),
            extra: 96.0,
        };
        let (laid, _) = present_layout(&ds, s.area.0, s.area.1, scale);
        let ours: Vec<_> = screens.iter().filter(|sc| sc.console == console).map(|sc| (sc.screen, sc.m)).collect();
        assert_eq!(ours, laid.screens, "console {console}");
    }
    // 3x screens: 8 DS pixels at 3x between the consoles.
    let upper = screens.iter().filter(|sc| sc.console == 0).map(|sc| sc.rect.3).fold(f32::MIN, f32::max);
    let lower = screens.iter().filter(|sc| sc.console == 1).map(|sc| sc.rect.1).fold(f32::MAX, f32::min);
    assert_eq!(lower - upper, 24.0);
    // Dragged into a Custom layout: every screen stays where it was.
    let places = s.places();
    let p = moved(&places, &screens, s.area, (1, Screen::Top), (0.0, 0.0), 0.0, 0);
    let mut d = s.display;
    d.layout = LayoutType::Custom;
    d.set_placements(REPLAYS_BOTH, Some(&p));
    let after = Scene { display: d, params: key_params(d, REPLAYS_BOTH, view, false), ..s };
    assert!(after.four_screens() && !after.packed());
    for (a, b) in screens.iter().zip(after.screens()) {
        for (x, y) in [(a.rect.0, b.rect.0), (a.rect.1, b.rect.1), (a.rect.2, b.rect.2), (a.rect.3, b.rect.3)] {
            assert!((x - y).abs() < 0.01, "{a:?} vs {b:?}");
        }
    }
}

#[test]
fn a_window_aspect_keeps_its_corner_when_four_screens_are_placed() {
    let mut s = scene(LayoutType::Natural, (1600.0, 800.0), REPLAYS_BOTH);
    s.scale = 0.0;
    s.display.aspect_top = ds_layout::Aspect::Window;
    s.params = base_params(s.display, false);
    let screens = s.screens();
    let p = moved(&s.places(), &screens, s.area, (1, Screen::Bottom), (0.0, 0.0), 0.0, 0);
    let mut d = s.display;
    d.layout = LayoutType::Custom;
    d.set_placements(REPLAYS_BOTH, Some(&p));
    let after = Scene { display: d, params: base_params(d, false), ..s };
    // Twice as wide over the whole area: every screen keeps its top
    // edge, and its left one where it still fits.
    for (a, b) in screens.iter().zip(after.screens()) {
        assert!((a.rect.1 - b.rect.1).abs() < 0.01, "{a:?} vs {b:?}");
        if a.rect.0 + (b.rect.2 - b.rect.0) <= s.area.0 {
            assert!((a.rect.0 - b.rect.0).abs() < 0.01, "{a:?} vs {b:?}");
        }
    }
}

/// The display after dragging `grab` by `delta`, as the editor does.
fn drag(s: &Scene, grab: Grab, delta: (f32, f32)) -> DsDisplay {
    let editor = Editor {
        scene: *s,
        stand_in: true,
        labels: Default::default(),
        accents: None,
        on_change: Box::new(|d: DsDisplay| d),
    };
    let screens = s.screens();
    let drag = Drag {
        grab,
        from: Point::ORIGIN,
        scene: *s,
        places: s.places(),
        screens,
    };
    editor.dragged(&drag, Point::new(delta.0, delta.1), 1.0)
}

#[test]
fn hybrid_mode_grabs_each_screen_and_a_drag_keeps_all_three() {
    // Hybrid draws 4:3 whatever the aspects, and so does Custom with
    // Hybrid mode.
    let aspects = [ds_layout::Aspect::Native, ds_layout::Aspect::Wide16x9, ds_layout::Aspect::Window];
    for (swap, aspect) in [false, true].into_iter().flat_map(|swap| aspects.map(|a| (swap, a))) {
        let mut s = hybrid_scene((1280.0, 720.0), MATCHES, swap);
        s.display.aspect_top = aspect;
        s.display.aspect_bottom = aspect;
        s.params = base_params(s.display, false);
        let screens = s.screens();
        assert_eq!(screens.len(), 3);
        let big = screens[2];
        assert_eq!((big.spot, big.screen), (Spot::Large, if swap { Screen::Bottom } else { Screen::Top }));
        let center = |r: (f32, f32, f32, f32)| ((r.0 + r.2) / 2.0, (r.1 + r.3) / 2.0);
        assert_eq!(hit(&s, &screens, center(big.rect), GRAB, HANDLE), Some(Grab::Move(0, Spot::Large)));
        assert_eq!(hit(&s, &screens, center(screens[0].rect), GRAB, HANDLE), Some(Grab::Move(0, Spot::Top)));
        // No line to drag: Hybrid sizes its screens itself.
        assert!(!has_line(&s.params));
        // Grabbed, not moved yet: Custom with Hybrid mode, every
        // screen where it was drawn.
        for spot in [Spot::Top, Spot::Bottom, Spot::Large] {
            let d = drag(&s, Grab::Move(0, spot), (0.0, 0.0));
            assert_eq!((d.layout, d.hybrid), (LayoutType::Custom, true));
            let after = Scene { display: d, params: base_params(d, false), ..s };
            near_rects(&screens, &after.screens());
        }
        // The large copy moves alone.
        let d = drag(&s, Grab::Move(0, Spot::Large), (0.0, 100.0));
        let after = Scene { display: d, params: base_params(d, false), ..s }.screens();
        near_rects(&screens[..2], &after[..2]);
        assert!(after[2].rect.1 > big.rect.1, "{:?} vs {:?}", after[2], big);
    }
}

#[test]
fn hybrid_mode_for_both_consoles_places_six_screens() {
    let mut s = hybrid_scene((1600.0, 800.0), REPLAYS_BOTH, false);
    s.scale = 0.0;
    let screens = s.screens();
    assert_eq!(screens.len(), 6);
    assert_eq!(screens.iter().filter(|sc| sc.spot == Spot::Large).count(), 2);
    // Dragged: four-screen Custom, each console with its own copy,
    // every screen where it was.
    let d = drag(&s, Grab::Move(1, Spot::Large), (0.0, 0.0));
    assert!(d.placements_of(REPLAYS_BOTH).unwrap().iter().all(|p| p.hybrid.is_some()));
    let after = Scene { display: d, params: base_params(d, false), ..s };
    assert!(after.four_screens());
    near_rects(&screens, &after.screens());
    // Cleared and ticked again: back to Hybrid's six places.
    let off = with_hybrid(&after, false);
    let cleared = Scene { display: off, params: base_params(off, false), ..s };
    assert_eq!(cleared.screens().len(), 4);
    let on = with_hybrid(&cleared, true);
    let again = Scene { display: on, params: base_params(on, false), ..s };
    assert!(again.four_screens());
    near_rects(&screens, &again.screens());
}

#[test]
fn a_fractional_resize_snaps_its_edge_to_the_area() {
    let mut s = scene(LayoutType::Custom, (1000.0, 800.0), MATCHES);
    s.params = base_params(s.display, true);
    let screens = s.screens();
    let top = find(&screens, 0, Screen::Top).unwrap().rect;
    // Drag the corner to within a few pixels of the right edge.
    let dx = 1000.0 - top.2 - 3.0;
    let r = resized(&s.places(), &screens, s.area, (0, Screen::Top), (dx, 0.0), false, 8.0, 0);
    let mut d = s.display;
    d.set_placements(MATCHES, Some(&r));
    let after = Scene { display: d, params: base_params(d, true), ..s };
    let now = find(&after.screens(), 0, Screen::Top).unwrap().rect;
    assert!((now.2 - 1000.0).abs() < 3.0, "{now:?}");
}

/// With Fractional scaling, a corner and a line go where the cursor
/// does, pixel by pixel.
#[test]
fn a_fractional_drag_moves_a_pixel_at_a_time() {
    let mut s = scene(LayoutType::Custom, (1900.0, 1000.0), MATCHES);
    s.params = base_params(s.display, true);
    let screens = s.screens();
    let from = find(&screens, 0, Screen::Top).unwrap().rect;
    // (From 1: where it started it is lined up with the bottom screen.)
    for px in 1..60 {
        for (dx, dy) in [(-px as f32, -1000.0), (-1000.0, -px as f32)] {
            let r = resized(&s.places(), &screens, s.area, (0, Screen::Top), (dx, dy), false, 0.0, 0);
            let mut d = s.display;
            d.set_placements(MATCHES, Some(&r));
            let now = Scene { display: d, params: base_params(d, true), ..s }.screens();
            let now = find(&now, 0, Screen::Top).unwrap().rect;
            let (at, want) = if dy == -1000.0 { (now.2, (from.2 + dx).round()) } else { (now.3, (from.3 + dy).round()) };
            assert!((at - want).abs() < 0.2, "{dx} {dy}: at {at}, not {want}");
        }
    }
    let mut s = scene(LayoutType::Natural, (1900.0, 1000.0), MATCHES);
    s.params = base_params(s.display, true);
    let l = line(&s.screens(), 0).unwrap();
    for px in -60..60 {
        let to = l.at + px as f32;
        let d = line_dragged(&s, 0, l, to, false);
        let now = Scene { display: d, params: base_params(d, true), ..s };
        let at = line(&now.screens(), 0).unwrap().at;
        assert!((at - to).abs() < 0.6, "the line at {at}, not {to}");
    }
}

#[test]
fn a_sizing_preset_resizes_custom_screens_in_place() {
    let places = [Placement::new(place(0.0, 0.0, 1.0), place(1.0, 1.0, 1.0))];
    let s = custom(&places, (1024.0, 1152.0), MATCHES);
    let d = sized(&s, Sizing::Even);
    assert_eq!(d.sizing, Sizing::Even);
    let after = Scene { display: d, params: base_params(d, false), ..s };
    let screens = after.screens();
    assert_eq!(ds_layout::down_scale(&find(&screens, 0, Screen::Top).unwrap().m), 3.0);
    assert_eq!(ds_layout::down_scale(&find(&screens, 0, Screen::Bottom).unwrap().m), 3.0);
}

#[test]
fn the_picture_in_picture_starts_whole_and_moves() {
    let mut s = scene(LayoutType::Natural, (1920.0, 1080.0), DsLayoutKey::one(DsLayoutContext::Replays));
    s.pip = true;
    let ((x0, y0, x1, y1), scale) = s.pip_rect(1.0).unwrap();
    assert_eq!(scale, scale.floor());
    assert!(x1 <= 1920.0 && y0 >= 0.0 && x0 < x1 && y0 < y1);
    let p = pip_dragged(&s, &s.screens(), false, (-100.0, 50.0), 0.0).unwrap();
    let moved = Scene { display: DsDisplay { pip: Some(p), ..s.display }, ..s };
    let ((a0, b0, _, _), _) = moved.pip_rect(1.0).unwrap();
    assert!((a0 - (x0 - 100.0)).abs() < 0.01 && (b0 - (y0 + 50.0)).abs() < 0.01);
}

/// Where whole scales leave one of both top screens no room, the
/// places start where both are drawn (both kept, smaller), not with
/// console 2's missing.
#[test]
fn joint_places_match_the_drawn_screens_in_a_short_area() {
    let s = joint_scene(DsDisplay::default(), (600.0, 380.0), OpponentView::StackVertically);
    let screens = s.screens();
    assert_eq!(screens.len(), 2);
    let places = s.places();
    let bottom = find(&screens, 0, Screen::Bottom).unwrap();
    assert_eq!(places[0].bottom.scale, ds_layout::down_scale(&bottom.m));
    assert!(places[0].bottom.y > places[0].top.y, "{places:?}");
    // A sizing picked keeps both too.
    let custom = joint_scene(
        DsDisplay {
            layout: LayoutType::Custom,
            ..DsDisplay::default()
        },
        (600.0, 380.0),
        OpponentView::StackVertically,
    );
    let d = sized(&custom, Sizing::EmphasizeTop);
    let p = d.placement(JOINT, 0).unwrap();
    assert!(p.top.scale > 0.5 && p.bottom.scale > 0.5, "{p:?}");
}

/// Hybrid draws all three screens whatever the sizing: made Custom by
/// a drag, a typed place or the tick, a one-screen sizing is Even so
/// none of them goes.
#[test]
fn hybrid_mode_made_custom_keeps_every_screen_with_a_one_screen_sizing() {
    let area = (1280.0, 720.0);
    for sizing in [Sizing::TopOnly, Sizing::BottomOnly] {
        let mut s = hybrid_scene(area, MATCHES, false);
        s.display.sizing = sizing;
        s.params = base_params(s.display, false);
        let screens = s.screens();
        assert_eq!(screens.len(), 3);
        let at = |d: DsDisplay| Scene { display: d, params: base_params(d, false), ..s };
        for spot in [Spot::Top, Spot::Bottom, Spot::Large] {
            let d = drag(&s, Grab::Move(0, spot), (0.0, 0.0));
            assert_eq!((d.layout, d.sizing), (LayoutType::Custom, Sizing::Even));
            near_rects(&screens, &at(d).screens());
        }
        let big = screens[2].rect;
        let typed = with_position(&s, 0, Spot::Large, PlaceField::X, big.0);
        assert_eq!((typed.layout, typed.sizing), (LayoutType::Custom, Sizing::Even));
        near_rects(&screens, &at(typed).screens());
        // Ticked in Custom: Hybrid's three screens, all shown.
        let start = [Placement::new(place(0.0, 0.0, 1.0), place(1.0, 1.0, 1.0))];
        let mut c = custom(&start, area, MATCHES);
        c.display.sizing = sizing;
        c.params = base_params(c.display, false);
        let on = with_hybrid(&c, true);
        assert_eq!(on.sizing, Sizing::Even);
        near_rects(&screens, &at(on).screens());
        // Custom with places, not Hybrid's: the sizing as it was.
        let moved = with_position(&at(on), 0, Spot::Top, PlaceField::X, 0.0);
        assert_eq!(moved.sizing, Sizing::Even);
        let one = DsDisplay { sizing, ..on };
        assert_eq!(with_position(&at(one), 0, Spot::Top, PlaceField::X, 0.0).sizing, sizing);
    }
}

#[test]
fn the_picture_in_picture_box_names_the_top_screen() {
    let labels = [
        "Top screen",
        "Bottom screen",
        "Console 1",
        "Console 2",
        "Top screen (large)",
        "Bottom screen (large)",
    ]
    .map(String::from);
    assert_eq!(pip_label(&labels), "Console 2 - Top screen");
}

#[test]
fn the_line_ends_mirror_each_other() {
    let s = scene(LayoutType::Horizontal, (2400.0, 1290.0), MATCHES);
    let l = line(&s.screens(), 0).unwrap();
    let left = line_dragged(&s, 0, l, -10000.0, true);
    let right = line_dragged(&s, 0, l, 10000.0, true);
    assert_eq!((left.custom_top, left.custom_bottom), (right.custom_bottom, right.custom_top));
}

#[test]
fn joint_line_drag_sets_console_sizes() {
    let display = DsDisplay {
        gap: 8,
        ..DsDisplay::default()
    };
    let s = joint_scene(display, (1920.0, 1080.0), OpponentView::StackHorizontally);
    assert_eq!(s.panes().len(), 1);
    let screens = s.screens();
    // Side by side, both 3x, 8 DS pixels apart.
    let (a, b) = (find(&screens, 0, Screen::Top).unwrap(), find(&screens, 0, Screen::Bottom).unwrap());
    assert_eq!((ds_layout::down_scale(&a.m), ds_layout::down_scale(&b.m)), (3.0, 3.0));
    assert_eq!(b.rect.0 - a.rect.2, 24.0);
    let l = line(&screens, 0).unwrap();
    assert!(!l.vertical);
    assert_eq!(hit(&s, &screens, (l.at, 540.0), 8.0, 12.0), Some(Grab::Line(0, l)));
    let d = line_dragged(&s, 0, l, l.at + 400.0, true);
    assert_eq!(d.sizing, Sizing::Custom);
    assert!(d.custom_top > d.custom_bottom, "{d:?}");
    let lang: unic_langid::LanguageIdentifier = "en-US".parse().unwrap();
    let choices = sizing_choices(&lang, &s);
    assert_eq!(
        choices.iter().map(|c| c.0).collect::<Vec<_>>(),
        [Sizing::Even, Sizing::EmphasizeTop, Sizing::EmphasizeBottom, Sizing::Custom]
    );
}

#[test]
fn a_typed_screen_gap_takes_its_digits() {
    use crate::ui::widgets::parse_screen_gap;
    assert_eq!(parse_screen_gap("8"), 8);
    assert_eq!(parse_screen_gap(""), 0);
    assert_eq!(parse_screen_gap("012"), 12);
    assert_eq!(parse_screen_gap("1a5 px"), 15);
    assert_eq!(parse_screen_gap("123456"), 999);
}

#[test]
fn snapped_screens_stay_the_gap_apart_in_a_shorter_area() {
    // Snapped stacked in a 1200x1000 area: a 3x top, a 1x bottom 16
    // below it (gap 8), and side by side in another configuration.
    let area = (1200.0, 1000.0);
    let start = [Placement::new(place(0.0, 0.0, 3.0), place(0.0, 1.0, 1.0))];
    let mut s = custom(&start, area, MATCHES);
    s.display.gap = 8;
    s.params.gap = 8;
    let screens = s.screens();
    let p = moved(&s.places(), &screens, area, (0, Screen::Bottom), (0.0, -212.0), 8.0, 8);
    let mut p = p;
    p[0].made_in = Some(area);
    let mut d = s.display;
    d.set_placements(MATCHES, Some(&p));
    // Drawn in a match whose netgraph takes 120 of the height.
    for (w, h) in [(1200.0, 880.0), (1200.0, 1000.0), (1000.0, 1200.0)] {
        let mut short = s;
        short.area = (w, h);
        short.display = d;
        let sc = short.screens();
        let t = find(&sc, 0, Screen::Top).unwrap().rect;
        let b = find(&sc, 0, Screen::Bottom).unwrap().rect;
        assert_eq!(b.1 - t.3, 16.0, "in {w}x{h}");
        // Lined up on the left all the same.
        assert_eq!((t.0, b.0), (0.0, 0.0));
        // Editing there starts from what is drawn.
        let again = short.places();
        assert_eq!(again[0].made_in, Some((w, h)));
        let mut redrawn = short;
        redrawn.display.set_placements(MATCHES, Some(&again));
        let sc2 = redrawn.screens();
        assert_eq!(find(&sc2, 0, Screen::Bottom).unwrap().rect, b);
    }
    // Screens far apart still go by their own shares.
    let far = [Placement { made_in: Some(area), ..Placement::new(place(0.0, 0.0, 1.0), place(1.0, 1.0, 1.0)) }];
    let mut f = custom(&far, (1200.0, 880.0), MATCHES);
    f.display.gap = 8;
    f.params.gap = 8;
    let b = find(&f.screens(), 0, Screen::Bottom).unwrap().rect;
    assert_eq!(b.3, 880.0);
}

#[test]
fn reset_goes_back_to_each_configurations_new_setup_settings() {
    use crate::config::Config;
    let both = DsLayoutKey::both(DsLayoutContext::Replays);
    let joint = DsLayoutKey::both(DsLayoutContext::Spectating).with_hidden(true);
    let mut c = Config::default();
    let mut odd = c.display(both);
    odd.layout = LayoutType::Vertical;
    odd.sizing = Sizing::Even;
    odd.gap = 40;
    odd.swap = true;
    odd.filter = true;
    c.set_display(both, odd);
    // 1080p: Playing's Emphasize top, both consoles Emphasize top too.
    let d = reset(c.display(both), both, Config::default_display(both, Some((1920, 1080))));
    assert_eq!((d.layout, d.sizing, d.gap, d.swap), (LayoutType::Horizontal, Sizing::EmphasizeTop, 8, false));
    assert!(d.filter);
    // 1440p: Playing's sizes for the monitor; both consoles still
    // Emphasize top; two consoles' top screens alone Even.
    let playing = Config::default_display(DsLayoutKey::one(DsLayoutContext::Matches), Some((2560, 1440)));
    assert_eq!((playing.sizing, playing.custom_top, playing.custom_bottom), (Sizing::Custom, 6.0, 3.0));
    assert_eq!(Config::default_display(both, Some((2560, 1440))).sizing, Sizing::EmphasizeTop);
    assert_eq!(Config::default_display(joint, Some((2560, 1440))).sizing, Sizing::Even);
    // Only this configuration's places go.
    let mut placed = c.display(both);
    placed.layout = LayoutType::Custom;
    placed.set_placements(MATCHES, Some(&[Placement::new(place(0.0, 0.0, 2.0), place(1.0, 1.0, 1.0))]));
    placed.set_placements(both, Some(&[Placement::new(place(0.0, 0.0, 2.0), place(1.0, 1.0, 1.0)); 2]));
    let d = reset(placed, both, Config::default_display(both, None));
    assert!(d.placements_of(both).is_none());
    assert!(d.placements_of(MATCHES).is_some());
}

/// The line dragged to where a Screen sizing puts it is that sizing
/// again, from Custom's sizes too, and Custom's anywhere else.
#[test]
fn a_line_dragged_onto_a_sizing_is_that_sizing() {
    let joint = JOINT;
    for (layout, area, key, fractional, emphasis) in [
        (LayoutType::Natural, (1024.0, 1152.0), MATCHES, false, false),
        (LayoutType::Natural, (1920.0, 1080.0), MATCHES, false, false),
        (LayoutType::Horizontal, (1920.0, 1080.0), MATCHES, false, false),
        (LayoutType::Horizontal, (2560.0, 1440.0), MATCHES, false, true),
        (LayoutType::Horizontal, (1920.0, 1080.0), MATCHES, true, false),
        (LayoutType::Natural, (1300.0, 1100.0), MATCHES, true, true),
        (LayoutType::Natural, (2560.0, 1440.0), REPLAYS_BOTH, false, false),
        (LayoutType::Horizontal, (1920.0, 1080.0), joint, false, false),
    ] {
        let with = |sizing: Sizing, custom: (f32, f32)| {
            let mut s = scene(layout, area, key);
            s.display.sizing = sizing;
            s.display.swap_emphasis = emphasis;
            (s.display.custom_top, s.display.custom_bottom) = custom;
            s.params = key_params(s.display, key, s.view, fractional);
            s
        };
        let sizings = [Sizing::Even, Sizing::EmphasizeTop, Sizing::EmphasizeBottom];
        let custom = with(Sizing::Custom, (1.0, 1.0));
        for from in sizings.map(|s| with(s, (5.0, 2.0))).into_iter().chain([custom]) {
            let l = line(&from.screens(), 0).unwrap();
            let along = |d: f32| if l.vertical { (0.0, d) } else { (d, 0.0) };
            for to in sizings {
                let there = line(&with(to, (5.0, 2.0)).screens(), 0).unwrap().at;
                let d = drag(&from, Grab::Line(0, l), along(there - l.at));
                let what = format!("{layout:?} {area:?} {key:?} {fractional} {:?} -> {to:?}", from.display.sizing);
                let drawn = with(d.sizing, (d.custom_top, d.custom_bottom));
                // (Two sizings may draw the same in a small room.)
                assert_ne!(d.sizing, Sizing::Custom, "{what}");
                near_rects(&drawn.screens(), &with(to, (5.0, 2.0)).screens());
            }
        }
    }
    // Between two sizings: Custom's.
    let s = scene(LayoutType::Natural, (1536.0, 1536.0), MATCHES);
    let l = line(&s.screens(), 0).unwrap();
    let d = drag(&s, Grab::Line(0, l), (0.0, 192.0));
    assert_eq!((d.sizing, d.custom_top, d.custom_bottom), (Sizing::Custom, 5.0, 3.0));
}

/// A screen resized by its corner to a Screen sizing's own sizes, in a
/// built-in layout's places, is that sizing.
#[test]
fn custom_sizes_a_sizing_gives_are_that_sizing() {
    let mut s = scene(LayoutType::Horizontal, (1920.0, 1080.0), MATCHES);
    s.display.sizing = Sizing::EmphasizeTop;
    s.params = key_params(s.display, MATCHES, s.view, false);
    let screens = s.screens();
    let size = |screen| ds_layout::down_scale(&find(&screens, 0, screen).unwrap().m);
    let sizes = DsDisplay {
        sizing: Sizing::Custom,
        custom_top: size(Screen::Top),
        custom_bottom: size(Screen::Bottom),
        ..s.display
    };
    let even = scene(LayoutType::Horizontal, (1920.0, 1080.0), MATCHES);
    assert_eq!(with_matching_sizing(&even, sizes).sizing, Sizing::EmphasizeTop);
    let other = DsDisplay { custom_top: sizes.custom_top - 1.0, ..sizes };
    assert_eq!(with_matching_sizing(&even, other).sizing, Sizing::Custom);
}

/// Screens dragged away and back where a built-in layout puts them
/// are that layout, not Custom.
#[test]
fn custom_places_on_a_built_in_layout_are_that_layout() {
    let key = DsLayoutKey::one(DsLayoutContext::Replays);
    let mut s = scene(LayoutType::Horizontal, (1920.0, 1080.0), key);
    let places = s.places();
    s.display.layout = LayoutType::Custom;
    s.display.set_placements(key, Some(&places));
    s.params = key_params(s.display, key, s.view, !s.params.integer);
    assert_eq!(matching_layout(&s, Some(LayoutType::Horizontal)), Some(LayoutType::Horizontal));
    let mut moved = places.clone();
    moved[0].top.x = (moved[0].top.x - 0.1).max(0.0);
    s.display.set_placements(key, Some(&moved));
    s.params = key_params(s.display, key, s.view, !s.params.integer);
    assert_eq!(matching_layout(&s, Some(LayoutType::Horizontal)), None);
}
