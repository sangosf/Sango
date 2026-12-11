//! Debug: record exactly what goes to the speakers, to find where a pop
//! comes from. While on, every fill [`Edges`](super::Edges) hands on is
//! kept, with a line per fill that had anything happen to it (sound
//! missing, a gap, the stream cutting sound out). Turned off, it writes
//! `sound_<time>.wav` and `sound_<time>.csv` beside the match logs
//! (`logs/sound`), as every match's end does while it is on. At most [`MAX_SECS`] are kept.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use super::NUM_CHANNELS;

/// The longest recording kept, in seconds (about 55 MB at 48 kHz).
pub const MAX_SECS: usize = 300;

static ON: AtomicBool = AtomicBool::new(false);

struct Rec {
    rate: u32,
    samples: Vec<i16>,
    /// `frame,delivered,of,gap,splice,mode`
    events: Vec<String>,
}

static REC: Mutex<Option<Rec>> = Mutex::new(None);

pub fn recording() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn start() {
    *REC.lock().unwrap() = Some(Rec {
        rate: 0,
        samples: Vec::new(),
        events: Vec::new(),
    });
    ON.store(true, Ordering::Relaxed);
}

/// Keep one fill (called by [`Edges`](super::Edges) on the audio
/// thread, only while recording).
pub(crate) fn fill(rate: u32, buf: &[[i16; NUM_CHANNELS]], delivered: usize, in_gap: bool, splice: bool, mode: u8) {
    let mut g = REC.lock().unwrap();
    let Some(r) = g.as_mut() else { return };
    r.rate = rate;
    let frame = r.samples.len() / NUM_CHANNELS;
    if frame >= MAX_SECS * rate as usize {
        return;
    }
    if delivered < buf.len() || in_gap || splice {
        r.events
            .push(format!("{frame},{delivered},{},{},{},{mode}", buf.len(), in_gap as u8, splice as u8));
    }
    for f in buf {
        r.samples.extend_from_slice(f);
    }
}

/// At a match's end, while recording: write what was kept so far and go
/// on recording into a new file.
pub fn save_and_go_on() {
    if !recording() {
        return;
    }
    let rec = REC.lock().unwrap().replace(Rec {
        rate: 0,
        samples: Vec::new(),
        events: Vec::new(),
    });
    if let Some(rec) = rec {
        if !rec.samples.is_empty() {
            std::thread::spawn(move || write(rec));
        }
    }
}

/// Stop and write the files; returns the WAV's path.
pub fn stop() -> Option<std::path::PathBuf> {
    ON.store(false, Ordering::Relaxed);
    let rec = REC.lock().unwrap().take()?;
    write(rec)
}

fn write(rec: Rec) -> Option<std::path::PathBuf> {
    let Some((logs, _)) = crate::diag::netplay_log_dir() else {
        log::warn!("sound recording: no logs folder, not written");
        return None;
    };
    let dir = logs.parent().unwrap_or(logs).join("sound");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        log::warn!("sound recording: can't make {}: {e}", dir.display());
        return None;
    }
    let stamp = chrono_stamp();
    let wav = dir.join(format!("sound_{stamp}.wav"));
    let csv = dir.join(format!("sound_{stamp}.csv"));
    let rate = if rec.rate == 0 { 48_000 } else { rec.rate };
    let data_len = (rec.samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(NUM_CHANNELS as u16).to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * NUM_CHANNELS as u32 * 2).to_le_bytes());
    out.extend_from_slice(&((NUM_CHANNELS * 2) as u16).to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for s in &rec.samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    if let Err(e) = std::fs::write(&wav, out) {
        log::warn!("sound recording: can't write {}: {e}", wav.display());
        return None;
    }
    let mut text = String::from("frame,delivered,of,in_gap,splice,mode\n");
    for e in &rec.events {
        text.push_str(e);
        text.push('\n');
    }
    std::fs::write(&csv, text).ok()?;
    log::info!("sound recording written to {}", wav.display());
    Some(wav)
}

/// Milliseconds since the Unix epoch and the process: two Sangos on
/// one PC never share a name.
fn chrono_stamp() -> String {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| format!("{}_{}", d.as_millis(), std::process::id()))
        .unwrap_or_default()
}
