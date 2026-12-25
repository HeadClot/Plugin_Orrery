//! Reading and writing the file and its recovery copy. Everything here blocks, so
//! it only runs in tasks.

use crate::editing::new_random;
use engine_fs::virtual_fs;
use orrery_core::{Loaded, System};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// Tells whether a file is still the one that was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Print(u64);

impl Print {
    fn of(bytes: &[u8]) -> Self {
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        Self(hasher.finish())
    }
}

/// A file that was opened.
pub(crate) struct Opened {
    pub loaded: Loaded,
    pub print: Print,
    /// What was kept when the editor closed unexpectedly, if it differs.
    pub kept: Option<System>,
}

fn bytes(path: &Path) -> Result<Option<Vec<u8>>, String> {
    let there = virtual_fs::exists(path).map_err(|error| error.to_string())?;
    if !there {
        return Ok(None);
    }
    let read = virtual_fs::read_file(path);
    read.map(Some).map_err(|error| error.to_string())
}

fn read(bytes: Vec<u8>) -> Result<Loaded, String> {
    let text = String::from_utf8(bytes).map_err(|error| error.to_string())?;
    orrery_core::from_text(&text).map_err(|error| error.to_string())
}

/// Opens the file, and looks for a recovery copy beside it.
pub(crate) fn open(path: &Path, keeper: &Keeper) -> Result<Opened, String> {
    let bytes = bytes(path)?.ok_or_else(|| "it is not there any more".to_owned())?;
    let print = Print::of(&bytes);
    let mut loaded = read(bytes)?;
    let mut kept = keeper.read();
    // In the file with the next save.
    if let Some(kept) = kept.as_ref().filter(|_| loaded.system.id.is_empty()) {
        loaded.system.id.clone_from(&kept.id);
    }
    loaded.system.ensure_id(&mut new_random());
    if let Some(kept) = &mut kept {
        kept.id.clone_from(&loaded.system.id);
    }
    let kept = kept.filter(|kept| *kept != loaded.system);
    Ok(Opened {
        loaded,
        print,
        kept,
    })
}

/// What the file is now. `None` when it is gone.
pub(crate) fn print(path: &Path) -> Result<Option<Print>, String> {
    Ok(bytes(path)?.map(|bytes| Print::of(&bytes)))
}

/// How a save ended.
pub(crate) enum Saved {
    /// The file now holds the system.
    Done(Print),
    /// Someone else changed the file, so nothing was written.
    Changed(Print),
    Failed(String),
}

/// Writes the file whole, unless somebody changed it since `base`. It is left alone
/// when it holds this text already, and when nothing was `edited`: a file written
/// by hand then keeps its own layout.
pub(crate) fn save(path: &Path, text: &str, base: Option<Print>, edited: bool) -> Saved {
    let ours = Print::of(text.as_bytes());
    match print(path) {
        Err(error) => return Saved::Failed(error),
        Ok(Some(now)) if now == ours => return Saved::Done(ours),
        Ok(Some(now)) if Some(now) != base => return Saved::Changed(now),
        Ok(Some(now)) if !edited => return Saved::Done(now),
        // Unchanged, or gone.
        Ok(_) => {}
    }
    match virtual_fs::write_file_atomically(path, text.as_bytes()) {
        Ok(()) => Saved::Done(ours),
        Err(error) => Saved::Failed(error.to_string()),
    }
}

/// Keeps one recovery copy beside a file.
///
/// Copies are written in the background, and so are saves. Each gets a number when
/// it is asked for, so that a late copy never lands after the save that made it
/// useless.
#[derive(Clone)]
pub(crate) struct Keeper {
    path: PathBuf,
    turn: Arc<Mutex<Turn>>,
}

#[derive(Default)]
struct Turn {
    /// Copies up to this number are of no use any more.
    done: u64,
    /// The number of the copy that is there.
    written: u64,
}

impl Keeper {
    pub fn beside(file: &Path) -> Self {
        let mut name = file.file_name().unwrap_or_default().to_owned();
        name.push(".autosave");
        Self {
            path: file.with_file_name(name),
            turn: Arc::default(),
        }
    }

    fn read(&self) -> Option<System> {
        let bytes = bytes(&self.path).ok()??;
        read(bytes).ok().map(|loaded| loaded.system)
    }

    pub fn write(&self, number: u64, text: &str) -> Result<(), String> {
        let mut turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        if number <= turn.done {
            return Ok(());
        }
        turn.written = number;
        virtual_fs::write_file_atomically(&self.path, text.as_bytes())
            .map_err(|error| error.to_string())
    }

    /// Takes the copy away, unless it is newer than `number`.
    pub fn remove(&self, number: u64) -> Result<(), String> {
        let mut turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        turn.done = turn.done.max(number);
        if turn.written > number || !virtual_fs::exists(&self.path).unwrap_or(false) {
            return Ok(());
        }
        virtual_fs::delete_path(&self.path).map_err(|error| error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("orrery_{name}_{}", std::process::id()));
        virtual_fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn a_save_never_replaces_what_someone_else_wrote() {
        let folder = folder("save");
        let path = folder.join("a.starsystem");
        virtual_fs::write_file(&path, b"one").unwrap();
        let base = print(&path).unwrap();
        virtual_fs::write_file(&path, b"theirs").unwrap();
        let Saved::Changed(theirs) = save(&path, "mine", base, true) else {
            panic!("it was replaced");
        };
        assert_eq!(virtual_fs::read_file(&path).unwrap(), b"theirs");
        // Knowing about it, the designer may.
        assert!(matches!(
            save(&path, "mine", Some(theirs), true),
            Saved::Done(_)
        ));
        assert_eq!(virtual_fs::read_file(&path).unwrap(), b"mine");
        virtual_fs::delete_path(&folder).unwrap();
    }

    #[test]
    fn saving_without_an_edit_leaves_the_layout_of_the_file() {
        let folder = folder("same");
        let path = folder.join("a.starsystem");
        virtual_fs::write_file(&path, b"{ }").unwrap();
        let base = print(&path).unwrap();
        assert!(matches!(save(&path, "{}", base, false), Saved::Done(_)));
        assert_eq!(virtual_fs::read_file(&path).unwrap(), b"{ }");
        virtual_fs::delete_path(&folder).unwrap();
    }

    #[test]
    fn a_late_copy_does_not_come_back_after_a_save() {
        let folder = folder("keep");
        let keeper = Keeper::beside(&folder.join("a.starsystem"));
        keeper.write(1, "first").unwrap();
        keeper.remove(3).unwrap();
        keeper.write(2, "late").unwrap();
        assert!(!virtual_fs::exists(&keeper.path).unwrap());
        // One that is newer than the save stays.
        keeper.write(5, "newer").unwrap();
        keeper.remove(4).unwrap();
        assert!(virtual_fs::exists(&keeper.path).unwrap());
        virtual_fs::delete_path(&folder).unwrap();
    }
}
