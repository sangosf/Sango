//! Snapshots for spectators.
//!
//! A viewer joining a live match, or one that has fallen far behind,
//! starts from a snapshot of the match: the whole pair's state at a
//! confirmed tick. The netplay session has exactly that already: the
//! rollback session's settled state, built only from confirmed inputs,
//! which it keeps to rewind to ([`tango_match::Match::export_settled`]).
//! The drive loop copies it out when the spectating server asks (a few
//! ms, at most once every 10 s a match); compressing it happens on
//! another thread, here.

/// zstd level for snapshots: 3 compresses a 15 MB pair state to about
/// 4 MB in ~35 ms.
const ZSTD_LEVEL: i32 = 3;

/// Compress a snapshot for the wire.
pub fn compress(raw: &[u8]) -> std::io::Result<Vec<u8>> {
    zstd::bulk::compress(raw, ZSTD_LEVEL)
}

/// Decompress a snapshot as [`compress`] makes them.
pub fn decompress(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    // A pair state is ~15 MB; leave room.
    zstd::bulk::decompress(bytes, 64 << 20)
}
