//! Snapshots for spectators.
//!
//! A viewer joining a live match, or one that has fallen far behind,
//! starts from a snapshot of the match: the whole pair's state at a
//! confirmed tick. The netplay session has exactly that already: the
//! rollback session's settled state, built only from confirmed inputs,
//! which it keeps to rewind to ([`sango_match::Match::export_settled`]).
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

/// A copied snapshot on its way to the spectators. Dropped (once it is
/// packed), its buffer goes back to the match that copied it, whose next
/// copy then lands in memory it already has instead of a fresh 15 MB.
pub struct SnapshotBytes {
    bytes: Vec<u8>,
    home: std::sync::Weak<std::sync::Mutex<Option<Vec<u8>>>>,
}

impl SnapshotBytes {
    pub(crate) fn new(bytes: Vec<u8>, home: &std::sync::Arc<std::sync::Mutex<Option<Vec<u8>>>>) -> Self {
        SnapshotBytes {
            bytes,
            home: std::sync::Arc::downgrade(home),
        }
    }
}

impl std::ops::Deref for SnapshotBytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.bytes
    }
}

impl Drop for SnapshotBytes {
    fn drop(&mut self) {
        // Gone with the match (the drive loop has ended): freed here.
        if let Some(home) = self.home.upgrade() {
            *home.lock().unwrap() = Some(std::mem::take(&mut self.bytes));
        }
    }
}

/// Decompress a snapshot as [`compress`] makes them.
pub fn decompress(bytes: &[u8]) -> std::io::Result<Vec<u8>> {
    // A pair state is ~15 MB; leave room.
    zstd::bulk::decompress(bytes, 64 << 20)
}
