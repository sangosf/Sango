//! Downloading one Sango package from the mod list, with progress, for
//! what needs a package this player doesn't have yet: a lobby opponent's
//! stack, a replay's.
//!
//! Only a web mod list (Sango's main one, or the player's when it is a
//! URL) has packages to download; each is kept as
//! [`crate::mods::fetch_remote`] leaves it, in its own folder. The
//! package is checked against the list's hash and its own manifest before
//! anything is written, so a failed, cut-off or cancelled download leaves
//! nothing a scan would pick up.

use crate::config::Config;
use crate::http::{self, Fetch, Http};
use crate::mods::ModKey;
use crate::storage::{self, Storage};
use sango_mods::index::Index;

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
    #[error("there's no mod list on the web to download from")]
    NotRemote,
    #[error("{0} {1} isn't on the mod list")]
    NotListed(String, semver::Version),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Http(#[from] http::Error),
    #[error(transparent)]
    Package(#[from] sango_mods::Error),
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
    progress: impl Fn(Progress) -> bool + Send + Sync,
) -> Result<Outcome, Error> {
    let remotes = crate::mods::remotes(config);
    if remotes.is_empty() {
        return Err(Error::NotRemote);
    }
    if let Err(e) = crate::mods::fetch_list(http, storage, config).await {
        log::warn!("mods: refreshing the list before a download: {e}");
    }
    let (remote, entry) = remotes
        .iter()
        .find_map(|remote| {
            let raw = storage.read(&remote.dir.join(sango_mods::index::FILE_NAME)).ok()?;
            let index = Index::parse(&String::from_utf8_lossy(&raw)).ok()?;
            let entry = index
                .entries()
                .find(|(n, v, _)| n.as_str() == name && *v == version)
                .map(|(_, _, e)| e.clone())?;
            Some((remote.clone(), entry))
        })
        .ok_or_else(|| Error::NotListed(name.to_owned(), version.clone()))?;
    let dir = remote.dir;

    let package_url = entry.package_url(&remote.url);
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
    let (package, _) = sango_mods::package::read(std::io::Cursor::new(&body))?;
    let m = &package.manifest;
    if m.name != name || &m.version != version {
        return Err(Error::WrongPackage(name.to_owned(), version.clone(), m.label()));
    }
    let file = dir.join(format!("{name}-{version}.{}", sango_mods::package::EXTENSION));
    storage::write_atomic(storage, &file, &body)?;
    log::info!("mods: downloaded {name} {version} ({} bytes)", body.len());
    Ok(Outcome::Installed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::Memory;
    use sango_mods::index::{Entry, Index};
    use sango_mods::Package;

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
        let package = Package::new(sango_mods::Manifest::parse(&raw).unwrap());
        let mut out = std::io::Cursor::new(Vec::new());
        sango_mods::package::write(&package, None, &mut out).unwrap();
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
        config.main_mod_list = "off".into();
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
        config.main_mod_list = "off".into();
        config.mod_list = "https://example.invalid/mods/index.json".into();
        let v1 = semver::Version::new(1, 0, 0);
        assert!(matches!(
            download(&http, &storage, &config, "hosted", &v1, |_| true).await,
            Ok(Outcome::Installed)
        ));
        let file = crate::mods::remote_dir(&config).join("hosted-1.0.0.sangomod");
        assert_eq!(storage.read(&file).unwrap(), hosted_raw);
    }

    /// A package made with `title`, so two builds of one version differ.
    fn pack_as(name: &str, version: &str, title: &str) -> Vec<u8> {
        let raw = format!(
            "format = 1\nkind = \"patch\"\nname = \"{name}\"\nversion = \"{version}\"\ntitle = \"{title}\"\ngames = [\"CRBE_00\"]\n[[changes]]\ntype = \"edit\"\nfile = \"arm9\"\noffset = 0\nbytes = \"00\"\n"
        );
        let package = Package::new(sango_mods::Manifest::parse(&raw).unwrap());
        let mut out = std::io::Cursor::new(Vec::new());
        sango_mods::package::write(&package, None, &mut out).unwrap();
        out.into_inner()
    }

    #[tokio::test]
    async fn authors_publish_their_own_versions_through_the_main_list() {
        const MAIN: &str = "https://main.example.invalid/mods/index.json";
        const AUTHOR: &str = "https://author.example.invalid/sango/p.json";
        let main = format!(r#"{{"format":1,"sources":{{"p":"{AUTHOR}"}}}}"#);
        let author_list = |versions: &[(&str, &[u8])]| {
            let mut index = Index::default();
            for (v, raw) in versions {
                let (package, _) = sango_mods::package::read(std::io::Cursor::new(raw)).unwrap();
                index.insert("p".into(), semver::Version::parse(v).unwrap(), Entry::describe(&package.manifest, format!("p-{v}.sangomod"), raw));
            }
            // A name the main list didn't hand this author.
            let other = pack_as("q", "1.0.0", "q");
            let (q, _) = sango_mods::package::read(std::io::Cursor::new(&other)).unwrap();
            index.insert("q".into(), semver::Version::new(1, 0, 0), Entry::describe(&q.manifest, "q-1.0.0.sangomod".into(), &other));
            index.to_json().into_bytes()
        };
        let serve = |author: Vec<u8>, files: &[(&str, &[u8])]| {
            let mut served: std::collections::HashMap<String, Vec<u8>> =
                [(MAIN.to_owned(), main.clone().into_bytes()), (AUTHOR.to_owned(), author)].into();
            for (name, raw) in files {
                served.insert(format!("https://author.example.invalid/sango/{name}"), raw.to_vec());
            }
            Served(served)
        };
        let _turn = crate::mods::SCAN_TURN.lock().unwrap_or_else(|e| e.into_inner());
        let storage = Memory::default();
        let mut config = Config::with_data_path("/data".into());
        config.main_mod_list = MAIN.into();
        let dir = config.mods_path().join("sango");
        let v1 = semver::Version::new(1, 0, 0);
        let v11 = semver::Version::new(1, 1, 0);

        // The author publishes 1.0.0.
        let p1 = pack_as("p", "1.0.0", "first");
        let http = serve(author_list(&[("1.0.0", &p1)]), &[("p-1.0.0.sangomod", &p1)]);
        crate::mods::fetch_remote(&http, &storage, &config).await.unwrap();
        assert!(!storage.is_file(&dir.join("p-1.0.0.sangomod")), "only when asked for");
        assert!(matches!(download(&http, &storage, &config, "p", &v1, |_| true).await, Ok(Outcome::Installed)));
        assert_eq!(storage.read(&dir.join("p-1.0.0.sangomod")).unwrap(), p1);
        assert!(!storage.is_file(&dir.join("q-1.0.0.sangomod")), "only the name the main list gave");

        // Then swaps 1.0.0 for another file and adds 1.1.0: the swap is
        // refused, the copy here stays, the new version comes in.
        let p1b = pack_as("p", "1.0.0", "swapped");
        let p11 = pack_as("p", "1.1.0", "second");
        let http = serve(
            author_list(&[("1.0.0", &p1b), ("1.1.0", &p11)]),
            &[("p-1.0.0.sangomod", &p1b), ("p-1.1.0.sangomod", &p11)],
        );
        assert!(matches!(download(&http, &storage, &config, "p", &v11, |_| true).await, Ok(Outcome::Installed)));
        assert_eq!(storage.read(&dir.join("p-1.0.0.sangomod")).unwrap(), p1, "a published version never changes");
        assert_eq!(storage.read(&dir.join("p-1.1.0.sangomod")).unwrap(), p11);
        let merged = Index::parse(&String::from_utf8_lossy(&storage.read(&dir.join("index.json")).unwrap())).unwrap();
        let listed: Vec<_> = merged.entries().map(|(n, v, _)| format!("{n} {v}")).collect();
        assert_eq!(listed, vec!["p 1.1.0"]);

        // The swapped file isn't offered for download either.
        assert!(matches!(
            download(&http, &storage, &config, "p", &v1, |_| true).await,
            Err(Error::NotListed(..))
        ));

        // The author takes everything down: what was downloaded stays.
        let http = serve(author_list(&[]), &[]);
        crate::mods::fetch_remote(&http, &storage, &config).await.unwrap();
        let listing = crate::storage::Listing::new(
            storage
                .0
                .lock()
                .unwrap()
                .iter()
                .filter(|(p, _)| p.starts_with(config.mods_path()))
                .map(|(path, data)| crate::storage::Entry { path: path.clone(), len: data.len() as u64, modified: None })
                .collect(),
        );
        crate::mods::scan(&storage, &config, &listing);
        assert_eq!(crate::mods::find("p", &v1).unwrap().manifest.title, "first");
        assert!(crate::mods::find("p", &v11).is_some());
    }
}
