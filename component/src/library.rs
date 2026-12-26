//! The solar system files in use, shared by every level that shows one.
//!
//! A file is read once, on a thread of its own, and again after it is saved.
//! If the new version cannot be read, the last good one stays.
//!
//! While a system is changed on the map, levels show that unsaved version: see
//! [`show_unsaved`]. It is only in memory; the file stays as it was saved.
//!
//! [`peek`] and [`is_waiting`] are asked every frame, so they never touch the
//! disk, not even to see where a file is.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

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
    /// See [`id`].
    id: Option<String>,
    search: Search,
    state: State,
}

/// Looking for a file that is not where it was.
#[derive(Default)]
enum Search {
    /// The file is there.
    #[default]
    No,
    Needed,
    Running,
    /// The file is here now.
    Found(String),
    /// It was not found.
    Over,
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

/// How often to look again for a file that was moved, and how long to wait before.
const SEARCH_TRIES: usize = 8;
const SEARCH_PAUSE: Duration = Duration::from_millis(400);

/// What the project calls the files of this plugin when it gives them ids.
const ID_KIND: &str = "starsystem";

fn files() -> MutexGuard<'static, BTreeMap<Key, File>> {
    static FILES: OnceLock<Mutex<BTreeMap<Key, File>>> = OnceLock::new();
    FILES
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The unsaved versions, by the place of their file as [`plain`] writes it.
/// Never locked before [`files`], so that the two cannot wait for each other.
fn unsaved() -> MutexGuard<'static, BTreeMap<String, Arc<System>>> {
    static UNSAVED: OnceLock<Mutex<BTreeMap<String, Arc<System>>>> = OnceLock::new();
    UNSAVED
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Shows `system` in every level that uses the file at `path`, instead of what
/// is in the file.
pub fn show_unsaved(path: &Path, system: System) {
    unsaved().insert(plain(path), Arc::new(system));
}

/// Shows what is in the file again: the unsaved version was given up.
pub fn drop_unsaved(path: &Path) {
    unsaved().remove(&plain(path));
}

/// The unsaved version is in the file now. It stays on show until the file has
/// been read, so that the old one is not seen in between.
pub fn unsaved_was_saved(path: &Path) {
    let place = plain(path);
    let mut files = files();
    let Some(system) = unsaved().remove(&place) else {
        return;
    };
    for file in files.values_mut() {
        if file.place.as_ref() == Some(&place) {
            file.system = Some(system.clone());
        }
    }
}

/// Whether the map has changes of the file at `path` that are not saved.
pub fn is_unsaved(path: &Path) -> bool {
    unsaved().contains_key(&plain(path))
}

/// What to show of a file: the unsaved version, or else the last one read.
fn current(file: &File) -> Option<Arc<System>> {
    let place = file.place.as_ref();
    place
        .and_then(|place| unsaved().get(place).cloned())
        .or_else(|| file.system.clone())
}

fn key(asset: &str) -> Key {
    let project = engine_state::get_project_path().unwrap_or_default();
    (project, asset.to_owned())
}

/// One way to write a path, however it came.
pub(crate) fn plain(path: &Path) -> String {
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

/// The system in `asset`, if it has been read, with unsaved changes. Starts reading it when it has
/// not, or when the file changed. Never waits.
pub fn peek(asset: &str) -> Option<Arc<System>> {
    let key = key(asset);
    let mut files = files();
    let file = files.entry(key.clone()).or_default();
    let system = current(file);
    if file.state == State::Old {
        file.state = State::Reading;
        drop(files);
        start_reading(key);
    }
    system
}

/// Whether `asset` still has to be read, or read again.
pub fn is_waiting(asset: &str) -> bool {
    files().get(&key(asset)).is_none_or(|file| {
        // Found counts too: the level still has to be told.
        let moving = !matches!(file.search, Search::No | Search::Over);
        file.state != State::Read || moving
    })
}

/// The system in `asset`, read on the spot if it never was. For game code that
/// asks before the level has finished loading.
pub fn now(asset: &str) -> Option<Arc<System>> {
    let key = key(asset);
    if let Some(file) = files().get(&key) {
        if file.system.is_some() || file.state == State::Read {
            return current(file);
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
    current(file)
}

/// The file at `path` was saved. Returns whether anybody uses it.
pub fn changed(path: &Path) -> bool {
    let path = plain(path);
    let mut used = false;
    for file in files().values_mut() {
        // While nobody knows yet where a file is, it could be this one.
        let may_be = file.place.as_ref().is_none_or(|place| *place == path)
            // A file that could not be found may be this one, under a new name.
            || matches!(file.search, Search::Over);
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

/// What a level remembers of the file of `asset`, to find it again when it was
/// renamed or moved. `None` until it was read, and in a game.
pub fn id(asset: &str) -> Option<String> {
    files().get(&key(asset))?.id.clone()
}

/// Where the file with this `id` is now. `None` while the one at `asset` is still
/// there, and when it cannot be found. Never waits.
pub fn moved_to(asset: &str, id: &str) -> Option<String> {
    let mut files = files();
    let key = key(asset);
    let file = files.get_mut(&key)?;
    match &file.search {
        Search::Needed if !id.is_empty() => {
            file.search = Search::Running;
            drop(files);
            start_search(key, id.to_owned());
            None
        }
        Search::Found(asset) => Some(asset.clone()),
        _ => None,
    }
}

/// The project's files changed places: look at all of them again.
pub fn places_changed() {
    for file in files().values_mut() {
        file.state = match file.state {
            State::Reading | State::ReadingOld => State::ReadingOld,
            State::Old | State::Read => State::Old,
        };
    }
}

fn start_search(key: Key, id: String) {
    let spec = ThreadSpec::new("orrery-find", ThreadRole::Io).owner("orrery");
    let for_thread = key.clone();
    let started = spawn_thread(spec, move || {
        let project = Path::new(&for_thread.0);
        let mut found = find(project, &id);
        // The project hears that the old name is gone before it knows the new one.
        for _ in 0..SEARCH_TRIES {
            if found.is_some() {
                break;
            }
            std::thread::sleep(SEARCH_PAUSE);
            found = find(project, &id);
        }
        if found.is_none() {
            tracing::warn!("the solar system '{}' is gone", for_thread.1);
        }
        search_ended(&for_thread, found);
    });
    if let Err(error) = started {
        tracing::warn!("no thread to look for '{}': {error}", key.1);
        search_ended(&key, None);
    }
}

fn search_ended(key: &Key, found: Option<String>) {
    if let Some(file) = files().get_mut(key) {
        file.search = found.map_or(Search::Over, Search::Found);
    }
}

/// The only solar system file of the project with this id: its own, or else the one
/// the project gave it.
fn find(project: &Path, id: &str) -> Option<String> {
    let index = engine_fs::open_project_file_index(project).ok()??;
    let query = engine_fs::FileIndexQuery {
        extension: Some(orrery_core::EXTENSION.to_owned()),
        ..Default::default()
    };
    let is_it = |path: &String| {
        let text = engine_fs::virtual_fs::read_to_string(&project.join(path));
        let loaded = text
            .ok()
            .and_then(|text| orrery_core::from_text(&text).ok());
        loaded.is_some_and(|loaded| loaded.system.id == id)
    };
    let all = index.query(&query).ok()?;
    let mut same = all.into_iter().map(|file| file.path).filter(is_it);
    match (same.next(), same.next()) {
        (Some(one), None) => return Some(one),
        (Some(one), Some(two)) => {
            tracing::warn!("'{one}' and '{two}' are copies, so nobody can tell which was moved");
            return None;
        }
        _ => {}
    }
    let path = index.path_for_asset_id_kind(ID_KIND, id).ok()??;
    let path = path.strip_prefix(project).unwrap_or(&path);
    let is_there = engine_fs::virtual_fs::exists(&project.join(path)).unwrap_or(false);
    is_there.then(|| path.to_string_lossy().replace('\\', "/"))
}

/// Asks the project for the id of the file at `path`, or to give it one. The engine
/// tells about moved files only when they have one.
#[cfg(feature = "editor")]
fn ask_id(project: &str, path: &Path) -> Option<String> {
    let index = engine_fs::open_project_file_index(Path::new(project)).ok()??;
    let id = index.ensure_typed_asset_id(ID_KIND, path);
    id.map_err(|error| tracing::warn!("no id for {}: {error}", path.display()))
        .ok()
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

/// Where the file is that a system or a level names. Looks on the disk.
pub fn path_of(asset: &str) -> PathBuf {
    let project = engine_state::get_project_path().unwrap_or_default();
    helio_component::subsystems::resolve_asset_path(Path::new(&project), asset)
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
        Ok(loaded) => {
            #[cfg(feature = "editor")]
            {
                let given = ask_id(project, &path);
                let own = Some(loaded.system.id.clone()).filter(|id| !id.is_empty());
                let mut files = files();
                let file = files.entry(key.clone()).or_default();
                file.id = own.or(given);
                file.search = Search::No;
            }
            // Their sizes are needed as soon as the system is there.
            crate::models::read_all(&loaded.system);
            Some(Arc::new(loaded.system))
        }
        Err(error) => {
            tracing::warn!("the solar system '{asset}' could not be read: {error}");
            #[cfg(feature = "editor")]
            if !engine_fs::virtual_fs::exists(&path).unwrap_or(true) {
                files().entry(key.clone()).or_default().search = Search::Needed;
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_shows_the_unsaved_version_until_it_is_given_up() {
        let path = Path::new("C:/none/shown.starsystem");
        let mut file = File {
            system: Some(Arc::new(System::empty("saved"))),
            place: Some(plain(path)),
            id: None,
            search: Search::No,
            state: State::Read,
        };
        let name = |file: &File| current(file).unwrap().name.clone();
        show_unsaved(path, System::empty("changed"));
        assert_eq!(name(&file), "changed");
        drop_unsaved(path);
        assert_eq!(name(&file), "saved");
        // Without a place nobody can tell whose version it is.
        show_unsaved(path, System::empty("changed"));
        file.place = None;
        assert_eq!(name(&file), "saved");
        drop_unsaved(path);
    }

    #[test]
    fn a_path_is_the_same_file_however_it_is_written() {
        let one = Path::new(r"assets\systems/a.starsystem");
        assert!(is_same_file(one, Path::new("assets/systems/a.starsystem")) || !cfg!(windows));
        assert!(!is_same_file(one, Path::new("assets/systems/b.starsystem")));
    }
}
