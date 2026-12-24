//! The project's own presets: one file each, so that they can be shared and
//! changed without code.

use engine_fs::virtual_fs;
use orrery_design::presets::{self, Preset};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where they are, seen from the project.
const FOLDER: [&str; 2] = ["assets", "body_presets"];

/// What was found.
#[derive(Default)]
pub(crate) struct Library {
    pub presets: Vec<Arc<Preset>>,
    /// Files that could not be read, and why.
    pub broken: Vec<(String, String)>,
}

fn folder(project: &Path) -> PathBuf {
    project.join(FOLDER[0]).join(FOLDER[1])
}

/// Reads all of them, by name. It blocks, so it only runs in a task.
pub(crate) fn read(project: Option<&Path>) -> Library {
    let mut library = Library::default();
    let Some(folder) = project.map(folder) else {
        return library;
    };
    // Without the folder there are none.
    let Ok(entries) = virtual_fs::list_dir(&folder) else {
        return library;
    };
    for entry in entries {
        let path = folder.join(&entry.name);
        if path.extension().is_none_or(|ext| ext != presets::EXTENSION) {
            continue;
        }
        let text = virtual_fs::read_to_string(&path).map_err(|error| error.to_string());
        let read =
            text.and_then(|text| presets::read_one(&text).map_err(|error| error.to_string()));
        match read {
            Ok(preset) => library.presets.push(Arc::new(preset)),
            Err(why) => library.broken.push((entry.name, why)),
        }
    }
    library.presets.sort_by(|a, b| a.name.cmp(&b.name));
    library
}

/// Writes a new one. `false` when a file with that name is there already.
pub(crate) fn write(project: &Path, preset: &Preset) -> Result<bool, String> {
    let folder = folder(project);
    let path = folder.join(presets::file_name(&preset.name));
    if virtual_fs::exists(&path).map_err(|error| error.to_string())? {
        return Ok(false);
    }
    let text = presets::to_text(preset).map_err(|error| error.to_string())?;
    virtual_fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let written = virtual_fs::write_file_atomically(&path, text.as_bytes());
    written.map(|()| true).map_err(|error| error.to_string())
}
