//! Self-updater.
//!
//! Lifecycle:
//!
//!   1. Query GitHub for the latest tango release.
//!   2. If newer than the current build, stream the platform's
//!      installer asset to `<data>/updater/incomplete`.
//!   3. On clean download, rename → `pending.<ext>`.
//!   4. Next launch (or "Update Now" button) renames pending →
//!      `in_progress.<ext>` and runs it. The rename is a poison
//!      flag so a busted installer doesn't get re-run on the
//!      following launch.
//!   5. The installer replaces the current binary; we exit.
//!
//! The `path` passed to [`Updater::new`] is the cache dir for
//! step (2)/(3)/(4) files — `config.data_path/updater`.

use crate::config;
use futures::StreamExt;
use tokio::io::AsyncWriteExt;

// `per_page` trims the cache-miss response; 10 is plenty, since we
// only ever act on the newest release we can run (the page would have
// to be all-prereleases-newer-than-latest-stable to hide anything
// from a stable-channel user, and then only until the next stable).
/// Off until Sango has a release feed of its own: the URL below is
/// upstream Tango's, so updating would replace Sango with Tango. While
/// false the updater never starts and a downloaded installer is never
/// run; Settings still shows the setting, saying this build doesn't
/// update, and About shows no updater status.
pub const AVAILABLE: bool = false;

const GITHUB_RELEASES_URL: &str = "https://api.github.com/repos/tangobattle/tango/releases?per_page=10";

/// Debug tab: About and the update pop-up show a made-up update, one
/// patch version ahead of this build. Nothing is downloaded, and Update
/// now does nothing. Off at every launch.
static FAKE_UPDATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn fake_update_on() -> bool {
    FAKE_UPDATE.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_fake_update(on: bool) {
    FAKE_UPDATE.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The made-up update the Debug tab shows.
pub fn fake_release() -> Release {
    let mut version: semver::Version = env!("CARGO_PKG_VERSION").parse().unwrap();
    version.patch += 1;
    version.pre = semver::Prerelease::EMPTY;
    Release {
        version,
        info: "A made-up update from the Debug tab, to see how one looks.\n\nNothing is downloaded or installed."
            .to_owned(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: semver::Version,
    pub info: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// Either we haven't queried yet (`release: None`) or we
    /// queried and the latest is what we're running
    /// (`release: Some(...)`).
    UpToDate {
        release: Option<Option<Release>>,
    },
    UpdateAvailable {
        release: Release,
    },
    Downloading {
        release: Release,
        current: u64,
        total: u64,
    },
    ReadyToUpdate {
        release: Release,
    },
}

#[derive(serde::Deserialize)]
struct GithubReleaseAssetInfo {
    name: String,
    browser_download_url: String,
}

#[derive(serde::Deserialize)]
struct GithubReleaseInfo {
    tag_name: String,
    assets: Vec<GithubReleaseAssetInfo>,
    body: String,
    prerelease: bool,
}

fn is_target_installer(s: &str) -> bool {
    if cfg!(target_os = "macos") {
        s.ends_with("-macos.dmg")
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        s.ends_with("-x86_64-windows.exe")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        s.ends_with("-x86_64-linux.AppImage")
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        s.ends_with("-aarch64-linux.AppImage")
    } else {
        false
    }
}

const INCOMPLETE_FILENAME: &str = "incomplete";

#[cfg(target_os = "windows")]
const PENDING_FILENAME: &str = "pending.exe";
#[cfg(target_os = "windows")]
const IN_PROGRESS_FILENAME: &str = "in_progress.exe";

#[cfg(target_os = "macos")]
const PENDING_FILENAME: &str = "pending.dmg";
#[cfg(target_os = "macos")]
const IN_PROGRESS_FILENAME: &str = "in_progress.dmg";

#[cfg(target_os = "linux")]
const PENDING_FILENAME: &str = "pending.AppImage";
#[cfg(target_os = "linux")]
const IN_PROGRESS_FILENAME: &str = "in_progress.AppImage";

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
const PENDING_FILENAME: &str = "pending.bin";
#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
const IN_PROGRESS_FILENAME: &str = "in_progress.bin";

#[cfg(target_os = "windows")]
fn do_update(path: &std::path::Path) {
    // Detach so closing tango's process doesn't take the
    // installer down with it.
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x00000008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x00000200;
    let _ = std::process::Command::new(path)
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn();
    std::process::exit(0);
}

#[cfg(not(target_os = "windows"))]
fn do_update(path: &std::path::Path) {
    // No automated hand-off outside Windows (it would take macOS
    // CFBundle + Linux execve gymnastics). Open the downloaded
    // asset and let the user finish manually rather than fail
    // silently.
    let _ = open::that(path);
    std::process::exit(0);
}

/// Whether a release at `version` is nothing to update to for a build
/// that has `have`: the same version, or an older one. Only a newer
/// release is ever offered, so a test build ahead of the latest
/// release is never taken back to it.
fn has_latest(version: &semver::Version, have: &semver::Version) -> bool {
    version <= have
}

pub struct Updater {
    path: std::path::PathBuf,
    releases_url: String,
    current_version: semver::Version,
    allow_prerelease_upgrades: bool,
    status: std::sync::Arc<tokio::sync::Mutex<Status>>,
    cancellation_token: Option<tokio_util::sync::CancellationToken>,
}

impl Updater {
    /// `path` is the cache directory (downloads land inside).
    /// `allow_prerelease_upgrades` is sampled once at start —
    /// changes via Settings take effect on next launch.
    pub fn new(path: &std::path::Path, allow_prerelease_upgrades: bool) -> Self {
        let current_version: semver::Version = env!("CARGO_PKG_VERSION").parse().unwrap();
        Self::with_source(path, GITHUB_RELEASES_URL, current_version, allow_prerelease_upgrades)
    }

    /// The updater for any release list and running version. Only
    /// [`Updater::new`] (and the tests) call it.
    fn with_source(
        path: &std::path::Path,
        releases_url: &str,
        current_version: semver::Version,
        allow_prerelease_upgrades: bool,
    ) -> Self {
        Self {
            path: path.to_owned(),
            releases_url: releases_url.to_owned(),
            current_version,
            allow_prerelease_upgrades,
            status: std::sync::Arc::new(tokio::sync::Mutex::new(Status::UpToDate { release: None })),
            cancellation_token: None,
        }
    }

    /// If a previous session left a `pending.<ext>` installer in
    /// the cache, rename it (poison flag) and execute it. Exits
    /// the process on success. Safe no-op when nothing pending.
    pub fn finish_update(&self) {
        let pending_path = self.path.join(PENDING_FILENAME);
        if std::fs::metadata(&pending_path).is_ok() {
            let new_path = self.path.join(IN_PROGRESS_FILENAME);
            if std::fs::rename(&pending_path, &new_path).is_ok() {
                do_update(&new_path);
            }
        }
    }

    /// Throws away a downloaded installer, whole or partial, so turning
    /// automatic updates off also cancels one waiting for the next start.
    pub fn discard_downloads(&self) {
        for name in [PENDING_FILENAME, INCOMPLETE_FILENAME, IN_PROGRESS_FILENAME] {
            let _ = std::fs::remove_file(self.path.join(name));
        }
    }

    pub fn status_blocking(&self) -> Status {
        self.status.blocking_lock().clone()
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if enabled {
            self.start();
        } else {
            self.stop();
            self.discard_downloads();
            // The task holds the lock only between awaits, never across
            // one, so this waits at most for one assignment. Not
            // `blocking_lock`, which panics on a runtime thread.
            loop {
                if let Ok(mut status) = self.status.try_lock() {
                    *status = Status::UpToDate { release: None };
                    break;
                }
                std::thread::yield_now();
            }
        }
    }

    fn start(&mut self) {
        if self.cancellation_token.is_some() {
            return;
        }

        // Clean up stale crash artifacts; attempt any pending
        // update again in case a previous session was killed
        // between rename and exec.
        let _ = std::fs::remove_file(self.path.join(INCOMPLETE_FILENAME));
        let _ = std::fs::remove_file(self.path.join(IN_PROGRESS_FILENAME));
        self.finish_update();

        let cancellation_token = tokio_util::sync::CancellationToken::new();
        let captured = cancellation_token.clone();
        let status = self.status.clone();
        let path = self.path.clone();
        let current_version = self.current_version.clone();
        let allow_prerelease = self.allow_prerelease_upgrades;
        let releases_url = self.releases_url.clone();

        let cancelled = cancellation_token.clone();
        tokio::task::spawn(async move {
            // ETag of the last poll we fully processed. GitHub honors
            // If-None-Match with a 304 (which doesn't count against
            // the rate limit either), so the steady-state check costs
            // a header exchange instead of the whole release list.
            // In-memory only: a fresh launch does one full fetch to
            // repopulate status, which is what we want anyway.
            let mut etag: Option<String> = None;
            'l: loop {
                let res = async {
                    let client = reqwest::Client::new();
                    let resp = tokio::time::timeout(std::time::Duration::from_secs(30), async {
                        let mut req = client.get(&releases_url).header("User-Agent", "sango");
                        if let Some(etag) = etag.as_deref() {
                            req = req.header("If-None-Match", etag);
                        }
                        Ok::<_, anyhow::Error>(req.send().await?)
                    })
                    .await??;

                    // Nothing has changed since the last pass we fully
                    // completed — including asset uploads, which are
                    // part of the response body the ETag validates.
                    if resp.status() == reqwest::StatusCode::NOT_MODIFIED {
                        return Ok(());
                    }
                    let resp = resp.error_for_status()?;

                    let new_etag = resp
                        .headers()
                        .get(reqwest::header::ETAG)
                        .and_then(|v| v.to_str().ok())
                        .map(|s| s.to_owned());
                    let releases = tokio::time::timeout(
                        std::time::Duration::from_secs(30),
                        resp.json::<Vec<GithubReleaseInfo>>(),
                    )
                    .await??;
                    etag = new_etag;

                    // Pick the highest semver among non-prerelease
                    // (or all, if the user opted in).
                    let Some((version, info)) = releases
                        .into_iter()
                        .flat_map(|r| {
                            if !r.tag_name.starts_with('v') {
                                return None;
                            }
                            let v: semver::Version = r.tag_name[1..].parse().ok()?;
                            if !allow_prerelease && (r.prerelease || !v.pre.is_empty()) {
                                return None;
                            }
                            Some((v, r))
                        })
                        .max_by_key(|(v, _)| v.clone())
                    else {
                        anyhow::bail!("no releases found");
                    };

                    let release = Release {
                        version: version.clone(),
                        info: info.body.clone(),
                    };

                    // Skip if we already know about this one.
                    {
                        let mut g = status.lock().await;
                        match &*g {
                            Status::UpToDate { .. } => {
                                if has_latest(&version, &current_version) {
                                    *g = Status::UpToDate {
                                        release: Some(if version == current_version {
                                            Some(release.clone())
                                        } else {
                                            None
                                        }),
                                    };
                                    return Ok(());
                                }
                            }
                            Status::ReadyToUpdate { release: r } => {
                                if has_latest(&version, &r.version) {
                                    return Ok(());
                                }
                            }
                            _ => {}
                        }
                    }

                    // Find platform installer asset.
                    let Some(asset) = info.assets.into_iter().find(|a| is_target_installer(&a.name)) else {
                        log::info!("release {version} has no asset for this target");
                        return Ok(());
                    };

                    *status.lock().await = Status::UpdateAvailable {
                        release: release.clone(),
                    };

                    // Stream the download into `incomplete`,
                    // updating the progress status as we go.
                    let resp = tokio::time::timeout(
                        std::time::Duration::from_secs(30),
                        reqwest::get(&asset.browser_download_url),
                    )
                    .await??;
                    let total = resp.content_length().unwrap_or(0);
                    let mut current = 0u64;
                    let incomplete_path = path.join(INCOMPLETE_FILENAME);
                    {
                        let mut f = tokio::fs::File::create(&incomplete_path).await?;
                        let mut stream = resp.bytes_stream();
                        while let Some(chunk) =
                            tokio::time::timeout(std::time::Duration::from_secs(30), stream.next()).await?
                        {
                            let chunk = chunk?;
                            f.write_all(&chunk).await?;
                            current += chunk.len() as u64;
                            *status.lock().await = Status::Downloading {
                                release: release.clone(),
                                current,
                                total,
                            };
                        }
                    }
                    // Turned off mid-download: keep nothing.
                    if cancelled.is_cancelled() {
                        let _ = std::fs::remove_file(&incomplete_path);
                        return Ok(());
                    }
                    std::fs::rename(incomplete_path, path.join(PENDING_FILENAME))?;
                    *status.lock().await = Status::ReadyToUpdate { release };
                    Ok::<(), anyhow::Error>(())
                }
                .await;
                if let Err(e) = res {
                    log::warn!("updater failed: {e:?}");
                    // A pass that died partway (e.g. mid-download)
                    // must not be skipped by a 304 next cycle.
                    etag = None;
                }

                tokio::select! {
                    _ = tokio::time::sleep(std::time::Duration::from_secs(30 * 60)) => {}
                    _ = captured.cancelled() => { break 'l; }
                }
            }

            // On cancel: clean up the half-download so we don't
            // leak it across runs. Pending stays — the user may
            // still want to apply it on next launch.
            let _ = std::fs::remove_file(path.join(INCOMPLETE_FILENAME));
        });
        self.cancellation_token = Some(cancellation_token);
    }

    fn stop(&mut self) {
        if let Some(t) = self.cancellation_token.take() {
            t.cancel();
        }
    }
}

impl Drop for Updater {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Convenience: where the updater cache lives for a given
/// config. Used by both `Updater::new` and any UI that needs
/// to show the user where the downloads are.
pub fn updater_cache_dir(config: &config::Config) -> std::path::PathBuf {
    config.data_path.join("updater")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    const INSTALLER: &[u8] = b"not really an installer";

    /// An empty cache directory of its own, removed when dropped.
    struct CacheDir(std::path::PathBuf);

    impl CacheDir {
        fn new() -> Self {
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let path = std::env::temp_dir().join(format!("sango-updater-test-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for CacheDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A release list and one installer served from 127.0.0.1, standing in
    /// for GitHub. Returns the list's URL and a count of installer
    /// downloads.
    fn serve(releases: &[(&str, bool)]) -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let list = serde_json::Value::Array(
            releases
                .iter()
                .map(|(tag, prerelease)| {
                    serde_json::json!({
                        "tag_name": tag,
                        "body": format!("notes for {tag}"),
                        "prerelease": prerelease,
                        "assets": [{
                            "name": "sango-x86_64-windows.exe",
                            "browser_download_url": format!("{base}/{tag}/sango-x86_64-windows.exe"),
                        }],
                    })
                })
                .collect(),
        )
        .to_string();
        let downloads = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = downloads.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                if reader.read_line(&mut request_line).is_err() {
                    continue;
                }
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_err() || line == "\r\n" || line.is_empty() {
                        break;
                    }
                }
                let path = request_line.split(' ').nth(1).unwrap_or("").to_owned();
                let (content_type, body) = if path == "/releases" {
                    ("application/json", list.clone().into_bytes())
                } else {
                    counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    ("application/octet-stream", INSTALLER.to_vec())
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body);
            }
        });
        (format!("{base}/releases"), downloads)
    }

    /// Runs the updater against `releases` as `current` and waits until
    /// it has decided: an installer is ready, or the first pass ended.
    async fn check(current: &str, releases: &[(&str, bool)]) -> (Status, CacheDir, usize) {
        let dir = CacheDir::new();
        let (url, downloads) = serve(releases);
        let mut updater = Updater::with_source(dir.path(), &url, current.parse().unwrap(), false);
        updater.set_enabled(true);
        let mut status = Status::UpToDate { release: None };
        for _ in 0..200 {
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            status = updater.status.lock().await.clone();
            if matches!(status, Status::ReadyToUpdate { .. } | Status::UpToDate { release: Some(_) }) {
                break;
            }
        }
        // Stopped the way quitting stops it, which keeps a download.
        drop(updater);
        let downloads = downloads.load(std::sync::atomic::Ordering::SeqCst);
        (status, dir, downloads)
    }

    #[test]
    fn only_newer_versions_count() {
        let v = |s: &str| s.parse::<semver::Version>().unwrap();
        assert!(!has_latest(&v("1.0.1"), &v("1.0.0")));
        assert!(has_latest(&v("1.0.0"), &v("1.0.0")));
        assert!(has_latest(&v("1.0.0"), &v("1.0.1-dev")));
        assert!(has_latest(&v("1.0.0-rc.1"), &v("1.0.0")));
        assert!(!has_latest(&v("1.0.0"), &v("1.0.0-rc.1")));
    }

    #[tokio::test]
    async fn newer_release_is_downloaded() {
        let (status, dir, downloads) = check("1.0.0", &[("v1.0.1", false), ("v1.0.0", false), ("v0.9.0", false)]).await;
        let Status::ReadyToUpdate { release } = status else {
            panic!("expected an update, got {status:?}");
        };
        assert_eq!(release.version, "1.0.1".parse().unwrap());
        assert_eq!(release.info, "notes for v1.0.1");
        assert_eq!(downloads, 1);
        assert_eq!(std::fs::read(dir.path().join(PENDING_FILENAME)).unwrap(), INSTALLER);
        assert!(!dir.path().join(INCOMPLETE_FILENAME).exists());
    }

    #[tokio::test]
    async fn older_release_is_ignored() {
        let (status, dir, downloads) = check("1.0.1-dev", &[("v1.0.0", false)]).await;
        assert_eq!(status, Status::UpToDate { release: Some(None) });
        assert_eq!(downloads, 0);
        assert!(!dir.path().join(PENDING_FILENAME).exists());
    }

    #[tokio::test]
    async fn same_release_is_up_to_date() {
        let (status, dir, downloads) = check("1.0.0", &[("v1.0.0", false), ("v0.9.0", false)]).await;
        let Status::UpToDate { release: Some(Some(release)) } = status else {
            panic!("expected up to date, got {status:?}");
        };
        assert_eq!(release.version, "1.0.0".parse().unwrap());
        assert_eq!(downloads, 0);
        assert!(!dir.path().join(PENDING_FILENAME).exists());
    }

    #[tokio::test]
    async fn turning_off_discards_the_download() {
        let dir = CacheDir::new();
        let (url, _) = serve(&[("v1.0.1", false)]);
        let mut updater = Updater::with_source(dir.path(), &url, "1.0.0".parse().unwrap(), false);
        updater.set_enabled(true);
        for _ in 0..200 {
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
            if matches!(*updater.status.lock().await, Status::ReadyToUpdate { .. }) {
                break;
            }
        }
        assert!(dir.path().join(PENDING_FILENAME).exists());
        updater.set_enabled(false);
        assert!(!dir.path().join(PENDING_FILENAME).exists());
        assert_eq!(updater.status.lock().await.clone(), Status::UpToDate { release: None });
    }

    #[tokio::test]
    async fn prerelease_is_not_offered() {
        let (status, _dir, downloads) = check("1.0.0", &[("v1.0.1-rc.1", true), ("v1.0.0", false)]).await;
        assert!(matches!(status, Status::UpToDate { release: Some(Some(_)) }), "{status:?}");
        assert_eq!(downloads, 0);
    }
}
