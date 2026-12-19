//! melonDS's own layouts (`ScreenLayout::Setup`): Natural, Vertical,
//! Horizontal and Hybrid, with their sizings, and the Auto sizing's
//! guess.

use super::custom::setup_custom;
use super::layout::Layout;
use super::matrix::{largest_scale, multiply, rotate_fast, scale, scale_xy, transform, translate, IDENTITY};
use super::params::{LayoutType, Params, Screen, Sizing};

/// melonDS's `ScreenLayout::Setup` for a pane of `w` × `h` pixels; when
/// the pane leaves a screen of two no room at all (whole scales in a
/// small pane: one at 0×), the top screen alone instead, at what fits
/// (melonDS would show the bottom one only, which shows little of a
/// battle). Hybrid mode lays melonDS's own layouts out as its Hybrid.
pub fn setup(w: f32, h: f32, p: Params) -> Layout {
    if p.hybrid && matches!(p.layout, LayoutType::Natural | LayoutType::Vertical | LayoutType::Horizontal) {
        return setup(
            w,
            h,
            Params {
                layout: LayoutType::Hybrid,
                hybrid: false,
                ..p
            },
        );
    }
    if p.layout == LayoutType::Custom {
        if let Some(placement) = p.placement {
            return setup_custom(w, h, p, placement);
        }
        return setup(w, h, Params { layout: LayoutType::Natural, ..p });
    }
    let laid = setup_melonds(w, h, p);
    let two = !matches!(p.sizing, Sizing::TopOnly | Sizing::BottomOnly);
    let dropped = laid.screens.iter().any(|(_, m)| largest_scale(m) < 0.5);
    if two && dropped {
        // Not as Hybrid, which would set its sizing back to Even.
        let layout = if p.layout == LayoutType::Hybrid { LayoutType::Natural } else { p.layout };
        return setup_melonds(w, h, Params { sizing: Sizing::TopOnly, layout, ..p });
    }
    laid
}

/// [`setup`] for two consoles' top screens laid out as one console's two
/// (see [`Layout::joint_part`]): where whole scales leave one of them no
/// room, both at what fits instead of the first alone.
pub fn setup_joint(w: f32, h: f32, p: Params) -> Layout {
    let laid = setup(w, h, p);
    let both = [Screen::Top, Screen::Bottom].iter().all(|s| laid.screens.iter().any(|(t, _)| t == s));
    if both || !p.integer {
        return laid;
    }
    setup(w, h, Params { integer: false, ..p })
}

fn setup_melonds(w: f32, h: f32, p: Params) -> Layout {
    let mut layout_type = p.layout;
    // Custom: whole multipliers without fractional scaling, the larger
    // screen emphasized, Even when they match.
    let custom = (p.sizing == Sizing::Custom)
        .then_some(p.custom)
        .flatten()
        .map(|(t, b)| if p.integer { (t.floor().max(1.0), b.floor().max(1.0)) } else { (t, b) });
    let mut sizing = match custom {
        Some((t, b)) if t > b => Sizing::EmphasizeTop,
        Some((t, b)) if t < b => Sizing::EmphasizeBottom,
        Some(_) => Sizing::Even,
        None if p.sizing == Sizing::Custom => Sizing::EmphasizeTop,
        None => p.sizing,
    };
    let mut swap = p.swap;
    let (mut top_aspect, mut bot_aspect) = (p.aspect_top.ratio(w, h), p.aspect_bottom.ratio(w, h));
    let rotation = p.rotation.index();
    let gap = p.gap as f32;

    let hyb_enable = layout_type == LayoutType::Hybrid;
    let mut hyb_screen = Screen::Top;
    if hyb_enable {
        layout_type = LayoutType::Natural;
        sizing = Sizing::Even;
        hyb_screen = if swap { Screen::Bottom } else { Screen::Top };
        swap = false;
        top_aspect = 1.0;
        bot_aspect = 1.0;
    }

    let mut refpoints: [[f32; 2]; 6] = [
        [0.0, 0.0],
        [256.0, 192.0],
        [0.0, 0.0],
        [256.0, 192.0],
        [0.0, 0.0],
        [256.0, 192.0],
    ];

    let layout = match layout_type {
        LayoutType::Natural => rotation % 2,
        LayoutType::Vertical => 0,
        LayoutType::Horizontal => 1,
        LayoutType::Hybrid | LayoutType::Custom => unreachable!(),
    };

    let bot_scale: f32;
    let mut hyb_scale = 1.0f32;
    let mut bot_trans = [0.0f32; 4];
    let mut hyb_trans = [0.0f32; 2];

    let mut top = IDENTITY;
    let mut bot = IDENTITY;
    let mut hyb = IDENTITY;

    translate(&mut top, -128.0, -96.0);
    translate(&mut bot, -128.0, -96.0);
    scale_xy(&mut top, top_aspect, 1.0);
    scale_xy(&mut bot, bot_aspect, 1.0);

    // rotation
    {
        let mut rot = IDENTITY;
        rotate_fast(&mut rot, rotation);
        top = multiply(&rot, &top);
        bot = multiply(&rot, &bot);
        hyb = multiply(&rot, &hyb);
        for (i, m) in [(0, &top), (1, &top), (2, &bot), (3, &bot)] {
            let (x, y) = transform(m, (refpoints[i][0], refpoints[i][1]));
            refpoints[i] = [x, y];
        }
    }

    let mut pos_offset = 0usize;
    let mut pos_count = if hyb_enable { 6 } else { 4 };
    let (mut top_enable, mut bot_enable) = (true, true);

    if sizing == Sizing::TopOnly || sizing == Sizing::BottomOnly {
        let top_only = sizing == Sizing::TopOnly;
        let prim = if top_only { 0 } else { 2 };
        let h_size = (refpoints[prim][0] - refpoints[prim + 1][0]).abs();
        let v_size = (refpoints[prim][1] - refpoints[prim + 1][1]).abs();
        let mut s = (w / h_size).min(h / v_size);
        if p.integer {
            s = s.floor();
        }
        top_enable = top_only;
        bot_enable = !top_only;
        bot_scale = s;
        scale(if top_only { &mut top } else { &mut bot }, s);
        for i in prim..prim + 2 {
            refpoints[i][0] *= s;
            refpoints[i][1] *= s;
        }
        pos_offset = prim;
        pos_count = 2;
    } else {
        // move screens apart
        {
            let idx = if layout == 0 { 1 } else { 0 };
            let move_v = rotation % 2 == layout;
            let mut offset_bot = (if move_v { 192.0 } else { 256.0 * bot_aspect }) / 2.0 + gap / 2.0;
            let mut offset_top = -((if move_v { 192.0 } else { 256.0 * top_aspect }) / 2.0 + gap / 2.0);
            if (rotation == 1 || rotation == 2) ^ swap {
                offset_top = -offset_top;
                offset_bot = -offset_bot;
            }
            translate(
                &mut top,
                if idx == 0 { offset_top } else { 0.0 },
                if idx == 1 { offset_top } else { 0.0 },
            );
            translate(
                &mut bot,
                if idx == 0 { offset_bot } else { 0.0 },
                if idx == 1 { offset_bot } else { 0.0 },
            );
            refpoints[0][idx] += offset_top;
            refpoints[1][idx] += offset_top;
            refpoints[2][idx] += offset_bot;
            refpoints[3][idx] += offset_bot;
            bot_trans[idx] = offset_bot;
        }

        // scale
        if sizing == Sizing::Even {
            let (mut min_x, mut max_x) = (refpoints[0][0], refpoints[0][0]);
            let (mut min_y, mut max_y) = (refpoints[0][1], refpoints[0][1]);
            for r in &refpoints[1..4] {
                min_x = min_x.min(r[0]);
                min_y = min_y.min(r[1]);
                max_x = max_x.max(r[0]);
                max_y = max_y.max(r[1]);
            }
            let mut h_size = max_x - min_x;
            let mut v_size = max_y - min_y;
            // The pair's own length, its gap included.
            let pair_len = if layout == 0 { v_size } else { h_size };
            // Hybrid: the big screen as long as the pair (as melonDS)
            // and, unlike melonDS, the screen gap between it and the pair.
            let mut hyb_ratio = 0.0f32;
            if hyb_enable {
                hyb_ratio = if layout == 0 {
                    (4.0 * v_size) / (3.0 * h_size)
                } else {
                    (4.0 * h_size) / (3.0 * v_size)
                };
                if layout == 0 {
                    h_size += (v_size * 4.0) / 3.0 + gap;
                } else {
                    v_size += (h_size * 4.0) / 3.0 + gap;
                }
            }
            let mut s = (w / h_size).min(h / v_size);
            // Custom with equal multipliers: no larger than them.
            if let Some((t, _)) = custom {
                s = s.min(t);
            }
            if p.integer {
                s = s.floor();
            }
            // Whole too with integer scaling (melonDS's is s × (384 +
            // gap) / 192, fractional with a gap).
            let hyb_whole = |s: f32| if p.integer { (hyb_ratio * s).floor() } else { hyb_ratio * s };
            // A whole big screen can free room for one more step.
            if p.integer && hyb_enable {
                let next = s + 1.0;
                let (across, along) = if layout == 0 { (w, h) } else { (h, w) };
                let fits = 256.0 * (hyb_whole(next) + next) + gap * next <= across && pair_len * next <= along;
                if fits && custom.is_none_or(|(t, _)| next <= t) {
                    s = next;
                }
            }
            hyb_scale = hyb_whole(s);
            scale(&mut top, s);
            scale(&mut bot, s);
            scale(&mut hyb, hyb_scale);
            for r in &mut refpoints[0..4] {
                r[0] *= s;
                r[1] *= s;
            }
            bot_scale = s;

            // move screens aside
            if hyb_enable {
                // The big screen's 256 side, then the gap at the pair's scale.
                let mut hyb_width = 256.0 * hyb_scale + gap * s;
                if rotation > 1 {
                    hyb_width = -hyb_width;
                }
                let (dx, dy) = if layout == 0 {
                    (hyb_width, 0.0)
                } else {
                    (0.0, hyb_width)
                };
                translate(&mut top, dx, dy);
                translate(&mut bot, dx, dy);
                for r in &mut refpoints[0..4] {
                    r[layout as usize] += hyb_width;
                }
                bot_trans[2 + layout as usize] += hyb_width;

                hyb_trans[0] = s * if rotation == 0 || rotation == 3 { min_x } else { max_x };
                hyb_trans[1] = s * if rotation == 0 || rotation == 1 { min_y } else { max_y };
                // A whole big scale can leave it shorter than the pair:
                // centred along the pair, on a whole pixel.
                let spare = ((pair_len * s - 192.0 * hyb_scale) / 2.0).floor().max(0.0);
                hyb_trans[(1 - layout) as usize] += if rotation == 0 || rotation == 3 { spare } else { -spare };
                translate(&mut hyb, hyb_trans[0], hyb_trans[1]);
                for i in 4..6 {
                    let (x, y) = transform(&hyb, (refpoints[i][0], refpoints[i][1]));
                    refpoints[i] = [x, y];
                }
            }
        } else {
            let emph_top = sizing == Sizing::EmphasizeTop;
            let (prim, sec) = if emph_top { (0, 2) } else { (2, 0) };
            let bounds = |a: usize| {
                let (x0, x1) = (refpoints[a][0], refpoints[a + 1][0]);
                let (y0, y1) = (refpoints[a][1], refpoints[a + 1][1]);
                (x0.min(x1), x0.max(x1), y0.min(y1), y0.max(y1))
            };
            let (p_min_x, p_max_x, p_min_y, p_max_y) = bounds(prim);
            let (s_min_x, s_max_x, s_min_y, s_max_y) = bounds(sec);
            let p_h = if layout == 1 {
                p_max_x.max(-p_min_x)
            } else {
                p_max_x - p_min_x
            };
            let p_v = if layout == 0 {
                p_max_y.max(-p_min_y)
            } else {
                p_max_y - p_min_y
            };
            let s_h = if layout == 1 {
                s_max_x.max(-s_min_x)
            } else {
                s_max_x - s_min_x
            };
            let s_v = if layout == 0 {
                s_max_y.max(-s_min_y)
            } else {
                s_max_y - s_min_y
            };

            let mut prim_scale = (w / p_h).min(h / p_v);
            let mut sec_scale = 1.0f32;
            if p.integer {
                prim_scale = prim_scale.floor();
            }
            if layout == 0 {
                if h - p_v * prim_scale < s_v {
                    prim_scale = (w / p_h).min((h - s_v) / p_v);
                } else {
                    sec_scale = ((h - p_v * prim_scale) / s_v).min(w / s_h);
                }
            } else if w - p_h * prim_scale < s_h {
                prim_scale = ((w - s_h) / p_h).min(h / p_v);
            } else {
                sec_scale = ((w - p_h * prim_scale) / s_h).min(h / s_v);
            }
            // Custom: the smaller screen at its multiplier where it fits,
            // the larger one at its own or what that leaves; when that
            // would make it the smaller, both shrink together (as Even).
            if let Some((t, b)) = custom {
                let (want_prim, want_sec) = if emph_top { (t, b) } else { (b, t) };
                let whole = |v: f32| if p.integer { v.floor() } else { v };
                let sec = whole(want_sec.min((w / s_h).min(h / s_v)));
                let room = if layout == 0 {
                    (w / p_h).min((h - s_v * sec) / p_v)
                } else {
                    ((w - s_h * sec) / p_h).min(h / p_v)
                };
                let prim = whole(want_prim.min(room));
                if prim >= sec {
                    (prim_scale, sec_scale) = (prim, sec);
                } else {
                    let even = if layout == 0 {
                        (h / (p_v + s_v)).min(w / p_h).min(w / s_h)
                    } else {
                        (w / (p_h + s_h)).min(h / p_v).min(h / s_v)
                    };
                    let both = even.min(want_sec);
                    (prim_scale, sec_scale) = (both, both);
                }
            }
            if p.integer {
                prim_scale = prim_scale.floor();
                sec_scale = sec_scale.floor();
            }
            let (prim_m, sec_m) = if emph_top {
                (&mut top, &mut bot)
            } else {
                (&mut bot, &mut top)
            };
            scale(prim_m, prim_scale);
            scale(sec_m, sec_scale);
            for i in prim..prim + 2 {
                refpoints[i][0] *= prim_scale;
                refpoints[i][1] *= prim_scale;
            }
            for i in sec..sec + 2 {
                refpoints[i][0] *= sec_scale;
                refpoints[i][1] *= sec_scale;
            }
            bot_scale = if emph_top { sec_scale } else { prim_scale };
        }
    }

    // position
    {
        let pts = &refpoints[pos_offset..pos_offset + pos_count];
        let (mut min_x, mut max_x) = (pts[0][0], pts[0][0]);
        let (mut min_y, mut max_y) = (pts[0][1], pts[0][1]);
        for r in &pts[1..] {
            min_x = min_x.min(r[0]);
            min_y = min_y.min(r[1]);
            max_x = max_x.max(r[0]);
            max_y = max_y.max(r[1]);
        }
        // melonDS halves the pane in integer arithmetic (`screenWidth/2`).
        let tx = (w as i32 / 2) as f32 - (max_x - min_x) / 2.0 - min_x;
        let ty = (h as i32 / 2) as f32 - (max_y - min_y) / 2.0 - min_y;
        translate(&mut top, tx, ty);
        translate(&mut bot, tx, ty);
        translate(&mut hyb, tx, ty);
        bot_trans[2] += tx;
        bot_trans[3] += ty;
        hyb_trans[0] += tx;
        hyb_trans[1] += ty;
    }

    // the touch screen's way back
    let mut touch = None;
    let mut hybrid_touch = None;
    if bot_enable {
        let mut m = IDENTITY;
        translate(&mut m, -bot_trans[2], -bot_trans[3]);
        scale(&mut m, 1.0 / bot_scale);
        translate(&mut m, -bot_trans[0], -bot_trans[1]);
        let mut rot = IDENTITY;
        rotate_fast(&mut rot, (4 - rotation) & 3);
        m = multiply(&rot, &m);
        scale_xy(&mut m, 1.0 / bot_aspect, 1.0);
        translate(&mut m, 128.0, 96.0);
        touch = Some(m);

        if hyb_enable && hyb_screen == Screen::Bottom {
            let mut hm = IDENTITY;
            translate(&mut hm, -hyb_trans[0], -hyb_trans[1]);
            scale(&mut hm, 1.0 / hyb_scale);
            hybrid_touch = Some(multiply(&rot, &hm));
        }
    }

    let mut screens = Vec::with_capacity(3);
    if top_enable {
        screens.push((Screen::Top, top));
    }
    if bot_enable {
        screens.push((Screen::Bottom, bot));
    }
    if hyb_enable {
        screens.push((hyb_screen, hyb));
    }
    Layout {
        large: hyb_enable.then(|| screens.len() - 1),
        screens,
        touch,
        hybrid_touch,
    }
}

/// melonDS's "Auto" sizing guess from the last three frames' main-engine
/// screen (`POWCNT1` bit 15: the 3D engine draws on the top screen),
/// newest first: flickering between the two means 3D on both, so even.
pub fn auto_sizing(history: [bool; 3]) -> Sizing {
    if history[0] == history[2] && history[0] != history[1] {
        Sizing::Even
    } else if history[0] {
        Sizing::EmphasizeTop
    } else {
        Sizing::EmphasizeBottom
    }
}
