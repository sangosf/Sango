//! `sango://spectate/<code>` links: what a player shares so others can
//! spectate their match, and what Sango accepts back (pasted into the
//! Spectate tab, or handed over by the OS when such a link is clicked).

/// The URL scheme Sango answers to.
pub const SCHEME: &str = "sango";

/// The link that opens Sango on the match with this spectate code.
pub fn link(code: &str) -> String {
    format!("{SCHEME}://spectate/{code}")
}

/// The spectate code in what the user pasted or the OS passed: a link
/// (`sango://spectate/<code>`, with or without the slashes, any case of
/// scheme, a trailing slash) or the bare code. `None` when it holds no
/// code of the right shape (26 of a-z, 2-7).
pub fn parse(input: &str) -> Option<String> {
    let s = input.trim();
    let rest = match s.split_once(':') {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case(SCHEME) => rest,
        Some(_) => return None,
        None => s,
    };
    let rest = rest.trim_start_matches('/');
    let rest = rest.strip_prefix("spectate").map(|r| r.trim_start_matches('/')).unwrap_or(rest);
    let code = rest.trim_end_matches('/').to_ascii_lowercase();
    let well_formed = code.len() == 26 && code.bytes().all(|c| c.is_ascii_lowercase() || (b'2'..=b'7').contains(&c));
    well_formed.then_some(code)
}

/// Make this Sango the handler of `sango://` links for the current user
/// (`HKCU\Software\Classes\sango`), unless a handler is registered whose
/// program still exists (the installer's, or an earlier run's). Windows
/// only; elsewhere a no-op. Errors are only logged.
pub fn register_handler() {
    #[cfg(target_os = "windows")]
    if let Err(e) = windows::register() {
        log::warn!("couldn't register the sango:// link handler: {e}");
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE,
        REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
    };

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// `HKCU\<path>`, created if missing.
    fn key(path: &str) -> Result<HKEY, String> {
        let mut hkey: HKEY = std::ptr::null_mut();
        let path = wide(path);
        // SAFETY: valid NUL-terminated path, out-pointer to a local.
        let r = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_READ | KEY_WRITE,
                std::ptr::null(),
                &mut hkey,
                std::ptr::null_mut(),
            )
        };
        if r != ERROR_SUCCESS {
            return Err(format!("open {:?}: error {r}", String::from_utf16_lossy(&path)));
        }
        Ok(hkey)
    }

    fn set(hkey: HKEY, name: Option<&str>, value: &str) -> Result<(), String> {
        let name = name.map(wide);
        let data = wide(value);
        // SAFETY: valid key, NUL-terminated name and UTF-16 data with its
        // byte length.
        let r = unsafe {
            RegSetValueExW(
                hkey,
                name.as_ref().map_or(std::ptr::null(), |n| n.as_ptr()),
                0,
                REG_SZ,
                data.as_ptr().cast(),
                (data.len() * 2) as u32,
            )
        };
        if r != ERROR_SUCCESS {
            return Err(format!("set value: error {r}"));
        }
        Ok(())
    }

    /// The registered `shell\open\command`, if any.
    fn registered_command() -> Option<String> {
        let path = wide(&format!("Software\\Classes\\{}\\shell\\open\\command", super::SCHEME));
        let mut buf = vec![0u16; 2048];
        let mut len = (buf.len() * 2) as u32;
        // SAFETY: valid NUL-terminated subkey, buffer and its byte length.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                path.as_ptr(),
                std::ptr::null(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut len,
            )
        };
        if r != ERROR_SUCCESS {
            return None;
        }
        let n = (len as usize / 2).saturating_sub(1);
        Some(String::from_utf16_lossy(&buf[..n.min(buf.len())]))
    }

    /// The program a `"<exe>" "%1"` command runs, if it exists.
    fn command_works(command: &str) -> bool {
        let exe = command.trim().strip_prefix('"').and_then(|s| s.split('"').next());
        exe.is_some_and(|p| std::path::Path::new(p).is_file())
    }

    pub(super) fn register() -> Result<(), String> {
        if registered_command().is_some_and(|c| command_works(&c)) {
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe = exe.display().to_string();
        let base = format!("Software\\Classes\\{}", super::SCHEME);
        let root = key(&base)?;
        let result = (|| {
            set(root, None, "URL:Sango spectate link")?;
            set(root, Some("URL Protocol"), "")?;
            let icon = key(&format!("{base}\\DefaultIcon"))?;
            let r = set(icon, None, &format!("\"{exe}\",0"));
            // SAFETY: a key this function opened.
            unsafe { RegCloseKey(icon) };
            r?;
            let command = key(&format!("{base}\\shell\\open\\command"))?;
            let r = set(command, None, &format!("\"{exe}\" \"%1\""));
            // SAFETY: a key this function opened.
            unsafe { RegCloseKey(command) };
            r
        })();
        // SAFETY: a key this function opened.
        unsafe { RegCloseKey(root) };
        if result.is_ok() {
            log::info!("registered the sango:// link handler: {exe}");
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "abcdefghijklmnopqrstuvwxyz";

    #[test]
    fn a_link_round_trips() {
        assert_eq!(link(CODE), "sango://spectate/abcdefghijklmnopqrstuvwxyz");
        assert_eq!(parse(&link(CODE)).as_deref(), Some(CODE));
    }

    #[test]
    fn accepts_the_shapes_people_paste() {
        for s in [
            CODE,
            " sango://spectate/abcdefghijklmnopqrstuvwxyz/ ",
            "SANGO://spectate/abcdefghijklmnopqrstuvwxyz",
            "sango:spectate/abcdefghijklmnopqrstuvwxyz",
            "sango://ABCDEFGHIJKLMNOPQRSTUVWXYZ",
        ] {
            assert_eq!(parse(s).as_deref(), Some(CODE), "{s}");
        }
    }

    #[test]
    fn refuses_what_is_not_a_code() {
        for s in ["", "sango://spectate/", "https://spectate/abcdefghijklmnopqrstuvwxyz", "abc", "abcdefghijklmnopqrstuvwxy1"] {
            assert_eq!(parse(s), None, "{s}");
        }
    }
}
