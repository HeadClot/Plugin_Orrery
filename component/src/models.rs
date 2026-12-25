//! How large the models are that bodies wear, read in the background.
//!
//! A model is made as large as its body, so its own size has to be known before it
//! can be shown. [`peek`] is asked while a level is drawn and never touches the
//! disk. A model that was read is read again when its file changes.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use editor_task_queue::{spawn_thread, ThreadRole, ThreadSpec};
use engine_fs::virtual_fs;
use helio_component::subsystems::resolve_asset_path;
use meshes_component::mesh_cache::{decode_asset, read_asset_settings, read_local_bounds};
use orrery_core::model::OwnLook;
use orrery_core::System;

use crate::library::plain;

/// What has to be known of a model to show it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    /// Metres from the middle to the end of its longest side.
    pub half_m: f32,
    /// The parts that can have a material each, in their order. Only read when a
    /// body gives the model materials, for it takes reading the whole file.
    pub parts: Vec<Part>,
    /// How the model is set to be drawn when it is far away or very detailed.
    pub is_virtual: bool,
    pub is_impostor: bool,
}

/// A part of a model, as the engine tells one from another.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub source: Option<u32>,
    pub name: String,
}

/// A model as a system names it: the project, the path, and whether its parts
/// are needed.
type Key = (String, String, bool);

#[derive(Default)]
struct Entry {
    /// `None` when it is missing or no model.
    model: Option<Arc<Model>>,
    /// Where its file is.
    place: String,
    is_read: bool,
    /// Counts the times it was asked for, so that only the last answer counts.
    asked: u64,
}

/// Goes up whenever something is known that was not before.
static REVISION: AtomicU64 = AtomicU64::new(0);

fn entries() -> MutexGuard<'static, BTreeMap<Key, Entry>> {
    static ENTRIES: OnceLock<Mutex<BTreeMap<Key, Entry>>> = OnceLock::new();
    let entries = ENTRIES.get_or_init(Mutex::default);
    entries.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What is shown is out of date when this is another number than before.
pub fn revision() -> u64 {
    REVISION.load(Ordering::Acquire)
}

fn key(look: &OwnLook) -> Option<Key> {
    let asset = look.mesh_asset.as_deref()?.trim();
    let project = engine_state::get_project_path().unwrap_or_default();
    let parts = look
        .material_assets
        .iter()
        .any(|one| !one.trim().is_empty());
    (!asset.is_empty()).then(|| (project, asset.to_owned(), parts))
}

/// The model of `look`, if it has been read and is one.
pub fn peek(look: &OwnLook) -> Option<Arc<Model>> {
    entries().get(&key(look)?)?.model.clone()
}

/// Whether all models of `system` were read. Starts reading those that were not.
pub fn are_ready(system: &System) -> bool {
    let mut ready = true;
    for key in keys(system) {
        let mut entries = entries();
        match entries.get(&key) {
            Some(entry) => ready &= entry.is_read,
            None => {
                ready = false;
                entries.insert(key.clone(), Entry::default());
                drop(entries);
                start_reading(key);
            }
        }
    }
    ready
}

/// Reads the models of `system` that are not known yet, on this thread.
pub(crate) fn read_all(system: &System) {
    for key in keys(system) {
        let is_known = entries().get(&key).is_some_and(|entry| entry.is_read);
        if !is_known {
            read(&key);
        }
    }
}

/// The models of the bodies that show one: linked content goes before a look.
fn keys(system: &System) -> impl Iterator<Item = Key> + '_ {
    let bodies = system.bodies.values();
    bodies
        .filter(|body| {
            body.content
                .as_deref()
                .is_none_or(|link| link.trim().is_empty())
        })
        .filter_map(|body| key(body.look.as_ref()?))
}

/// Reads a changed file again. A missing model may be this one.
pub fn changed(path: &Path) -> bool {
    let is_model = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("mesh"));
    if !is_model {
        return false;
    }
    let place = plain(path);
    read_again(|entry| entry.model.is_none() || entry.place == place)
}

/// Files may have been renamed or moved.
pub fn places_changed() {
    read_again(|_| true);
}

fn read_again(is_meant: impl Fn(&Entry) -> bool) -> bool {
    let meant: Vec<Key> = entries()
        .iter()
        .filter(|(_, entry)| is_meant(entry))
        .map(|(key, _)| key.clone())
        .collect();
    let any = !meant.is_empty();
    meant.into_iter().for_each(start_reading);
    any
}

fn start_reading(key: Key) {
    let spec = ThreadSpec::new("orrery-model", ThreadRole::Io).owner("orrery");
    let for_thread = key.clone();
    if let Err(error) = spawn_thread(spec, move || read(&for_thread)) {
        tracing::warn!("no thread to read the model '{}': {error}", key.1);
        let asked = ask(&key, String::new());
        arrived(key, asked, None);
    }
}

fn ask(key: &Key, place: String) -> u64 {
    let mut entries = entries();
    let entry = entries.entry(key.clone()).or_default();
    entry.place = place;
    entry.asked += 1;
    entry.asked
}

fn read(key: &Key) {
    profiling::profile_scope!("Orrery::read_model");
    let (project, asset, with_parts) = key;
    let path = resolve_asset_path(Path::new(project), asset);
    // Said before reading, so that a change from here on is noticed.
    let asked = ask(key, plain(&path));
    let model = model(&path, *with_parts);
    if model.is_none() {
        tracing::warn!("the model '{asset}' of a solar system is missing or has no size");
    }
    arrived(key.clone(), asked, model);
}

fn model(path: &Path, with_parts: bool) -> Option<Model> {
    let bounds = read_local_bounds(path).filter(|bounds| !bounds.is_empty)?;
    let side = |axis: usize| bounds.max[axis] - bounds.min[axis];
    let half_m = side(0).max(side(1)).max(side(2)) / 2.0;
    let parts = if with_parts {
        let (asset, _) = decode_asset(&virtual_fs::read_file(path).ok()?)?;
        let named = asset.material_slots.into_iter().enumerate();
        named
            .map(|(index, slot)| Part {
                source: slot.source_material,
                // As the engine calls a part without a name.
                name: if slot.name.is_empty() {
                    format!("Material Slot {}", index + 1)
                } else {
                    slot.name
                },
            })
            .collect()
    } else {
        Vec::new()
    };
    let settings = read_asset_settings(path);
    (half_m.is_finite() && half_m > 0.0).then_some(Model {
        half_m,
        parts,
        is_virtual: settings.virtual_geometry,
        is_impostor: settings.impostor,
    })
}

/// The middle of a model in metres, read on this thread. `None` when it is missing.
pub fn middle(asset: &str) -> Option<[f64; 3]> {
    let project = engine_state::get_project_path().unwrap_or_default();
    let path = resolve_asset_path(Path::new(&project), asset.trim());
    let bounds = read_local_bounds(&path).filter(|bounds| !bounds.is_empty)?;
    let middle = |axis: usize| f64::from(bounds.min[axis] + bounds.max[axis]) / 2.0;
    Some([middle(0), middle(1), middle(2)])
}

fn arrived(key: Key, asked: u64, model: Option<Model>) {
    let mut entries = entries();
    let entry = entries.entry(key).or_default();
    if entry.asked != asked {
        return;
    }
    let is_news = !entry.is_read || entry.model.as_deref() != model.as_ref();
    entry.is_read = true;
    if is_news {
        entry.model = model.map(Arc::new);
        REVISION.fetch_add(1, Ordering::AcqRel);
    }
}
