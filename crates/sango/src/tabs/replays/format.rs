//! Replay metadata formatting shared by the list and the detail panel.

use super::*;

/// A replay's millis-since-epoch timestamp, formatted per `fmt` in
/// local time; `"(?)"` when the value is out of range.
pub(super) fn format_ts(ms: u64, fmt: &str) -> String {
    std::time::UNIX_EPOCH
        .checked_add(std::time::Duration::from_millis(ms))
        .map(|t| chrono::DateTime::<chrono::Local>::from(t).format(fmt).to_string())
        .unwrap_or_else(|| "(?)".to_string())
}

/// What [`format_ts`]'s local-time conversion reads from the system,
/// in a form that compares: while two stamps are equal, every
/// timestamp formats the same, so text built under one can be kept.
/// It changes when the user picks another time zone or turns automatic
/// daylight saving time on or off. A stamp the system couldn't give
/// equals no other, so text is then rebuilt every time, as before.
#[derive(Clone, Debug)]
pub(super) struct ZoneStamp(Option<ZoneRules>);

impl PartialEq for ZoneStamp {
    fn eq(&self, other: &Self) -> bool {
        matches!((&self.0, &other.0), (Some(a), Some(b)) if a == b)
    }
}

/// chrono asks Windows for the current zone's rules year by year
/// (`GetTimeZoneInformationForYear` with no zone given), which come
/// from the zone's registry key and the automatic daylight saving
/// switch; the biases and dates cover a zone with no key.
#[cfg(target_os = "windows")]
#[derive(Clone, Debug, PartialEq, Eq)]
struct ZoneRules {
    key_name: [u16; 128],
    dynamic_daylight_disabled: bool,
    biases: [i32; 3],
    dates: [[u16; 8]; 2],
}

/// chrono reads the zone from `TZ`, else `/etc/localtime`.
#[cfg(not(target_os = "windows"))]
#[derive(Clone, Debug, PartialEq, Eq)]
struct ZoneRules {
    tz: Option<std::ffi::OsString>,
    localtime_link: Option<std::path::PathBuf>,
    localtime_modified: Option<std::time::SystemTime>,
}

#[cfg(target_os = "windows")]
pub(super) fn zone_stamp() -> ZoneStamp {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::Time::{
        GetDynamicTimeZoneInformation, DYNAMIC_TIME_ZONE_INFORMATION, TIME_ZONE_ID_INVALID,
    };
    // SAFETY: a plain-data struct, all zeroes is a valid value, and the
    // call only writes into it.
    let mut tz: DYNAMIC_TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetDynamicTimeZoneInformation(&mut tz) } == TIME_ZONE_ID_INVALID {
        return ZoneStamp(None);
    }
    let date = |d: SYSTEMTIME| {
        [
            d.wYear,
            d.wMonth,
            d.wDayOfWeek,
            d.wDay,
            d.wHour,
            d.wMinute,
            d.wSecond,
            d.wMilliseconds,
        ]
    };
    ZoneStamp(Some(ZoneRules {
        key_name: tz.TimeZoneKeyName,
        dynamic_daylight_disabled: tz.DynamicDaylightTimeDisabled != 0,
        biases: [tz.Bias, tz.StandardBias, tz.DaylightBias],
        dates: [date(tz.StandardDate), date(tz.DaylightDate)],
    }))
}

#[cfg(not(target_os = "windows"))]
pub(super) fn zone_stamp() -> ZoneStamp {
    let localtime = std::path::Path::new("/etc/localtime");
    ZoneStamp(Some(ZoneRules {
        tz: std::env::var_os("TZ"),
        localtime_link: std::fs::read_link(localtime).ok(),
        localtime_modified: std::fs::metadata(localtime).and_then(|m| m.modified()).ok(),
    }))
}

/// Display label for the `link_code` field of a replay's
/// metadata. Direct-TCP sessions leave the field blank in the
/// metadata (see `netplay::take_pre_match`); render those as a
/// localized "(direct)" marker so the row / detail panel still
/// has something where the link code would be.
pub(super) fn link_code_display<'a>(lang: &LanguageIdentifier, code: &'a str) -> std::borrow::Cow<'a, str> {
    if code.is_empty() {
        std::borrow::Cow::Owned(t!(lang, "replays-direct-marker"))
    } else {
        std::borrow::Cow::Borrowed(code)
    }
}
