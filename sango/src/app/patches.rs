//! Package downloads and Mods and Patches tab actions.

use super::desktop::{open_path, reveal_path};
use super::{App, Message, RescanFollowup};
use crate::library::download;
use crate::tabs;

impl App {
    pub(super) fn update_patches(&mut self, msg: tabs::patches::Message) -> iced::Task<Message> {
        let Some(effect) = self.patches.update(msg) else {
            return iced::Task::none();
        };
        use tabs::patches::Effect as E;
        match effect {
            E::OpenPath(s) => open_path(s),
            E::RevealPath(p) => reveal_path(p),
            // A rescan reads the mod list again, fetching a remote one.
            E::Reload => self.rescan_off_thread(RescanFollowup::ForceRebuildLoaded),
            E::Rescan => {
                // ForceRebuildLoaded, not Refresh: the selection tuple
                // is unchanged by an install, so `refresh_loaded` would
                // take its early-return and leave the Play tab showing
                // the game unpatched.
                let followup = if self.replay_controller.has_pending() {
                    RescanFollowup::RetryPendingWatch
                } else {
                    RescanFollowup::ForceRebuildLoaded
                };
                self.rescan_off_thread(followup)
            }
            E::InstallFailed => {
                // Don't leave a replay queued behind a download that
                // isn't coming.
                self.replay_controller.cancel_pending();
                iced::Task::none()
            }
            E::SettleMakeScroll => tabs::make_patch::settle_scroll(),
            E::PickRoms => iced::Task::perform(
                async move {
                    let picked = rfd::AsyncFileDialog::new()
                        .add_filter("DS ROM", &["nds"])
                        .pick_files()
                        .await
                        .unwrap_or_default();
                    picked
                        .into_iter()
                        .map(|h| {
                            let path = h.path().to_path_buf();
                            let mut header = [0u8; 0x200];
                            let game = std::fs::File::open(&path)
                                .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut header))
                                .ok()
                                .and_then(|()| crate::library::mod_maker::identify(&header));
                            (path, game)
                        })
                        .collect::<Vec<_>>()
                },
                |picked| Message::Patches(tabs::patches::Message::Make(tabs::make_patch::Message::RomsPicked(picked))),
            ),
            E::MakePackage(request) => {
                let scanners = self.scanners.clone();
                let config = self.config.clone();
                iced::Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let lang = config.language.clone();
                            crate::library::mod_maker::make(
                                crate::library::storage(),
                                &scanners.roms,
                                &config,
                                &lang,
                                &request,
                            )
                            .map_err(|e| tabs::make_patch::error_text(&lang, &e))
                        })
                        .await
                        .unwrap_or_else(|e| Err(e.to_string()))
                    },
                    |result| Message::Patches(tabs::patches::Message::Make(tabs::make_patch::Message::Saved(result))),
                )
            }
            E::ToggleFavorite(name) => {
                if !self.config.favorite_patches.remove(&name) {
                    self.config.favorite_patches.insert(name);
                }
                self.persist_config();
                iced::Task::none()
            }
        }
    }

    /// Download one package version from the mod list, reporting byte
    /// progress as it goes.
    ///
    /// Progress and the terminal result travel down one channel, so the
    /// stream ends exactly when the download does — no polling and no
    /// separate completion signal to keep in sync.
    pub(super) fn install_package(&mut self, key: download::VersionKey) -> iced::Task<Message> {
        self.downloads.start(key, &self.config).map(Message::Download)
    }

    pub(super) fn cancel_download(&mut self, key: download::VersionKey) -> iced::Task<Message> {
        self.downloads.cancel(&key);
        self.replay_controller.cancel_pending();
        iced::Task::none()
    }
}
