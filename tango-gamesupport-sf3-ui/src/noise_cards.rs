//! The Noise Cards tab: the 5 equipped Noise Cards, laid out like the
//! Folder tab, each as its suit and rank, its name and the effect it
//! gives ("♥ 3 TaursFireN / SprArmr", "★" for the Jokers). The game keeps no other list of
//! them, so the editor is the folder editor's two panes: the slots on
//! the left, all 100 cards on the right. Under the cards, their Noise
//! Hand: the hand they make and what it adds.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use iced::widget::{button, column, container, row, scrollable, stack, text, Space};
use iced::{Alignment, Element, Fill, Length};
use iced::widget::image;
use tango_gamesupport_common_ui::editor::loaded::{self, OpenSave};
use tango_gamesupport_common_ui::editor::view::{
    baseline_row, caption_on_baseline, clear_all_button, drag_handle, drag_scrolling, edit_row_wrap, edit_row_wrap_maybe_danger_text, editor_pane, editor_panes, folder, limit_caption,
    placeholder, remove_button, reorder_list, sorted_library_header, Action, DragEvent, NoiseCardSort, State,
};
use tango_gamesupport_common_ui::style::{self, TEXT_BODY, TEXT_CAPTION};
use tango_gamesupport_common_ui::t;
use tango_gamesupport_common_ui::widgets::{self, muted_text_style};
use tango_gamesupport_sf3_dataview::edit::{with_noise_card, SetNoiseCards};
use tango_gamesupport_sf3_dataview::noise::{self, Hand};
use tango_gamesupport_sf3_dataview::older;
use tango_gamesupport_sf3_dataview::rom;
use tango_gamesupport_sf3_dataview::save::{Save, NUM_NOISE_SLOTS};
use unic_langid::LanguageIdentifier;

use crate::abilities::{cart_of, save_of};
use crate::purpose::washed_out;

/// Rows keep a card row's height, which its 28 px picture sets.
const ROW_HEIGHT: f32 = 28.0;
/// The suit and rank cell: just wider than the widest, "♦ 13", so every
/// row's picture starts at the same place.
const SUIT_RANK_WIDTH: f32 = 30.0;
/// The suit's column in it, as wide as the widest suit.
const SUIT_WIDTH: f32 = 11.0;

const SUITS: [&str; 4] = ["♥", "♦", "♠", "♣"];

/// The suit and rank: "♥ 3"; the Jokers have no rank, only "★".
fn suit_rank(card: &rom::NoiseCard) -> String {
    match SUITS.get(card.suit as usize) {
        Some(suit) => format!("{suit} {}", card.rank),
        None => "★".into(),
    }
}

/// The suit's stripe on the row's left edge, where the folder puts a Mega
/// or Giga card's; the Jokers' is gray.
pub(crate) fn accent(card: &rom::NoiseCard) -> Option<iced::Color> {
    match card.suit {
        0 => Some(iced::Color::from_rgb8(0xdc, 0x69, 0x6e)),
        1 => Some(iced::Color::from_rgb8(0xeb, 0xae, 0x4d)),
        2 => Some(iced::Color::from_rgb8(0x38, 0xaa, 0xc2)),
        3 => Some(iced::Color::from_rgb8(0x7a, 0xba, 0x3c)),
        _ => Some(iced::Color::from_rgb8(0x9e, 0x9e, 0x9e)),
    }
}

/// The effect's name: the ability it gives.
fn effect(cart: &rom::Assets, card: &rom::NoiseCard) -> String {
    cart.ability(card.ability)
        .map(|a| a.name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("{:#06x}", card.ability))
}

fn name(card: &rom::NoiseCard) -> String {
    if card.name.is_empty() {
        format!("{:#04x}", card.number)
    } else {
        card.name.clone()
    }
}

/// The card as one line: "♥ 3 TaursFireN / SprArmr".
fn label(cart: &rom::Assets, card: &rom::NoiseCard) -> String {
    format!("{} {} / {}", suit_rank(card), name(card), effect(cart, card))
}

/// The equipped cards, empty slots dropped.
pub(crate) fn packed(save: &Save, cart: &rom::Assets) -> Vec<u16> {
    save.noise_cards()
        .into_iter()
        .filter(|&n| cart.noise_card(n as usize).is_some())
        .collect()
}

/// A card's suit and rank, then its name and effect, in the cells every
/// list here shares.
/// A card's art sources in [`NOISE_CARD_ART`].
fn arts(card: &rom::NoiseCard) -> &'static [Art] {
    NOISE_CARD_ART.get(card.number as usize).copied().unwrap_or(&[])
}

/// The suit, centred in a column of its own so every rank starts at the
/// same place whatever the suit's width, then the rank (none for a Joker).
fn suit_rank_cell<'a>(card: &rom::NoiseCard) -> Element<'a, Action> {
    let (suit, rank) = match SUITS.get(card.suit as usize) {
        Some(suit) => (*suit, card.rank.to_string()),
        None => ("★", String::new()),
    };
    row![
        container(text(suit).size(TEXT_BODY)).center_x(Length::Fixed(SUIT_WIDTH)),
        text(rank).size(TEXT_BODY),
    ]
    .spacing(4)
    .width(Length::Fixed(SUIT_RANK_WIDTH))
    .into()
}

/// A row's cells: the suit and rank, the art's list icon in the Folder
/// rows' icon cell (bare without art), then the name with the effect
/// just after it in small gray text, like an ability's P value. With
/// `inverted` (the "Invert Noise Card name and effect" tick), the effect
/// comes first and the name is the small gray text.
pub(crate) fn cells<'a>(
    loaded: &OpenSave,
    cart: &rom::Assets,
    card: &rom::NoiseCard,
    inverted: bool,
) -> [Element<'a, Action>; 3] {
    let (first, second) = if inverted {
        (effect(cart, card), name(card))
    } else {
        (name(card), effect(cart, card))
    };
    [
        suit_rank_cell(card),
        folder::icon_cell(loaded, arts(card).iter().find_map(|&art| noise_art_icon(loaded, art))),
        baseline_row([
            text(first).size(TEXT_BODY).into(),
            caption_on_baseline(text(second).size(TEXT_CAPTION).style(muted_text_style).width(Fill)),
        ])
        .width(Fill)
        .into(),
    ]
}

/// The suit and rank only one equipped card may have. The Jokers all
/// share theirs, so only one Joker may be equipped.
fn suit_rank_key(cart: &rom::Assets, number: u16) -> Option<(u8, u8)> {
    cart.noise_card(number as usize).map(|c| (c.suit, c.rank))
}

/// A rule the equipped cards break, which only a save from outside Sango
/// can (the editor never equips a clashing card): it keeps the save from
/// being saved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Clash {
    /// The same card in two slots.
    SameCard,
    /// Two Jokers (they all share one suit and rank).
    Jokers,
    /// Two cards of one suit and rank.
    SuitRank,
}

impl Clash {
    /// "the same card is equipped more than once", lower case, for a list.
    fn text(self, lang: &LanguageIdentifier) -> String {
        match self {
            Clash::SameCard => t!(lang, "noise-card-clash-same-card"),
            Clash::Jokers => t!(lang, "noise-card-clash-jokers"),
            Clash::SuitRank => t!(lang, "noise-card-clash-suit-rank"),
        }
    }
}

/// What the card in `slot` of `equipped` clashes with another slot over,
/// if anything.
fn slot_clash(cart: &rom::Assets, equipped: &[u16], slot: usize) -> Option<Clash> {
    let number = equipped[slot];
    let others = || equipped.iter().enumerate().filter(move |&(i, _)| i != slot).map(|(_, &n)| n);
    if others().any(|n| n == number) {
        return Some(Clash::SameCard);
    }
    let key = suit_rank_key(cart, number)?;
    others().any(|n| suit_rank_key(cart, n) == Some(key)).then(|| {
        if SUITS.get(key.0 as usize).is_none() {
            Clash::Jokers
        } else {
            Clash::SuitRank
        }
    })
}

/// Every rule the equipped cards break, each once, in slot order.
fn clashes(cart: &rom::Assets, equipped: &[u16]) -> Vec<Clash> {
    let mut found = vec![];
    for slot in 0..equipped.len() {
        if let Some(clash) = slot_clash(cart, equipped, slot).filter(|c| !found.contains(c)) {
            found.push(clash);
        }
    }
    found
}

/// `text` with its first letter in upper case.
fn sentence(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// What keeps the save from being saved on this tab: the rules the
/// equipped cards break, one line each.
pub(crate) fn errors(lang: &LanguageIdentifier, loaded: &OpenSave) -> Vec<String> {
    let (Some(save), Some(cart)) = (save_of(loaded), cart_of(loaded)) else {
        return vec![];
    };
    clashes(cart, &packed(save, cart)).into_iter().map(|c| sentence(&c.text(lang))).collect()
}

/// The warning beside the card count when the equipped cards break a
/// rule, as the Brother Folders tab shows a Brother's.
fn clash_warning<'a>(lang: &LanguageIdentifier, cart: &rom::Assets, equipped: &[u16]) -> Option<Element<'a, Action>> {
    let found = clashes(cart, equipped);
    if found.is_empty() {
        return None;
    }
    let words = found.iter().map(|c| c.text(lang)).collect::<Vec<_>>().join(", ");
    let icon = lucide_icons::Icon::TriangleAlert
        .widget()
        .size(TEXT_CAPTION)
        .style(|theme: &iced::Theme| text::Style { color: Some(theme.palette().danger) });
    Some(row![icon, limit_caption(sentence(&words), true)].spacing(4).align_y(Alignment::Center).into())
}

/// Where a Noise Card's art comes from: a Battle Card of this cart, or
/// of Star Force 1 or 2 for a card SF3 doesn't have, read from that
/// game's ROM when the ROM scan found one ([`older`]). The Purposes use
/// it too.
#[derive(Clone, Copy)]
pub(crate) enum Art {
    Sf3(u16),
    Sf1(u16),
    Sf2(u16),
}

use Art::{Sf1, Sf2, Sf3};

/// The Battle Cards whose art stands for each Noise Card (mostly the
/// card the virus it is named after drops), by Noise Card number; the
/// first one there is art for wins. Empty = not matched yet.
const NOISE_CARD_ART: [&[Art]; 100] = [
    &[Sf3(0x184)], // 0x00 LeoKingdmN -> LeoKingdm[GX]
    &[Sf1(0x067), Sf2(0x06d)], // 0x01 MoaianN -> MoaiFall1 (SF1, SF2)
    &[Sf3(0x0ac)], // 0x02 TaursFireN -> TaursFire
    &[Sf3(0x024)], // 0x03 RaidN -> Buki1
    &[Sf1(0x034)], // 0x04 MelamanderN -> TailBurnr1 (SF1)
    &[Sf3(0x036)], // 0x05 KomaN -> MadFire1
    &[Sf3(0x02d)], // 0x06 DoomCountN -> TimeBomb1
    &[Sf3(0x02a)], // 0x07 Ku'iN -> BigDrop1
    &[Sf3(0x01e)], // 0x08 MettennaN -> GrandWave1
    &[Sf3(0x0d6)], // 0x09 BomN -> KiloBomb1
    &[Sf3(0x0a3)], // 0x0a JackCorvsN -> JackCorvs
    &[Sf1(0x02b), Sf2(0x02e)], // 0x0b HotRoaderN -> FireRing1 (SF1, SF2)
    &[Sf2(0x028)], // 0x0c BoodachN -> BooHat1 (SF2)
    &[Sf3(0x033)], // 0x0d ScorcherN -> MechFlame1
    &[Sf3(0x0d3)], // 0x0e BubbaDanceN -> DanceFire1
    &[Sf3(0x0c1)], // 0x0f SiriusN -> Sirius
    &[Sf3(0x030)], // 0x10 BoomN -> HeatUppr1
    &[Sf3(0x159)], // 0x11 LibraSclsN -> LibraScls
    &[Sf3(0x060)], // 0x12 MusashiN -> Bushido1
    &[Sf3(0x00c)], // 0x13 OmegaXCopyN -> BeastSlap1
    &[Sf1(0x031)], // 0x14 RockyGN -> FireBazk1 (SF1)
    &[Sf2(0x0ca)], // 0x15 HarpNoteN -> HarpNote (SF2)
    &[Sf3(0x072)], // 0x16 GrabityN -> BlackHole1
    &[Sf3(0x0be)], // 0x17 ApolloFlmN -> ApolloFlm
    &[Sf2(0x02b)], // 0x18 HareJetN -> JetSki1 (SF2)
    &[Sf3(0x03f)], // 0x19 BlueSharkN -> SharkAtk1
    &[Sf3(0x156)], // 0x1a GenAurigaN -> GenAuriga
    &[Sf3(0x05d)], // 0x1b ChakramN -> BuzzSaw1
    &[Sf3(0x0d9)], // 0x1c SnoRollN -> SnoBall1
    &[Sf3(0x09a)], // 0x1d DiamndIceN -> DiamndIce
    &[Sf3(0x01c)], // 0x1e OctoNinjaN -> BlackInk
    &[Sf3(0x0dc)], // 0x1f PiranN -> PiranKss1
    &[Sf1(0x040), Sf2(0x03d)], // 0x20 GooeyN -> StickyRain1 (SF1, SF2)
    &[Sf1(0x064)], // 0x21 LuPelvisN -> PowerSong (SF1)
    &[Sf3(0x183)], // 0x22 PegasuMgcN -> PegasuMgc[GX]
    &[Sf3(0x039)], // 0x23 WibbledeeN -> WideWave1
    &[Sf3(0x03c)], // 0x24 StreamCancroN -> BubblHook1
    &[Sf3(0x042)], // 0x25 SpinguinN -> IceSpin1
    &[Sf1(0x05e)], // 0x26 Junk-ON -> JunkCube1 (SF1)
    &[Sf1(0x07b)], // 0x27 JammerN -> JamMachGun (SF1)
    &[Sf3(0x144)], // 0x28 YetiBlzrdN -> YetiBlzrd
    &[Sf3(0x063)], // 0x29 BoneArcherN -> SkullArrw1
    &[Sf3(0x06f)], // 0x2a MalWizardN -> MalWizard1
    &[Sf3(0x001)], // 0x2b CannonBaseN -> Cannon
    &[Sf3(0x147)], // 0x2c PlesioSrfN -> PlesioSrf
    &[Sf3(0x0a0)], // 0x2d QueenVrgoN -> QueenVrgo
    &[Sf2(0x067)], // 0x2e AirSquiggleN -> JngleStrm (SF2)
    &[Sf3(0x153)], // 0x2f CancrBublN -> CancrBubl
    &[Sf3(0x04b)], // 0x30 VoltragonN -> ThndrHead1
    &[Sf3(0x0bb)], // 0x31 MoonDstryN -> MoonDstry
    &[Sf1(0x043)], // 0x32 BoomBoltN -> CloudShot1 (SF1)
    &[Sf1(0x049), Sf2(0x046)], // 0x33 EyezN -> VolticEye1 (SF1, SF2)
    &[Sf3(0x0d0)], // 0x34 DarkReaperN -> Scythe1
    &[Sf3(0x0b5)], // 0x35 DrkPhntmN -> DrkPhntm
    &[Sf3(0x048)], // 0x36 ShockMummyN -> MummyHand1
    &[Sf3(0x06c)], // 0x37 NoiseWzrdN -> NoiseWzrd1
    &[Sf3(0x066)], // 0x38 BaseMortarN -> MadVulcn1
    &[Sf3(0x016)], // 0x39 GreatAxN -> GreatAxe
    &[Sf1(0x028)], // 0x3a PeekabooN -> GhostPulse1 (SF1)
    &[Sf3(0x0b8)], // 0x3b RogueN -> Rogue
    &[Sf1(0x073), Sf2(0x073)], // 0x3c McCleaverN -> BsrkSwrd1 (SF1, SF2)
    &[Sf1(0x061)], // 0x3d BellGongN -> SyncHook1 (SF1)
    &[Sf3(0x027)], // 0x3e SmilesN -> SmileCoin1
    &[Sf3(0x04e)], // 0x3f ZapperN -> FlashStrk1
    &[Sf3(0x15c)], // 0x40 CrwnThundrN -> CrwnThndr
    &[Sf2(0x049)], // 0x41 LampisN -> FlckrKck1 (SF2)
    &[Sf1(0x046)], // 0x42 ZapAceN -> ThndrBall1 (SF1)
    &[Sf2(0x0c4)], // 0x43 HollowN -> Hollow (SF2)
    &[Sf3(0x097)], // 0x44 SpadMgnesN -> SpadMgnes
    &[Sf3(0x045)], // 0x45 StealthN -> StlthLzr1
    &[Sf1(0x06d)], // 0x46 MageraN -> MgcCrystl1 (SF1)
    &[Sf3(0x150)], // 0x47 GeminSparkN -> GeminSprk
    &[Sf3(0x069)], // 0x48 MuDefenderN -> MuTech1
    &[Sf1(0x052), Sf2(0x052)], // 0x49 PrivateMopN -> MopLance1 (SF1, SF2)
    &[Sf3(0x0b2)], // 0x4a WolfWoodsN -> WolfWoods
    &[Sf3(0x0ef)], // 0x4b MonoSwordN -> ElecSlash
    &[Sf3(0x0df)], // 0x4c StormN -> Squall1
    &[Sf3(0x057)], // 0x4d GrassPollenN -> PollnShot1
    &[Sf2(0x0d6)], // 0x4e KngFooKidN -> KngFooKid (SF2)
    &[Sf3(0x09d)], // 0x4f ClubStrngN -> ClubStrng
    &[Sf2(0x05e)], // 0x50 MatJinnN -> GrnCarpet (SF2)
    &[Sf3(0x0e2)], // 0x51 PuffN -> PuffBlst1
    &[Sf3(0x051)], // 0x52 ArachnidN -> ArachAtk1
    &[Sf1(0x04f)], // 0x53 RhinoHornN -> JumboHamr1 (SF1)
    &[Sf3(0x14a)], // 0x54 TerraCndrN -> TerraCndr
    &[Sf3(0x021)], // 0x55 CrowcarN -> JetAttack1
    &[Sf2(0x05b)], // 0x56 FlitN -> NeedlAtk1 (SF2)
    &[Sf3(0x185)], // 0x57 DragonSkyN -> DragonSky[GX]
    &[Sf3(0x05a)], // 0x58 NuttyN -> AcornBomb1
    &[Sf1(0x058)], // 0x59 TropiCongaN -> VulcnSeed1 (SF1)
    &[Sf1(0x055), Sf2(0x055)], // 0x5a FokxN -> Fokx-Fu1 (SF1, SF2)
    &[Sf2(0x01d)], // 0x5b MurianN -> Guardian (SF2)
    &[Sf3(0x14d)], // 0x5c QnOphiucaN -> QnOphiuca
    &[Sf3(0x054)], // 0x5d ShuriKenN -> Shuriken1
    &[Sf3(0x0af)], // 0x5e CygnsWingN -> CygnsWing
    &[Sf3(0x0a6)], // 0x5f DreadJokrN -> DreadJokr
    &[Sf1(0x0f7)], // 0x60 AndromedaN -> Andromeda (SF1)
    &[Sf3(0x0a9)], // 0x61 AcidAceN -> AcidAce
    &[Sf2(0x0f7)], // 0x62 Le MuN -> Le Mu (SF2)
    &[Sf3(0x0ce)], // 0x63 CrimsonDragnN -> CrmsnMteor
];

/// An older game's card picture, as the popover and the list draw it.
type OlderArt = Option<((u32, u32, image::Handle), loaded::ArtIcons)>;

/// `art`'s picture from the last ROM scan's carts, made into handles
/// once per scan.
fn older_art(game: older::Game, id: u16) -> OlderArt {
    static HANDLES: LazyLock<Mutex<(u64, HashMap<(older::Game, u16), OlderArt>)>> = LazyLock::new(Default::default);
    let mut handles = HANDLES.lock().unwrap_or_else(|e| e.into_inner());
    let generation = older::generation();
    if handles.0 != generation {
        *handles = (generation, HashMap::new());
    }
    handles
        .1
        .entry((game, id))
        .or_insert_with(|| {
            let picture = older::picture(game, id)?;
            let icons = loaded::art_icons(&picture);
            let (w, h) = picture.dimensions();
            Some(((w, h, image::Handle::from_rgba(w, h, picture.into_raw())), icons))
        })
        .clone()
}

/// An SF3 card's picture from the clean cart the last ROM scan read
/// (`picker_cards`), never a Mod's: the Noise Cards show the game's own
/// art whatever Mod the editor reads. Made into handles once per scan.
fn clean_art(id: u16) -> OlderArt {
    type Kept = (Option<Arc<rom::PickerCards>>, HashMap<u16, OlderArt>);
    static HANDLES: LazyLock<Mutex<Kept>> = LazyLock::new(Default::default);
    let cards = tango_gamesupport_sf3_dataview::picker_cards::cards()?;
    let mut handles = HANDLES.lock().unwrap_or_else(|e| e.into_inner());
    if !handles.0.as_ref().is_some_and(|kept| Arc::ptr_eq(kept, &cards)) {
        *handles = (Some(cards.clone()), HashMap::new());
    }
    handles
        .1
        .entry(id)
        .or_insert_with(|| {
            let picture = cards.cards.get(id as usize)?.as_ref()?.1.clone();
            let icons = loaded::art_icons(&picture);
            let (w, h) = picture.dimensions();
            Some(((w, h, image::Handle::from_rgba(w, h, picture.into_raw())), icons))
        })
        .clone()
}

/// [`art_image`] for a Noise Card: an SF3 card's picture from the clean
/// cart ([`clean_art`]), the loaded save's only when no scan read one.
fn noise_art_image(loaded: &OpenSave, art: Art) -> Option<(u32, u32, image::Handle)> {
    match art {
        Sf3(id) => clean_art(id).map(|(picture, _)| picture).or_else(|| art_image(loaded, art)),
        _ => art_image(loaded, art),
    }
}

/// [`art_icon`] for a Noise Card, from the clean cart as [`noise_art_image`].
fn noise_art_icon(loaded: &OpenSave, art: Art) -> Option<image::Handle> {
    match art {
        Sf3(id) => clean_art(id).map(|(_, icons)| folder::art_icon_handle(&icons)).or_else(|| art_icon(loaded, art)),
        _ => art_icon(loaded, art),
    }
}

/// Art's picture for the popover: this cart's from the loaded save's
/// images, an older game's from [`older_art`].
pub(crate) fn art_image(loaded: &OpenSave, art: Art) -> Option<(u32, u32, image::Handle)> {
    match art {
        Sf3(id) => loaded.chip_images.get(id as usize).cloned().flatten(),
        Sf1(id) => older_art(older::Game::Sf1, id).map(|(picture, _)| picture),
        Sf2(id) => older_art(older::Game::Sf2, id).map(|(picture, _)| picture),
    }
}

/// Art's list icon, at the Folder rows' size for the display scale.
pub(crate) fn art_icon(loaded: &OpenSave, art: Art) -> Option<image::Handle> {
    match art {
        Sf3(id) => folder::chip_icon_handle(loaded, id as usize),
        Sf1(id) => older_art(older::Game::Sf1, id).map(|(_, icons)| folder::art_icon_handle(&icons)),
        Sf2(id) => older_art(older::Game::Sf2, id).map(|(_, icons)| folder::art_icon_handle(&icons)),
    }
}

/// The effect's description on hover, `note` under it, with `issue`
/// beneath, beside the card's art from [`NOISE_CARD_ART`].
pub(crate) fn with_description<'a>(
    loaded: &OpenSave,
    cart: &rom::Assets,
    card: &rom::NoiseCard,
    note: Option<String>,
    issue: Option<String>,
    inner: Element<'a, Action>,
) -> Element<'a, Action> {
    let mut description = cart.ability(card.ability).map(|a| a.description.clone()).unwrap_or_default();
    if let Some(note) = note {
        if !description.is_empty() {
            description.push('\n');
        }
        description.push_str(&note);
    }
    let description = (!description.is_empty()).then_some(description);
    let image = arts(card).iter().find_map(|&art| noise_art_image(loaded, art));
    folder::detail_popover_with_issue(inner, image, description, None, issue)
}

fn count_caption<'a>(lang: &LanguageIdentifier, count: usize) -> Element<'a, Action> {
    limit_caption(
        t!(
            lang,
            "noise-card-edit-count",
            count = count as i64,
            limit = NUM_NOISE_SLOTS as i64
        ),
        false,
    )
    .into()
}

/// A line of a preset dropdown.
#[derive(Clone, PartialEq)]
struct PresetChoice {
    index: usize,
    label: String,
}

impl std::fmt::Display for PresetChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// Where the Flush sits among the preset dropdown's lines: after the
/// first three hands, as the owner listed them.
const FLUSH_LINE: usize = 3;

/// The Presets controls, in the bar above the tabs after the "Turned
/// On" tick while editing, each a part of its own (they wrap one by
/// one): "Presets:" with the dropdown of hands (named as the cart names
/// them, the last the MoveBug set), for the Flush a dropdown of the four
/// suits, then Apply, which equips the picked preset's five cards.
pub(crate) fn presets<'a>(
    lang: &LanguageIdentifier,
    cart: &rom::Assets,
    edit: &tango_gamesupport_common_ui::editor::view::EditState,
) -> Vec<Element<'a, Action>> {
    use sweeten::widget::pick_list;
    let hand_label = |hand: Hand| match hand.game_name(cart.japanese()) {
        Some(name) => name.to_string(),
        None if cart.japanese() => Hand::MOVE_BUG_JP.to_string(),
        None => t!(lang, "noise-card-preset-move-bug"),
    };
    // The dropdown's lines: the presets with the Flush put in at its place.
    let mut lines: Vec<(String, Option<usize>)> =
        noise::PRESETS.iter().enumerate().map(|(i, p)| (hand_label(p.hand), Some(i))).collect();
    lines.insert(FLUSH_LINE, (hand_label(Hand::Flush), None));
    let choices: Vec<PresetChoice> =
        lines.iter().enumerate().map(|(index, (label, _))| PresetChoice { index, label: label.clone() }).collect();
    let picked = edit.noise_card_preset.filter(|&line| line < lines.len());
    let picker = pick_list(choices.clone(), picked.map(|line| choices[line].clone()), |c: PresetChoice| {
        Action::NoiseCardPresetPicked(c.index)
    })
    .placeholder(t!(lang, "noise-card-preset-pick"))
    .padding(style::CONTROL_PADDING)
    .text_size(TEXT_BODY)
    .style(widgets::chunky_pick_list);
    let mut parts: Vec<Element<'a, Action>> = vec![row![
        text(t!(lang, "noise-card-presets")).size(TEXT_CAPTION).style(muted_text_style),
        picker,
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()];
    let is_flush = picked == Some(FLUSH_LINE);
    if is_flush {
        // Hearts, Diamonds, Spades, Clubs, each after its suit's sign.
        let suits: Vec<PresetChoice> = [
            t!(lang, "noise-card-suit-hearts"),
            t!(lang, "noise-card-suit-diamonds"),
            t!(lang, "noise-card-suit-spades"),
            t!(lang, "noise-card-suit-clubs"),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, name)| PresetChoice { index, label: format!("{} {name}", SUITS[index]) })
        .collect();
        let suit = edit.noise_card_preset_suit.min(suits.len() - 1);
        parts.push(
            pick_list(suits.clone(), Some(suits[suit].clone()), |c: PresetChoice| {
                Action::NoiseCardPresetSuitPicked(c.index)
            })
            .padding(style::CONTROL_PADDING)
            .text_size(TEXT_BODY)
            .style(widgets::chunky_pick_list)
            .into(),
        );
    }
    let cards = picked.map(|line| match lines[line].1 {
        Some(preset) => noise::PRESETS[preset].cards.to_vec(),
        None => noise::FLUSH_PRESETS[edit.noise_card_preset_suit.min(noise::FLUSH_PRESETS.len() - 1)].cards.to_vec(),
    });
    // Built as the Edit and Play buttons are (icon, label, the shared
    // padding), so it is exactly as tall; yellow as Play is.
    parts.push(widgets::labeled_icon_button_maybe(
        lucide_icons::Icon::Check,
        t!(lang, "noise-card-preset-apply"),
        cards.map(set),
        style::CONTROL_PADDING,
        widgets::primary_button,
    ));
    parts
}

/// The hand's name in the loaded cart's language (like ability names,
/// English or Japanese); no hand is the UI's "None".
pub(crate) fn hand_name(lang: &LanguageIdentifier, cart: &rom::Assets, hand: &noise::NoiseHand) -> String {
    match hand.hand.game_name(cart.japanese()) {
        Some(name) => name.to_string(),
        None if cart.japanese() => Hand::NO_HAND_JP.to_string(),
        None => t!(lang, "noise-card-hand-nothing"),
    }
}

fn ability_name(cart: &rom::Assets, id: u16) -> String {
    cart.ability(id)
        .map(|a| a.name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("{id:#06x}"))
}

/// The Noise Hand as one line, "Full House: HP+500", with no hand the
/// bugs ("None: HP Bug1, BstrBug1"); `None` without cards.
pub(crate) fn hand_line(lang: &LanguageIdentifier, cart: &rom::Assets, equipped: &[u16]) -> Option<String> {
    let cards: Vec<&rom::NoiseCard> = equipped.iter().filter_map(|&n| cart.noise_card(n as usize)).collect();
    if cards.is_empty() {
        return None;
    }
    let hand = noise::noise_hand(&cards);
    let name = hand_name(lang, cart, &hand);
    Some(if hand.bonus.is_empty() {
        match hand.hand {
            Hand::Nothing => name,
            _ => t!(lang, "noise-card-hand-no-bonus", hand = name),
        }
    } else {
        let bonus: Vec<String> = hand.bonus.iter().map(|&a| ability_name(cart, a)).collect();
        t!(lang, "noise-card-hand-bonus", hand = name, bonus = bonus.join(", "))
    })
}

/// The hand's name as a mark beside the header, drawn like the folder's
/// DEF and TAG marks: orange for the top three, blue for 2 Pair and 3 of a Kind, gray
/// with no hand, green for the rest (the owner's colors).
pub(crate) fn hand_mark<'a>(name: String, hand: Hand) -> Element<'a, Action> {
    let color = match hand {
        Hand::Nothing => iced::Color::from_rgb8(0x9e, 0x9e, 0x9e),
        Hand::StraightFlush | Hand::RoyalStraightFlush | Hand::FiveOfAKind => {
            iced::Color::from_rgb8(0xfb, 0x59, 0x00)
        }
        Hand::TwoPair | Hand::ThreeOfAKind => iced::Color::from_rgb8(0x00, 0x20, 0x92),
        _ => iced::Color::from_rgb8(0x10, 0x9a, 0x49),
    };
    container(text(name).size(10).color(iced::Color::WHITE))
        .padding([1, 4])
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(color)),
            border: iced::Border {
                radius: 3.0.into(),
                ..Default::default()
            },
            ..Default::default()
        })
        .into()
}

/// The Noise Hand, under its own header with the hand's mark: what it
/// adds, an ability a row the way the Abilities tab lists them (with no
/// hand, the bugs). As tall as it needs, or with `fill` the rest of the
/// column's height.
fn hand_pane<'a>(lang: &LanguageIdentifier, cart: &rom::Assets, equipped: &[u16], fill: bool) -> Element<'a, Action> {
    let cards: Vec<&rom::NoiseCard> = equipped.iter().filter_map(|&n| cart.noise_card(n as usize)).collect();
    let hand = (!cards.is_empty()).then(|| noise::noise_hand(&cards));
    let mut title = row![text(t!(lang, "noise-card-hand")).size(TEXT_BODY)]
        .spacing(8)
        .align_y(Alignment::Center);
    if let Some(hand) = &hand {
        title = title.push(hand_mark(hand_name(lang, cart, hand), hand.hand));
    }
    let header = container(title).width(Fill).padding(style::HEADER_PADDING);
    let bonus = hand.map(|h| h.bonus).unwrap_or_default();
    let mut list = column![].spacing(widgets::row_gap());
    for (i, &id) in bonus.iter().enumerate() {
        let inner = row![text(ability_name(cart, id)).size(TEXT_BODY).width(Fill)]
            .height(Length::Fixed(ROW_HEIGHT))
            .align_y(Alignment::Center)
            .padding([3, 12]);
        let row = edit_row_wrap(container(inner).into(), None, i, None);
        let description = cart
            .ability(id)
            .map(|a| a.description.clone())
            .filter(|d| !d.is_empty());
        list = list.push(folder::detail_popover_with_issue(row, None, description, None, None));
    }
    if bonus.is_empty() {
        let line = if cards.is_empty() {
            t!(lang, "noise-card-hand-none")
        } else {
            t!(lang, "noise-card-hand-no-bonus-row")
        };
        let inner = row![text(line).size(TEXT_BODY).style(muted_text_style).width(Fill)]
            .height(Length::Fixed(ROW_HEIGHT))
            .align_y(Alignment::Center)
            .padding([3, 12]);
        list = list.push(edit_row_wrap(container(inner).into(), None, 0, None));
    }
    if fill {
        return editor_pane(header, widgets::hover_gaps(list));
    }
    container(column![header, widgets::hover_gaps(list)])
        .width(Fill)
        .height(Length::Shrink)
        .style(widgets::pane)
        .into()
}

/// The read-only tab: the equipped cards, one row each, the way the
/// folder lists its cards, and the Noise Hand under them.
pub fn render<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, inverted: bool) -> Element<'a, Action> {
    let (Some(save), Some(cart)) = (save_of(loaded), cart_of(loaded)) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let equipped = packed(save, cart);
    let hand = hand_pane(lang, cart, &equipped, false);
    let mut bar = tango_gamesupport_common_ui::editor::view::wrap_bar()
        .push(baseline_row([
            text(t!(lang, "noise-card-edit-cards")).size(TEXT_BODY).into(),
            caption_on_baseline(count_caption(lang, equipped.len())),
        ]))
        .push(invert_tick(lang, inverted));
    if let Some(warning) = clash_warning(lang, cart, &equipped) {
        bar = bar.push(warning);
    }
    let header = container(bar).width(Fill).padding(style::HEADER_PADDING);
    let mut list = column![].spacing(widgets::row_gap());
    for (i, &number) in equipped.iter().enumerate() {
        let Some(card) = cart.noise_card(number as usize) else {
            continue;
        };
        let clash = slot_clash(cart, &equipped, i);
        let [suit, icon, rest] = cells(loaded, cart, card, inverted);
        let inner = row![suit, icon, rest]
            .spacing(8)
            .height(Length::Fixed(ROW_HEIGHT))
            .align_y(Alignment::Center);
        let row = edit_row_wrap_maybe_danger_text(container(inner).padding([3, 12]).into(), accent(card), i, None, clash.is_some());
        let row = if save.noise_cards_on() { row } else { washed_out(row) };
        let issue = clash.map(|c| sentence(&c.text(lang)) + ".");
        list = list.push(with_description(loaded, cart, card, None, issue, row));
    }
    let cards = container(column![header, widgets::hover_gaps(list)])
        .width(Fill)
        .height(Length::Shrink)
        .style(widgets::pane);
    column![cards, hand].spacing(style::PANE_GAP).width(Fill).into()
}

/// An edit that changes nothing: what a drag that didn't end in a drop
/// stages.
#[derive(Debug)]
pub(crate) struct Unchanged;

impl tango_gamesupport_common_ui::dataview::model::edit::GameEdit for Unchanged {
    fn apply(
        &self,
        _model: &mut tango_gamesupport_common_ui::dataview::model::SaveModel,
    ) -> tango_gamesupport_common_ui::dataview::model::edit::Invalidation {
        Default::default()
    }
}

/// The "Invert Noise Card name and effect" tick beside the card count,
/// in view and edit mode alike.
fn invert_tick<'a>(lang: &LanguageIdentifier, on: bool) -> Element<'a, Action> {
    iced::widget::checkbox(on)
        .label(t!(lang, "noise-card-invert"))
        .on_toggle(Action::ToggleNoiseCardInverted)
        .size(TEXT_BODY)
        .text_size(12)
        .style(widgets::chunky_checkbox)
        .into()
}

fn set(cards: Vec<u16>) -> Action {
    Action::Game(Arc::new(SetNoiseCards(cards)))
}

/// The editor: the 5 slots (left) beside all 100 cards (right). A slot's
/// card can be removed or dragged to another place; a library row equips
/// its card the way the game does, taking the place of the equipped one
/// of its suit and rank, else the first empty slot. A row that can't go
/// in (the slots are full, or it is in one already) is grayed out and
/// says why.
pub fn render_edit<'a>(lang: &'a LanguageIdentifier, loaded: &'a OpenSave, state: &'a State) -> Element<'a, Action> {
    let (Some(edit), Some(save), Some(cart)) = (state.editing.as_ref(), save_of(loaded), cart_of(loaded)) else {
        return placeholder(t!(lang, "save-empty"));
    };
    let equipped = packed(save, cart);

    // ----- Left pane: the slots -----
    let mut rows: Vec<Element<'a, Action>> = Vec::with_capacity(NUM_NOISE_SLOTS);
    for slot in 0..NUM_NOISE_SLOTS {
        let card = equipped.get(slot).and_then(|&n| cart.noise_card(n as usize));
        let row = match card {
            Some(card) => {
                let mut rest = equipped.clone();
                rest.remove(slot);
                let clash = slot_clash(cart, &equipped, slot);
                let [suit, icon, label] = cells(loaded, cart, card, state.noise_card_inverted);
                let inner = row![suit, icon, label, remove_button(set(rest))]
                    .spacing(8)
                    .height(Length::Fixed(ROW_HEIGHT))
                    .align_y(Alignment::Center);
                let issue = clash.map(|c| sentence(&c.text(lang)) + ".");
                let inner = with_description(loaded, cart, card, None, issue, container(inner).padding([3, 12]).into());
                let row = edit_row_wrap_maybe_danger_text(inner, accent(card), slot, Some(drag_handle()), clash.is_some());
                if save.noise_cards_on() { row } else { washed_out(row) }
            }
            None => {
                let inner = row![
                    container(text("—").size(TEXT_BODY).style(muted_text_style)).width(Length::Fixed(SUIT_RANK_WIDTH)),
                    folder::icon_cell(loaded, None),
                    Space::new().width(Fill)
                ]
                .spacing(8)
                .height(Length::Fixed(ROW_HEIGHT))
                .align_y(Alignment::Center);
                edit_row_wrap(
                    container(inner).padding([3, 12]).into(),
                    None,
                    slot,
                    Some(Space::new().width(Length::Fixed(16.0)).into()),
                )
            }
        };
        rows.push(row);
    }
    // A drop moves a card; a drop on an empty slot moves it to the end of
    // the packed list, so no gap opens.
    let order = equipped.clone();
    let slots = reorder_list(rows, move |ev| match ev {
        DragEvent::Dropped { index, target_index } if index < order.len() => {
            let to = target_index.min(order.len() - 1);
            let mut moved = order.clone();
            let n = moved.remove(index);
            moved.insert(to, n);
            set(moved)
        }
        _ => Action::Game(Arc::new(Unchanged)),
    });
    let header = tango_gamesupport_common_ui::editor::view::wrap_bar()
        .push(baseline_row([
            text(t!(lang, "noise-card-edit-cards")).size(TEXT_BODY).into(),
            caption_on_baseline(count_caption(lang, equipped.len())),
        ]))
        .push(invert_tick(lang, state.noise_card_inverted));
    let header = match clash_warning(lang, cart, &equipped) {
        Some(warning) => header.push(warning),
        None => header,
    };
    let header = header.push_end(clear_all_button(lang, set(vec![])));
    // Only as tall as the 5 slots; the Noise Hand under them takes the rest.
    let slots_pane = container(column![
        container(header).width(Fill).padding(style::HEADER_PADDING),
        drag_scrolling(scrollable(slots).style(widgets::chunky_scrollable).width(Fill))
    ])
    .width(Fill)
    .height(Length::Shrink)
    .style(widgets::pane);
    let left = column![slots_pane, hand_pane(lang, cart, &equipped, true)]
        .spacing(style::PANE_GAP)
        .width(Fill)
        .height(Fill);

    // ----- Right pane: the library -----
    let filter = edit.noise_card_filter.to_lowercase();
    let mut library = column![].spacing(widgets::row_gap());
    let mut shown = 0usize;
    for card in sorted_library(cart, state.noise_card_sort, state.noise_card_descending) {
        if !filter.is_empty() && !label(cart, card).to_lowercase().contains(filter.as_str()) {
            continue;
        }
        let number = card.number as u16;
        let key = |n| suit_rank_key(cart, n);
        // The Debug tab's Ignore editor limits: any card to the first empty
        // slot, a second Joker, suit and rank or copy too.
        let ignore = widgets::ignore_editor_limits();
        let next = if ignore {
            (equipped.len() < NUM_NOISE_SLOTS).then(|| [equipped.as_slice(), &[number]].concat())
        } else {
            with_noise_card(&equipped, number, key)
        };
        let replaced = key(number)
            .filter(|_| !ignore)
            .and_then(|k| equipped.iter().copied().find(|&e| key(e) == Some(k)));
        let issue = if equipped.contains(&number) && !ignore {
            Some(t!(lang, "noise-card-equipped"))
        } else if next.is_none() {
            Some(t!(lang, "noise-card-cannot-add-full"))
        } else {
            None
        };
        let note = replaced
            .filter(|&r| r != number)
            .and_then(|r| cart.noise_card(r as usize))
            .map(|r| t!(lang, "noise-card-replaces", card = label(cart, r)));
        // All 5 slots taken is a full list: not dimmed.
        let dim = next.is_some() || equipped.contains(&number);
        let on_add = next.filter(|_| issue.is_none()).map(set);
        library = library.push(library_row(
            loaded,
            cart,
            card,
            state.noise_card_inverted,
            shown,
            on_add,
            note,
            issue,
            dim,
        ));
        shown += 1;
    }
    let library_header = sorted_library_header(
        lang,
        t!(lang, "noise-card-edit-search"),
        &edit.noise_card_filter,
        Action::NoiseCardFilterChanged,
        &NoiseCardSort::ALL,
        state.noise_card_sort,
        sort_label,
        Action::NoiseCardSortChanged,
        Some((state.noise_card_descending, Action::NoiseCardDescendingChanged)),
    );
    editor_panes(left.into(), editor_pane(library_header, widgets::hover_gaps(library)))
}

fn sort_label(sort: NoiseCardSort, lang: &LanguageIdentifier) -> String {
    match sort {
        NoiseCardSort::Suit => t!(lang, "noise-card-sort-suit"),
        NoiseCardSort::Number => t!(lang, "noise-card-sort-number"),
        NoiseCardSort::Hex => t!(lang, "noise-card-sort-hex"),
        NoiseCardSort::Name => t!(lang, "noise-card-sort-name"),
        NoiseCardSort::Effect => t!(lang, "noise-card-sort-effect"),
    }
}

/// The card IDs in suit order: the suits in turn (♥ ♦ ♠ ♣), each by
/// rank with the two cards of a rank in a fixed order, then the Jokers.
const NUMBER_ORDER: [u8; 100] = [
    0x00, 0x0C, 0x0D, 0x01, 0x02, 0x0E, 0x03, 0x04, 0x0F, 0x05, 0x06, 0x10, 0x11, 0x07, 0x08, 0x12, 0x13, 0x09, 0x0A,
    0x14, 0x15, 0x0B, 0x16, 0x17, // ♥
    0x18, 0x23, 0x2F, 0x24, 0x19, 0x25, 0x26, 0x1A, 0x1B, 0x27, 0x28, 0x1C, 0x1D, 0x29, 0x2A, 0x1E, 0x1F, 0x2B, 0x2C,
    0x20, 0x21, 0x2D, 0x2E, 0x22, // ♦
    0x47, 0x3C, 0x3D, 0x30, 0x31, 0x3E, 0x3F, 0x32, 0x33, 0x34, 0x40, 0x41, 0x35, 0x36, 0x42, 0x43, 0x37, 0x38, 0x44,
    0x45, 0x39, 0x3A, 0x3B, 0x46, // ♠
    0x48, 0x53, 0x54, 0x49, 0x55, 0x56, 0x4A, 0x4B, 0x57, 0x4C, 0x5E, 0x4D, 0x58, 0x59, 0x4E, 0x4F, 0x5A, 0x5B, 0x50,
    0x51, 0x5C, 0x52, 0x5D, // ♣
    0x5F, 0x60, 0x61, 0x62, 0x63, // ★
];

/// Where card `number` (its ID) sits in [`NUMBER_ORDER`] (suit order); past the end
/// for an ID the table lacks.
fn number_rank(number: u8) -> usize {
    NUMBER_ORDER
        .iter()
        .position(|&n| n == number)
        .unwrap_or(NUMBER_ORDER.len())
}

/// All 100 cards, in `sort` order, back to front when `descending`.
/// Hex is the raw card ID; every other order breaks ties by suit order.
/// Number goes rank by rank, each rank's cards in suit order (♥ ♦ ♠ ♣,
/// so 1 of every suit, then 2, ...), the Jokers last.
fn sorted_library(cart: &rom::Assets, sort: NoiseCardSort, descending: bool) -> Vec<&rom::NoiseCard> {
    let mut list: Vec<&rom::NoiseCard> = cart.noise_cards().iter().collect();
    let number = |c: &rom::NoiseCard| (number_rank(c.number), c.number);
    match sort {
        NoiseCardSort::Suit => list.sort_by_key(|c| number(c)),
        NoiseCardSort::Number => list.sort_by_key(|c| (c.rank == 0, c.rank, number(c))),
        NoiseCardSort::Hex => list.sort_by_key(|c| c.number),
        NoiseCardSort::Name => list.sort_by_cached_key(|c| (name(c).to_lowercase(), number(c))),
        NoiseCardSort::Effect => list.sort_by_cached_key(|c| (effect(cart, c).to_lowercase(), number(c))),
    }
    if descending {
        list.reverse();
    }
    list
}

#[cfg(test)]
mod tests {
    use super::NUMBER_ORDER;

    /// The number order lists each of the 100 card IDs exactly once.
    #[test]
    fn number_order_is_every_id_once() {
        let mut ids = NUMBER_ORDER.to_vec();
        ids.sort();
        assert_eq!(ids, (0..100).collect::<Vec<u8>>());
    }
}

/// One library row: the whole row equips the card. One that can't be
/// equipped has a tooltip saying why, and is washed out like the folder
/// library's when `dim` (not when the slots are just full).
fn library_row<'a>(
    loaded: &OpenSave,
    cart: &rom::Assets,
    card: &rom::NoiseCard,
    inverted: bool,
    row_idx: usize,
    on_add: Option<Action>,
    note: Option<String>,
    issue: Option<String>,
    dim: bool,
) -> Element<'a, Action> {
    let [suit, icon, label] = cells(loaded, cart, card, inverted);
    let inner = row![suit, icon, label]
        .spacing(8)
        .height(Length::Fixed(ROW_HEIGHT))
        .align_y(Alignment::Center);
    let accent = accent(card);
    let stripe: Element<'a, Action> = container(Space::new())
        .width(Length::Fixed(6.0))
        .height(Fill)
        .style(move |_theme: &iced::Theme| container::Style {
            background: accent.map(iced::Background::Color),
            ..Default::default()
        })
        .into();
    let content = row![stripe, container(inner).width(Fill).padding([3, 12])]
    .height(Length::Shrink)
    .align_y(Alignment::Center);
    let addable = on_add.is_some();
    let mut body = button(content)
        .width(Fill)
        .padding(0)
        .style(widgets::list_item(false, row_idx));
    if let Some(action) = on_add {
        body = body.on_press(action);
    }
    let row: Element<'a, Action> = if addable || !dim {
        body.into()
    } else {
        stack![
            body,
            container(Space::new())
                .width(Fill)
                .height(Fill)
                .style(|theme: &iced::Theme| container::Style {
                    background: Some(iced::Background::Color(iced::Color {
                        a: 0.6,
                        ..widgets::plate_color(theme)
                    })),
                    ..Default::default()
                }),
        ]
        .into()
    };
    with_description(loaded, cart, card, note, issue, row)
}

/// The tab as text: a card a line, then the Noise Hand.
pub fn as_text(lang: &LanguageIdentifier, loaded: &OpenSave) -> Option<String> {
    let (save, cart) = (save_of(loaded)?, cart_of(loaded)?);
    let equipped = packed(save, cart);
    let mut out = String::new();
    for &n in &equipped {
        if let Some(card) = cart.noise_card(n as usize) {
            out.push_str(&label(cart, card));
            out.push('\n');
        }
    }
    if let Some(line) = hand_line(lang, cart, &equipped) {
        out.push_str(&format!("\n{}: {line}\n", t!(lang, "noise-card-hand")));
    }
    Some(out)
}
