use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

use openlogs_gamedata::{
    Fetch, FetchError, HttpFetch, Paced, Retry, Retrying, download_file, download_map_table,
};
use thiserror::Error;

/// wago.tools turns file downloads away (HTTP 429) after a few dozen quick ones.
const DOWNLOAD_GAP: Duration = Duration::from_secs(4);
/// Not relative to the working directory: npm runs the exports from `ui`.
const STORE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/game-files");

#[derive(Debug, Error)]
pub enum GameFileError {
    #[error(transparent)]
    Fetch(#[from] FetchError),
    #[error("the game file store failed: {0}")]
    Store(#[from] io::Error),
}

/// The files of one game build, each downloaded once and kept for later exports.
pub struct GameFiles<F> {
    fetch: F,
    build: String,
    dir: PathBuf,
}

impl<F: Fetch> GameFiles<F> {
    pub fn open(fetch: F, build: String, store: &Path) -> io::Result<Self> {
        let dir = store.join(&build);
        fs::create_dir_all(&dir)?;
        Ok(Self { fetch, build, dir })
    }

    pub fn build(&self) -> &str {
        &self.build
    }

    pub fn file(&self, id: u32) -> Result<Vec<u8>, GameFileError> {
        let path = self.dir.join(id.to_string());
        match fs::read(&path) {
            Err(err) if err.kind() == ErrorKind::NotFound => {
                let bytes = download_file(&self.fetch, id, &self.build)?;
                write_whole(&path, &bytes)?;
                Ok(bytes)
            }
            read => Ok(read?),
        }
    }

    pub fn map_table(&self) -> Result<Vec<u8>, FetchError> {
        download_map_table(&self.fetch, &self.build)
    }
}

pub fn store() -> &'static Path {
    Path::new(STORE)
}

pub fn slow_downloads() -> impl Fetch {
    Retrying {
        inner: Paced {
            inner: HttpFetch::for_bulk_data(),
            gap: DOWNLOAD_GAP,
        },
        retry: Retry::DOWNLOADS,
    }
}

/// Puts the file under its name only once it is complete.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let part = path.with_extension("part");
    fs::write(&part, bytes)?;
    fs::rename(&part, path)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// Answers with the URL it was asked for, after `failures` errors.
    #[derive(Default)]
    struct Site {
        failures: usize,
        asked: Mutex<usize>,
    }

    impl Fetch for &Site {
        fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
            let mut asked = self.asked.lock().unwrap();
            *asked += 1;
            if *asked <= self.failures {
                return Err(FetchError::Status {
                    url: url.to_string(),
                    code: 500,
                });
            }
            Ok(url.as_bytes().to_vec())
        }
    }

    fn open<'a>(site: &'a Site, build: &str, store: &Path) -> GameFiles<&'a Site> {
        GameFiles::open(site, build.to_string(), store).unwrap()
    }

    #[test]
    fn a_file_is_downloaded_once() {
        let (site, store) = (Site::default(), tempfile::tempdir().unwrap());

        let first = open(&site, "1.60.1", store.path()).file(7).unwrap();
        let second = open(&site, "1.60.1", store.path()).file(7).unwrap();

        assert_eq!(first, second);
        assert_eq!(*site.asked.lock().unwrap(), 1);
    }

    #[test]
    fn another_build_downloads_again() {
        let (site, store) = (Site::default(), tempfile::tempdir().unwrap());

        let old = open(&site, "1.60.1", store.path()).file(7).unwrap();
        let new = open(&site, "1.60.2", store.path()).file(7).unwrap();

        assert_ne!(old, new);
    }

    #[test]
    fn a_failed_download_leaves_nothing_behind() {
        let site = Site {
            failures: 1,
            ..Site::default()
        };
        let store = tempfile::tempdir().unwrap();
        let files = open(&site, "1.60.1", store.path());

        assert!(files.file(7).is_err());

        assert!(files.file(7).is_ok());
        assert_eq!(*site.asked.lock().unwrap(), 2);
    }
}
