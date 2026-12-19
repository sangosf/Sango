//! Hiding a player's secrets from live spectators, on the viewer's pair
//! only: what [`sango_match::spectator::Hiding`] keeps from viewers.
//!
//! From RE notes `docs/spectator_hiding.md` and `docs/sound.md` (all four
//! builds). Every piece is display or sound alone, because the viewer's
//! emulation must stay the match's, and that takes the same work as well
//! as the same data: the consoles must spend the same cycles as the
//! players' do. A frame that ends sooner can end a tick sooner, and the
//! console then reads its buttons a tick early. Skipping the Lock-On
//! sound did that once on a card's use (a 2026-12-06 match: one battle
//! frame a tick early, a different press read, a different battle for the
//! rest of the match), and a Custom Screen timer kept counting did it on
//! another. So every piece leaves the console's work exactly as it was,
//! checked with each console's cycle count at every battle frame's pad
//! read and at its end, the viewer's pair against a plain one over whole
//! recorded matches with everything hidden:
//! - edits of the frames the viewer is shown ([`Filter`]): the Custom
//!   Screen blanked, the top screen's banner kept blinking and the
//!   timer's digits shown once its player is done with the Custom Screen
//!   (the banner in video memory and the game's map copy, which only
//!   drawing reads; the digits painted from the other console's), the
//!   card bar, the class squares and the Noise number covered.
//! - what the emulator leaves out of what the viewer gets, and of nothing
//!   else: a hidden sound's channels, muted in the audio alone
//!   ([`Nds::set_audio_host_mute`], from traps that follow each request
//!   to its channels), and a Lock-On marker's polygons, left out of the
//!   picture alone ([`Nds::set_hidden_gx_host_tags`]).
//!
//! Not exact, and so not used: a sound played at volume 0 or 1 (the sound
//! driver's work follows the volume), a marker's draw sent no geometry, a
//! frame of a class square's animation, any skipped call, a whole HUD
//! function (some call the battle's second RNG, whose output goes into
//! the link record), a sprite's "show" (hiding the Noise number's digits
//! that way changed the second RNG's draws).
//!
//! Each console draws only its own player's Custom Screen, hand, Noise
//! number and Lock-On, so console `n` is player `n`'s and follows
//! player `n`'s setting.
//!
//! [`Nds::set_audio_host_mute`]: sango_backend_melonds::Nds::set_audio_host_mute
//! [`Nds::set_hidden_gx_host_tags`]: sango_backend_melonds::Nds::set_hidden_gx_host_tags

mod addrs;
mod banner;
mod card_bar;
mod filter;
mod frame;
mod hidden_label;
mod list_banners;
mod lock_on;
mod noise;
mod sound;
mod timer_digits;
mod traps;

pub(crate) use addrs::custom_ok_pressed;
pub use filter::Filter;
pub use hidden_label::NameSource;
pub use list_banners::{
    list_disconnect_banner, list_draw_banner, list_error_banner, list_hidden_noise, list_ongoing_banner,
    list_result_banner, list_score_banner, list_score_banner_width, list_start_banner, ListResult,
};
pub use sound::{no_battle_music, set_no_battle_music, sound_traps};
pub use traps::{hidden_counts, traps, Trap};
