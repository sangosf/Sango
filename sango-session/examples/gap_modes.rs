//! Hear the gap modes side by side: plays a stretch of a Debug sound
//! recording (logs/sound/sound_*.wav and its .csv) with gaps cut into
//! it, through each mode's gap filler, and writes one WAV per mode.
//!
//! gap_modes <recording.wav> <out dir> [seconds]
//!
//! The stretch is the longest one in the recording with no gap or cut
//! of its own. Every two seconds the sound stops for 30, 60, 120, 250
//! then 500 ms (and round again), then goes on from where it stopped,
//! as it does when a PC falls behind.

use std::sync::atomic::Ordering;

use sango_session::audio::edges::{Edges, GapMode, GAP_MODE};

const FILL: usize = 480;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let wav = std::fs::read(&args[1]).expect("read wav");
    let out_dir = std::path::PathBuf::from(&args[2]);
    let secs: f64 = args.get(3).map(|s| s.parse().unwrap()).unwrap_or(14.0);
    let rate = u32::from_le_bytes(wav[24..28].try_into().unwrap());
    let frames: Vec<[i16; 2]> = wav[44..]
        .chunks_exact(4)
        .map(|c| [i16::from_le_bytes([c[0], c[1]]), i16::from_le_bytes([c[2], c[3]])])
        .collect();

    // The longest clean stretch: the recording lists only the fills
    // with a gap or a cut in them.
    let csv = std::fs::read_to_string(std::path::Path::new(&args[1]).with_extension("csv")).expect("read csv");
    let mut marks: Vec<(usize, usize)> = csv
        .lines()
        .skip(1)
        .filter_map(|line| {
            let v: Vec<usize> = line.split(',').take(3).map(|x| x.trim().parse().unwrap_or(0)).collect();
            (v.len() == 3).then(|| (v[0], v[0] + v[2]))
        })
        .collect();
    marks.push((frames.len(), frames.len()));
    let (mut best, mut clean_from) = ((0usize, 0usize), 0usize);
    for (start, end) in marks {
        if start.saturating_sub(clean_from) > best.1 - best.0 {
            best = (clean_from, start);
        }
        clean_from = clean_from.max(end);
    }
    // Skip its first second (the fade in after whatever came before).
    let from = best.0 + rate as usize;
    let len = ((secs * rate as f64) as usize).min(best.1.saturating_sub(from));
    let src = &frames[from..from + len];
    eprintln!("stretch {:.1}s at {:.1}s", len as f64 / rate as f64, from as f64 / rate as f64);

    std::fs::create_dir_all(&out_dir).unwrap();
    write_wav(&out_dir.join("0_original.wav"), rate, src);
    for (mode, name) in [
        (GapMode::Cut, "1_cut"),
        (GapMode::Fade, "2_fade"),
        (GapMode::Hold, "3_loop"),
        (GapMode::Freeze, "4_freeze"),
    ] {
        GAP_MODE.store(mode as u8, Ordering::Relaxed);
        let out = play(src, rate, mode);
        write_wav(&out_dir.join(format!("{name}.wav")), rate, &out);
    }
}

/// Plays `src` in fills, with the gaps cut in.
fn play(src: &[[i16; 2]], rate: u32, mode: GapMode) -> Vec<[i16; 2]> {
    let gaps_ms = [30usize, 60, 120, 250, 500];
    let every = 2 * rate as usize;
    let mut e = Edges::new(rate);
    let mut out = Vec::new();
    let (mut at, mut played, mut gap_left, mut next_gap, mut g) = (0usize, 0usize, 0usize, every, 0usize);
    while at < src.len() {
        let mut buf = vec![[0i16; 2]; FILL];
        let mut delivered = 0;
        for f in buf.iter_mut() {
            if gap_left == 0 && played >= next_gap {
                gap_left = gaps_ms[g % gaps_ms.len()] * rate as usize / 1000;
                g += 1;
                next_gap += every;
            }
            played += 1;
            if gap_left > 0 {
                gap_left -= 1;
                break;
            }
            if at >= src.len() {
                break;
            }
            *f = src[at];
            at += 1;
            delivered += 1;
        }
        // A fill is the sound up to the gap; the gap's own fills are
        // empty.
        if delivered < FILL && gap_left > 0 {
            let missing = FILL - delivered;
            gap_left = gap_left.saturating_sub(missing - 1);
            played += missing - 1;
        }
        let n = e.apply(&mut buf, delivered);
        if mode == GapMode::Cut {
            buf[n..].fill([0, 0]);
        }
        out.extend_from_slice(&buf);
    }
    out
}

fn write_wav(path: &std::path::Path, rate: u32, frames: &[[i16; 2]]) {
    let data = (frames.len() * 4) as u32;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data.to_le_bytes());
    for f in frames {
        b.extend_from_slice(&f[0].to_le_bytes());
        b.extend_from_slice(&f[1].to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}
