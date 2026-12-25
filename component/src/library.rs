//! The solar system files in use, shared by every level that shows one.
//!
//! A file is read once, on a thread of its own, and again after it is saved.
//! If the new version cannot be read, the last good one stays.
//!
//! [`peek`] and [`is_waiting`] are asked every frame, so they never touch the
//! disk, not even to see where a file is.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};

use editor_task_queue::{spawn_thread, ThreadRole, ThreadSpec};
use orrery_core::System;

/// A file as a component names it, in the project that is open.
type Key = (String, String);

#[derive(Default)]
struct File {
    /// The last version that could be read.
    system: Option<Arc<System>>,
    /// Where it is, as [`plain`] writes it, once somebody looked.
    place: Option<String>,
    state: State,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum State {
    /// Never read, or changed since.
    #[default]
    Old,
    Reading,
    /// Changed while it was being read, so what arrives is already old.
    ReadingOld,
    Read,
}

fn files() -> MutexGuard<'static, BTreeMap<Key, File>> {
    static FILES: OnceLock<Mutex<BTreeMap<Key, File>>> = OnceLock::new();
    FILES
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn key(asset: &str) -> Key {
    let project = engine_state::get_project_path().unwrap_or_default();
    (project, asset.to_owned())
}

/// One way to write a path, however it came.
fn plain(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.strip_prefix("//?/").unwrap_or(&text);
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text.to_owned()
    }
}

/// Whether two paths are the same file, however they are written.
pub fn is_same_file(one: &Path, other: &Path) -> bool {
    plain(one) == plain(other)
}

/// The system in `asset`, if it has been read. Starts reading it when it has
/// not, or when the file changed. Never waits.
pub fn peek(asset: &str) -> Option<Arc<System>> {
    let key = key(asset);
    let mut files = files();
    let file = files.entry(key.clone()).or_default();
    let system = file.system.clone();
    if file.state == State::Old {
        file.state = State::Reading;
        drop(files);
        start_reading(key);
    }
    system
}

/// Whether `asset` still has to be read, or read again.
pub fn is_waiting(asset: &str) -> bool {
    files()
        .get(&key(asset))
        .is_none_or(|file| file.state != State::Read)
}

/// The system in `asset`, read on the spot if it never was. For game code that
/// asks before the level has finished loading.
pub fn now(asset: &str) -> Option<Arc<System>> {
    let key = key(asset);
    if let Some(file) = files().get(&key) {
        if file.system.is_some() || file.state == State::Read {
            return file.system.clone();
        }
    }
    let system = read(&key);
    let mut files = files();
    let file = files.entry(key).or_default();
    // The reading thread may have been faster: keep one version for everybody.
    if file.system.is_none() {
        file.system = system;
        if file.state == State::Old {
            file.state = State::Read;
        }
    }
    file.system.clone()
}

/// The file at `path` was saved. Returns whether anybody uses it.
pub fn changed(path: &Path) -> bool {
    let path = plain(path);
    let mut used = false;
    for file in files().values_mut() {
        // While nobody knows yet where a file is, it could be this one.
        let may_be = file.place.as_ref().is_none_or(|place| *place == path);
        if may_be {
            used = true;
            file.state = match file.state {
                State::Reading | State::ReadingOld => State::ReadingOld,
                State::Old | State::Read => State::Old,
            };
        }
    }
    used
}

/// Whether `path` is a solar system file.
pub fn is_system_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(orrery_core::EXTENSION))
}

fn start_reading(key: Key) {
    let spec = ThreadSpec::new("orrery-read", ThreadRole::Io).owner("orrery");
    let for_thread = key.clone();
    let started = spawn_thread(spec, move || {
        let system = read(&for_thread);
        arrived(for_thread, system);
    });
    if let Err(error) = started {
        tracing::warn!("no thread to read '{}': {error}", key.1);
        arrived(key, None);
    }
}

fn arrived(key: Key, system: Option<Arc<System>>) {
    let mut files = files();
    let file = files.entry(key).or_default();
    if system.is_some() {
        file.system = system;
    }
    file.state = match file.state {
        State::ReadingOld => State::Old,
        _ => State::Read,
    };
}

fn read(key: &Key) -> Option<Arc<System>> {
    profiling::profile_scope!("Orrery::read");
    let (project, asset) = key;
    let path: PathBuf = helio_component::subsystems::resolve_asset_path(Path::new(project), asset);
    // Said before reading, so that a save from here on is noticed.
    files().entry(key.clone()).or_default().place = Some(plain(&path));
    let loaded = engine_fs::virtual_fs::read_to_string(&path)
        .map_err(|error| error.to_string())
        .and_then(|text| orrery_core::from_text(&text).map_err(|error| error.to_string()));
    match loaded {
        Ok(loaded) => Some(Arc::new(loaded.system)),
        Err(error) => {
            tracing::warn!("the solar system '{asset}' could not be read: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_the_same_file_however_it_is_written() {
        let one = Path::new(r"assets\systems/a.starsystem");
        assert!(is_same_file(one, Path::new("assets/systems/a.starsystem")) || !cfg!(windows));
        assert!(!is_same_file(one, Path::new("assets/systems/b.starsystem")));
    }
}
