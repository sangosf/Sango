//! Link Power, as the game computes it: the real Brothers' given Link
//! Power, the team bonus, the NPC Brothers and Brother battles; and who
//! is on Mega Man's team.

use super::*;

/// The Ability Wave's capacity (Link Power): a u16 in Mega Man's own
/// profile, which the game recomputes from the Brothers.
pub(super) const LINK_POWER: usize = PROFILES + ProfileNumber::LinkPowerShown.offset();

/// The game flag (bit 15 of this u16) that turns team bonuses on at all.
pub(super) const TEAM_FLAG: usize = 0x3e5e;

/// Link Power from the Brothers on Mega Man's team, by how many there are
/// (`gTeamLinkPowerBonus`).
const TEAM_LINK_POWER: [u16; 7] = [0, 50, 60, 70, 80, 90, 100];
/// The NPC Brothers the story adds: 15 u32 character IDs, 0 empty.
pub(super) const NPC_BROTHERS: usize = 0x3ab4;
pub const NUM_NPC_BROTHERS: usize = 15;
/// Brother battles' Link Power (a byte, at most 120).
pub(super) const BROTHER_BATTLE_LINK_POWER: usize = 0x3d19;
pub const MAX_BROTHER_BATTLE_LINK_POWER: u16 = 120;
/// The most Link Power the game computes (`LinkPower_Compute`).
pub const MAX_LINK_POWER: u16 = 1900;

/// The NPC Brothers that give Link Power (`subscreen_infotbl.bin` entry
/// 6), by character ID (the game's name table, `mess_static.bin` block 3):
/// the help quest flag that raises it, the Link Power without it and with
/// it. Luna, Bud, Zack and Sonia give 60, or 100 once their help quest's
/// flag is set; A.C. Eos 100; the rest 40. 900 all together.
pub const LINK_POWER_NPC_BROTHERS: [(u32, Option<usize>, u16, u16); 15] = [
    (3, Some(0x1615), 60, 100),
    (4, Some(0x1627), 60, 100),
    (5, Some(0x1617), 60, 100),
    (6, Some(0x1621), 60, 100),
    (13, None, 100, 100),
    (17, None, 40, 40),
    (19, None, 40, 40),
    (23, None, 40, 40),
    (35, None, 40, 40),
    (36, None, 40, 40),
    (57, None, 40, 40),
    (58, None, 40, 40),
    (64, None, 40, 40),
    (100, None, 40, 40),
    (122, None, 40, 40),
];

/// The Link Power an NPC Brother gives ([`LINK_POWER_NPC_BROTHERS`]); any
/// other character gives none.
fn npc_brother_link_power(id: u32, flag: impl Fn(usize) -> bool) -> u16 {
    LINK_POWER_NPC_BROTHERS
        .iter()
        .find(|n| n.0 == id)
        .map_or(0, |&(_, quest, without, with)| if quest.is_some_and(&flag) { with } else { without })
}

/// Where Mega Man's Link Power comes from (`LinkPower_Compute`), each part
/// as the game counts it; [`LinkPowerParts::total`] is what it stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkPowerParts {
    /// The real Brothers' given Link Power, at most 130 each.
    pub brothers: u16,
    /// The team bonus: 0, 50 ... 100 for 0-6 real Brothers on his team.
    pub team: u16,
    /// The NPC Brothers'.
    pub npcs: u16,
    /// Brother battles', at most 120.
    pub battles: u16,
}

impl LinkPowerParts {
    /// All of them, at most 1900.
    pub fn total(&self) -> u16 {
        (self.brothers + self.team + self.npcs + self.battles).min(MAX_LINK_POWER)
    }
}

impl Save {
    /// The Ability Wave's capacity (Link Power).
    pub fn link_power(&self) -> u16 {
        u16_at(&self.data, LINK_POWER)
    }

    /// The Link Power the game computes on opening the Ability Wave
    /// (`LinkPower_Compute`, RJ US `0x0202d568`): the real Brothers' given
    /// Link Power (at most 130 each), the team bonus, the NPC Brothers and
    /// Brother battles, at most 1900.
    pub fn computed_link_power(&self) -> u16 {
        self.link_power_parts().total()
    }

    /// [`Save::computed_link_power`]'s parts.
    pub fn link_power_parts(&self) -> LinkPowerParts {
        let real = self.slots_of_kind(SLOT_REAL_BROTHER);
        let brothers: u16 = real
            .clone()
            .map(|slot| {
                self.profile_number(slot, ProfileNumber::LinkPowerGiven)
                    .min(ProfileNumber::LinkPowerGiven.max())
            })
            .sum();
        let team = TEAM_LINK_POWER[real.filter(|&slot| self.on_players_team(slot)).count()];
        let npcs: u16 = (0..NUM_NPC_BROTHERS)
            .map(|i| npc_brother_link_power(u32_at(&self.data, NPC_BROTHERS + 4 * i), |f| self.flag(f)))
            .sum();
        let battles = (self.data[BROTHER_BATTLE_LINK_POWER] as u16).min(MAX_BROTHER_BATTLE_LINK_POWER);
        LinkPowerParts { brothers, team, npcs, battles }
    }

    /// Write [`Save::computed_link_power`] as Mega Man's stored Link Power
    /// (+0x60), as the game does when the Ability Wave opens.
    pub fn store_computed_link_power(&mut self) {
        let total = self.computed_link_power();
        put_u16(&mut self.data, LINK_POWER, total);
        self.edited = true;
    }

    /// The NPC Brothers list (+0x3ab4): 15 character IDs, 0 empty.
    pub fn npc_brothers(&self) -> [u32; NUM_NPC_BROTHERS] {
        std::array::from_fn(|i| u32_at(&self.data, NPC_BROTHERS + 4 * i))
    }

    /// Whether character `id` is an NPC Brother.
    pub fn has_npc_brother(&self, id: u32) -> bool {
        id != 0 && self.npc_brothers().contains(&id)
    }

    /// Make character `id` an NPC Brother or not, the way the story does
    /// (`NpcBrotherList_Add` / `_Remove`): added to the first empty place
    /// unless already there (nothing when the list is full), removed by
    /// clearing every place that holds it, the others staying put. Then
    /// Mega Man's stored Link Power is brought up to date.
    pub fn set_npc_brother(&mut self, id: u32, on: bool) {
        if id == 0 {
            return;
        }
        let list = self.npc_brothers();
        if on {
            if let Some(i) = (!list.contains(&id)).then(|| list.iter().position(|&n| n == 0)).flatten() {
                put_u32(&mut self.data, NPC_BROTHERS + 4 * i, id);
            }
        } else {
            for (i, _) in list.iter().enumerate().filter(|(_, &n)| n == id) {
                put_u32(&mut self.data, NPC_BROTHERS + 4 * i, 0);
            }
        }
        self.store_computed_link_power();
    }

    /// Whether NPC Brother help quest flag `flag` is set.
    pub fn help_quest_done(&self, flag: usize) -> bool {
        self.flag(flag)
    }

    /// Set or clear an NPC Brother's help quest flag (a story flag; only
    /// the ones in [`LINK_POWER_NPC_BROTHERS`] are taken), then bring Mega
    /// Man's stored Link Power up to date.
    pub fn set_help_quest_done(&mut self, flag: usize, on: bool) {
        if LINK_POWER_NPC_BROTHERS.iter().any(|n| n.1 == Some(flag)) {
            self.set_flag(flag, on);
            self.store_computed_link_power();
        }
    }

    /// The Brother battles byte (+0x3d19) as saved; the game counts at
    /// most [`MAX_BROTHER_BATTLE_LINK_POWER`] of it.
    pub fn brother_battle_link_power(&self) -> u8 {
        self.data[BROTHER_BATTLE_LINK_POWER]
    }

    /// Set the Brother battles byte (at most 120), then bring Mega Man's
    /// stored Link Power up to date.
    pub fn set_brother_battle_link_power(&mut self, value: u8) {
        self.data[BROTHER_BATTLE_LINK_POWER] = value.min(MAX_BROTHER_BATTLE_LINK_POWER as u8);
        self.store_computed_link_power();
    }

    /// The real Brothers (slot kind 2) not on Mega Man's team by their
    /// own marks: the team byte, or a team name other than his.
    pub fn brothers_off_team(&self) -> Vec<usize> {
        let team = self.profile_text(0, ProfileText::Team);
        self.slots_of_kind(SLOT_REAL_BROTHER)
            .filter(|&slot| {
                !self.profile_team_bonus(slot)
                    || self.profile_text(slot, ProfileText::Team) != team
            })
            .collect()
    }

    /// Put every real Brother on Mega Man's team: team byte set, his team
    /// name. Opponent Noise and server slots stay in no team.
    pub fn put_brothers_on_team(&mut self) {
        let team = self.profile_text(0, ProfileText::Team);
        for slot in self.brothers_off_team() {
            self.set_profile_team_bonus(slot, true);
            self.set_profile_text(slot, ProfileText::Team, &team);
        }
    }

    /// Whether a profile's Purpose counts, as the game tests it
    /// (`Profiles_IsActive`, RJ US `0x02029a6c`): Mega Man's always does; a
    /// Brother's when team bonuses are on, its team bonus byte is set, and
    /// its team name is Mega Man's (not empty).
    pub fn on_players_team(&self, profile: usize) -> bool {
        if profile == 0 {
            return true;
        }
        let team = self.profile_text(0, ProfileText::Team);
        u16_at(&self.data, TEAM_FLAG) & 0x8000 != 0
            && self.profile_team_bonus(profile)
            && !team.is_empty()
            && self.profile_text(profile, ProfileText::Team) == team
    }
}
