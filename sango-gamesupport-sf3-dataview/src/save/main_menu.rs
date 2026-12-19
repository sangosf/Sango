//! The main menu's stars: which flags light each one.

use super::*;

/// The title screen's 8 marks, each lit by its game flags: all of them
/// when there are several, the version's own for the one the versions
/// split (Black Ace 0x18c5, Red Joker 0x18c6, checked on the 12 dumps).
/// The title screen (ov012, RJ US `0x0212e3e0` on) draws them, and
/// `func_02009574` counts them the same way. Which mark is which: the
/// sprite each one shows (`title_local.bin` entry 3, animations 0-5 and
/// 7: S, M, G, SS, AJ, Σ, Rogue; the version emblem is `title.bin` entry
/// 17), and The Rockman EXE Zone's list.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MainMenuStar {
    /// The Black Ace / Red Joker emblem: the story's final boss beaten.
    Emblem,
    /// S COMP: Standard Class cards complete in the Library.
    StandardComplete,
    /// M COMP: Mega Class cards complete in the Library.
    MegaComplete,
    /// G COMP: Giga Class cards complete in the Library.
    GigaComplete,
    /// SS: Sirius beaten in the Black Hole Server.
    Sirius,
    /// AJ: AcidAceBB (Black Ace) or DreadJokerRR (Red Joker) beaten.
    AceJoker,
    /// Σ: MoonDestroyerΣ, ApolloFlameΣ and SiriusΣ beaten.
    Sigma,
    /// Rogue: RogueZZ beaten.
    Rogue,
}

/// The marks as the title screen places them, left to right: the top
/// row (gold) M, S, the emblem, G, SS; the bottom row (silver) AJ, Σ,
/// Rogue.
pub const MAIN_MENU_STARS: [MainMenuStar; 8] = [
    MainMenuStar::MegaComplete,
    MainMenuStar::StandardComplete,
    MainMenuStar::Emblem,
    MainMenuStar::GigaComplete,
    MainMenuStar::Sirius,
    MainMenuStar::AceJoker,
    MainMenuStar::Sigma,
    MainMenuStar::Rogue,
];

impl MainMenuStar {
    /// The flags that light it, for `version`.
    pub fn flags(self, version: Version) -> &'static [usize] {
        match self {
            MainMenuStar::Emblem => &[0x89f],
            MainMenuStar::StandardComplete => &[0x15c0],
            MainMenuStar::MegaComplete => &[0x15c1],
            MainMenuStar::GigaComplete => &[0x15c2],
            MainMenuStar::Sirius => &[0x1888],
            MainMenuStar::AceJoker => match version {
                Version::BlackAce => &[0x18c5],
                Version::RedJoker => &[0x18c6],
            },
            MainMenuStar::Sigma => &[0x18cb, 0x18cf, 0x18c8],
            MainMenuStar::Rogue => &[0x18ca],
        }
    }

    /// On the bottom row (silver)?
    pub fn bottom_row(self) -> bool {
        matches!(self, MainMenuStar::AceJoker | MainMenuStar::Sigma | MainMenuStar::Rogue)
    }
}
