//! Where the designer put the nodes: in the editor's settings folder, by project
//! and system file, so that two designers each have their own arrangement.
//! Everything here blocks, so it only runs in tasks.

use engine_fs::virtual_fs;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Projects that are remembered, and the largest file that is read or written.
const MOST_PROJECTS: usize = 50;
const MOST_BYTES: usize = 256 * 1024;

type Places = BTreeMap<String, [f64; 2]>;

fn path() -> PathBuf {
    let folder = pulsar_install_layout::appdata_dir().join("configs");
    folder.join("orrery_connections.json")
}

fn all() -> BTreeMap<String, Places> {
    let bytes = virtual_fs::read_file(&path()).ok();
    let bytes = bytes.filter(|bytes| bytes.len() <= MOST_BYTES);
    bytes
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn key(project: &Path) -> String {
    project.to_string_lossy().replace('\\', "/")
}

pub(super) fn read(project: &Path) -> Places {
    all().remove(&key(project)).unwrap_or_default()
}

pub(super) fn write(project: &Path, places: Places) -> Result<(), String> {
    let mut all = all();
    let own = key(project);
    all.insert(own.clone(), places);
    while all.len() > MOST_PROJECTS {
        let Some(other) = all.keys().find(|name| **name != own).cloned() else {
            break;
        };
        all.remove(&other);
    }
    let bytes = serde_json::to_vec_pretty(&all).map_err(|error| error.to_string())?;
    if bytes.len() > MOST_BYTES {
        return Err("too many systems to keep their places".to_owned());
    }
    let path = path();
    if let Some(folder) = path.parent() {
        virtual_fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    virtual_fs::write_file_atomically(&path, &bytes).map_err(|error| error.to_string())
}
