//! The screen settings each kind of session keeps ([`DsLayoutKey`]):
//! which one follows which, the Custom layout's places for each, and
//! where [`Config`] stores them.

use super::{Config, DsDisplay};
use crate::platform::video::ds_layout;
use serde::{Deserialize, Serialize};

/// Every configuration's screen settings, by [`DsLayoutKey::index`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DsDisplays(pub [DsDisplay; DS_CONFIGURATIONS]);

/// How many configurations keep their own screen settings
/// ([`DsLayoutKey::ALL`]).
pub const DS_CONFIGURATIONS: usize = 7;

impl DsDisplays {
    pub fn get(&self, key: DsLayoutKey) -> DsDisplay {
        self.0[key.index()]
    }
}

/// Which kind of session a DS pane shows: each has its own Custom
/// layout ([`DsPlacements`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum DsLayoutContext {
    /// A match being played, netplay or alone.
    Matches,
    /// A replay being watched.
    Replays,
    /// A live match being watched.
    Spectating,
}

/// One configuration (and its Custom layout): a kind of session, for
/// replays and live spectating whether both consoles are shown (four
/// screens, laid out over the whole game area) or one, and for live
/// spectating whether both players hide their Custom Screen (the bottom
/// screens black all battle, so only the top screens are drawn).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct DsLayoutKey {
    pub context: DsLayoutContext,
    pub both: bool,
    pub hidden: bool,
}

impl DsLayoutKey {
    /// Every configuration, in the order the settings list them.
    pub const ALL: [Self; DS_CONFIGURATIONS] = [
        Self::one(DsLayoutContext::Matches),
        Self::one(DsLayoutContext::Replays),
        Self::both(DsLayoutContext::Replays),
        Self::one(DsLayoutContext::Spectating),
        Self::one(DsLayoutContext::Spectating).with_hidden(true),
        Self::both(DsLayoutContext::Spectating),
        Self::both(DsLayoutContext::Spectating).with_hidden(true),
    ];

    pub const fn one(context: DsLayoutContext) -> Self {
        Self {
            context,
            both: false,
            hidden: false,
        }
    }

    pub const fn both(context: DsLayoutContext) -> Self {
        Self {
            context,
            both: true,
            hidden: false,
        }
    }

    /// Matches only ever show one console.
    pub fn new(context: DsLayoutContext, both: bool) -> Self {
        Self {
            context,
            both: both && context != DsLayoutContext::Matches,
            hidden: false,
        }
    }

    /// The same, with both bottom screens hidden or not (live spectating
    /// only).
    pub const fn with_hidden(self, hidden: bool) -> Self {
        Self {
            hidden: hidden && matches!(self.context, DsLayoutContext::Spectating),
            ..self
        }
    }

    /// Both consoles' top screens laid out as one console's two (both
    /// bottom screens hidden): console 1's as the top screen, console
    /// 2's as the bottom one.
    pub const fn joint(self) -> bool {
        self.both && self.hidden
    }

    /// The one it follows until it has settings of its own: with the
    /// bottom screens hidden, the same without; every other, Playing's
    /// (both consoles with Emphasize top, see [`Self::following`]).
    pub const fn follows(self) -> Self {
        if self.hidden {
            self.with_hidden(false)
        } else {
            Self::one(DsLayoutContext::Matches)
        }
    }

    /// What it shows while it still follows another: that one's
    /// settings, but both consoles (bottom screens shown) emphasize the
    /// top screen, as sizes picked for one console over the whole pane
    /// don't fit half of it.
    /// Both consoles' top screens as one console (see [`Self::joint`])
    /// start even, following the stacking, unswapped.
    fn following(self, followed: DsDisplay) -> DsDisplay {
        if self.joint() {
            DsDisplay {
                layout: ds_layout::LayoutType::Natural,
                sizing: ds_layout::Sizing::Even,
                swap: false,
                swap_emphasis: false,
                aspect_bottom: followed.aspect_top,
                custom_bottom: followed.custom_top,
                ..followed
            }
        } else if self.both && !self.hidden {
            DsDisplay {
                sizing: ds_layout::Sizing::EmphasizeTop,
                ..followed
            }
        } else {
            followed
        }
    }

    /// Its slot: 0-3 in [`Config::ds_display_for`] (stable: older
    /// configs keep theirs), 4 in [`Config::ds_display_hidden`], 5 in
    /// [`Config::ds_display_joint`]; `None` for Playing's
    /// ([`Config::ds_display`]).
    fn stored(self) -> Option<usize> {
        match (self.context, self.both, self.hidden) {
            (DsLayoutContext::Matches, _, _) => None,
            (DsLayoutContext::Replays, false, _) => Some(0),
            (DsLayoutContext::Replays, true, _) => Some(1),
            (DsLayoutContext::Spectating, false, false) => Some(2),
            (DsLayoutContext::Spectating, true, false) => Some(3),
            (DsLayoutContext::Spectating, false, true) => Some(4),
            (DsLayoutContext::Spectating, true, true) => Some(5),
        }
    }

    /// The number of consoles this layout places.
    pub fn consoles(self) -> usize {
        if self.both {
            2
        } else {
            1
        }
    }

    /// Its place in [`Self::ALL`].
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|k| *k == self).unwrap_or(0)
    }
}

/// The Custom layout's screen places for each [`DsLayoutKey`]: one
/// console's two screens, or both consoles' four (the main console's
/// first), each in the whole game area.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(default)]
pub struct DsPlacements {
    pub matches: Option<ds_layout::Placement>,
    pub replays: Option<ds_layout::Placement>,
    pub spectating: Option<ds_layout::Placement>,
    pub replays_both: Option<[ds_layout::Placement; 2]>,
    pub spectating_both: Option<[ds_layout::Placement; 2]>,
    /// Live spectating with both bottom screens hidden.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spectating_hidden: Option<ds_layout::Placement>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spectating_both_hidden: Option<[ds_layout::Placement; 2]>,
}

impl DsPlacements {
    /// No places kept (what an older config says, too).
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The places of one console (0: the main one) in a layout.
    pub fn get(&self, key: DsLayoutKey, console: usize) -> Option<ds_layout::Placement> {
        match (key.context, key.both, key.hidden) {
            (DsLayoutContext::Replays, true, _) => self.replays_both.map(|p| p[console.min(1)]),
            (DsLayoutContext::Spectating, true, false) => self.spectating_both.map(|p| p[console.min(1)]),
            (DsLayoutContext::Spectating, true, true) => self.spectating_both_hidden.map(|p| p[console.min(1)]),
            _ if console > 0 => None,
            (DsLayoutContext::Matches, _, _) => self.matches,
            (DsLayoutContext::Replays, _, _) => self.replays,
            (DsLayoutContext::Spectating, _, false) => self.spectating,
            (DsLayoutContext::Spectating, _, true) => self.spectating_hidden,
        }
    }

    /// Both consoles' top screens as one console's places (see
    /// [`DsLayoutKey::joint`]): console 1's top place as the top, console
    /// 2's as the bottom.
    pub fn joint(&self) -> Option<ds_layout::Placement> {
        self.spectating_both_hidden.map(|[a, b]| ds_layout::Placement {
            top: a.top,
            bottom: b.top,
            made_in: a.made_in,
            hybrid: None,
        })
    }

    /// Keeps [`Self::joint`]'s places as each console's top screen's, as
    /// older builds read them.
    pub fn set_joint(&mut self, joint: Option<ds_layout::Placement>) {
        let one = |p: ds_layout::ScreenPlace, made_in| ds_layout::Placement {
            made_in,
            ..ds_layout::Placement::new(p, p)
        };
        self.spectating_both_hidden = joint.map(|j| [one(j.top, j.made_in), one(j.bottom, j.made_in)]);
    }

    /// Every console's places in a layout, if it has any.
    pub fn get_all(&self, key: DsLayoutKey) -> Option<Vec<ds_layout::Placement>> {
        (0..key.consoles()).map(|i| self.get(key, i)).collect()
    }

    /// Sets (or with `None` forgets) a layout's places: one per console
    /// it places.
    pub fn set_all(&mut self, key: DsLayoutKey, places: Option<&[ds_layout::Placement]>) {
        let one = places.and_then(|p| p.first().copied());
        let two = places.and_then(|p| (p.len() >= 2).then(|| [p[0], p[1]]));
        match (key.context, key.both, key.hidden) {
            (DsLayoutContext::Replays, true, _) => self.replays_both = two,
            (DsLayoutContext::Spectating, true, false) => self.spectating_both = two,
            (DsLayoutContext::Spectating, true, true) => self.spectating_both_hidden = two,
            (DsLayoutContext::Matches, _, _) => self.matches = one,
            (DsLayoutContext::Replays, _, _) => self.replays = one,
            (DsLayoutContext::Spectating, _, false) => self.spectating = one,
            (DsLayoutContext::Spectating, _, true) => self.spectating_hidden = one,
        }
    }
}

/// Both consoles' top screens as one console's two, from an older
/// build's settings for them: a copy of those with both bottom screens
/// shown, where each console drew its own top screen in its half. What
/// meant nothing there starts as a new one does (Natural, Even,
/// unswapped); the rest, and a Custom layout's places (each console's
/// top screen's, as they are kept now), stay.
pub(super) fn older_joint(older: DsDisplay) -> DsDisplay {
    let joint = DsLayoutKey::both(DsLayoutContext::Spectating).with_hidden(true);
    let new = joint.following(older);
    DsDisplay {
        layout: if older.layout == ds_layout::LayoutType::Custom {
            older.layout
        } else {
            new.layout
        },
        ..new
    }
}

/// A sizing as both consoles' top screens laid out as one console's
/// two take it (see [`DsLayoutKey::joint`]): those that place one
/// screen alone, or guess, are Even's.
pub fn joint_sizing(sizing: ds_layout::Sizing) -> ds_layout::Sizing {
    use ds_layout::Sizing::*;
    match sizing {
        EmphasizeTop | EmphasizeBottom | Custom | Even => sizing,
        Auto | TopOnly | BottomOnly => Even,
    }
}

impl Config {
    /// Every configuration's screen settings.
    pub fn ds_displays(&self) -> DsDisplays {
        // An older build's Hybrid layout reads as Hybrid mode.
        let own = |key: DsLayoutKey| {
            match key.stored() {
                None => Some(self.ds_display),
                Some(i) => self.ds_slot(i),
            }
            .map(DsDisplay::migrated)
        };
        let mut all = [self.ds_display.migrated(); DS_CONFIGURATIONS];
        // Those that follow Playing's first, then those that follow them.
        for hidden in [false, true] {
            for (i, key) in DsLayoutKey::ALL.iter().enumerate() {
                if key.hidden == hidden {
                    all[i] = own(*key).unwrap_or_else(|| key.following(all[key.follows().index()]));
                }
                // Older builds only offered Top only there: the sizings
                // that place one screen (or guess) are Even's.
                if key.joint() {
                    all[i].sizing = joint_sizing(all[i].sizing);
                }
            }
        }
        DsDisplays(all)
    }

    /// One configuration's screen settings.
    pub fn display(&self, key: DsLayoutKey) -> DsDisplay {
        self.ds_displays().get(key)
    }

    /// Bilinear filtering is on in every configuration.
    pub fn filtered_everywhere(&self) -> bool {
        let displays = self.ds_displays();
        DsLayoutKey::ALL.iter().all(|k| displays.get(*k).filter)
    }

    /// Bilinear filtering on or off in every configuration, their other
    /// settings left alone (one following another goes on following it).
    pub fn set_filter_everywhere(&mut self, filter: bool) {
        self.ds_display.filter = filter;
        let own = self.ds_display_for.iter_mut().chain(&mut self.ds_display_hidden).chain([&mut self.ds_display_joint]);
        for display in own.flatten() {
            display.filter = filter;
        }
    }

    /// Sets one configuration's screen settings. The others keep theirs
    /// (one still following Playing's gets a copy first).
    pub fn set_display(&mut self, key: DsLayoutKey, display: DsDisplay) {
        // Those following Playing's keep what they showed (both consoles
        // with Emphasize top); one with the bottom screens hidden goes on
        // following its own (the same settings, the top screens alone)
        // until it is changed itself.
        let before = self.ds_displays();
        for k in DsLayoutKey::ALL {
            if let Some(i) = k.stored().filter(|_| k.follows() == key && !k.hidden) {
                self.ds_slot_mut(i).get_or_insert(before.get(k));
            }
        }
        match key.stored() {
            None => self.ds_display = display,
            Some(i) => *self.ds_slot_mut(i) = Some(display),
        }
    }

    /// A configuration's own settings by [`DsLayoutKey::stored`].
    fn ds_slot(&self, i: usize) -> Option<DsDisplay> {
        match i {
            0..4 => self.ds_display_for[i],
            4 => self.ds_display_hidden[0],
            _ => self.ds_display_joint.or_else(|| self.ds_display_hidden[1].map(older_joint)),
        }
    }

    fn ds_slot_mut(&mut self, i: usize) -> &mut Option<DsDisplay> {
        match i {
            0..4 => &mut self.ds_display_for[i],
            4 => &mut self.ds_display_hidden[0],
            _ => &mut self.ds_display_joint,
        }
    }
}
