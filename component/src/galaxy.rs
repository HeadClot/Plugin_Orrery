//! Where the star systems of the project are, for a game: the galaxy file that the
//! *Connections* view of the editor writes. It is read once, and again after it
//! changed.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use orrery_core::galaxy::{distance, Galaxy, EXTENSION, PATH};

static READ: Mutex<BTreeMap<String, Arc<Galaxy>>> = Mutex::new(BTreeMap::new());

fn read_files() -> MutexGuard<'static, BTreeMap<String, Arc<Galaxy>>> {
    READ.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether `path` is a galaxy file.
pub fn is_galaxy_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION))
}

/// The galaxy file changed: it is read again when asked for.
pub fn changed() {
    read_files().clear();
}

fn resolve(project: &str, asset: &str) -> std::path::PathBuf {
    helio_component::subsystems::resolve_asset_path(Path::new(project), asset)
}

fn load(project: &str) -> Arc<Galaxy> {
    if let Some(galaxy) = read_files().get(project) {
        return galaxy.clone();
    }
    let path = resolve(project, PATH);
    let galaxy = match engine_fs::virtual_fs::read_to_string(&path) {
        Ok(text) => Galaxy::from_text(&text).unwrap_or_else(|why| {
            tracing::warn!("the galaxy file cannot be read: {why}");
            Galaxy::default()
        }),
        // A project without one has no places.
        Err(_) => Galaxy::default(),
    };
    let galaxy = Arc::new(galaxy);
    read_files().insert(project.to_owned(), galaxy.clone());
    galaxy
}

/// Where the system of the file `asset` is, in light years. `None` when it has no
/// place.
pub fn place(asset: &str) -> Option<[f64; 3]> {
    let project = engine_state::get_project_path().unwrap_or_default();
    let galaxy = load(&project);
    let gone =
        |other: &str| !engine_fs::virtual_fs::exists(&resolve(&project, other)).unwrap_or(true);
    let at = galaxy.find(asset, "", gone).or_else(|| {
        // Renamed since its place was set.
        let system = crate::library::now(asset)?;
        galaxy.find(asset, &system.id, gone)
    })?;
    Some(galaxy.systems[at].place)
}

/// Light years between two systems. `None` when one of them has no place.
pub fn distance_ly(one: &str, other: &str) -> Option<f64> {
    Some(distance(place(one)?, place(other)?))
}
