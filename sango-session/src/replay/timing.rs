//! The replay viewer's timing log: one line a second of where playback's
//! time went, written only while the diagnostics logs are on
//! ([`crate::diag::log_dir`]): `SANGO_DIAG_DIR` set, or a `sango-log.on`
//! file beside the executable (then into `logs/` there).
//!
//! Each line, times in milliseconds as average/max over the second:
//! ticks played and the pacing target; on the drive thread, waiting for
//! the pair's lock (a seek holds it), emulating the tick (both
//! consoles), capturing it (both consoles' savestate and pictures, for
//! scrubbing) and publishing the pictures; on the UI thread, reading the
//! frames and preparing the main and opponent pictures on the GPU; then
//! whether the opponent view is on, the display renderer, and how far the
//! background keyframe pass (a second simulation) has got.

use super::*;
use std::io::Write as _;
use std::time::Duration;

pub(crate) struct TimingLog {
    out: std::io::BufWriter<std::fs::File>,
    started: std::time::Instant,
    second: std::time::Instant,
    ticks: u32,
    /// Per drive-thread part: summed and max.
    parts: [(Duration, Duration); 4],
    prefetch: Arc<AtomicU32>,
    total: u32,
}

impl TimingLog {
    pub(crate) fn open(prefetch: Arc<AtomicU32>, total: u32) -> Option<Self> {
        let dir = crate::diag::log_dir()?;
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join(format!("replay_timing_{}.log", std::process::id()));
        let mut out = std::io::BufWriter::new(std::fs::File::create(&path).ok()?);
        log::info!("sango diag: replay timing log {}", path.display());
        let _ = writeln!(
            out,
            "# secs ticks target | lock emulate capture publish (avg/max ms) | ui: read prep_main prep_opp (avg/max ms, count) | opp renderer pitch prefetch"
        );
        let now = std::time::Instant::now();
        Some(Self {
            out,
            started: now,
            second: now,
            ticks: 0,
            parts: Default::default(),
            prefetch,
            total,
        })
    }

    /// One played tick: how long its parts took.
    pub(crate) fn tick(&mut self, parts: [Duration; 4], target: f32, perspective: &Perspective) {
        self.ticks += 1;
        for (acc, d) in self.parts.iter_mut().zip(parts) {
            acc.0 += d;
            acc.1 = acc.1.max(d);
        }
        if self.second.elapsed() < Duration::from_secs(1) {
            return;
        }
        let n = self.ticks.max(1);
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let mut line = format!(
            "{:7.1} {:4} {:5.1} |",
            self.started.elapsed().as_secs_f64(),
            self.ticks,
            target
        );
        for (sum, max) in self.parts {
            line += &format!(" {:6.2}/{:6.2}", ms(sum) / n as f64, ms(max));
        }
        line += " | ui:";
        for w in &crate::diag::HOST_WORK {
            let sum = w[0].swap(0, Ordering::Relaxed);
            let count = w[1].swap(0, Ordering::Relaxed);
            let max = w[2].swap(0, Ordering::Relaxed);
            let avg = if count > 0 { sum as f64 / count as f64 / 1000.0 } else { 0.0 };
            line += &format!(" {avg:6.2}/{:6.2} x{count:<4}", max as f64 / 1000.0);
        }
        let renderer = sango_match::DisplayRenderer::from_bits(perspective.display_renderer.load(Ordering::Relaxed));
        let _ = writeln!(
            self.out,
            "{line} | opp={} {:?}x{} pitch={} prefetch={}/{}",
            perspective.surfaces.pip_visible() as u8,
            renderer.kind,
            renderer.scale,
            crate::audio::KEEP_PITCH.load(Ordering::Relaxed) as u8,
            self.prefetch.load(Ordering::Relaxed),
            self.total
        );
        let _ = self.out.flush();
        self.second = std::time::Instant::now();
        self.ticks = 0;
        self.parts = Default::default();
    }
}
