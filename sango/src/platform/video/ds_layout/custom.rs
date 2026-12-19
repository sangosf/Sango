//! Sango's Custom layout: each screen at its own place and size, and
//! screens joined in the pane they were set in kept so in another.

use super::layout::Layout;
use super::matrix::{multiply, rotate_fast, scale, scale_xy, translate, IDENTITY};
use super::melonds::setup;
use super::params::{LayoutType, Params, Placement, Screen, ScreenPlace, Sizing, Spot};

/// Sango's Custom layout: each screen on its own at its [`ScreenPlace`],
/// rotated and stretched like the others, shrunk to fit the pane (in
/// whole steps with integer scaling) and kept inside it, and with Hybrid
/// mode the large copy at its own place, drawn last, and every screen at
/// 4:3 (as melonDS's Hybrid draws them). Only the one-screen sizings
/// matter here; gap only keeps joined screens apart, and swap only picks
/// the screen the large copy shows.
pub(super) fn setup_custom(w: f32, h: f32, p: Params, placement: Placement) -> Layout {
    let rotation = p.rotation.index();
    let (top_enable, bot_enable) = match p.sizing {
        Sizing::TopOnly => (true, false),
        Sizing::BottomOnly => (false, true),
        _ => (true, true),
    };
    let enabled = |screen: Screen| match screen {
        Screen::Top => top_enable,
        Screen::Bottom => bot_enable,
    };
    // Both screens, a hidden one too, so one shown alone sits where it
    // does beside the other.
    let mut boxes = custom_boxes(w, h, p, placement);
    // Hybrid mode's large copy: at its own place, or, where the places
    // have none yet, where melonDS's Hybrid draws it in this pane.
    let copied = Spot::Large.screen(p.swap);
    let own_copy = placement.hybrid.filter(|_| p.hybrid);
    let mut large = own_copy
        .or_else(|| p.hybrid.then(|| hybrid_place(w, h, p)).flatten())
        .map(|place| custom_box(w, h, p, copied, place));
    // Set in a pane of another size: two screens that were joined along
    // an axis there (touching or up to the screen gap apart, or lined up
    // on an edge or middle) stay so along it, moving as one box; the
    // large copy joined so to that pair stays so too, the pair moving
    // with it.
    if let (Some((rw, rh)), [a, b]) = (placement.made_in, &mut boxes[..]) {
        if (rw, rh) != (w, h) {
            let made = custom_boxes(rw, rh, p, placement);
            let gaps = |a: &CustomBox, b: &CustomBox| p.gap as f32 * (a.2 + b.2) / 2.0;
            for (axis, room, made_room) in [(0, w, rw), (1, h, rh)] {
                let shares = if axis == 0 {
                    [placement.top.x, placement.bottom.x]
                } else {
                    [placement.top.y, placement.bottom.y]
                };
                let gap = (gaps(&made[0], &made[1]), gaps(a, b));
                if let Some([at_a, at_b]) = keep_joined(axis, room, made_room, gap, (a, b), (&made[0], &made[1]), shares)
                {
                    a.4[axis] = at_a;
                    b.4[axis] = at_b;
                }
            }
            if let (Some(c), Some(place)) = (large.as_mut(), own_copy) {
                let made_copy = custom_box(rw, rh, p, copied, place);
                let made_pair = union_box(&made[0], &made[1]);
                for (axis, room, made_room) in [(0, w, rw), (1, h, rh)] {
                    let pair = union_box(a, b);
                    let shares = if axis == 0 { [place.x, placement.top.x] } else { [place.y, placement.top.y] };
                    // Hybrid's gap between the copy and the pair is at
                    // the pair's scale.
                    let gap = (gaps(&made[0], &made[1]), gaps(a, b));
                    if let Some([at_c, at_pair]) =
                        keep_joined(axis, room, made_room, gap, (c, &pair), (&made_copy, &made_pair), shares)
                    {
                        c.4[axis] = at_c;
                        let by = at_pair - pair.4[axis];
                        a.4[axis] += by;
                        b.4[axis] += by;
                    }
                }
            }
        }
    }
    boxes.retain(|b| enabled(b.0));
    // The large copy shows with the screen it copies.
    let large = large.filter(|b| enabled(b.0));
    let pair = boxes.len();
    let mut screens = Vec::with_capacity(3);
    let mut touch = None;
    let mut hybrid_touch = None;
    for (i, (screen, aspect, s, [sw, sh], [left, top])) in boxes.into_iter().chain(large).enumerate() {
        let (cx, cy) = (left + sw / 2.0, top + sh / 2.0);

        let mut m = IDENTITY;
        translate(&mut m, -128.0, -96.0);
        scale_xy(&mut m, aspect, 1.0);
        let mut rot = IDENTITY;
        rotate_fast(&mut rot, rotation);
        m = multiply(&rot, &m);
        scale(&mut m, s);
        translate(&mut m, cx, cy);
        screens.push((screen, m));

        if screen == Screen::Bottom {
            let mut t = IDENTITY;
            translate(&mut t, -cx, -cy);
            scale(&mut t, 1.0 / s);
            let mut back = IDENTITY;
            rotate_fast(&mut back, (4 - rotation) & 3);
            t = multiply(&back, &t);
            scale_xy(&mut t, 1.0 / aspect, 1.0);
            translate(&mut t, 128.0, 96.0);
            if i < pair {
                touch = Some(t);
            } else {
                hybrid_touch = Some(t);
            }
        }
    }
    Layout {
        large: (screens.len() > pair).then_some(pair),
        screens,
        touch,
        hybrid_touch,
    }
}

/// One screen of a Custom layout: which, its aspect, scale, size and near
/// corner.
type CustomBox = (Screen, f32, f32, [f32; 2], [f32; 2]);

/// Where melonDS's Hybrid draws its large screen in a `w` × `h` pane, as
/// a Custom place: a Custom layout's with Hybrid mode on whose places
/// have none of their own.
fn hybrid_place(w: f32, h: f32, p: Params) -> Option<ScreenPlace> {
    let hybrid = Params {
        layout: LayoutType::Hybrid,
        placement: None,
        hybrid: false,
        ..p
    };
    Placement::from_layout(&setup(w, h, hybrid), w, h).hybrid
}

/// The box two Custom boxes take together (its scale theirs on average).
fn union_box(a: &CustomBox, b: &CustomBox) -> CustomBox {
    let lo = [a.4[0].min(b.4[0]), a.4[1].min(b.4[1])];
    let hi = [
        (a.4[0] + a.3[0]).max(b.4[0] + b.3[0]),
        (a.4[1] + a.3[1]).max(b.4[1] + b.3[1]),
    ];
    (a.0, 1.0, (a.2 + b.2) / 2.0, [hi[0] - lo[0], hi[1] - lo[1]], lo)
}

/// The Custom layout's top and bottom screens in a `w` × `h` pane, each
/// at its own share of the room beside it.
fn custom_boxes(w: f32, h: f32, p: Params, placement: Placement) -> Vec<CustomBox> {
    vec![
        custom_box(w, h, p, Screen::Top, placement.top),
        custom_box(w, h, p, Screen::Bottom, placement.bottom),
    ]
}

/// One of the Custom layout's screens (or the large copy of it) at
/// `place` in a `w` × `h` pane. With Hybrid mode on every screen is 4:3,
/// as melonDS's Hybrid draws them, so its places are kept as they were
/// drawn there.
fn custom_box(w: f32, h: f32, p: Params, screen: Screen, place: ScreenPlace) -> CustomBox {
    let rotation = p.rotation.index();
    let aspect = match screen {
        _ if p.hybrid => 1.0,
        Screen::Top => p.aspect_top.ratio(w, h),
        Screen::Bottom => p.aspect_bottom.ratio(w, h),
    };
    // The screen's native size as rotated.
    let (nw, nh) = if rotation % 2 == 0 { (256.0 * aspect, 192.0) } else { (192.0, 256.0 * aspect) };
    let fit = (w / nw).min(h / nh);
    let mut s = place.scale.max(0.01).min(fit);
    if p.integer && s >= 1.0 {
        s = s.floor();
    }
    let size = [nw * s, nh * s];
    // Not rounded to whole pixels, as melonDS's own layouts aren't
    // (the picture is drawn at whole pixels all the same).
    let at = [
        place.x.clamp(0.0, 1.0) * (w - size[0]).max(0.0),
        place.y.clamp(0.0, 1.0) * (h - size[1]).max(0.0),
    ];
    (screen, aspect, s, size, at)
}

/// Along `axis`, where two screens go in a room `room` long (their
/// sizes here in `now`) when in the pane they were set in (`made`, a
/// room `made_room` long) they were joined: side by side touching or up
/// to the screen gap apart (`gap`: the gap there and here, physical),
/// or lined up on their near edges, far edges or middles (a pixel off
/// for middles, as melonDS's Hybrid centres its large screen in whole
/// pixels). The pair
/// keeps that, the gap at their sizes here, and moves as one box at its
/// share of the room (when the pair filled the room, the first one's
/// own share in `shares`, top then bottom). `None` when they weren't
/// joined or the pair doesn't fit.
fn keep_joined(
    axis: usize,
    room: f32,
    made_room: f32,
    (made_gap, now_gap): (f32, f32),
    now: (&CustomBox, &CustomBox),
    made: (&CustomBox, &CustomBox),
    shares: [f32; 2],
) -> Option<[f32; 2]> {
    const NEAR: f32 = 0.5;
    let (lo_a, len_a) = (made.0 .4[axis], made.0 .3[axis]);
    let (lo_b, len_b) = (made.1 .4[axis], made.1 .3[axis]);
    let (now_a, now_b) = (now.0 .3[axis], now.1 .3[axis]);
    let (first_a, apart) = if lo_a <= lo_b {
        (true, lo_b - (lo_a + len_a))
    } else {
        (false, lo_a - (lo_b + len_b))
    };
    // Each one's start in the pair's box, and the box's length, here.
    let (in_a, in_b) = if (-NEAR..=made_gap + NEAR).contains(&apart) {
        // Side by side: the gap kept as the gap, any other spacing kept.
        let between = if (apart - made_gap).abs() <= NEAR { now_gap } else { apart.max(0.0) };
        if first_a {
            (0.0, now_a + between)
        } else {
            (now_b + between, 0.0)
        }
    } else if (lo_a - lo_b).abs() <= NEAR {
        (0.0, 0.0)
    } else if (lo_a + len_a - (lo_b + len_b)).abs() <= NEAR {
        let span = now_a.max(now_b);
        (span - now_a, span - now_b)
    } else if (lo_a + len_a / 2.0 - (lo_b + len_b / 2.0)).abs() <= 2.0 * NEAR {
        let span = now_a.max(now_b);
        ((span - now_a) / 2.0, (span - now_b) / 2.0)
    } else {
        return None;
    };
    let span = (in_a + now_a).max(in_b + now_b);
    if span > room + NEAR {
        return None;
    }
    // The pair's box where it was, as a share of the room beside it.
    let made_lo = lo_a.min(lo_b);
    let made_span = (lo_a + len_a).max(lo_b + len_b) - made_lo;
    let free = made_room - made_span;
    let share = if free > NEAR {
        (made_lo / free).clamp(0.0, 1.0)
    } else {
        shares[if first_a { 0 } else { 1 }].clamp(0.0, 1.0)
    };
    let start = share * (room - span).max(0.0);
    Some([start + in_a, start + in_b])
}
