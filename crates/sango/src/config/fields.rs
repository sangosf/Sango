//! How some of [`Config`](super::Config)'s fields are read and written:
//! the language as its tag, and what older builds or hand edits left
//! (a nickname past the limit, a frame delay out of range, the old
//! picture-in-picture tick) read as today's values.

use super::OpponentView;
use serde::Deserialize;

const MAX_NICKNAME_CHARS: usize = 24;

/// Byte index where a nickname first exceeds the character limit.
pub(crate) fn nickname_overflow(nickname: &str) -> Option<usize> {
    nickname.char_indices().nth(MAX_NICKNAME_CHARS).map(|(index, _)| index)
}

pub(super) fn default_language() -> unic_langid::LanguageIdentifier {
    sango_library::lang::FALLBACK_LANG
}

pub(super) fn ser_language<S: serde::Serializer>(lang: &unic_langid::LanguageIdentifier, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&lang.to_string())
}

pub(super) fn de_language<'de, D: serde::Deserializer<'de>>(d: D) -> Result<unic_langid::LanguageIdentifier, D::Error> {
    let s = String::deserialize(d)?;
    s.parse().map_err(serde::de::Error::custom)
}

pub(super) fn de_nickname<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let mut nickname = Option::<String>::deserialize(d)?;
    if let Some(name) = nickname.as_mut() {
        if let Some(index) = nickname_overflow(name) {
            name.truncate(index);
        }
    }
    Ok(nickname)
}

/// A stored frame delay from outside the supported range (hand-edited,
/// or written when the range was wider) is pulled into it on load, so
/// everything downstream can take `frame_delay` as valid.
pub(super) fn de_frame_delay<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    Ok(crate::session::pvp::clamp_frame_delay(u32::deserialize(d)?))
}

/// Read the old `show_opponent_pip: bool` setting as well as the new
/// four-way enum. The field itself carries a serde alias below, so an
/// existing `true` becomes picture-in-picture without invalidating the
/// user's whole config file.
pub(super) fn de_opponent_view<'de, D: serde::Deserializer<'de>>(d: D) -> Result<OpponentView, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Wire {
        View(OpponentView),
        LegacyPip(bool),
    }

    Ok(match Wire::deserialize(d)? {
        Wire::View(view) => view,
        Wire::LegacyPip(true) => OpponentView::PictureInPicture,
        Wire::LegacyPip(false) => OpponentView::Off,
    })
}
