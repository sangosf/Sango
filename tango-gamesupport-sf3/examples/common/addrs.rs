//! The addresses the headless checks read, per build: RJ US's, ported to
//! the other three like `pvp::priming`'s layouts (each site matched by
//! its surrounding code, each variable by the literal pool word the
//! matched code loads it from, the RE notes' relocs).

#![allow(dead_code)]

use tango_backend_melonds::{Link, Nds};

pub struct Addrs {
    pub name: &'static str,
    pub battle: u32,
    pub players: u32,
    pub scene: u32,
    pub scene_battle: u32,
    /// Wireless aid (host 0).
    pub aid: u32,
    /// The direct feed's staging record (`feed::OWN` is its +0).
    pub own: u32,
    /// Health words: comm/link error flag (bit 0), RNG2, the WH error
    /// and the connected count.
    pub comm_error: u32,
    pub rng2: u32,
    pub wh_error: u32,
    pub connected: u32,
    /// The main frame's entry, the battle step's and the frame pacing's.
    pub main: u32,
    pub step: u32,
    pub pace: u32,
    /// The two battle sides' pad objects.
    pub pads: [u32; 2],
}

#[rustfmt::skip]
pub static ALL: [Addrs; 4] = [
    Addrs { name: "rj us", battle: 0x0218_97ac, players: 0x0219_5ef4, scene: 0x020f_8ca0, scene_battle: 0x0201_4799,
        aid: 0x0210_c62c, own: 0x0210_c6bc, comm_error: 0x0211_2635, rng2: 0x0210_8bd4, wh_error: 0x0210_b100,
        connected: 0x0210_b120, main: 0x0201_3798, step: 0x0212_c8b0, pace: 0x0201_3a48, pads: [0x0218_f09c, 0x0218_f0e6] },
    Addrs { name: "ba us", battle: 0x0218_978c, players: 0x0219_5ed4, scene: 0x020f_8c80, scene_battle: 0x0201_4799,
        aid: 0x0210_c60c, own: 0x0210_c69c, comm_error: 0x0211_2615, rng2: 0x0210_8bb4, wh_error: 0x0210_b0e0,
        connected: 0x0210_b100, main: 0x0201_3798, step: 0x0212_c890, pace: 0x0201_3a48, pads: [0x0218_f07c, 0x0218_f0c6] },
    Addrs { name: "rj jp", battle: 0x0218_32cc, players: 0x0218_f7e4, scene: 0x020f_2c60, scene_battle: 0x0201_47a9,
        aid: 0x0210_65ec, own: 0x0210_667c, comm_error: 0x0210_c5f5, rng2: 0x0210_2b94, wh_error: 0x0210_50c0,
        connected: 0x0210_50e0, main: 0x0201_37a8, step: 0x0212_67b0, pace: 0x0201_3a58, pads: [0x0218_89b4, 0x0218_89fe] },
    Addrs { name: "ba jp", battle: 0x0218_328c, players: 0x0218_f7a4, scene: 0x020f_2c40, scene_battle: 0x0201_47a9,
        aid: 0x0210_65cc, own: 0x0210_665c, comm_error: 0x0210_c5d5, rng2: 0x0210_2b74, wh_error: 0x0210_50a0,
        connected: 0x0210_50c0, main: 0x0201_37a8, step: 0x0212_6790, pace: 0x0201_3a58, pads: [0x0218_8974, 0x0218_89be] },
];

/// The cart's game code, in the header the boot copies to main RAM.
const HEADER_GAME_CODE: u32 = 0x027f_fe0c;

/// The addresses of the cart this console runs.
pub fn of(nds: &mut Nds) -> &'static Addrs {
    match &nds.read32(HEADER_GAME_CODE).to_le_bytes() {
        b"CRRE" => &ALL[0],
        b"CRBE" => &ALL[1],
        b"CRRJ" => &ALL[2],
        b"CRBJ" => &ALL[3],
        code => panic!("not an SF3 cart: {:?}", String::from_utf8_lossy(code)),
    }
}

/// The registration's support for a console's cart.
pub fn pvp(nds: &mut Nds) -> &'static tango_gamesupport_sf3::pvp::Pvp {
    use tango_gamesupport_sf3::pvp;
    match of(nds).name {
        "rj us" => &pvp::US_RJ,
        "ba us" => &pvp::US_BA,
        "rj jp" => &pvp::JP_RJ,
        _ => &pvp::JP_BA,
    }
}

/// `rom.nds` for both consoles, or `rom0.nds+rom1.nds` for one each.
pub fn read_roms(arg: &str) -> [Vec<u8>; 2] {
    let mut it = arg.split('+').map(|p| std::fs::read(p).expect("rom"));
    let r0 = it.next().unwrap();
    let r1 = it.next().unwrap_or_else(|| r0.clone());
    [r0, r1]
}

pub fn boot(roms: &[Vec<u8>; 2], saves: &[Vec<u8>; 2], rtc: std::time::SystemTime) -> Link {
    Link::new_pair([&roms[0], &roms[1]], [Some(&saves[0]), Some(&saves[1])], rtc).expect("boot")
}
