//! The project's own presets: one file each, so that they can be shared and
//! changed without code. Everything here blocks, so it only runs in tasks.

use engine_fs::virtual_fs;
use orrery_design::presets::{self, Preset};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Where they are, seen from the project.
const FOLDER: [&str; 2] = ["assets", "body_presets"];

/// Where deleted ones go, seen from the project. The engine has a recycle bin,
/// but plugins cannot use it.
pub(crate) const TRASH: &str = ".pulsar/trash/orrery";

/// One preset of the project.
pub(crate) struct Own {
    /// The name of its file.
    pub file: String,
    pub preset: Arc<Preset>,
    /// The models, materials and objects it asks for that are not there.
    pub missing: Vec<String>,
}

/// What was found.
#[derive(Default)]
pub(crate) struct Library {
    pub presets: Vec<Own>,
    /// Files that could not be read, and why.
    pub broken: Vec<(String, String)>,
}

impl Library {
    pub fn file(&self, file: &str) -> Option<&Own> {
        self.presets.iter().find(|own| own.file == file)
    }
}

fn folder(project: &Path) -> PathBuf {
    project.join(FOLDER[0]).join(FOLDER[1])
}

/// The files a preset asks for that are not in the project.
fn missing(project: &Path, preset: &Preset) -> Vec<String> {
    let mut missing: Vec<String> = Vec::new();
    for body in std::iter::once(&preset.body).chain(&preset.others) {
        let look = body.look.iter();
        let look = look.flat_map(|look| look.mesh_asset.iter().chain(&look.material_assets));
        for path in look.chain(body.content.iter()) {
            let path = path.trim();
            let gone =
                !path.is_empty() && matches!(virtual_fs::exists(&project.join(path)), Ok(false));
            if gone && !missing.iter().any(|one| one == path) {
                missing.push(path.to_owned());
            }
        }
    }
    missing
}

/// Reads all of them, by name.
pub(crate) fn read(project: Option<&Path>) -> Library {
    let mut library = Library::default();
    let Some(project) = project else {
        return library;
    };
    let folder = folder(project);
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
            Ok(preset) => library.presets.push(Own {
                file: entry.name,
                missing: missing(project, &preset),
                preset: Arc::new(preset),
            }),
            Err(why) => library.broken.push((entry.name, why)),
        }
    }
    let presets = &mut library.presets;
    presets.sort_by(|a, b| a.preset.name.cmp(&b.preset.name));
    library
}

/// Writes a preset. `old` is the file it was in, if it had one: that is then
/// written over, or moved along with a new name. `false` when another preset
/// has that file name already.
pub(crate) fn write(project: &Path, preset: &Preset, old: Option<&str>) -> Result<bool, String> {
    let folder = folder(project);
    let file = presets::file_name(&preset.name);
    // A name that only differs in capitals is the same file on some computers.
    let same = old.is_some_and(|old| old.eq_ignore_ascii_case(&file));
    let path = folder.join(&file);
    if !same && virtual_fs::exists(&path).map_err(|error| error.to_string())? {
        return Ok(false);
    }
    let text = presets::to_text(preset).map_err(|error| error.to_string())?;
    virtual_fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    virtual_fs::write_file_atomically(&path, text.as_bytes()).map_err(|error| error.to_string())?;
    if let Some(old) = old.filter(|_| !same) {
        virtual_fs::delete_path(&folder.join(old)).map_err(|error| error.to_string())?;
    }
    Ok(true)
}

/// Writes a second one like `preset`, with a number after its name.
pub(crate) fn duplicate(project: &Path, preset: &Preset) -> Result<(), String> {
    for number in 2..100 {
        let mut copy = preset.clone();
        copy.name = format!("{} {number}", preset.name);
        // What goes round it is named after the preset.
        for other in &mut copy.others {
            if let Some(rest) = other.name.strip_prefix(&preset.name) {
                other.name = format!("{}{rest}", copy.name);
            }
        }
        if write(project, &copy, None)? {
            break;
        }
    }
    Ok(())
}

/// Moves a preset's file out of the way, where it can be fetched back.
pub(crate) fn trash(project: &Path, file: &str) -> Result<(), String> {
    let bin = project.join(TRASH);
    virtual_fs::create_dir_all(&bin).map_err(|error| error.to_string())?;
    let mut to = bin.join(file);
    for number in 2..100 {
        if !virtual_fs::exists(&to).map_err(|error| error.to_string())? {
            break;
        }
        // Nothing that was deleted before is written over.
        to = bin.join(format!("{number}_{file}"));
    }
    virtual_fs::rename(&folder(project).join(file), &to).map_err(|error| error.to_string())
}
