use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

use openlogs_gamedata::{
    Fetch, FetchError, HttpFetch, LiquidKind, Paced, Retry, Retrying, download_file,
    download_map_table, download_table, liquid_kinds,
};
use thiserror::Error;

use crate::out_dir::write_whole;

/// wago.tools turns file downloads away (HTTP 429) after a few dozen quick ones.
const DOWNLOAD_GAP: Duration = Duration::from_secs(4);
/// Not relative to the working directory: npm runs the exports from `ui`.
const STORE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/game-files");

/// World and building files, models, their bones, skins and textures.
const GAME_FILE_STARTS: [&[u8; 4]; 5] = [b"REVM", b"MD21", b"SKL1", b"SKIN", b"BLP2"];

#[derive(Debug, Error)]
pub enum GameFileError {
    #[error(transparent)]
    Fetch(#[from] FetchError),
    #[error("the build has no file {0}")]
    Missing(u32),
    #[error("the answer for file {0} is no game file")]
    NoGameFile(u32),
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
                if is_refusal(&bytes) {
                    return Err(GameFileError::Missing(id));
                }
                if !GAME_FILE_STARTS
                    .iter()
                    .any(|start| bytes.starts_with(*start))
                {
                    return Err(GameFileError::NoGameFile(id));
                }
                write_whole(&path, &bytes)?;
                Ok(bytes)
            }
            read => Ok(read?),
        }
    }

    pub fn map_table(&self) -> Result<Vec<u8>, FetchError> {
        download_map_table(&self.fetch, &self.build)
    }

    pub fn table(&self, name: &str) -> Result<Vec<u8>, FetchError> {
        download_table(&self.fetch, name, &self.build)
    }

    pub fn liquid_kinds(&self) -> Result<BTreeMap<u32, LiquidKind>, Box<dyn std::error::Error>> {
        Ok(liquid_kinds(
            &self.table("LiquidType")?,
            &self.table("LiquidTypeXTexture")?,
        )?)
    }
}

/// wago.tools answers with nothing or a JSON error, but status 200, for a file it does not have.
fn is_refusal(answer: &[u8]) -> bool {
    answer.is_empty() || answer.starts_with(b"{")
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

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// Answers with a texture that names the URL it was asked for, after `failures` errors.
    #[derive(Default)]
    struct Site {
        failures: usize,
        answer: Option<&'static [u8]>,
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
            let texture = [b"BLP2", url.as_bytes()].concat();
            Ok(self.answer.map_or(texture, <[u8]>::to_vec))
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

    #[test]
    fn a_page_instead_of_the_file_is_not_kept() {
        let maintenance = Site {
            answer: Some(b"<!DOCTYPE html>"),
            ..Site::default()
        };
        let store = tempfile::tempdir().unwrap();

        let page = open(&maintenance, "1.60.1", store.path()).file(7);

        assert!(matches!(page, Err(GameFileError::NoGameFile(7))));
        let site = Site::default();
        assert!(open(&site, "1.60.1", store.path()).file(7).is_ok());
    }

    #[test]
    fn a_file_the_site_does_not_have_is_missing() {
        for answer in [&b""[..], br#"{"error":"File not found"}"#] {
            let site = Site {
                answer: Some(answer),
                ..Site::default()
            };
            let store = tempfile::tempdir().unwrap();
            let files = open(&site, "1.60.1", store.path());

            for _ in 0..2 {
                assert!(matches!(files.file(7), Err(GameFileError::Missing(7))));
            }
        }
    }
}
