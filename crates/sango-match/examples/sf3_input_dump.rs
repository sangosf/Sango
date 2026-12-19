//! Scratch (untracked): dump the per-tick inputs of both players from SF3
//! recordings into one compact file for the prediction study.
//!
//! Usage: sf3_input_dump <out.bin> <replay>...
//!
//! Output (little endian):
//!   b"SF3I" u32 n_matches
//!   per match: u16 name_len, name bytes (file name), u8 owner_index
//!     (player slot whose nickname is "F-00", 255 if none), u8 local_player_index,
//!     u32 sim_version_p1, u32 sim_version_p2, u8 is_complete, u32 n_ticks,
//!     then n_ticks rows of 2 players x (u16 keys, u8 touch_flag, u8 x, u8 y).
//! keys bits (sango_match::keys): 0 A, 1 B, 2 Select, 3 Start, 4 Right, 5 Left,
//!   6 Up, 7 Down, 8 R, 9 L, 10 X, 11 Y, 12 Mic.
//! Recordings of the same match (same RNG seed) are kept once.

use std::io::Write as _;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out_path = &args[0];
    let mut files: Vec<String> = args[1..].to_vec();
    files.sort();
    let mut seen = std::collections::HashSet::<[u8; 16]>::new();
    let mut matches = Vec::new();
    for path in &files {
        let f = match std::fs::File::open(path) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("skip {path}: {e}");
                continue;
            }
        };
        let replay = match sango_replay::Replay::decode(std::io::BufReader::new(f)) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("undecodable {path}: {e}");
                continue;
            }
        };
        let name = std::path::Path::new(path)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();
        if !seen.insert(replay.rng_seed) {
            eprintln!("duplicate match (same seed): {name}");
            continue;
        }
        let nick = |p: u8| replay.metadata.side(p).map(|s| s.nickname.clone()).unwrap_or_default();
        let simv = |p: u8| {
            replay
                .metadata
                .side(p)
                .and_then(|s| s.game_info.as_ref())
                .map(|g| g.sim_version)
                .unwrap_or(0)
        };
        let fam = |p: u8| {
            replay
                .metadata
                .side(p)
                .and_then(|s| s.game_info.as_ref())
                .map(|g| format!("{}/{}", g.rom_family, g.rom_variant))
                .unwrap_or_default()
        };
        let owner = if nick(0) == "F-00" {
            0u8
        } else if nick(1) == "F-00" {
            1
        } else {
            255
        };
        println!(
            "{name}\tp1={} ({}, sim {})\tp2={} ({}, sim {})\tlocal={}\tcomplete={}\tticks={}",
            nick(0),
            fam(0),
            simv(0),
            nick(1),
            fam(1),
            simv(1),
            replay.local_player_index,
            replay.is_complete,
            replay.inputs.len()
        );
        matches.push((name, owner, replay.local_player_index, simv(0), simv(1), replay.is_complete, replay.inputs));
    }
    let mut out = std::io::BufWriter::new(std::fs::File::create(out_path).unwrap());
    out.write_all(b"SF3I").unwrap();
    out.write_all(&(matches.len() as u32).to_le_bytes()).unwrap();
    for (name, owner, local, s1, s2, complete, inputs) in &matches {
        out.write_all(&(name.len() as u16).to_le_bytes()).unwrap();
        out.write_all(name.as_bytes()).unwrap();
        out.write_all(&[*owner, *local]).unwrap();
        out.write_all(&s1.to_le_bytes()).unwrap();
        out.write_all(&s2.to_le_bytes()).unwrap();
        out.write_all(&[*complete as u8]).unwrap();
        out.write_all(&(inputs.len() as u32).to_le_bytes()).unwrap();
        for row in inputs {
            for p in row {
                out.write_all(&p.keys.to_le_bytes()).unwrap();
                match p.touch {
                    Some((x, y)) => out.write_all(&[1, x, y]).unwrap(),
                    None => out.write_all(&[0, 0, 0]).unwrap(),
                }
            }
        }
    }
    println!("wrote {} matches to {out_path}", matches.len());
}
