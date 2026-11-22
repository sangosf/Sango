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
