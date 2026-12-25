//! What Orrery does in the level editor: the ways from the level to the map and
//! back. All changes to a system are made on the map.
//!
//! - [`create_solar_system`]: Create > Solar System.
//! - [`open_selected`]: the planet button in the header of the Hierarchy.
//! - `field`: the button below the system's file in the inspector.
//! - [`frame`]: where the camera goes to look at a planet.
//! - `show`: "Show in the level" on the map.

mod create;
mod field;
mod frame;
pub(crate) mod show;

pub use create::create_solar_system;
pub use frame::frame;

use crate::open;
use orrery_component::sync::BodyObject;
use orrery_component::StarSystemComponent;
use orrery_core::BodyId;
use pulsar_scene_model::attachments::{enabled_components, enabled_components_of};
use pulsar_scene_model::world_ext::SceneWorldExt as _;
use pulsar_scenedb::{Entity, World};
use rust_i18n::t;
use ui_level_editor::commands::CommandResult;
use ui_level_editor::LevelEditorState;

/// How many objects above the selected one are looked at.
const DEEPEST: usize = 256;

/// What to show on the map: a file, and a body in it.
type Wanted = (String, Option<BodyId>);

/// Opens the map of what is selected: a system, a body, or anything that belongs
/// to one. With nothing of a system selected, the level's only system opens.
pub fn open_selected(state: &mut LevelEditorState) -> CommandResult {
    let wanted = {
        let world = state.scene.world();
        let selected = world.selected_entity();
        selected
            .and_then(|object| system_of(&world, object))
            .or_else(|| only_system(&world))
    };
    match wanted {
        Some((file, body)) => {
            open::open_map(file, body);
            CommandResult::noop("Opened on the map; the level stays as it is")
        }
        None => {
            open::tell(t!("Orrery.Level.SelectFirst").to_string());
            CommandResult::noop("No solar system is selected")
        }
    }
}

/// The object and everything above it, nearest first.
fn upwards(world: &World, object: Entity) -> impl Iterator<Item = Entity> + '_ {
    std::iter::successors(Some(object), |object| world.parent_of(*object)).take(DEEPEST)
}

/// The system that `object` is, or belongs to, and the body it belongs to.
fn system_of(world: &World, object: Entity) -> Option<Wanted> {
    upwards(world, object).find_map(|object| {
        if let Some(made) = world.get::<BodyObject>(object) {
            let system = world.get::<StarSystemComponent>(made.system)?;
            let file = system.system_asset.to_string();
            return Some((file, Some(made.body.id.clone())));
        }
        enabled_components_of::<StarSystemComponent>(world, object)
            .into_iter()
            .map(|(_, system)| system.system_asset.to_string())
            .find(|file| !file.is_empty())
            .map(|file| (file, None))
    })
}

/// The file of the level's system, if all its systems show the same one.
fn only_system(world: &World) -> Option<Wanted> {
    let mut files = enabled_components::<StarSystemComponent>(world)
        .map(|(_, _, system)| system.system_asset.to_string())
        .filter(|file| !file.is_empty());
    let first = files.next()?;
    files.all(|file| file == first).then_some((first, None))
}
