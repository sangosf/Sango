//! The Noise Hand: the bonus the equipped Noise Cards give on top of
//! their own abilities, for the hand they make rated like poker, Jokers
//! filling gaps. A port of the game's own code (RE notes `src/main/noise_card.cpp`, `NoiseCards_BuildStats`,
//! RJ US `0x020349c4`).

use crate::rom;

const JOKER: u8 = 4;

/// The hand the cards make (`NoiseCards_RateHand`'s kinds 0-10). One
/// pair (kind 1) is no hand: it gets the suit bugs like no pair does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hand {
    Nothing,
    TwoPair,
    ThreeOfAKind,
    FourOfAKind,
    FiveOfAKind,
    Straight,
    Flush,
    FullHouse,
    StraightFlush,
    RoyalStraightFlush,
}

impl Hand {
    fn from_kind(kind: u8) -> Self {
        match kind {
            2 => Self::TwoPair,
            3 => Self::ThreeOfAKind,
            4 => Self::FourOfAKind,
            5 => Self::FiveOfAKind,
            6 => Self::Straight,
            7 => Self::Flush,
            8 => Self::FullHouse,
            9 => Self::StraightFlush,
            10 => Self::RoyalStraightFlush,
            _ => Self::Nothing,
        }
    }

    /// The hand's name as the game writes it, in the US or JP carts'
    /// text; a Flush is named by its suit. From the Noise Card dealer's
    /// lines that name the hand you made (US `mess_sub.bin` block 63, JP
    /// block 66, messages 11-22; same in Red Joker and Black Ace). The US
    /// "Two pair" and "Three of a kind" are capitalised like the other
    /// hands. No hand has no name.
    pub fn game_name(self, suit: Option<u8>, japanese: bool) -> Option<&'static str> {
        const FLUSH_US: [&str; 4] = ["Heart Flush", "Diamond Flush", "Spade Flush", "Club Flush"];
        const FLUSH_JP: [&str; 4] = ["ハートのフラッシュ", "ダイヤのフラッシュ", "スペードのフラッシュ", "クラブのフラッシュ"];
        let (us, jp) = match self {
            Self::Nothing => return None,
            Self::TwoPair => ("Two Pair", "２ペア"),
            Self::ThreeOfAKind => ("Three of a Kind", "３カード"),
            Self::FourOfAKind => ("Four of a Kind", "４カード"),
            Self::FiveOfAKind => ("Five of a Kind", "５カード"),
            Self::Straight => ("Straight", "ストレート"),
            Self::Flush => {
                let s = suit.filter(|&s| s < 4)? as usize;
                (FLUSH_US[s], FLUSH_JP[s])
            }
            Self::FullHouse => ("Full House", "フルハウス"),
            Self::StraightFlush => ("Straight Flush", "ストレートフラッシュ"),
            Self::RoyalStraightFlush => ("Royal Flush", "ロイヤルストレートフラッシュ"),
        };
        Some(if japanese { jp } else { us })
    }
}

/// The hand kind by how many other cards match one: none, a pair, three,
/// four, five of a kind (`data_020dc894`).
const KIND_BY_MATCHES: [u8; 5] = [0, 1, 3, 4, 5];
/// The royal straight's ranks, in the sorted order (`data_020dc89c`).
const ROYAL: [u8; 5] = [1, 10, 11, 12, 13];

/// Rates the cards (suit, rank) like the game does, quirks and all.
fn rate(cards: &[(u8, u8)]) -> u8 {
    let count = cards.len();
    let mut values: Vec<u8> = cards.iter().filter(|c| c.0 != JOKER).map(|c| c.1).collect();
    values.sort_unstable();
    let n_values = values.len();
    values.resize(5, 0);
    let mut jokers = (count - n_values) as i32;
    let mut group = [0u8; 5];
    let mut result = 0u8;

    // Pairs, three/four/five of a kind.
    let mut groups = 0;
    for i in 0..count {
        if group[i] != 0 || cards[i].0 == JOKER {
            continue;
        }
        let mut matches = 0;
        for j in i + 1..count {
            if cards[j].0 != JOKER && cards[i].1 == cards[j].1 {
                group[i] = 1;
                group[j] = 1;
                matches += 1;
            }
        }
        if matches != 0 {
            groups += 1;
            for g in group.iter_mut().take(count) {
                if *g == 1 {
                    *g = KIND_BY_MATCHES[matches];
                    result = result.max(KIND_BY_MATCHES[matches]);
                }
            }
        }
    }

    match groups {
        0 => {
            if jokers as usize == count {
                return 0;
            }
            if jokers != 0 {
                result = KIND_BY_MATCHES[jokers as usize];
            }
        }
        1 => {
            if jokers != 0 {
                let k = KIND_BY_MATCHES.iter().position(|&r| r == result).unwrap_or(5);
                result = KIND_BY_MATCHES[(jokers as usize + k).min(4)];
            }
        }
        _ => {
            result = if (0..count).any(|j| cards[j].0 != JOKER && group[j] == 3) {
                8
            } else {
                2
            };
            if jokers != 0 {
                result = 8;
            }
        }
    }

    if result <= 3 && count >= 5 {
        // Flush: every card not a Joker of one suit.
        let suit = cards.iter().find(|c| c.0 != JOKER).map(|c| c.0);
        if cards.iter().all(|c| c.0 == JOKER || Some(c.0) == suit) {
            result = 7;
        }

        // Straight: the royal one (1, 10-13) first, then any run, the
        // Jokers filling gaps.
        let mut wild = jokers;
        let mut k = 0;
        let mut royal = true;
        for &r in ROYAL.iter() {
            if values[k] != r {
                wild -= 1;
                if wild < 0 {
                    royal = false;
                    break;
                }
            } else {
                k += 1;
            }
        }
        if royal {
            result = if result == 7 { 10 } else { 6 };
        } else {
            let mut straight = true;
            for j in 0..n_values.saturating_sub(1) {
                let (a, b) = (values[j], values[j + 1]);
                let diff = b as i32 - a as i32;
                if diff != 1 {
                    if b != a && jokers != 0 {
                        jokers -= diff - 1;
                        if jokers < 0 {
                            straight = false;
                            break;
                        }
                    } else {
                        straight = false;
                        break;
                    }
                }
            }
            if straight {
                result = if result == 7 { 9 } else { 6 };
            }
        }
    }
    result
}

/// The bugs a hand of kind 0 or 1 gives, unless every card not a Joker
/// shares one suit (`NoiseCards_GetHandSuit`): per suit with n cards,
/// level ceil(n / 2) (`NoiseCards_AddSuitBonus`).
fn suit_bugs(cards: &[(u8, u8)]) -> Vec<u16> {
    let first = cards.iter().find(|c| c.0 != JOKER).map(|c| c.0);
    if cards.iter().all(|c| c.0 == JOKER || Some(c.0) == first) {
        return vec![];
    }
    let mut out = Vec::new();
    for (suit, base) in [0x3856u16, 0x385a, 0x385e, 0x3862].into_iter().enumerate() {
        let n = cards.iter().filter(|c| c.0 == suit as u8).count() as u16;
        if n != 0 {
            out.push(base + n.div_ceil(2));
        }
    }
    out
}

/// The abilities a hand adds (`NoiseCards_GetHandBonus`); a Flush's
/// depend on its suit.
fn hand_bonus(hand: Hand, suit: Option<u8>) -> Vec<u16> {
    match hand {
        Hand::Straight => vec![0x386c],
        Hand::Flush => match suit {
            Some(0) => vec![0x3804],
            Some(1) => vec![0x3801],
            Some(2) => vec![0x3802],
            Some(3) => vec![0x3827, 0x386a],
            _ => vec![],
        },
        Hand::FullHouse => vec![0x386e],
        Hand::FourOfAKind => vec![0x3870],
        Hand::StraightFlush => vec![0x3871, 0x386f],
        Hand::RoyalStraightFlush => vec![0x3825],
        Hand::FiveOfAKind => vec![0x3830],
        _ => vec![],
    }
}

/// What the cards make, and what that adds: the hand's abilities, or
/// with no hand the bugs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoiseHand {
    pub hand: Hand,
    pub bonus: Vec<u16>,
    /// The suit of the first card not a Joker (a Flush's suit).
    pub suit: Option<u8>,
}

impl NoiseHand {
    /// [`Hand::game_name`] with this hand's suit.
    pub fn game_name(&self, japanese: bool) -> Option<&'static str> {
        self.hand.game_name(self.suit, japanese)
    }
}

/// Rates the equipped cards (filled slots, in slot order).
pub fn noise_hand(cards: &[&rom::NoiseCard]) -> NoiseHand {
    let suits_ranks: Vec<(u8, u8)> = cards.iter().take(5).map(|c| (c.suit, c.rank)).collect();
    let hand = Hand::from_kind(rate(&suits_ranks));
    let suit = suits_ranks.iter().find(|c| c.0 != JOKER).map(|c| c.0);
    let bonus = match hand {
        Hand::Nothing => suit_bugs(&suits_ranks),
        _ => hand_bonus(hand, suit),
    };
    NoiseHand { hand, bonus, suit }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: u8 = 0;
    const D: u8 = 1;
    const S: u8 = 2;
    const C: u8 = 3;
    const J: (u8, u8) = (JOKER, 0);

    fn hand(cards: &[(u8, u8)]) -> Hand {
        Hand::from_kind(rate(cards))
    }

    #[test]
    fn hands() {
        assert_eq!(hand(&[]), Hand::Nothing);
        assert_eq!(hand(&[(H, 3)]), Hand::Nothing);
        assert_eq!(hand(&[(H, 3), (S, 3)]), Hand::Nothing);
        assert_eq!(hand(&[(H, 3), (S, 3), (D, 5), (C, 5)]), Hand::TwoPair);
        assert_eq!(hand(&[(H, 3), (S, 3), (D, 3)]), Hand::ThreeOfAKind);
        assert_eq!(hand(&[(H, 3), (S, 3), (D, 3), (C, 3)]), Hand::FourOfAKind);
        assert_eq!(hand(&[(H, 3), (S, 3), (D, 5), (C, 5), (H, 5)]), Hand::FullHouse);
        assert_eq!(hand(&[(H, 5), (S, 5), (D, 5), (C, 3), (H, 3)]), Hand::FullHouse);
        assert_eq!(hand(&[(H, 2), (S, 3), (D, 4), (C, 5), (H, 6)]), Hand::Straight);
        assert_eq!(hand(&[(H, 2), (H, 9), (H, 4), (H, 5), (H, 12)]), Hand::Flush);
        assert_eq!(hand(&[(S, 2), (S, 3), (S, 4), (S, 5), (S, 6)]), Hand::StraightFlush);
        assert_eq!(hand(&[(C, 10), (C, 11), (C, 12), (C, 13), (C, 1)]), Hand::RoyalStraightFlush);
        assert_eq!(hand(&[(D, 10), (C, 11), (C, 12), (C, 13), (C, 1)]), Hand::Straight, "1, 10-13 any suits");
        // Four cards make no straight or flush.
        assert_eq!(hand(&[(H, 2), (H, 3), (H, 4), (H, 5)]), Hand::Nothing);
    }

    #[test]
    fn game_names() {
        assert_eq!(Hand::Nothing.game_name(Some(H), false), None);
        assert_eq!(Hand::Flush.game_name(Some(S), false), Some("Spade Flush"));
        assert_eq!(Hand::Flush.game_name(Some(C), true), Some("クラブのフラッシュ"));
        assert_eq!(Hand::RoyalStraightFlush.game_name(Some(H), false), Some("Royal Flush"));
        assert_eq!(Hand::RoyalStraightFlush.game_name(Some(H), true), Some("ロイヤルストレートフラッシュ"));
        assert_eq!(Hand::TwoPair.game_name(None, true), Some("２ペア"));
    }

    #[test]
    fn jokers_fill_gaps() {
        assert_eq!(hand(&[J]), Hand::Nothing);
        assert_eq!(hand(&[J, J, J, J, J]), Hand::Nothing);
        assert_eq!(hand(&[(H, 3), J]), Hand::Nothing);
        assert_eq!(hand(&[(H, 3), (S, 3), J]), Hand::ThreeOfAKind);
        assert_eq!(hand(&[(H, 3), (S, 3), (D, 3), (C, 3), J]), Hand::FiveOfAKind);
        assert_eq!(hand(&[(H, 3), (S, 3), (D, 5), (C, 5), J]), Hand::FullHouse);
        assert_eq!(hand(&[(H, 2), (S, 3), J, (C, 5), (H, 6)]), Hand::Straight);
        assert_eq!(hand(&[(H, 2), (H, 3), J, J, (H, 6)]), Hand::StraightFlush);
        assert_eq!(hand(&[(C, 10), J, (C, 12), (C, 13), (C, 1)]), Hand::RoyalStraightFlush);
        assert_eq!(hand(&[(H, 2), (H, 9), J, (H, 5), (H, 12)]), Hand::Flush);
    }

    /// The Libra saves' cards (RE notes `docs/save.md`): ♠ 9, ♥ 11,
    /// ♠ 13, ♣ 12 and a Joker, a Straight with the Joker as the 10.
    #[test]
    #[ignore = "needs SF3_ROM"]
    fn libra_save_on_a_real_cart() {
        let cart = rom::Assets::new(&rom::CRRE_00, std::fs::read(std::env::var("SF3_ROM").unwrap()).unwrap());
        let cards: Vec<_> = [0x43, 0x0a, 0x3b, 0x5c, 0x63]
            .into_iter()
            .map(|n| cart.noise_card(n).unwrap())
            .collect();
        let h = noise_hand(&cards);
        assert_eq!(h.hand, Hand::Straight);
        assert_eq!(h.bonus, vec![0x386c]);
        assert_eq!(cart.ability(0x386c).unwrap().name, "HP+300");
    }

    #[test]
    fn bugs_by_suit() {
        // One ♥, two ♠: HP Bug1 and Panel (Move) Bug1.
        assert_eq!(suit_bugs(&[(H, 1), (S, 3), (S, 7)]), vec![0x3857, 0x385f]);
        // Three ♦ and two ♣: level 2 and 1.
        assert_eq!(suit_bugs(&[(D, 1), (D, 3), (D, 7), (C, 9), (C, 11)]), vec![0x385c, 0x3863]);
        // One suit (with a Joker): none.
        assert_eq!(suit_bugs(&[(H, 1), (H, 3), J]), Vec::<u16>::new());
        assert_eq!(suit_bugs(&[(H, 1)]), Vec::<u16>::new());
        // RE notes `docs/noise_hand.md`'s one-pair example: HP Bug2,
        // Status Bug1, Buster Bug1.
        let pair = [(H, 1), (H, 4), (H, 7), (D, 9), (C, 9)];
        assert_eq!(hand(&pair), Hand::Nothing);
        assert_eq!(suit_bugs(&pair), vec![0x3858, 0x385b, 0x3863]);
        assert_eq!(hand(&[(D, 10), (H, 11), (S, 12), (C, 13), J]), Hand::Straight);
    }
}
