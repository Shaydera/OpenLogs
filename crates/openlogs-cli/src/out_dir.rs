//! The folder an export writes for the app.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

/// Puts the file under its name only once it is complete.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let part = path.with_extension("part");
    fs::write(&part, bytes)?;
    fs::rename(&part, path)
}

/// The files of an export by name, and the index that lists them for the app.
pub struct Export<'a> {
    pub files: BTreeMap<String, Vec<u8>>,
    pub index: &'a str,
    pub index_bytes: Vec<u8>,
}

impl Export<'_> {
    /// Replaces the folder's earlier export. The index is there only while the export is
    /// complete, so the app and the package upload never take half of one.
    pub fn write(&self, dir: &Path) -> io::Result<()> {
        refuse_other_files(dir, self.index)?;
        fs::create_dir_all(dir)?;
        let index = dir.join(self.index);
        if index.exists() {
            fs::remove_file(&index)?;
        }
        for (name, bytes) in &self.files {
            write_whole(&dir.join(name), bytes)?;
        }
        remove_stale(dir, &self.files)?;
        write_whole(&index, &self.index_bytes)
    }
}

/// An error if the folder holds anything but a complete export, since writing one deletes in it.
pub fn refuse_other_files(dir: &Path, index: &str) -> io::Result<()> {
    let is_free = !dir.exists() || dir.join(index).exists() || fs::read_dir(dir)?.next().is_none();
    if is_free {
        return Ok(());
    }
    Err(io::Error::new(
        ErrorKind::DirectoryNotEmpty,
        format!(
            "{} holds other files or an unfinished export; empty it first",
            dir.display()
        ),
    ))
}

/// Removes what earlier exports left behind: files named by a number that are not in `kept`.
fn remove_stale(dir: &Path, kept: &BTreeMap<String, Vec<u8>>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_exported(&name) && !kept.contains_key(&name) {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

fn is_exported(name: &str) -> bool {
    let Some((stem, extension)) = name.split_once('.') else {
        return false;
    };
    let number = stem.strip_suffix("-mask").unwrap_or(stem);
    !number.is_empty()
        && number.bytes().all(|digit| digit.is_ascii_digit())
        && ["jpg", "room", "model", "part"].contains(&extension)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn export(files: &[&str]) -> Export<'static> {
        Export {
            files: files
                .iter()
                .map(|name| (name.to_string(), Vec::new()))
                .collect(),
            index: "rooms.json",
            index_bytes: Vec::new(),
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_new_export_replaces_only_the_files_of_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        export(&["1.jpg", "2.jpg", "2-mask.jpg", "3347.room", "137726.model"])
            .write(dir.path())
            .unwrap();
        for file in ["9.part", "notes.txt", "photo.jpg"] {
            fs::write(dir.path().join(file), b"").unwrap();
        }

        export(&["1.jpg", "4.jpg"]).write(dir.path()).unwrap();

        assert_eq!(
            names(dir.path()),
            ["1.jpg", "4.jpg", "notes.txt", "photo.jpg", "rooms.json"]
        );
    }

    #[test]
    fn a_folder_with_other_files_is_not_touched() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("20260714.jpg"), b"").unwrap();

        assert!(export(&["1.jpg"]).write(dir.path()).is_err());

        assert_eq!(names(dir.path()), ["20260714.jpg"]);
    }
}
