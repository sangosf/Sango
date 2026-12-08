//! One DS booted alone, as the seam's [`Console`](tango_match::Console).

use crate::link::{input_of, rtc_parts, DsSide, Screens};

/// One DS booted alone, as the seam's [`Console`](tango_match::Console):
/// a single core, not a pair with an idle seat.
pub struct SoloConsole {
    inner: melonds_rollback::Solo,
    /// The screens this ride's frames carry — the whole console, since
    /// a cart played alone is played the way it shipped. Held rather
    /// than assumed so the composition reads off the same selection a
    /// linked pair's does.
    screens: Screens,
    /// The console's shared display images, while the host gives some.
    share: Option<std::sync::Arc<tango_match::DisplayShare>>,
}

impl SoloConsole {
    /// Boot one console. `rtc` pins the cart clock, exactly as a
    /// match's negotiated clock does.
    pub fn new(
        rom: &[u8],
        save: Option<&[u8]>,
        rtc: std::time::SystemTime,
        firmware_color: Option<u8>,
    ) -> Result<Self, melonds::Error> {
        Ok(SoloConsole {
            inner: melonds_rollback::Solo::new_with_firmware_color(rom, save, rtc_parts(rtc), firmware_color)?,
            screens: Screens::BOTH,
            share: None,
        })
    }
}

impl tango_match::Console for SoloConsole {
    fn tick(&mut self, input: tango_match::HostInput) -> Result<(), tango_match::Error> {
        self.inner.tick(input_of(input));
        Ok(())
    }

    fn tick_ahead(&mut self, input: tango_match::HostInput, frames: u32) -> Result<bool, tango_match::Error> {
        self.inner
            .tick_ahead(input_of(input), frames)
            .map_err(|e| tango_match::Error::Backend(Box::new(e)))?;
        Ok(frames > 0)
    }

    fn settle(&mut self) -> Result<(), tango_match::Error> {
        self.inner
            .settle()
            .map_err(|e| tango_match::Error::Backend(Box::new(e)))
    }

    fn side(&mut self) -> Box<dyn tango_match::Side + '_> {
        Box::new(DsSide(self.inner.side(), self.screens, None, &mut self.share))
    }
}
