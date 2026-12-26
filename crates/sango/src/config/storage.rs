//! Where the config lives and how it gets there: the platform folders
//! (never a Tango one), loading with a new setup's defaults, saving,
//! and the background [`Writer`].

use super::ds_display::new_ds_display;
use super::{Config, DsDisplay, DsLayoutKey};
use crate::platform::video::ds_layout;

/// The folder Sango keeps its config, cache and (on a fresh install)
/// data in, under each of the platform's per-user directories (see
/// [`config_dir`], [`cache_dir`] and [`default_data_path`]).
const DATA_DIR_NAME: &str = "Sango";
/// File name of the config within the platform config directory.
const FILE_NAME: &str = "config.json";

impl Config {
    /// Where the crash supervisor rotates its session logs.
    pub fn logs_path(&self) -> std::path::PathBuf {
        self.data_path.join("logs")
    }

    pub fn load_or_create() -> Self {
        let Some(path) = config_path() else {
            log::warn!("could not resolve config dir, using defaults");
            return Self::default();
        };
        let mut config = sango_library::config::load_json_or_create(crate::library::storage(), &path, Self::defaults);
        // Host locations aren't persisted (see `cache_dir`), so bind
        // them on every load rather than only on a fresh default.
        config.library.cache_dir = cache_dir();
        config.library.bundled_mods_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("mods")));
        config
    }

    /// Defaults with this platform's directories filled in.
    fn defaults() -> Self {
        let mut config = Self {
            library: sango_library::config::Config {
                cache_dir: cache_dir(),
                ..sango_library::config::Config::with_data_path(default_data_path())
            },
            ..Self::default()
        };
        // A new setup's screen sizing fits the monitor (fullscreen).
        config.ds_display = new_ds_display(crate::platform::primary_monitor_size());
        // And its UI scale suits the monitor's size (see the welcome
        // screen's picker to change it).
        if let Some(display) = crate::window::primary_display() {
            config.ui_scale = crate::window::auto_ui_scale(&display);
            log::info!("first launch: UI scale {}%", (config.ui_scale * 100.0).round());
        }
        if config.ds_display.sizing == ds_layout::Sizing::Custom {
            config.ds_custom_top = format!("{}", config.ds_display.custom_top);
            config.ds_custom_bottom = format!("{}", config.ds_display.custom_bottom);
        }
        config
    }

    /// A configuration's screen settings as a new setup has them, on a
    /// monitor of `monitor` (physical pixels): what the screens editor's
    /// Reset goes back to.
    pub fn default_display(key: DsLayoutKey, monitor: Option<(u32, u32)>) -> DsDisplay {
        let config = Self {
            ds_display: new_ds_display(monitor),
            ..Self::default()
        };
        config.display(key)
    }

    pub fn save(&self) -> std::io::Result<()> {
        let Some(path) = config_path() else {
            return Err(std::io::Error::other("no config dir"));
        };
        sango_library::config::save_json(crate::library::storage(), &path, self)
    }
}

/// Debounced background writer for [`Config`]. The UI thread queues a
/// snapshot on every change ([`write`](Self::write)); a dedicated thread
/// coalesces bursts down to the newest snapshot and does the disk write,
/// so rapid selection changes cost one write and the render thread never
/// blocks on I/O. All writes happen on the one thread, so an older
/// snapshot can never land after a newer one.
pub struct Writer {
    tx: Option<std::sync::mpsc::Sender<Config>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Writer {
    pub fn new() -> Self {
        let (tx, rx) = std::sync::mpsc::channel::<Config>();
        let thread = std::thread::Builder::new()
            .name("config-writer".to_string())
            .spawn(move || {
                while let Ok(mut config) = rx.recv() {
                    // Coalesce a burst into its newest snapshot.
                    while let Ok(newer) = rx.try_recv() {
                        config = newer;
                    }
                    if let Err(e) = config.save() {
                        log::error!("failed to save config: {e}");
                    }
                }
            })
            .expect("spawn config writer");
        Self {
            tx: Some(tx),
            thread: Some(thread),
        }
    }

    pub fn write(&self, config: Config) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(config);
        }
    }

    /// Drain the queue and stop the thread — called before exit so the
    /// final write (window geometry, last selection) is on disk before
    /// the process ends. Idempotent; `write` after `flush` is a no-op.
    pub fn flush(&mut self) {
        self.tx = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.flush();
    }
}

/// The platform config directory Sango stores `config.json` under:
/// `%APPDATA%\Sango` on Windows, `~/.config/Sango` on Linux and
/// `~/Library/Application Support/Sango` on macOS. `None` only when the
/// OS user-dirs lookup fails, the same degraded case
/// [`Config::load_or_create`] already tolerates.
pub fn config_dir() -> Option<std::path::PathBuf> {
    directories_next::BaseDirs::new().map(|b| b.config_dir().join(DATA_DIR_NAME))
}

/// The platform cache directory (`%LOCALAPPDATA%\Sango` on Windows,
/// `~/.cache/Sango` on Linux, `~/Library/Caches/Sango` on macOS) for
/// derived data the app can always recompute.
fn cache_dir() -> Option<std::path::PathBuf> {
    directories_next::BaseDirs::new().map(|b| b.cache_dir().join(DATA_DIR_NAME))
}

/// Where a fresh install puts its data: `%APPDATA%\Sango` on Windows,
/// `~/.local/share/Sango` (`$XDG_DATA_HOME`) on Linux and
/// `~/Library/Application Support/Sango` on macOS. An existing config
/// keeps the `data_path` it saved, so this only picks a new install's
/// folder. Falls back to `./sango-data` if the lookup fails, so the app
/// still runs in degraded form rather than panicking.
fn default_data_path() -> std::path::PathBuf {
    directories_next::BaseDirs::new()
        .map(|b| b.data_dir().join(DATA_DIR_NAME))
        .unwrap_or_else(|| std::path::PathBuf::from("./sango-data"))
}

fn config_path() -> Option<std::path::PathBuf> {
    config_dir().map(|d| d.join(FILE_NAME))
}
