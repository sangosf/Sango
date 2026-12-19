//! The scenes the layout tests start from, shared with the editor's.

use crate::config::{DsDisplay, DsLayoutContext, DsLayoutKey, OpponentView};
use crate::platform::video::ds_layout::{LayoutType, Placement};
use crate::platform::video::framebuffer::AreaOf;

use super::{base_params, key_params, split_of, Scene, SceneScreen};

pub(crate) fn scene(layout: LayoutType, area: (f32, f32), key: DsLayoutKey) -> Scene {
    let display = DsDisplay {
        layout,
        ..DsDisplay::default()
    };
    Scene {
        display,
        shown: display,
        key,
        params: base_params(display, false),
        area,
        scale: 1.0,
        split: AreaOf::LeftOfTwo,
        pip: false,
        view: OpponentView::StackHorizontally,
        split_placement: None,
        video: false,
    }
}

pub(crate) const MATCHES: DsLayoutKey = DsLayoutKey::one(DsLayoutContext::Matches);
pub(crate) const REPLAYS_BOTH: DsLayoutKey = DsLayoutKey::both(DsLayoutContext::Replays);

pub(crate) fn custom(places: &[Placement], area: (f32, f32), key: DsLayoutKey) -> Scene {
    let mut s = scene(LayoutType::Custom, area, key);
    s.display.set_placements(key, Some(places));
    s
}

pub(crate) fn near_rects(a: &[SceneScreen], b: &[SceneScreen]) {
    assert_eq!(a.len(), b.len(), "{a:?} vs {b:?}");
    for (a, b) in a.iter().zip(b) {
        assert_eq!((a.console, a.spot, a.screen), (b.console, b.spot, b.screen));
        for (x, y) in [(a.rect.0, b.rect.0), (a.rect.1, b.rect.1), (a.rect.2, b.rect.2), (a.rect.3, b.rect.3)] {
            assert!((x - y).abs() < 0.01, "{a:?} vs {b:?}");
        }
    }
}

pub(crate) fn hybrid_scene(area: (f32, f32), key: DsLayoutKey, swap: bool) -> Scene {
    let mut s = scene(LayoutType::Natural, area, key);
    s.display.hybrid = true;
    s.display.swap = swap;
    s.params = base_params(s.display, false);
    s
}

pub(crate) const JOINT: DsLayoutKey = DsLayoutKey::both(DsLayoutContext::Spectating).with_hidden(true);

pub(crate) fn joint_scene(display: DsDisplay, area: (f32, f32), view: OpponentView) -> Scene {
    Scene {
        display,
        shown: display,
        key: JOINT,
        params: key_params(display, JOINT, view, false),
        area,
        scale: 1.0,
        split: split_of(view),
        pip: false,
        view,
        split_placement: None,
        video: false,
    }
}
