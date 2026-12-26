//! Images a window's graphics API made and exported, for a console's
//! display renderer to draw its frames into on the GPU.
//!
//! With an OpenGL display renderer and a window drawn by another API, a
//! frame used to be read back to the CPU and uploaded again. Shared
//! images skip both: the window allocates a few images whose memory it
//! can export, the console's OpenGL context imports that memory, draws
//! each finished frame into one of them and waits for it, and the window
//! samples the newest. Every frame reaches the window once and in order.
//!
//! The images take turns: a frame goes into one that is neither the
//! newest nor one of the last [`HELD`](DisplayShare::HELD) the window
//! showed, which it may still be drawing with.

use std::collections::VecDeque;
use std::sync::Mutex;

/// See the [module](self).
pub struct DisplayShare {
    /// Win32 handles of the images' memory: one dedicated allocation per
    /// image, each an optimal-tiling RGBA8 image (sRGB when `srgb`).
    pub handles: Vec<u64>,
    /// Bytes each allocation takes.
    pub mem_size: u64,
    /// The frame's size: both screens side by side.
    pub width: u32,
    pub height: u32,
    pub srgb: bool,
    slots: Mutex<Slots>,
    /// What keeps `handles` open (see [`new`](Self::new)).
    _open: Box<dyn std::any::Any + Send + Sync>,
}

#[derive(Default)]
struct Slots {
    /// The newest frame's image and its number.
    latest: Option<(usize, u64)>,
    count: u64,
    /// The images the window showed last, newest last.
    held: VecDeque<usize>,
    /// The console could not use the images.
    failed: bool,
}

impl DisplayShare {
    /// Images the window showed that stay untouched: frames it submitted
    /// may still be drawing with them.
    pub const HELD: usize = 3;
    /// Enough images that one is always free: the newest, the held ones,
    /// and one to draw into.
    pub const IMAGES: usize = Self::HELD + 2;

    /// `open` closes the handles when it is dropped, with the share: the
    /// console imports them a frame after it is given them, and by then
    /// the window may have moved on to images of another size. Importing
    /// a closed handle crashes AMD's driver, with no OpenGL error first.
    pub fn new(
        handles: Vec<u64>,
        mem_size: u64,
        width: u32,
        height: u32,
        srgb: bool,
        open: Box<dyn std::any::Any + Send + Sync>,
    ) -> Self {
        Self {
            handles,
            mem_size,
            width,
            height,
            srgb,
            slots: Mutex::new(Slots::default()),
            _open: open,
        }
    }

    /// Window side: the image with the newest frame, and the frame's
    /// number, to show now. It stays untouched until `HELD` other images
    /// have been shown.
    pub fn show(&self) -> Option<(usize, u64)> {
        let mut s = self.slots.lock().unwrap();
        let latest = s.latest?;
        if s.held.back() != Some(&latest.0) {
            s.held.retain(|&i| i != latest.0);
            s.held.push_back(latest.0);
            while s.held.len() > Self::HELD {
                s.held.pop_front();
            }
        }
        Some(latest)
    }

    /// The newest frame's number, without showing it.
    pub fn peek(&self) -> Option<u64> {
        self.slots.lock().unwrap().latest.map(|l| l.1)
    }

    /// Whether the console gave up on the images (frames are read back
    /// as before).
    pub fn failed(&self) -> bool {
        self.slots.lock().unwrap().failed
    }

    /// Console side: an image free to draw the next frame into.
    pub fn pick(&self) -> Option<usize> {
        let s = self.slots.lock().unwrap();
        (0..self.handles.len()).find(|i| s.latest.map(|l| l.0) != Some(*i) && !s.held.contains(i))
    }

    /// Console side: `image` holds a whole new frame.
    pub fn publish(&self, image: usize) {
        let mut s = self.slots.lock().unwrap();
        s.count += 1;
        s.latest = Some((image, s.count));
    }

    /// Console side: a frame was read back instead (it doesn't fit the
    /// images): the window shows that one, not an older image.
    pub fn clear_latest(&self) {
        self.slots.lock().unwrap().latest = None;
    }

    /// Console side: the images can't be used here.
    pub fn fail(&self) {
        let mut s = self.slots.lock().unwrap();
        s.failed = true;
        s.latest = None;
    }
}

impl std::fmt::Debug for DisplayShare {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DisplayShare")
            .field("images", &self.handles.len())
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_draws_over_newest_or_held() {
        let s = DisplayShare::new(vec![0; DisplayShare::IMAGES], 0, 1, 1, false, Box::new(()));
        for _ in 0..50 {
            let img = s.pick().expect("one is always free");
            let held: Vec<usize> = s.slots.lock().unwrap().held.iter().copied().collect();
            assert!(!held.contains(&img));
            assert_ne!(s.slots.lock().unwrap().latest.map(|l| l.0), Some(img));
            s.publish(img);
            s.show();
        }
    }
}
