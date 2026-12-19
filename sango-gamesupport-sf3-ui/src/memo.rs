//! The editor's picture caches. iced uploads an image once per handle, so
//! each picture is made into a handle once and kept. A picture belongs to
//! an owner: the cart load it came from (`rom::Assets::load_id`) or the
//! open save's bake (`OpenSave::art_id`). Each new load or bake has a new
//! number, so a cache keyed by it alone would grow on every rescan, Mod
//! change or reopened save. A [`Memo`] keeps only the owners used last.

use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Mutex;

/// How many owners a [`Memo`] keeps, the one used last first. More than
/// the carts the editor draws from at once (the open save's, and a
/// replay's two seats).
const OWNERS: usize = 4;

/// How many pictures a [`Memo`] keeps for one owner before it starts
/// over. Only the save's own hand-drawn logos come near it: a new
/// picture each time one is drawn on.
const PER_OWNER: usize = 512;

/// The owner of the pictures that come from no cart or bake (a save's
/// own logo, a ROM scan's icons).
pub(crate) const NO_OWNER: usize = 0;

/// Pictures by owner and key; see the module.
pub(crate) struct Memo<K, V> {
    /// The owners kept, the one used last first.
    owners: Mutex<Vec<(usize, HashMap<K, V>)>>,
}

impl<K: Eq + Hash, V: Clone> Memo<K, V> {
    pub(crate) const fn new() -> Self {
        Self {
            owners: Mutex::new(Vec::new()),
        }
    }

    /// `owner`'s value for `key`, made with `make` the first time. Making
    /// a new owner's first value drops the owner used longest ago once
    /// [`OWNERS`] are kept.
    pub(crate) fn get(&self, owner: usize, key: K, make: impl FnOnce() -> V) -> V {
        let mut owners = self.owners.lock().unwrap_or_else(|e| e.into_inner());
        match owners.iter().position(|(o, _)| *o == owner) {
            Some(0) => {}
            Some(i) => {
                let kept = owners.remove(i);
                owners.insert(0, kept);
            }
            None => {
                owners.insert(0, (owner, HashMap::new()));
                owners.truncate(OWNERS);
            }
        }
        let values = &mut owners[0].1;
        if !values.contains_key(&key) && values.len() >= PER_OWNER {
            values.clear();
        }
        values.entry(key).or_insert_with(make).clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_made_once_per_owner_and_key() {
        let memo = Memo::<u8, u32>::new();
        let mut made = 0;
        for _ in 0..3 {
            memo.get(1, 7, || {
                made += 1;
                70
            });
        }
        assert_eq!(made, 1);
        assert_eq!(memo.get(2, 7, || 71), 71);
        assert_eq!(memo.get(1, 7, || 0), 70);
    }

    #[test]
    fn only_the_owners_used_last_are_kept() {
        let memo = Memo::<u8, usize>::new();
        for owner in 1..=OWNERS + 1 {
            memo.get(owner, 0, || owner);
        }
        // Owner 1 was used longest ago, so it was dropped and is made again.
        assert_eq!(memo.get(1, 0, || 100), 100);
        // The others are still there.
        assert_eq!(memo.get(OWNERS + 1, 0, || 100), OWNERS + 1);
        let owners = memo.owners.lock().unwrap();
        assert_eq!(owners.len(), OWNERS);
    }

    #[test]
    fn an_owner_that_is_used_again_is_kept() {
        let memo = Memo::<u8, usize>::new();
        memo.get(1, 0, || 1);
        for owner in 2..=OWNERS + 3 {
            memo.get(owner, 0, || owner);
            memo.get(1, 0, || 0);
        }
        assert_eq!(memo.get(1, 0, || 0), 1);
    }

    #[test]
    fn one_owner_starts_over_past_its_limit() {
        let memo = Memo::<usize, usize>::new();
        for key in 0..PER_OWNER {
            memo.get(1, key, || key);
        }
        assert_eq!(memo.get(1, 0, || 999), 0);
        memo.get(1, PER_OWNER, || PER_OWNER);
        assert_eq!(memo.get(1, 0, || 999), 999);
    }
}
