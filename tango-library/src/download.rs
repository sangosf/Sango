//! Downloading one Sango package from the mod list, with progress, for
//! what needs a package this player doesn't have yet: a lobby opponent's
//! stack, a replay's.
//!
//! Only a URL mod list has packages to download; its list is the one
//! [`crate::mods::fetch_remote`] keeps in `<data>/mods/remote`. The
//! package is checked against the list's hash and its own manifest before
//! anything is written, so a failed, cut-off or cancelled download leaves
//! nothing a scan would pick up.

use crate::config::Config;
use crate::http::{self, Fetch, Http};
use crate::mods::{ModKey, Source};
use crate::storage::{self, Storage};
use tango_mods::index::Index;

/// A package version: the unit downloads are tracked by.
pub type VersionKey = ModKey;

/// Progress of one package download, in bytes.
#[derive(Debug, Clone, Copy)]
pub struct Progress {
    pub downloaded: u64,
    pub total: u64,
}

/// What a download is doing.
///
/// Owned by `App` rather than by a tab: the lobby and a replay both start
/// downloads, and several tabs show them.
#[derive(Debug, Clone, Copy)]
pub enum Download {
    Running(Progress),
    /// Kept after a failure so the UI can say so instead of going quiet.
    /// Replaced when the download is retried.
    Failed,
}

impl Download {
    /// Whole percent, once the server has said how big the package is.
    pub fn percent(&self) -> Option<u64> {
        match self {
            Download::Running(p) if p.total > 0 => Some(p.downloaded * 100 / p.total),
            _ => None,
        }
    }

    pub fn is_running(&self) -> bool {
        matches!(self, Download::Running(_))
    }

    /// Completed fraction for a progress bar, `None` until the size is
    /// known (and after a failure).
    pub fn fraction(&self) -> Option<f32> {
        match self {
            Download::Running(p) if p.total > 0 => Some(p.downloaded as f32 / p.total as f32),
            _ => None,
        }
    }
}

pub type Downloads = std::collections::HashMap<VersionKey, Download>;

/// How a download ended, short of an error.
#[derive(Debug)]
pub enum Outcome {
    Installed,
    /// `progress` asked to stop. Nothing was written.
    Cancelled,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the mod list isn't a URL, so there's nothing to download from")]
    NotRemote,
    #[error("{0} {1} isn't on the mod list")]
    NotListed(String, semver::Version),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Http(#[from] http::Error),
    #[error(transparent)]
    Package(#[from] tango_mods::Error),
    #[error("{0} {1}: the download is {2} instead")]
    WrongPackage(String, semver::Version, String),
}

/// Download `name` `version` from the mod list into `<data>/mods/remote`.
/// The list is refreshed first, so a package published since the last
/// look is found. `progress` returns false to cancel.
pub async fn download(
    http: &dyn Http,
    storage: &dyn Storage,
    config: &Config,
    name: &str,
    version: &semver::Version,
    progress: impl Fn(Progress) -> bool + crate::marker::WasmNotSend + crate::marker::WasmNotSync,
) -> Result<Outcome, Error> {
    let Source::Remote(url) = Source::from_setting(config) else {
        return Err(Error::NotRemote);
    };
    if let Err(e) = crate::mods::fetch_list(http, storage, config).await {
        log::warn!("mods: refreshing the list before a download: {e}");
    }
    let dir = crate::mods::remote_dir(config);
    let raw = storage.read(&dir.join(tango_mods::index::FILE_NAME))?;
    let index = Index::parse(&String::from_utf8_lossy(&raw))?;
    let entry = index
        .entries()
        .find(|(n, v, _)| n.as_str() == name && *v == version)
        .map(|(_, _, e)| e.clone())
        .ok_or_else(|| Error::NotListed(name.to_owned(), version.clone()))?;

    let package_url = entry.package_url(&url);
    let on_progress = move |downloaded, total| progress(Progress { downloaded, total });
    let fetched = http
        .get(http::Request {
            url: &package_url,
            if_none_match: None,
            max_len: entry.size,
            on_progress: Some(&on_progress),
        })
        .await?;
    let body = match fetched {
        Fetch::Cancelled => return Ok(Outcome::Cancelled),
        // Nothing sends a validator, so a 304 is the server misbehaving:
        // an empty body, which the check below refuses.
        Fetch::NotModified => Vec::new(),
        Fetch::Body { body, .. } => body,
    };
    entry.verify(&body)?;
    let (package, _) = tango_mods::package::read(std::io::Cursor::new(&body))?;
    let m = &package.manifest;
    if m.name != name || &m.version != version {
        return Err(Error::WrongPackage(name.to_owned(), version.clone(), m.label()));
    }
    let file = dir.join(format!("{name}-{version}.{}", tango_mods::package::EXTENSION));
    storage::write_atomic(storage, &file, &body)?;
    log::info!("mods: downloaded {name} {version} ({} bytes)", body.len());
    Ok(Outcome::Installed)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::test_support::Memory;
    use tango_mods::index::{Entry, Index};
    use tango_mods::Package;

    /// Serves fixed bodies by URL.
    struct Served(std::collections::HashMap<String, Vec<u8>>);
    impl Http for Served {
        fn get<'a>(&'a self, request: http::Request<'a>) -> http::GetFuture<'a> {
            let body = self.0.get(request.url).cloned();
            Box::pin(async move {
                let body = body.ok_or(http::Error::Status(404))?;
                if let Some(progress) = request.on_progress {
                    if !progress.call(body.len() as u64, body.len() as u64) {
                        return Ok(Fetch::Cancelled);
                    }
                }
                Ok(Fetch::Body { etag: None, body })
            })
        }
    }

    fn pack(name: &str) -> (Package, Vec<u8>) {
        let raw = format!(
            "format = 1\nkind = \"patch\"\nname = \"{name}\"\nversion = \"1.0.0\"\ntitle = \"{name}\"\ngames = [\"CRBE_00\"]\n[[changes]]\ntype = \"edit\"\nfile = \"arm9\"\noffset = 0\nbytes = \"00\"\n"
        );
        let package = Package::new(tango_mods::Manifest::parse(&raw).unwrap());
        let mut out = std::io::Cursor::new(Vec::new());
        tango_mods::package::write(&package, None, &mut out).unwrap();
        (package, out.into_inner())
    }

    #[tokio::test]
    async fn downloads_a_listed_package_and_nothing_else() {
        let (listed, listed_raw) = pack("listed");
        let mut index = Index::default();
        index.insert(
            "listed".into(),
            semver::Version::new(1, 0, 0),
            Entry::describe(&listed.manifest, "pkgs/listed-1.0.0.sangomod".into(), &listed_raw),
        );
        let (other, _) = pack("other");
        // Listed with the listed package's bytes: the download's own
        // manifest gives it away.
        index.insert(
            "swapped".into(),
            semver::Version::new(1, 0, 0),
            Entry::describe(&other.manifest, "pkgs/listed-1.0.0.sangomod".into(), &listed_raw),
        );
        let http = Served(
            [
                ("https://example.invalid/mods/index.json".to_owned(), index.to_json().into_bytes()),
                ("https://example.invalid/mods/pkgs/listed-1.0.0.sangomod".to_owned(), listed_raw.clone()),
            ]
            .into(),
        );
        let storage = Memory::default();
        let mut config = Config::with_data_path("/data".into());
        let v1 = semver::Version::new(1, 0, 0);

        // A local list has nowhere to download from.
        assert!(matches!(
            download(&http, &storage, &config, "listed", &v1, |_| true).await,
            Err(Error::NotRemote)
        ));

        config.mod_list = "https://example.invalid/mods/index.json".into();
        let file = crate::mods::remote_dir(&config).join("listed-1.0.0.sangomod");
        assert!(matches!(
            download(&http, &storage, &config, "listed", &v1, |_| false).await,
            Ok(Outcome::Cancelled)
        ));
        assert!(!storage.is_file(&file));
        assert!(matches!(
            download(&http, &storage, &config, "listed", &v1, |_| true).await,
            Ok(Outcome::Installed)
        ));
        assert_eq!(storage.read(&file).unwrap(), listed_raw);

        assert!(matches!(
            download(&http, &storage, &config, "missing", &v1, |_| true).await,
            Err(Error::NotListed(..))
        ));
        assert!(matches!(
            download(&http, &storage, &config, "swapped", &v1, |_| true).await,
            Err(Error::WrongPackage(..))
        ));
        assert!(!storage.is_file(&crate::mods::remote_dir(&config).join("swapped-1.0.0.sangomod")));
    }

    #[tokio::test]
    async fn a_package_at_a_full_address_comes_from_that_site() {
        let (hosted, hosted_raw) = pack("hosted");
        let mut index = Index::default();
        index.insert(
            "hosted".into(),
            semver::Version::new(1, 0, 0),
            Entry::describe(&hosted.manifest, "https://files.example.invalid/dl/hosted.sangomod".into(), &hosted_raw),
        );
        let http = Served(
            [
                ("https://example.invalid/mods/index.json".to_owned(), index.to_json().into_bytes()),
                ("https://files.example.invalid/dl/hosted.sangomod".to_owned(), hosted_raw.clone()),
            ]
            .into(),
        );
        let storage = Memory::default();
        let mut config = Config::with_data_path("/data".into());
        config.mod_list = "https://example.invalid/mods/index.json".into();
        let v1 = semver::Version::new(1, 0, 0);
        assert!(matches!(
            download(&http, &storage, &config, "hosted", &v1, |_| true).await,
            Ok(Outcome::Installed)
        ));
        let file = crate::mods::remote_dir(&config).join("hosted-1.0.0.sangomod");
        assert_eq!(storage.read(&file).unwrap(), hosted_raw);
    }
}
