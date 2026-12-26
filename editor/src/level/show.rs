//! From the map to the level: "Show in the level", or "Put in the level" when it
//! is not there yet.

use super::{create, frame};
use crate::open;
use engine_backend::subsystems::render::EditorCameraState;
use orrery_component::library::is_same_file;
use orrery_component::preview;
use orrery_component::sync::{carrying, objects_of};
use orrery_component::StarSystemComponent;
use orrery_core::BodyId;
use pulsar_scene_model::attachments::enabled_components;
use pulsar_scene_model::world_ext::SceneWorldExt as _;
use pulsar_scenedb::{Entity, World};
use rust_i18n::t;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ui_common::ui_call;
use ui_level_editor::ai_sessions::{find_editor, open_editors};
use ui_level_editor::commands::{execute_command, SceneCommand};
use ui_level_editor::extend::SharedState;

/// A level in a tab behind another one stands still. Once it is in front, its
/// bodies appear within a moment. This is how often it is looked at, and how long.
const LOOK: Duration = Duration::from_millis(100);
const LOOKS: usize = 40;

/// Where a system is, seen from the map.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    InALevel,
    /// A level is open, without this system.
    NotYet,
    NoLevel,
}

/// What the map asks for.
pub(crate) struct Request {
    pub file: PathBuf,
    pub project: PathBuf,
    /// The name of the system, for its object.
    pub name: String,
    pub body: Option<BodyId>,
    /// Play the look of the jump point `body` once it is in view.
    pub play: bool,
}

/// Where the system in `file` is now. `None` while a level is busy: ask again.
pub(crate) fn place_of(file: &Path, project: &Path) -> Option<Place> {
    let levels = open_editors();
    if levels.is_empty() {
        return Some(Place::NoLevel);
    }
    for level in levels {
        // Never wait here: this is asked while drawing.
        let state = level.try_read()?;
        if system_in(&state.scene.world(), file, project).is_some() {
            return Some(Place::InALevel);
        }
    }
    Some(Place::NotYet)
}

/// The bodies of the system in `file` with something of the designer's own under
/// them, in any open level. `None` while a level is busy: ask again.
pub(crate) fn carried_by_hand(file: &Path, project: &Path) -> Option<BTreeSet<BodyId>> {
    let mut carried = BTreeSet::new();
    for level in open_editors() {
        // Never wait here: this is asked while drawing.
        let state = level.try_read()?;
        let world = state.scene.world();
        if let Some((component, _)) = system_in(&world, file, project) {
            carried.extend(carrying(&world, component));
        }
    }
    Some(carried)
}

/// Goes to the level, selects the body and moves the camera to it. Puts the system
/// in the open level first when no level has it.
pub(crate) fn show(request: Request) {
    open::on_a_thread(move || {
        let Request {
            file,
            project,
            name,
            body,
            play,
        } = request;
        let has_it =
            |level: &SharedState| system_in(&level.read().scene.world(), &file, &project).is_some();
        let level = match open_editors().into_iter().find(has_it) {
            Some(level) => level,
            None => put(&file, &project, &name)?,
        };
        let path = level.read().scene.current_scene.clone();
        // A level that was never saved has no file to go to by.
        let path = path.ok_or_else(|| t!("Orrery.Level.GoThere").to_string())?;
        open::show_tab(&path)?;
        for _ in 0..LOOKS {
            if look_at(&level, &file, &project, body.as_ref()) {
                if let Some(body) = body.as_ref().filter(|_| play) {
                    play_at(&level, &file, &project, body);
                }
                return Ok(());
            }
            std::thread::sleep(LOOK);
        }
        // Everything but the body: the level shows no object for it.
        look_at(&level, &file, &project, None);
        Err(t!("Orrery.Level.NotThere").to_string())
    });
}

fn put(file: &Path, project: &Path, name: &str) -> Result<SharedState, String> {
    let asset = file
        .strip_prefix(project)
        .map_err(|_| t!("Orrery.Level.OtherProject").to_string())?;
    let asset = asset.to_string_lossy().replace('\\', "/");
    let level = find_editor(None).map_err(|_| t!("Orrery.Level.WhichLevel").to_string())?;
    create::put(&level, name, asset)?;
    Ok(level)
}

/// Selects the body, or the system without one, and looks at it. `false` when it
/// is not in the level yet.
fn look_at(level: &SharedState, file: &Path, project: &Path, body: Option<&BodyId>) -> bool {
    {
        let mut state = level.write();
        let found = {
            let world = state.scene.world();
            find(&world, file, project, body)
        };
        let Some((id, camera)) = found else {
            return false;
        };
        execute_command(&mut state, SceneCommand::SelectObject { id: Some(id) });
        state.build.pending_camera = Some(camera);
    }
    // A level where nothing happens draws only when asked.
    let _ = ui_call::call(LOOK * 10, |cx| cx.refresh_windows());
    true
}

/// Puts the camera before the jump point and plays its look.
fn play_at(level: &SharedState, file: &Path, project: &Path, point: &BodyId) {
    {
        let mut state = level.write();
        let found = {
            let world = state.scene.world();
            system_in(&world, file, project).and_then(|(component, _)| {
                let asset = world.get::<StarSystemComponent>(component)?;
                let asset = asset.system_asset.to_string();
                Some((preview::view(&world, component, point)?, asset))
            })
        };
        let Some(((eye, forward), asset)) = found else {
            return;
        };
        state.build.pending_camera = Some(EditorCameraState {
            position: eye.to_array(),
            yaw: forward.x.atan2(-forward.z) as f32,
            pitch: forward.y.clamp(-1.0, 1.0).asin() as f32,
        });
        preview::start(&asset, point.clone());
    }
    let _ = ui_call::call(LOOK * 10, |cx| cx.refresh_windows());
}

/// The id of the object to select, and the camera that sees it.
fn find(
    world: &World,
    file: &Path,
    project: &Path,
    body: Option<&BodyId>,
) -> Option<(String, EditorCameraState)> {
    let (component, owner) = system_in(world, file, project)?;
    let bodies = objects_of(world, component);
    let (selected, seen) = match body {
        Some(body) => {
            let object = *bodies.get(body)?;
            (object, object)
        }
        None => (owner, frame::middle_body(world, owner)?),
    };
    let (place, forward) = frame::lit_view(world, seen)?;
    let camera = EditorCameraState {
        position: place.to_array(),
        yaw: forward.x.atan2(-forward.z) as f32,
        pitch: forward.y.clamp(-1.0, 1.0).asin() as f32,
    };
    Some((world.stable_id_of(selected)?.to_owned(), camera))
}

/// The component that shows `file`, and the object it is on.
fn system_in(world: &World, file: &Path, project: &Path) -> Option<(Entity, Entity)> {
    enabled_components::<StarSystemComponent>(world)
        .find(|(_, _, system)| {
            !system.system_asset.is_empty()
                && is_same_file(&project.join(&*system.system_asset), file)
        })
        .map(|(component, owner, _)| (component, owner))
}
