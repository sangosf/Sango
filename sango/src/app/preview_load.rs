//! The save editor's preview build off the window thread: which build
//! the Play tab waits on, so a late one for an earlier pick is dropped.

use crate::library::{mods::ModKey, rom::GameRef};
use std::path::PathBuf;

/// What a preview is built from: the game, the save, the DATA file
/// picked for it (`None`: the save's own pick), and the Mod and Patches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewKey {
    pub game: GameRef,
    pub save_path: PathBuf,
    pub file: Option<usize>,
    pub mods: Vec<ModKey>,
}

impl PreviewKey {
    /// The same save file of the same game, whatever the Mod and Patches.
    pub fn same_save(&self, other: &Self) -> bool {
        self.game == other.game && self.save_path == other.save_path && self.file == other.file
    }
}

/// One build: its key and a number no other build has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewToken {
    serial: u64,
    key: PreviewKey,
}

/// What the new editor takes from the one on screen when it lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AfterLoad {
    /// The live editor session (staged edits included): the same save
    /// under another version or Mod.
    pub keep_session: bool,
    /// The view position (tab, sections, sorts) of the same save.
    pub keep_view: bool,
}

/// A built preview, handed over once: iced may clone the message.
#[derive(Clone)]
pub struct BuiltPreview(std::sync::Arc<std::sync::Mutex<Option<Result<sango_gamesupport::PreparedSave, String>>>>);

impl BuiltPreview {
    pub fn new(built: Result<sango_gamesupport::PreparedSave, String>) -> Self {
        Self(std::sync::Arc::new(std::sync::Mutex::new(Some(built))))
    }

    pub fn take(&self) -> Option<Result<sango_gamesupport::PreparedSave, String>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

impl std::fmt::Debug for BuiltPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BuiltPreview")
    }
}

/// The build the Play tab waits on, if any. Starting one or cancelling
/// makes every earlier one stale.
#[derive(Debug, Default)]
pub struct PreviewLoads {
    serial: u64,
    pending: Option<(PreviewToken, AfterLoad)>,
}

impl PreviewLoads {
    pub fn start(&mut self, key: PreviewKey, after: AfterLoad) -> PreviewToken {
        self.serial += 1;
        let token = PreviewToken {
            serial: self.serial,
            key,
        };
        self.pending = Some((token.clone(), after));
        token
    }

    /// A build is on its way: the editor on screen isn't the pick's yet.
    pub fn is_pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn pending_key(&self) -> Option<&PreviewKey> {
        self.pending().map(|(key, _)| key)
    }

    /// The build waited on: what it's built from, and what it takes from
    /// the editor on screen.
    pub fn pending(&self) -> Option<(&PreviewKey, AfterLoad)> {
        self.pending.as_ref().map(|(token, after)| (&token.key, *after))
    }

    pub fn cancel(&mut self) {
        self.pending = None;
    }

    /// The build `token` ended, while `current` is the pick. The build
    /// waited on stops being waited on, whether it's shown or not.
    pub fn finish(&mut self, token: &PreviewToken, current: Option<&PreviewKey>) -> Landed {
        let Some((waited, after)) = self.pending.take_if(|(waited, _)| waited == token) else {
            return Landed::Stale;
        };
        if current.is_some_and(|current| current.same_save(&waited.key)) {
            Landed::Show(after)
        } else {
            Landed::Moved
        }
    }
}

/// What to do with a build that ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Landed {
    /// Show it, taking `AfterLoad` from the editor on screen.
    Show(AfterLoad),
    /// It was waited on, but the pick moved on without a new build:
    /// dropped, and the pick looked at again.
    Moved,
    /// Not the one waited on (an earlier pick's, or cancelled): dropped.
    Stale,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(save: &str, mods: &[&str]) -> PreviewKey {
        PreviewKey {
            game: crate::library::game::games_in_family("sf3")
                .next()
                .expect("an SF3 game"),
            save_path: PathBuf::from(save),
            file: None,
            mods: mods
                .iter()
                .map(|name| (name.to_string(), semver::Version::new(1, 0, 0)))
                .collect(),
        }
    }

    const KEEP: AfterLoad = AfterLoad {
        keep_session: true,
        keep_view: false,
    };

    #[test]
    fn the_build_waited_on_lands_once() {
        let mut loads = PreviewLoads::default();
        let a = key("a.sav", &[]);
        let token = loads.start(a.clone(), KEEP);
        assert!(loads.is_pending());
        assert_eq!(loads.pending_key(), Some(&a));
        assert_eq!(loads.finish(&token, Some(&a)), Landed::Show(KEEP));
        assert!(!loads.is_pending());
        // A second delivery of the same message finds nothing waiting.
        assert_eq!(loads.finish(&token, Some(&a)), Landed::Stale);
    }

    #[test]
    fn an_earlier_pick_is_dropped() {
        let mut loads = PreviewLoads::default();
        let (a, b) = (key("a.sav", &[]), key("b.sav", &[]));
        let first = loads.start(a.clone(), AfterLoad::default());
        let second = loads.start(b.clone(), AfterLoad::default());
        // The first pick's build lands late: dropped, the second still waited on.
        assert_eq!(loads.finish(&first, Some(&b)), Landed::Stale);
        assert_eq!(loads.pending_key(), Some(&b));
        assert_eq!(loads.finish(&second, Some(&b)), Landed::Show(AfterLoad::default()));
    }

    #[test]
    fn a_rebuild_of_the_same_pick_drops_the_older_build() {
        let mut loads = PreviewLoads::default();
        let a = key("a.sav", &[]);
        let first = loads.start(a.clone(), AfterLoad::default());
        let second = loads.start(a.clone(), AfterLoad::default());
        assert_ne!(first, second);
        assert_eq!(loads.finish(&first, Some(&a)), Landed::Stale);
        assert!(loads.is_pending());
        assert_eq!(loads.finish(&second, Some(&a)), Landed::Show(AfterLoad::default()));
    }

    #[test]
    fn a_cancelled_build_is_dropped() {
        let mut loads = PreviewLoads::default();
        let a = key("a.sav", &[]);
        let token = loads.start(a.clone(), AfterLoad::default());
        loads.cancel();
        assert!(!loads.is_pending());
        assert_eq!(loads.finish(&token, Some(&a)), Landed::Stale);
    }

    #[test]
    fn a_build_for_a_save_no_longer_picked_is_dropped() {
        let mut loads = PreviewLoads::default();
        let (a, b) = (key("a.sav", &[]), key("b.sav", &[]));
        let token = loads.start(a.clone(), AfterLoad::default());
        assert_eq!(loads.finish(&token, Some(&b)), Landed::Moved);
        assert!(!loads.is_pending());
        let token = loads.start(a.clone(), AfterLoad::default());
        assert_eq!(loads.finish(&token, None), Landed::Moved);
        // Another DATA file of the same save is another save.
        let token = loads.start(a.clone(), AfterLoad::default());
        let other_file = PreviewKey {
            file: Some(1),
            ..a.clone()
        };
        assert_eq!(loads.finish(&token, Some(&other_file)), Landed::Moved);
        // Another Mod stack for the same save still lands: the editor
        // keeps the assets of the stack it was last rebuilt for.
        let token = loads.start(a.clone(), AfterLoad::default());
        assert_eq!(
            loads.finish(&token, Some(&key("a.sav", &["mod"]))),
            Landed::Show(AfterLoad::default())
        );
    }
}
