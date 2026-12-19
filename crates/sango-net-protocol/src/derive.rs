//! The determinism-critical derivations both peers must compute
//! identically from the negotiated state. Divergence here doesn't fail
//! loudly — it desyncs the simulation or splits the reconnect
//! rendezvous — so every implementation shares these functions.

/// The match seed: the two peers' commit nonces XOR'd. Order-free, so
/// both sides compute the same seed without agreeing who is "first".
pub fn derive_rng_seed(local_nonce: &[u8; 16], peer_nonce: &[u8; 16]) -> [u8; 16] {
    std::array::from_fn(|i| local_nonce[i] ^ peer_nonce[i])
}

/// The match clock: the *offerer's* commit-time wall clock (ms since
/// the unix epoch) wins. Pinned into every core's cart RTC on both
/// sides and recorded as the replay's `ts`.
pub fn pick_match_ts(is_offerer: bool, local_ts: u64, peer_ts: u64) -> u64 {
    if is_offerer {
        local_ts
    } else {
        peer_ts
    }
}

/// The match's spectate code: what a viewer needs to watch it, and what
/// the spectating server knows the match by. Made from the shared seed,
/// which only the two players have, so both Sangos show the same code
/// without telling each other, and nobody else can guess it: 128 bits
/// (`Shake128("sango:spectate:code:" || seed)`) as 26 characters of
/// lowercase base32 (a-z, 2-7), safe in a URL.
pub fn spectate_code(rng_seed: &[u8; 16]) -> String {
    spectate_code_inner(rng_seed)
}

/// What each player's Sango shows the spectating server to upload the
/// match alongside the other: `Shake128("sango:spectate:sender:" ||
/// seed)`, 32 bytes. Both players know it and nobody else does (unlike
/// the code, which viewers are given).
pub fn spectate_sender_proof(rng_seed: &[u8; 16]) -> [u8; 32] {
    use sha3::digest::{ExtendableOutput, Update, XofReader};
    let mut h = sha3::Shake128::default();
    h.update(b"sango:spectate:sender:");
    h.update(rng_seed);
    let mut out = [0u8; 32];
    h.finalize_xof().read(&mut out);
    out
}

fn spectate_code_inner(rng_seed: &[u8; 16]) -> String {
    use sha3::digest::{ExtendableOutput, Update, XofReader};
    let mut h = sha3::Shake128::default();
    h.update(b"sango:spectate:code:");
    h.update(rng_seed);
    let mut bytes = [0u8; 16];
    h.finalize_xof().read(&mut bytes);
    const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";
    // 128 bits in 5-bit groups: 26 characters, the last carrying 3 bits.
    let mut out = String::with_capacity(26);
    let (mut acc, mut bits) = (0u32, 0u32);
    for b in bytes {
        acc = (acc << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(ALPHABET[((acc >> bits) & 31) as usize] as char);
        }
    }
    if bits > 0 {
        out.push(ALPHABET[((acc << (5 - bits)) & 31) as usize] as char);
    }
    out
}

/// Picks the per-match local_player_index. Both peers must call this with
/// the same shared RNG state at the same point in the protocol so they end
/// up on opposite sides. Advances the RNG by one draw.
pub fn pick_local_player_index(rng: &mut rand_pcg::Mcg128Xsl64, is_offerer: bool) -> u8 {
    use rand::Rng;
    let did_polite_win = rng.gen::<bool>();
    if did_polite_win == is_offerer {
        0
    } else {
        1
    }
}

/// Derive the matchmaking reconnect `session_id`, the rendezvous code both peers
/// re-dial after a mid-match drop. It must be reproducible by either peer yet
/// unguessable to anyone else (so a stranger can't camp the rendezvous and
/// hijack the reconnect).
///
/// Two independent secrets are mixed in, neither sufficient alone:
///
/// * `rng_seed` — the shared match RNG seed (XOR of both commit nonces, exchanged
///   over the encrypted data channel). The *signaling server* never sees it.
/// * the two DTLS certificate fingerprints — per-connection, high-entropy, and
///   verified during the handshake, but unlike `rng_seed` never written to disk
///   (the seed doubles as the in-match RNG seed, so it lands in replay files). A
///   *replay holder* never sees the fingerprints.
///
/// So no single party outside the two peers can reproduce the id: the server has
/// the fingerprints but not the seed; a replay leaks the seed but not the
/// fingerprints. The two fingerprints are folded together by XOR — commutative,
/// so both peers reach the same value without having to agree on an order (which
/// is "local" vs "remote" is swapped between them).
///
/// Falls back to seed-only (the original construction) when a fingerprint is
/// missing or the two differ in length — e.g. a peer whose signaling stack didn't
/// surface one — so the two ends still agree on an id rather than silently
/// diverging. Domain-separated from the lobby commitment (same `Shake128`, over
/// `"tango:lobby:"`).
///
/// We also prefix it with _ as the client does not allow construction of
/// link codes containing _, but the server does permit them.
pub fn derive_reconnect_session_id(rng_seed: &[u8; 16], fp_a: &[u8], fp_b: &[u8]) -> String {
    use sha3::digest::{ExtendableOutput, Update, XofReader};
    let mut h = sha3::Shake128::default();
    h.update(b"tango:reconnect:");
    h.update(rng_seed);
    // Both fingerprints are SHA-256 digests (equal length); the empty / unequal
    // guard keeps the two peers in lockstep on the seed-only fallback when one is
    // absent rather than mixing in a lopsided value.
    if !fp_a.is_empty() && fp_a.len() == fp_b.len() {
        let folded: Vec<u8> = fp_a.iter().zip(fp_b).map(|(a, b)| a ^ b).collect();
        h.update(&folded);
    }
    let mut out = [0u8; 16];
    h.finalize_xof().read(&mut out);
    let mut code: String = "_".into();
    code.extend(out.iter().map(|b| format!("{b:02x}")));
    code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_seed_is_commutative() {
        let a = [0x11u8; 16];
        let b: [u8; 16] = std::array::from_fn(|i| i as u8);
        assert_eq!(derive_rng_seed(&a, &b), derive_rng_seed(&b, &a));
    }

    #[test]
    fn player_index_sides_are_opposite() {
        use rand::SeedableRng;
        let seed = [7u8; 16];
        let mut rng_a = rand_pcg::Mcg128Xsl64::from_seed(seed);
        let mut rng_b = rand_pcg::Mcg128Xsl64::from_seed(seed);
        let a = pick_local_player_index(&mut rng_a, true);
        let b = pick_local_player_index(&mut rng_b, false);
        assert_eq!(a + b, 1);
    }

    #[test]
    fn reconnect_id_fingerprints_commute_and_fall_back() {
        let seed = [3u8; 16];
        let fa = [0xaau8; 32];
        let fb = [0x55u8; 32];
        assert_eq!(
            derive_reconnect_session_id(&seed, &fa, &fb),
            derive_reconnect_session_id(&seed, &fb, &fa)
        );
        // One side missing → both must agree on the seed-only form.
        assert_eq!(
            derive_reconnect_session_id(&seed, &[], &fb),
            derive_reconnect_session_id(&seed, &[], &[])
        );
        assert!(derive_reconnect_session_id(&seed, &fa, &fb).starts_with('_'));
    }

    /// Both players compute the code from the same seed, so they get the
    /// same one; another match gets another; it is what the spectating
    /// server accepts (26 of a-z, 2-7).
    #[test]
    fn spectate_code_is_the_same_on_both_sides_and_well_formed() {
        let seed = [7u8; 16];
        let code = spectate_code(&seed);
        assert_eq!(code, spectate_code(&seed));
        assert_eq!(code.len(), 26);
        assert!(code.bytes().all(|c| c.is_ascii_lowercase() || (b'2'..=b'7').contains(&c)), "{code}");
        assert_ne!(code, spectate_code(&[8u8; 16]));
        // Not the reconnect id or anything else derived from the seed.
        assert_ne!(code, derive_reconnect_session_id(&seed, &[], &[]));
    }

    #[test]
    fn spectator_password_hash_checks_the_password() {
        use rand::SeedableRng;
        let mut rng = rand_pcg::Mcg128Xsl64::from_seed([1u8; 16]);
        let (pw, hash) = crate::control::new_spectator_password(&mut rng);
        assert_eq!(pw.len(), 8);
        assert!(hash.is_set());
        assert_eq!(crate::control::PasswordHash::of(hash.salt, &pw), hash);
        assert_ne!(crate::control::PasswordHash::of(hash.salt, "wrong"), hash);
    }
}
