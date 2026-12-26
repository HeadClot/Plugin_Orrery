//! Reading and writing the galaxy file. Everything here blocks, so it only runs
//! in tasks and for the assistant.
//!
//! A change is queued where it is made and written in the order it was made, on
//! top of what the file holds then. So two tabs never undo each other's work.

use engine_fs::virtual_fs;
use orrery_core::galaxy::{Galaxy, PATH};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// The largest galaxy file that is read.
const MOST_BYTES: usize = 1024 * 1024;

/// One system that got another place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Change {
    pub asset: String,
    pub id: String,
    /// The places in the file before and after. `None` is not in it.
    pub before: Option<[f64; 3]>,
    pub after: Option<[f64; 3]>,
    /// Where it was and is in the graph.
    pub was: Option<[f64; 2]>,
    pub now: Option<[f64; 2]>,
}

impl Change {
    pub fn turned_round(&self) -> Self {
        Self {
            asset: self.asset.clone(),
            id: self.id.clone(),
            before: self.after,
            after: self.before,
            was: self.now,
            now: self.was,
        }
    }
}

static QUEUE: Mutex<Vec<(PathBuf, Vec<Change>)>> = Mutex::new(Vec::new());
/// Held while the file is read or written.
static TURN: Mutex<()> = Mutex::new(());

pub(crate) fn queue(project: PathBuf, changes: Vec<Change>) {
    let mut queue = QUEUE.lock().unwrap_or_else(PoisonError::into_inner);
    queue.push((project, changes));
}

fn load(path: &Path) -> Result<Galaxy, String> {
    if !virtual_fs::exists(path).map_err(|error| error.to_string())? {
        return Ok(Galaxy::default());
    }
    let bytes = virtual_fs::read_file(path).map_err(|error| error.to_string())?;
    if bytes.len() > MOST_BYTES {
        return Err("it is too large".to_owned());
    }
    let text = String::from_utf8(bytes).map_err(|error| error.to_string())?;
    Galaxy::from_text(&text)
}

/// Writes the changes onto the file of `project`. A file that cannot be read is
/// left as it is.
fn write(project: &Path, changes: &[Change]) -> Result<(), String> {
    let path = project.join(PATH);
    let mut galaxy = load(&path)?;
    for change in changes {
        let gone = |asset: &str| !virtual_fs::exists(&project.join(asset)).unwrap_or(true);
        galaxy.set(&change.asset, &change.id, change.after, gone);
    }
    if galaxy.is_empty() {
        if virtual_fs::exists(&path).unwrap_or(false) {
            virtual_fs::delete_path(&path).map_err(|error| error.to_string())?;
        }
    } else {
        if let Some(folder) = path.parent() {
            virtual_fs::create_dir_all(folder).map_err(|error| error.to_string())?;
        }
        let text = galaxy.to_text()?;
        virtual_fs::write_file_atomically(&path, text.as_bytes())
            .map_err(|error| error.to_string())?;
    }
    orrery_component::galaxy::changed();
    Ok(())
}

fn flush_held() -> Result<(), String> {
    let queued = std::mem::take(&mut *QUEUE.lock().unwrap_or_else(PoisonError::into_inner));
    let mut failed = Ok(());
    for (project, changes) in queued {
        if let Err(why) = write(&project, &changes) {
            failed = Err(why);
        }
    }
    failed
}

/// Writes what is queued.
pub(crate) fn flush() -> Result<(), String> {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    flush_held()
}

/// The galaxy of `project`, with everything that was queued in it. Empty when
/// there is no file.
pub(crate) fn read(project: &Path) -> Result<Galaxy, String> {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    flush_held()?;
    load(&project.join(PATH))
}
