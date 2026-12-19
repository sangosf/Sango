use super::test_scenes::*;
use super::*;
use crate::config::{DsDisplay, DsLayoutContext, DsLayoutKey, OpponentView};
use crate::platform::video::ds_layout::{self, LayoutType, Placement, Screen, ScreenPlace, Sizing, Spot};
use crate::platform::video::framebuffer::AreaOf;

#[test]
fn the_fallback_area_leaves_out_the_bar_under_a_vertical_stack() {
    let window = (2400.0, 1500.0);
    let d = DsDisplay::default();
    assert_eq!(
        fallback_area(window, REPLAYS_BOTH, d, OpponentView::StackVertically, 1.25),
        (2400.0, 1500.0 - 96.0 * 1.25)
    );
    let live = DsLayoutKey::both(DsLayoutContext::Spectating);
    assert_eq!(
        fallback_area(window, live, d, OpponentView::StackVertically, 2.0),
        (2400.0, 1500.0 - 62.0 * 2.0)
    );
    assert_eq!(fallback_area(window, REPLAYS_BOTH, d, OpponentView::StackHorizontally, 1.25), window);
    let one = DsLayoutKey::one(DsLayoutContext::Replays);
    assert_eq!(fallback_area(window, one, d, OpponentView::StackVertically, 1.25), window);
    assert_eq!(fallback_area(window, MATCHES, d, OpponentView::Off, 1.0), window);
    // Both top screens as one console's two: as the opponent view
    // stacks them (Natural, Horizontal and Vertical alike).
    let joint = live.with_hidden(true);
    let at = |layout| DsDisplay { layout, ..d };
    let less = (2400.0, 1500.0 - 62.0);
    let area = |layout, view| fallback_area(window, joint, at(layout), view, 1.0);
    assert_eq!(area(LayoutType::Vertical, OpponentView::StackHorizontally), window);
    assert_eq!(area(LayoutType::Horizontal, OpponentView::StackVertically), less);
    assert_eq!(area(LayoutType::Natural, OpponentView::StackVertically), less);
    assert_eq!(area(LayoutType::Natural, OpponentView::StackHorizontally), window);
}

/// The strip the panes may size into goes by the split the area was
/// drawn with: a live viewer stacks by the window's shape, whatever
/// the setting says.
#[test]
fn the_strip_follows_the_split_drawn() {
    let key = DsLayoutKey::both(DsLayoutContext::Spectating);
    let strip = crate::session::view::bar_rest(DsLayoutContext::Spectating);
    let mut s = scene(LayoutType::Natural, (1000.0, 1600.0), key);
    // Set side by side, drawn one over the other.
    s.split = AreaOf::TopOfTwo;
    assert!(s.packed());
    assert_eq!(s.extra(), strip);
    let margin = crate::platform::video::framebuffer::SPLIT_MARGIN;
    let packed = ds_layout::stacked_panes(1000.0, 1600.0, s.params, margin, strip);
    assert_eq!(s.panes().iter().map(|p| (p.offset, p.size)).collect::<Vec<_>>(), packed.to_vec());
    // Set one over the other, drawn side by side.
    s.split = AreaOf::LeftOfTwo;
    s.view = OpponentView::StackVertically;
    assert_eq!(s.extra(), 0.0);
}

/// Both consoles sharing the area without four-screen places each
/// take the one-console configuration's, as the session draws them.
#[test]
fn split_panes_take_the_one_console_places() {
    use crate::platform::video::framebuffer::{present_layout, DsPresent, SPLIT_MARGIN};
    let place = Placement::new(
        ScreenPlace { x: 0.0, y: 0.0, scale: 1.0 },
        ScreenPlace { x: 1.0, y: 1.0, scale: 1.0 },
    );
    let mut s = scene(LayoutType::Custom, (1000.0, 1600.0), REPLAYS_BOTH);
    s.split = AreaOf::TopOfTwo;
    s.view = OpponentView::StackVertically;
    s.split_placement = Some(place);
    assert!(!s.four_screens() && s.packed());
    let panes = s.panes();
    let half = (1600.0 - 2.0 * SPLIT_MARGIN) / 2.0;
    assert_eq!(panes[0].params.placement, Some(place));
    assert_eq!((panes[0].offset, panes[0].size), ((0.0, SPLIT_MARGIN), (1000.0, half)));
    assert_eq!((panes[1].offset, panes[1].size), ((0.0, SPLIT_MARGIN + half), (1000.0, half)));
    let screens = s.screens();
    for console in 0..2 {
        let ds = DsPresent {
            params: ds_layout::Params {
                placement: Some(place),
                ..s.params
            },
            smooth: false,
            published: Default::default(),
            game_view: false,
            area: None,
            joint: None,
            stacked: Some(console),
            extra: crate::session::view::bar_rest(DsLayoutContext::Replays),
        };
        let (laid, _) = present_layout(&ds, 1000.0, 1600.0, 1.0);
        let ours: Vec<_> = screens.iter().filter(|sc| sc.console == console).map(|sc| (sc.screen, sc.m)).collect();
        assert_eq!(ours, laid.screens, "console {console}");
    }
}

#[test]
fn typed_positions_and_sizes_land_where_typed() {
    let s = scene(LayoutType::Natural, (1000.0, 800.0), MATCHES);
    let d = with_position(&s, 0, Screen::Bottom, PlaceField::X, 100.0);
    assert_eq!(d.layout, LayoutType::Custom);
    let after = Scene { display: d, params: base_params(d, false), ..s };
    let places = effective_places(&after);
    assert_eq!(position(&after, &places, 0, Screen::Bottom).0, 100.0);
    let d = with_position(&after, 0, Screen::Top, PlaceField::Size, 1.0);
    let after = Scene { display: d, params: base_params(d, false), ..s };
    let places = effective_places(&after);
    assert_eq!(position(&after, &places, 0, Screen::Top).2, 1.0);
    // The bottom screen kept its place.
    assert_eq!(position(&after, &places, 0, Screen::Bottom).0, 100.0);
}

#[test]
fn hybrid_mode_ticked_in_custom_starts_from_hybrids_places() {
    let area = (1280.0, 720.0);
    for swap in [false, true] {
        let start = [Placement::new(place(0.0, 0.0, 1.0), place(1.0, 1.0, 1.0))];
        let mut s = custom(&start, area, MATCHES);
        s.display.swap = swap;
        s.params = base_params(s.display, false);
        let on = with_hybrid(&s, true);
        assert_eq!((on.layout, on.hybrid), (LayoutType::Custom, true));
        let places = on.placement(MATCHES, 0).unwrap();
        assert_eq!(places.made_in, Some(area));
        let after = Scene { display: on, params: base_params(on, false), ..s };
        let drawn = after.screens();
        near_rects(&hybrid_scene(area, MATCHES, swap).screens(), &drawn);
        // The large copy's place, as typed numbers too.
        let big = drawn[2].rect;
        let (x, y, size) = position(&after, &effective_places(&after), 0, Spot::Large);
        assert_eq!((x, y, size), (big.0, big.1, ds_layout::down_scale(&drawn[2].m)));
        let typed = with_position(&after, 0, Spot::Large, PlaceField::X, 0.0);
        let moved = Scene { display: typed, params: base_params(typed, false), ..s }.screens();
        assert_eq!(moved[2].rect.0, 0.0);
        // Cleared: the copy goes, the other two stay where they are.
        let off = with_hybrid(&after, false);
        assert!(!off.hybrid);
        assert_eq!(off.placement(MATCHES, 0).unwrap().hybrid, None);
        let cleared = Scene { display: off, params: base_params(off, false), ..s }.screens();
        near_rects(&drawn[..2], &cleared);
    }
    // Not Custom: only the tick.
    let s = scene(LayoutType::Vertical, area, MATCHES);
    let on = with_hybrid(&s, true);
    assert_eq!((on.layout, on.hybrid, on.placements), (LayoutType::Vertical, true, s.display.placements));
    // The bottom screens hidden: it does nothing there.
    assert!(!hybrid_applies(DsLayoutKey::one(DsLayoutContext::Spectating).with_hidden(true)));
    assert!(!hybrid_applies(JOINT));
    let mut hidden = s;
    hidden.key = DsLayoutKey::one(DsLayoutContext::Spectating).with_hidden(true);
    hidden.display.hybrid = true;
    assert!(!key_params(hidden.display, hidden.key, OpponentView::Off, false).hybrid);
    assert!(!key_params(hidden.display, JOINT, OpponentView::StackVertically, false).hybrid);
}

#[test]
fn swaps_trade_custom_positions_and_sizes() {
    let p = Placement::new(place(0.0, 0.0, 3.0), place(1.0, 1.0, 1.0));
    let s = p.swapped(true, false);
    assert_eq!((s.top, s.bottom), (place(1.0, 1.0, 3.0), place(0.0, 0.0, 1.0)));
    let e = p.swapped(false, true);
    assert_eq!((e.top.x, e.top.scale, e.bottom.scale), (0.0, 1.0, 3.0));
    assert_eq!(p.swapped(true, true).swapped(true, true), p);
    // Stored as drawn: what is set comes back.
    let mut d = DsDisplay { swap: true, swap_emphasis: true, ..DsDisplay::default() };
    d.set_placements(MATCHES, Some(&[p]));
    assert_eq!(d.placement(MATCHES, 0), Some(p));
    assert_ne!(d.placements.get(MATCHES, 0), Some(p));
}

/// With the bottom screens hidden, the inset starts as big as with
/// them shown, not at 1x.
#[test]
fn the_picture_in_picture_keeps_its_size_with_the_bottom_screens_hidden() {
    let shown_key = DsLayoutKey::one(DsLayoutContext::Spectating);
    // Playing's default: side by side, Emphasize top.
    let display = DsDisplay {
        layout: LayoutType::Horizontal,
        sizing: Sizing::EmphasizeTop,
        ..DsDisplay::default()
    };
    let at = |key: DsLayoutKey| {
        let s = Scene {
            display,
            shown: display,
            key,
            params: key_params(display, key, OpponentView::PictureInPicture, false),
            area: (1920.0, 1080.0),
            scale: 1.0,
            split: AreaOf::LeftOfTwo,
            pip: true,
            view: OpponentView::PictureInPicture,
            split_placement: None,
            video: false,
        };
        s.pip_rect(1.0).unwrap().1
    };
    // Beside the top screen, 1x fits either way (2x would run into
    // the bottom screen, or off the right edge).
    let shown = at(shown_key);
    assert_eq!(shown, 1.0);
    assert_eq!(at(shown_key.with_hidden(true)), shown);
}

/// A Custom layout's bottom place sets the inset's default size with
/// the bottom screens hidden too.
#[test]
fn the_picture_in_picture_keeps_a_custom_size_with_the_bottom_screens_hidden() {
    let shown_key = DsLayoutKey::one(DsLayoutContext::Spectating);
    let mut display = DsDisplay {
        layout: LayoutType::Custom,
        ..DsDisplay::default()
    };
    display.set_placements(shown_key, Some(&[Placement::new(place(0.0, 0.0, 2.0), place(1.0, 1.0, 3.0))]));
    let at = |key: DsLayoutKey| {
        let s = Scene {
            display,
            shown: display,
            key,
            params: key_params(display, key, OpponentView::PictureInPicture, false),
            area: (1920.0, 1080.0),
            scale: 1.0,
            split: AreaOf::LeftOfTwo,
            pip: true,
            view: OpponentView::PictureInPicture,
            split_placement: None,
            video: false,
        };
        s.pip_rect(1.0).unwrap().1
    };
    // 3x beside the 2x top screen would cover the bottom one.
    assert_eq!(at(shown_key), 2.0);
    // Hidden: up to the shown layout's 3x, as much as fits beside
    // the top screen there.
    let hidden = shown_key.with_hidden(true);
    let params = key_params(display, hidden, OpponentView::PictureInPicture, false);
    let margin = (crate::session::view::PIP_MARGIN.0, crate::session::view::PIP_MARGIN.1);
    assert_eq!(at(hidden), ds_layout::pip_rect((1920.0, 1080.0), params, None, 3.0, margin).1);
}

/// Hybrid mode cleared in another layout drops the large copy's place
/// too: back in Custom, "Swap screens" trades the two screens again.
#[test]
fn hybrid_mode_cleared_in_another_layout_drops_the_large_copy() {
    let area = (1280.0, 720.0);
    let start = [Placement::new(place(0.0, 0.0, 1.0), place(1.0, 1.0, 1.0))];
    let s = custom(&start, area, MATCHES);
    let on = with_hybrid(&s, true);
    assert!(on.placements.get(MATCHES, 0).unwrap().hybrid.is_some());
    let at = |d: DsDisplay| Scene { display: d, params: base_params(d, false), ..s };
    let natural = DsDisplay { layout: LayoutType::Natural, ..on };
    let off = with_hybrid(&at(natural), false);
    assert!(!off.hybrid);
    assert_eq!(off.placements.get(MATCHES, 0).unwrap().hybrid, None);
    let custom = DsDisplay { layout: LayoutType::Custom, ..off };
    let plain = at(custom).screens();
    assert_eq!(plain.len(), 2);
    // Where they were drawn with the copy.
    near_rects(&at(on).screens()[..2], &plain);
    let swapped = at(DsDisplay { swap: true, ..custom }).screens();
    assert_eq!(swapped.len(), 2);
    for (a, b) in [(swapped[0].rect, plain[1].rect), (swapped[1].rect, plain[0].rect)] {
        assert!((a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01, "{a:?} vs {b:?}");
    }
}

/// Custom picked with Hybrid mode on, its places kept from before
/// without a large copy: the copy shows where melonDS's Hybrid draws
/// it, and that is the place it gets, the others staying put.
#[test]
fn custom_picked_with_hybrid_mode_on_places_the_large_copy() {
    let area = (1600.0, 800.0);
    for key in [MATCHES, REPLAYS_BOTH] {
        let start = [
            Placement::new(place(1.0, 0.0, 1.0), place(1.0, 1.0, 1.0)),
            Placement::new(place(0.0, 0.0, 1.0), place(0.0, 1.0, 1.0)),
        ];
        let mut s = custom(&start[..key.consoles()], area, key);
        s.scale = 0.0;
        s.display.hybrid = true;
        s.params = base_params(s.display, false);
        let drawn = s.screens();
        assert_eq!(drawn.iter().filter(|sc| sc.spot == Spot::Large).count(), key.consoles());
        // Typed places include the copy.
        assert!(effective_places(&s).iter().all(|p| p.hybrid.is_some()));
        let seeded = with_large_places(&s);
        let places = seeded.placements_of(key).unwrap();
        assert!(places.iter().all(|p| p.hybrid.is_some()), "{places:?}");
        let after = Scene { display: seeded, params: base_params(seeded, false), ..s };
        assert_eq!(with_large_places(&after), seeded);
        let now = after.screens();
        // The two screens where they were.
        let pair = |v: &[SceneScreen]| v.iter().filter(|sc| sc.spot != Spot::Large).copied().collect::<Vec<_>>();
        near_rects(&pair(&drawn), &pair(&now));
        if key == MATCHES {
            // One console: the copy where it showed.
            near_rects(&drawn, &now);
            assert!(near_rect_of(&now, Spot::Large, &hybrid_scene(area, MATCHES, false).screens()));
        }
        // Hybrid mode off: nothing to place.
        let mut off = s;
        off.display.hybrid = false;
        off.params = base_params(off.display, false);
        assert_eq!(with_large_places(&off), off.display);
    }
}

fn near_rect_of(a: &[SceneScreen], spot: Spot, b: &[SceneScreen]) -> bool {
    let (Some(a), Some(b)) = (a.iter().find(|s| s.spot == spot), b.iter().find(|s| s.spot == spot)) else {
        return false;
    };
    [(a.rect.0, b.rect.0), (a.rect.1, b.rect.1), (a.rect.2, b.rect.2), (a.rect.3, b.rect.3)]
        .iter()
        .all(|(x, y)| (x - y).abs() < 0.01)
}

#[test]
fn each_configuration_keeps_its_own_settings() {
    let mut c = crate::config::Config::default();
    let replays = DsLayoutKey::one(DsLayoutContext::Replays);
    let mut d = c.display(replays);
    d.rotation = ds_layout::Rotation::Deg90;
    c.set_display(replays, d);
    assert_eq!(c.display(replays).rotation, ds_layout::Rotation::Deg90);
    assert_eq!(c.display(MATCHES).rotation, ds_layout::Rotation::Deg0);
    let mut m = c.display(MATCHES);
    m.gap = 16;
    c.set_display(MATCHES, m);
    assert_ne!(c.display(DsLayoutKey::one(DsLayoutContext::Spectating)).gap, 16);
}

#[test]
fn joint_natural_follows_the_stacking() {
    let d = DsDisplay::default();
    let side = key_params(d, JOINT, OpponentView::StackHorizontally, false);
    assert_eq!(side.layout, LayoutType::Horizontal);
    let over = key_params(d, JOINT, OpponentView::StackVertically, false);
    assert_eq!(over.layout, LayoutType::Vertical);
    // Others as set; one aspect for both; a one-screen sizing is even;
    // no Hybrid mode.
    let d = DsDisplay {
        hybrid: true,
        sizing: Sizing::TopOnly,
        aspect_top: ds_layout::Aspect::Ds3,
        ..d
    };
    let p = key_params(d, JOINT, OpponentView::StackVertically, false);
    assert_eq!((p.layout, p.sizing, p.hybrid), (LayoutType::Vertical, Sizing::Even, false));
    assert_eq!(p.aspect_bottom, ds_layout::Aspect::Ds3);
    // One console's top screen alone stays so (no Hybrid mode).
    let one = DsLayoutKey::one(DsLayoutContext::Spectating).with_hidden(true);
    let p = key_params(d, one, OpponentView::Off, false);
    assert_eq!((p.layout, p.sizing, p.hybrid), (LayoutType::Natural, Sizing::TopOnly, false));
    // Custom follows the stacking until it has places.
    let mut d = DsDisplay {
        layout: LayoutType::Custom,
        ..d
    };
    let p = key_params(d, JOINT, OpponentView::StackHorizontally, false);
    assert_eq!(p.layout, LayoutType::Horizontal);
    d.set_placements(JOINT, Some(&[Placement::new(place(0.0, 0.5, 2.0), place(1.0, 0.5, 2.0))]));
    let p = key_params(d, JOINT, OpponentView::StackHorizontally, false);
    assert_eq!(p.layout, LayoutType::Custom);
}

#[test]
fn joint_place_rows_map_console_2_to_bottom() {
    // Side by side, the places start where the screens are drawn.
    let side = joint_scene(DsDisplay::default(), (1920.0, 1080.0), OpponentView::StackHorizontally);
    let places = effective_places(&side);
    let (left, right) = (position(&side, &places, 0, Screen::Top), position(&side, &places, 1, Screen::Top));
    let drawn = side.screens();
    assert_eq!((left.0, right.0), (drawn[0].rect.0, drawn[1].rect.0));
    let s = joint_scene(DsDisplay::default(), (1920.0, 1080.0), OpponentView::StackVertically);
    let places = effective_places(&s);
    assert_eq!(places.len(), 1);
    // Console 2's top screen is the joint layout's bottom one.
    let before = position(&s, &places, 1, Screen::Top);
    let first = position(&s, &places, 0, Screen::Top);
    // Stacked one over the other: console 2's under console 1's.
    assert_eq!(before.0, first.0);
    assert!(before.1 > first.1, "{before:?} {first:?}");
    assert_eq!(before.2, places[0].bottom.scale);
    let d = with_position(&s, 1, Screen::Top, PlaceField::X, 100.0);
    assert_eq!(d.layout, LayoutType::Custom);
    let after = Scene { display: d, params: key_params(d, JOINT, s.view, false), ..s };
    let places = effective_places(&after);
    assert_eq!(position(&after, &places, 1, Screen::Top).0, 100.0);
    // Console 1's stayed put.
    assert_eq!(position(&after, &places, 0, Screen::Top), position(&s, &effective_places(&s), 0, Screen::Top));
    // Stored as each console's top screen.
    let [a, b] = d.placements.spectating_both_hidden.unwrap();
    assert_eq!((a.top, b.top), (places[0].top, places[0].bottom));
}

#[test]
fn hidden_bottom_screens_have_their_own_configuration() {
    use crate::config::Config;
    let live = DsLayoutKey::one(DsLayoutContext::Spectating);
    let both = DsLayoutKey::both(DsLayoutContext::Spectating);
    let (live_hidden, both_hidden) = (live.with_hidden(true), both.with_hidden(true));
    assert_eq!(DsLayoutKey::ALL.len(), crate::config::DS_CONFIGURATIONS);
    assert!(!DsLayoutKey::one(DsLayoutContext::Replays).with_hidden(true).hidden);
    let mut c = Config::default();
    // Until changed, each follows the one without hidden screens.
    let mut d = c.display(both);
    d.gap = 16;
    c.set_display(both, d);
    assert_eq!(c.display(both_hidden).gap, 16);
    // Then its own: places included.
    let mut h = c.display(both_hidden);
    h.layout = LayoutType::Custom;
    let places = [Placement::new(place(0.0, 0.0, 2.0), place(1.0, 1.0, 2.0)); 2];
    h.set_placements(both_hidden, Some(&places));
    c.set_display(both_hidden, h);
    // Both top screens as one console's two: one place, the joint one.
    assert_eq!(c.display(both_hidden).placements_of(both_hidden).map(|p| p.len()), Some(1));
    assert_eq!(c.display(both).placements_of(both), None);
    assert_ne!(c.display(both).layout, LayoutType::Custom);
    assert_eq!(c.display(live_hidden).gap, c.display(live).gap);
    // Its editor shows them as one console's two screens.
    let s = scene_for(&c, both_hidden);
    assert_ne!(s.params.sizing, Sizing::TopOnly);
    let screens = s.screens();
    let shown: Vec<_> = screens.iter().map(|sc| (sc.console, sc.screen)).collect();
    assert_eq!(shown, [(0, Screen::Top), (0, Screen::Bottom)]);
    // One console's alone: its top screen.
    let s = scene_for(&c, live_hidden);
    assert_eq!(s.params.sizing, Sizing::TopOnly);
    assert!(s.screens().iter().all(|sc| sc.screen == Screen::Top));
    // Saved and read back, older configs (four slots) too.
    let json = serde_json::to_value(&c).unwrap();
    let back: Config = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(back.ds_displays(), c.ds_displays());
    let mut old = json;
    // Older builds read exactly four slots.
    assert_eq!(old["ds_display_for"].as_array().map(|a| a.len()), Some(4));
    old.as_object_mut().unwrap().remove("ds_display_hidden");
    let older: Config = serde_json::from_value(old).unwrap();
    assert_eq!(older.ds_display_hidden, [None; 2]);
}

#[test]
fn joined_screens_stay_joined_when_one_shrinks_or_lines_up() {
    let made = (2000.0, 1080.0);
    let draw = |places: Placement, area: (f32, f32), integer: bool| {
        let mut s = custom(&[places], area, MATCHES);
        s.display.gap = 8;
        s.params.gap = 8;
        s.params.integer = integer;
        let sc = s.screens();
        (find(&sc, 0, Screen::Top).unwrap().rect, find(&sc, 0, Screen::Bottom).unwrap().rect)
    };
    // Fractional: a 5.625x top filling the height, a 1.875x bottom
    // touching its right side. The top shrinks to fit 960: still
    // touching.
    let p = Placement {
        made_in: Some(made),
        ..Placement::new(place(0.0, 0.0, 5.625), place(1440.0 / 1520.0, 0.0, 1.875))
    };
    let (t, b) = draw(p, made, false);
    assert_eq!(b.0, t.2);
    let (t, b) = draw(p, (2000.0, 960.0), false);
    assert_eq!(t.3, 960.0);
    assert_eq!(b.0, t.2);
    // Filling the width there: the top screen stays at the left edge.
    let p = Placement {
        made_in: Some(made),
        ..Placement::new(place(0.0, 0.0, 5.625), place(1.0, 0.0, 2.1875))
    };
    let (t, b) = draw(p, (2000.0, 960.0), false);
    assert_eq!((t.0, b.0), (0.0, t.2));
    // Lined up on their top edges, the top screen in the middle.
    let area = (1200.0, 1000.0);
    let p = Placement {
        made_in: Some(area),
        ..Placement::new(place(0.0, 0.5, 3.0), place(1.0, 212.0 / 808.0, 1.0))
    };
    let (t, b) = draw(p, area, true);
    assert_eq!(t.1, b.1);
    let (t, b) = draw(p, (1200.0, 880.0), true);
    assert_eq!(t.1, b.1);
    assert_eq!(t.1, 152.0);
}

#[test]
fn a_hidden_screen_keeps_its_place_through_an_edit_elsewhere() {
    // Snapped stacked in 1200x1000, edited in 1200x880 with the bottom
    // screen hidden, then shown there again: still 16 below the top.
    let made = (1200.0, 1000.0);
    let p = Placement {
        made_in: Some(made),
        ..Placement::new(place(0.0, 0.0, 3.0), place(0.0, 592.0 / 808.0, 1.0))
    };
    let mut s = custom(&[p], (1200.0, 880.0), MATCHES);
    s.display.gap = 8;
    s.params.gap = 8;
    s.params.sizing = Sizing::TopOnly;
    let places = s.places();
    assert_eq!(places[0].made_in, Some((1200.0, 880.0)));
    let mut shown = custom(&places, (1200.0, 880.0), MATCHES);
    shown.params.gap = 8;
    let sc = shown.screens();
    let (t, b) = (find(&sc, 0, Screen::Top).unwrap().rect, find(&sc, 0, Screen::Bottom).unwrap().rect);
    assert_eq!(b.1 - t.3, 16.0);
    // The top screen alone is drawn where places() says it is.
    let top_alone = find(&s.screens(), 0, Screen::Top).unwrap().rect;
    assert_eq!(top_alone, t);
}
