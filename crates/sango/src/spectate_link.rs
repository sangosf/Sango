//! Sango's links: `sango://spectate/<code>`, what a player shares so
//! others can spectate their match, and `sango://play/<link code>`, an
//! invitation to fight (Sango searches with that link code at once). What
//! Sango accepts back: pasted into the Spectate or Play tab, or handed
//! over by the OS when such a link is clicked.

/// The URL scheme Sango answers to.
pub const SCHEME: &str = "sango";

/// A link Sango opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// Watch the match with this spectate code.
    Spectate(String),
    /// Search for a match with this link code.
    Play(String),
}

impl Link {
    /// The `sango://` form, as handed to a running Sango.
    pub fn url(&self) -> String {
        match self {
            Link::Spectate(code) => link(code),
            Link::Play(code) => play_link(code),
        }
    }
}

/// The link that opens Sango on the match with this spectate code.
pub fn link(code: &str) -> String {
    format!("{SCHEME}://spectate/{code}")
}

/// The link that has Sango search for a match with this link code.
pub fn play_link(code: &str) -> String {
    format!("{SCHEME}://play/{code}")
}

/// The web pages behind the links Sango copies (the spectating relay
/// answers them): clickable anywhere, e.g. on Discord, with an embed, and
/// they open the `sango://` link.
pub const WEB_HOST: &str = "sango.f-00.xyz";

/// The web link to watch the match with this spectate code, as the copy
/// buttons copy it.
pub fn web_link(code: &str) -> String {
    format!("https://{WEB_HOST}/spectate/{code}")
}

/// The web link to fight with this link code.
pub fn web_play_link(code: &str) -> String {
    format!("https://{WEB_HOST}/play/{code}")
}

/// What follows the scheme of a `sango:` link (the slashes after it
/// dropped), or the path of a web link on [`WEB_HOST`] (no query or
/// fragment), or the whole input when it has no scheme. `None` for
/// another scheme or host.
fn after_scheme(s: &str) -> Option<&str> {
    match s.split_once(':') {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case(SCHEME) => Some(rest.trim_start_matches('/')),
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http") => {
            let rest = rest.strip_prefix("//")?;
            let rest = rest.split(['?', '#']).next().unwrap_or(rest);
            let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
            let host = host.strip_prefix("www.").unwrap_or(host);
            host.eq_ignore_ascii_case(WEB_HOST).then(|| path.trim_start_matches('/'))
        }
        Some(_) => None,
        None => Some(s),
    }
}

/// `rest` without a leading `<word>` and the slashes after it (any case),
/// if it starts with that word.
fn strip_word<'a>(rest: &'a str, word: &str) -> Option<&'a str> {
    let head = rest.get(..word.len())?;
    let tail = &rest[word.len()..];
    (head.eq_ignore_ascii_case(word) && (tail.is_empty() || tail.starts_with('/'))).then(|| tail.trim_start_matches('/'))
}

/// A spectate code of the right shape (26 of a-z, 2-7; any case).
fn spectate_code(s: &str) -> Option<String> {
    let code = s.trim_end_matches('/').to_ascii_lowercase();
    let well_formed = code.len() == 26 && code.bytes().all(|c| c.is_ascii_lowercase() || (b'2'..=b'7').contains(&c));
    well_formed.then_some(code)
}

/// The longest link code (the owner's limit, 2026-12-12).
pub const MAX_LINK_CODE_LEN: usize = 24;

/// A link code as the Play tab's field takes one: letters, digits and
/// `-`, lowercased (matchmaking is case-sensitive, and the field
/// lowercases what is typed), 1 to [`MAX_LINK_CODE_LEN`] of them. Never
/// a `/` direct command: a link can't make Sango host or dial an address.
pub fn play_code(s: &str) -> Option<String> {
    let code = s.trim_end_matches('/').to_ascii_lowercase();
    let well_formed =
        (1..=MAX_LINK_CODE_LEN).contains(&code.len()) && code.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-');
    well_formed.then_some(code)
}

/// The spectate code in what the user pasted or the OS passed: a link
/// (`sango://spectate/<code>`, with or without the slashes, any case of
/// scheme, a trailing slash; or its web form
/// `https://sango.f-00.xyz/spectate/<code>`) or the bare code. `None` when it holds no
/// code of the right shape (26 of a-z, 2-7).
pub fn parse(input: &str) -> Option<String> {
    let rest = after_scheme(input.trim())?;
    spectate_code(strip_word(rest, "spectate").unwrap_or(rest))
}

/// The link code in a play link (`sango://play/<code>`, or its web form
/// `https://sango.f-00.xyz/play/<code>`). `None` when it
/// is no play link or holds no link code of the right shape
/// ([`play_code`]).
pub fn parse_play(input: &str) -> Option<String> {
    let s = input.trim();
    if !s.contains(':') {
        return None;
    }
    play_code(strip_word(after_scheme(s)?, "play")?)
}

/// What a clicked or handed-over link asks for: a play link, else a
/// spectate one ([`parse`]).
pub fn parse_link(input: &str) -> Option<Link> {
    match parse_play(input) {
        Some(code) => Some(Link::Play(code)),
        None => parse(input).map(Link::Spectate),
    }
}

/// The pipe a running Sango takes links on, one per user, so a link
/// clicked while Sango is open goes to it instead of starting another.
#[cfg(target_os = "windows")]
fn pipe_name() -> String {
    // Tests use a pipe of their own, so a running Sango doesn't take
    // their links.
    if let Ok(name) = std::env::var("SANGO_LINK_PIPE") {
        return name;
    }
    let user: String = std::env::var("USERNAME")
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    format!(r"\\.\pipe\sango-spectate-link-{user}")
}

/// Give `link` to a Sango that is already running, if there is one.
/// `true`: it took it, and this one has nothing left to do. (Sent in its
/// `sango://` form, which an older Sango takes for a spectate link too.)
pub fn hand_to_running(link: &Link) -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::io::Write as _;
        if let Ok(mut pipe) = std::fs::OpenOptions::new().write(true).open(pipe_name()) {
            return pipe.write_all(format!("{}\n", link.url()).as_bytes()).is_ok();
        }
    }
    let _ = link;
    false
}

/// The links handed over by Sangos started after this one
/// ([`hand_to_running`]). Only the first Sango running takes them; for
/// any other this never yields.
pub fn incoming() -> iced::Subscription<Link> {
    iced::Subscription::run(listen)
}

fn listen() -> impl futures::Stream<Item = Link> {
    iced::stream::channel(8, |mut out: futures::channel::mpsc::Sender<Link>| async move {
        #[cfg(target_os = "windows")]
        {
            use futures::SinkExt as _;
            use tokio::io::AsyncReadExt as _;
            use tokio::net::windows::named_pipe::ServerOptions;
            let name = pipe_name();
            let mut server = match ServerOptions::new().first_pipe_instance(true).create(&name) {
                Ok(s) => s,
                Err(e) => {
                    // Another Sango is the one taking links.
                    log::info!("not taking sango:// links here: {e}");
                    return std::future::pending().await;
                }
            };
            loop {
                if server.connect().await.is_err() {
                    continue;
                }
                let mut connected = server;
                server = match ServerOptions::new().create(&name) {
                    Ok(s) => s,
                    Err(e) => {
                        log::warn!("sango:// link pipe: {e}");
                        return std::future::pending().await;
                    }
                };
                let mut buf = Vec::new();
                let mut chunk = [0u8; 256];
                while buf.len() < 1024 {
                    match connected.read(&mut chunk).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                    if buf.contains(&b'\n') {
                        break;
                    }
                }
                if let Some(link) = parse_link(&String::from_utf8_lossy(&buf)) {
                    let _ = out.send(link).await;
                }
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = &mut out;
            std::future::pending::<()>().await;
        }
    })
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
            set(root, None, "URL:Sango link")?;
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

    /// A link handed over by a second Sango reaches the first one's
    /// listener; with nobody listening, the hand-over says so.
    #[cfg(target_os = "windows")]
    #[test]
    fn a_link_reaches_the_running_sango() {
        use futures::StreamExt as _;
        std::env::set_var("SANGO_LINK_PIPE", r"\\.\pipe\sango-spectate-link-test");
        let spectate = Link::Spectate(CODE.to_string());
        let play = Link::Play("brave-blue-wolf".to_string());
        assert!(!hand_to_running(&spectate), "nobody is listening yet");
        let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
        let got = rt.block_on(async {
            let mut links = Box::pin(listen());
            // Let the listener open the pipe.
            let sender = tokio::spawn(async {
                for _ in 0..50 {
                    if tokio::task::spawn_blocking(|| hand_to_running(&Link::Spectate(CODE.to_string()))).await.unwrap() {
                        return true;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                }
                false
            });
            let got = tokio::time::timeout(std::time::Duration::from_secs(5), links.next()).await;
            let sent = sender.await.unwrap();
            // And a play link, the same way.
            let sent_play = tokio::task::spawn_blocking(|| hand_to_running(&Link::Play("brave-blue-wolf".to_string())))
                .await
                .unwrap();
            let got_play = tokio::time::timeout(std::time::Duration::from_secs(5), links.next()).await;
            (sent, got.ok().flatten(), sent_play, got_play.ok().flatten())
        });
        assert_eq!(got, (true, Some(spectate), true, Some(play)));
    }

    #[test]
    fn play_links() {
        assert_eq!(play_link("brave-blue-wolf"), "sango://play/brave-blue-wolf");
        for s in ["sango://play/brave-blue-wolf", " SANGO://Play/Brave-Blue-Wolf/ ", "sango:play/brave-blue-wolf"] {
            assert_eq!(parse_play(s).as_deref(), Some("brave-blue-wolf"), "{s}");
            assert_eq!(parse_link(s), Some(Link::Play("brave-blue-wolf".to_string())), "{s}");
        }
        for s in [
            "",
            "brave-blue-wolf",
            "sango://play/",
            "sango://play/a b",
            "sango://play/x.y",
            "sango://play/a:b",
            "sango://playground/x",
            "https://play/abc",
        ] {
            assert_eq!(parse_play(s), None, "{s}");
        }
        assert_eq!(parse_play(&play_link(&"a".repeat(24))), Some("a".repeat(24)));
        assert_eq!(parse_play(&play_link(&"a".repeat(25))), None);
        assert_eq!(parse_play(&play_link(&"a".repeat(101))), None);
        assert_eq!(parse_link("sango://play/a:b"), None);
        assert_eq!(parse_link(&link(CODE)), Some(Link::Spectate(CODE.to_string())));
        // A play link is never taken for a spectate one, nor the reverse.
        assert_eq!(parse(&play_link(CODE)), None);
        assert_eq!(parse_play(&link(CODE)), None);
    }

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
    fn web_links() {
        assert_eq!(web_link(CODE), "https://sango.f-00.xyz/spectate/abcdefghijklmnopqrstuvwxyz");
        assert_eq!(web_play_link("brave-blue-wolf"), "https://sango.f-00.xyz/play/brave-blue-wolf");
        for s in [
            web_link(CODE),
            format!("{}/", web_link(CODE)),
            format!(" HTTPS://Sango.F-00.xyz/spectate/{} ", CODE.to_uppercase()),
            format!("http://sango.f-00.xyz/spectate/{CODE}?utm=x#y"),
            format!("https://www.sango.f-00.xyz/spectate/{CODE}"),
        ] {
            assert_eq!(parse(&s).as_deref(), Some(CODE), "{s}");
            assert_eq!(parse_link(&s), Some(Link::Spectate(CODE.to_string())), "{s}");
        }
        let play = web_play_link("brave-blue-wolf");
        assert_eq!(parse_play(&play).as_deref(), Some("brave-blue-wolf"));
        assert_eq!(parse_link(&play), Some(Link::Play("brave-blue-wolf".to_string())));
        assert_eq!(parse(&play), None);
        assert_eq!(parse_play(&web_link(CODE)), None);
        for s in [
            format!("https://evil.example/spectate/{CODE}"),
            format!("https://sango.f-00.xyz.evil.example/spectate/{CODE}"),
            format!("https://evilsango.f-00.xyz/spectate/{CODE}"),
            format!("ftp://sango.f-00.xyz/spectate/{CODE}"),
        ] {
            assert_eq!(parse(&s), None, "{s}");
        }
        assert_eq!(parse_play("https://evil.example/play/abc"), None);
    }

    #[test]
    fn refuses_what_is_not_a_code() {
        for s in ["", "sango://spectate/", "https://spectate/abcdefghijklmnopqrstuvwxyz", "abc", "abcdefghijklmnopqrstuvwxy1"] {
            assert_eq!(parse(s), None, "{s}");
        }
    }
}
