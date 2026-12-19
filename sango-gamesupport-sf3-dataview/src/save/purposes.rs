//! The Purpose Card: each profile's Purpose, the card's order, the
//! bonuses the counting Purposes add (the game's limits or a cart's), and
//! the Purpose switch.

use super::*;

/// A profile's Purpose Card effect (+0x66): 0 Ultimate Battle Master ...
/// 9 Ultimate Finalize, 10 none ("Remove").
pub(super) const PROFILE_PURPOSE: usize = 0x66;
pub const NUM_PURPOSES: u8 = 10;
pub const NO_PURPOSE: u8 = NUM_PURPOSES;
/// The Purpose Card's order: the profiles (0 Mega Man, 1-6 the Brother
/// slots) in the order their Purposes were set, 0xff ending the list.
/// A new Band, or Mega Man setting his own Purpose, moves that profile
/// to the end; a broken Band keeps its place (RJ US `0x02029b94`).
pub(super) const PURPOSE_ORDER: usize = 0x721f;
pub const NUM_PROFILES: usize = 7;
const PURPOSE_ORDER_END: u8 = 0xff;
/// The abilities each Purpose adds (`gPurposeTable`, RJ US `0x020e4344`).
const PURPOSE_ABILITIES: [&[u16]; NUM_PURPOSES as usize] = [
    &[0x3887, 0x3848],
    &[0x3888, 0x3849],
    &[0x3889, 0x384f],
    &[0x388a, 0x3850],
    &[0x388b, 0x384e],
    &[0x388c, 0x384c],
    &[0x388d, 0x384a],
    &[0x3884, 0x3851, 0x384d],
    &[0x384b, 0x3852],
    &[0x3885, 0x3886, 0x3847],
];
/// The Purpose abilities that share a group: a later one replaces an
/// earlier one of its group (`PlayerStats_ApplyAbility`).
const PURPOSE_CHARGE_SHOTS: std::ops::RangeInclusive<u16> = 0x3847..=0x384b;
const PURPOSE_BARRIERS: std::ops::RangeInclusive<u16> = 0x384c..=0x384d;
const PURPOSE_PANELS: std::ops::RangeInclusive<u16> = 0x384e..=0x3852;
/// The first "cards 3+ Attack Stars" ability: Normal, then Fire, Aqua,
/// Elec, Wood, Sword and Break.
const PURPOSE_STARS: u16 = 0x3887;
pub const NUM_STAR_KINDS: usize = 7;

/// How much each Purpose bonus adds and where it stops: the game's own
/// numbers by default, or those a cart's code holds
/// ([`crate::rom::Assets::purpose_limits`]), which a Mod may have changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PurposeLimits {
    /// Finalize Turns added by 0x3884 and 0x3885.
    pub turn_steps: [u8; 2],
    pub turn_cap: u8,
    /// Access Lv added by 0x3886.
    pub access_step: u8,
    pub access_cap: u8,
    /// Attack Stars added and their cap, by kind (Normal, Fire, Aqua,
    /// Elec, Wood, Sword, Break).
    pub star_steps: [u8; NUM_STAR_KINDS],
    pub star_caps: [u8; NUM_STAR_KINDS],
}

impl Default for PurposeLimits {
    fn default() -> Self {
        PurposeLimits {
            turn_steps: [1, 2],
            turn_cap: 9,
            access_step: 1,
            access_cap: 7,
            star_steps: [3; NUM_STAR_KINDS],
            star_caps: [6; NUM_STAR_KINDS],
        }
    }
}

/// What the Purpose Card adds when Finalizing, all counting Purposes put
/// together in the card's order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PurposeBonuses {
    /// Finalize Turns added, at most 9 (in the game as sold).
    pub finalize_turns: u8,
    /// Access Lv added, at most 7.
    pub access_lv: u8,
    /// The least Attack Stars by kind (Normal, Fire, Aqua, Elec, Wood,
    /// Sword, Break), 3 a Purpose, at most 6. [`PurposeLimits`] has a
    /// cart's own numbers.
    pub attack_stars: [u8; NUM_STAR_KINDS],
    /// The one ability of each group left: the last Purpose's.
    pub charge_shot: Option<u16>,
    pub barrier: Option<u16>,
    pub panel: Option<u16>,
}

impl Save {
    /// A profile's Purpose (0-9, [`NO_PURPOSE`] none).
    pub fn profile_purpose(&self, profile: usize) -> u8 {
        self.data[Self::profile(profile) + PROFILE_PURPOSE]
    }

    /// Set a profile's Purpose; numbers past [`NO_PURPOSE`] are dropped.
    pub fn set_profile_purpose(&mut self, profile: usize, purpose: u8) {
        if purpose <= NO_PURPOSE {
            self.data[Self::profile(profile) + PROFILE_PURPOSE] = purpose;
            self.edited = true;
        }
    }

    /// The Purpose Card's profiles, in order (up to the end mark).
    pub fn purpose_order(&self) -> Vec<usize> {
        self.data[PURPOSE_ORDER..PURPOSE_ORDER + NUM_PROFILES]
            .iter()
            .take_while(|&&p| p != PURPOSE_ORDER_END)
            .map(|&p| p as usize)
            .collect()
    }

    /// Write the Purpose Card's order: `order`'s profiles, each once, then
    /// the end mark.
    pub fn set_purpose_order(&mut self, order: &[usize]) {
        let mut seen = [false; NUM_PROFILES];
        let mut bytes = [PURPOSE_ORDER_END; NUM_PROFILES];
        let mut n = 0;
        for &p in order {
            if p < NUM_PROFILES && !std::mem::replace(&mut seen[p], true) {
                bytes[n] = p as u8;
                n += 1;
            }
        }
        self.data[PURPOSE_ORDER..PURPOSE_ORDER + NUM_PROFILES].copy_from_slice(&bytes);
        self.edited = true;
    }

    /// The Purpose Card's bonuses the way the game builds them
    /// (`Purposes_BuildStats`, RJ US `0x02034dfc`): the counting profiles'
    /// Purposes in the card's order, so of the abilities that share a group
    /// (Charge Shot, barrier, panel) the last one stays.
    pub fn purpose_bonuses(&self) -> PurposeBonuses {
        self.purpose_bonuses_with(
            |purpose| PURPOSE_ABILITIES.get(purpose as usize).map(|a| a.to_vec()),
            &PurposeLimits::default(),
        )
    }

    /// [`Save::purpose_bonuses`] with each Purpose's abilities taken from
    /// `abilities_of` (the cart's `gPurposeTable`), adding up and
    /// stopping as `limits` says (the cart's code).
    pub fn purpose_bonuses_with(
        &self,
        abilities_of: impl Fn(u8) -> Option<Vec<u16>>,
        limits: &PurposeLimits,
    ) -> PurposeBonuses {
        let mut out = PurposeBonuses::default();
        for profile in self.purpose_order() {
            let Some(abilities) = abilities_of(self.profile_purpose(profile)) else {
                continue;
            };
            if !self.on_players_team(profile) {
                continue;
            }
            for &a in abilities.iter() {
                match a {
                    // As the game: the byte goes up, then is cut to the cap.
                    0x3884 | 0x3885 => {
                        let step = limits.turn_steps[(a - 0x3884) as usize];
                        out.finalize_turns = out.finalize_turns.wrapping_add(step).min(limits.turn_cap);
                    }
                    0x3886 => out.access_lv = out.access_lv.wrapping_add(limits.access_step).min(limits.access_cap),
                    _ if PURPOSE_CHARGE_SHOTS.contains(&a) => out.charge_shot = Some(a),
                    _ if PURPOSE_BARRIERS.contains(&a) => out.barrier = Some(a),
                    _ if PURPOSE_PANELS.contains(&a) => out.panel = Some(a),
                    _ => {
                        let kind = a.wrapping_sub(PURPOSE_STARS) as usize;
                        if let Some(stars) = out.attack_stars.get_mut(kind) {
                            *stars = stars.wrapping_add(limits.star_steps[kind]).min(limits.star_caps[kind]);
                        }
                    }
                }
            }
        }
        out
    }

    /// The Purpose Card switch ([`NOISE_ENABLED`] bit 1).
    pub fn purposes_on(&self) -> bool {
        self.data[NOISE_ENABLED] & PURPOSES_ENABLED_BIT != 0
    }

    pub fn set_purposes_on(&mut self, on: bool) {
        let bit = if on { PURPOSES_ENABLED_BIT } else { 0 };
        self.data[NOISE_ENABLED] = self.data[NOISE_ENABLED] & !PURPOSES_ENABLED_BIT | bit;
        self.edited = true;
    }
}
