//! Create > Solar System: makes the file, places it and opens the map, without
//! asking for a name.

use crate::editing::new_random;
use crate::{open, provider};
use engine_fs::virtual_fs;
use orrery_component::component::StarSystemPath;
use orrery_component::StarSystemComponent;
use orrery_core::EXTENSION;
use rust_i18n::t;
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use ui_level_editor::ai_sessions::open_editors;
use ui_level_editor::commands::{CommandResult, TypedComponent};
use ui_level_editor::extend::{add_object, SharedState};
use ui_level_editor::scene_edit::{ObjectType, Transform};
use ui_level_editor::LevelEditorState;

/// Where new systems go, from the project's folder.
const FOLDER: &str = "assets/systems";

/// Makes a solar system, puts it in the level as one step to undo, and opens it.
/// Undoing takes it out of the level. The file stays, as with every other asset.
///
/// This runs on the thread that draws, which must not write files. So the object
/// comes a moment later, when its file is there.
pub fn create_solar_system(state: &mut LevelEditorState) -> CommandResult {
    // The same level as `state`, in the form that a thread can keep.
    let this: *const LevelEditorState = state;
    let levels = open_editors();
    let level = levels
        .into_iter()
        .find(|level| level.data_ptr() == this.cast_mut());
    open::on_a_thread(move || {
        let level = level.ok_or_else(|| t!("Orrery.Level.WhichLevel").to_string())?;
        let project = engine_state::get_project_path();
        let made = project
            .ok_or_else(|| "no project is open".to_owned())
            .and_then(|project| new_file(Path::new(&project)));
        let (file, name) =
            made.map_err(|why| t!("Orrery.Level.CannotCreate", why = why).to_string())?;
        put(&level, &name, file.clone())?;
        open::open_map(file, None);
        Ok(())
    });
    CommandResult::noop("The solar system is being made")
}

/// Adds an object that shows the system in `file`, in the middle of the level.
/// Not for the thread that draws.
pub(super) fn put(level: &SharedState, name: &str, file: String) -> Result<(), String> {
    let system = StarSystemComponent {
        system_asset: StarSystemPath(file),
        easy_to_see_in_editor: true,
        planets_move: true,
        ..StarSystemComponent::default()
    };
    let mut state = level.write();
    if !state.scene.is_edit_mode() {
        return Err(t!("Orrery.Level.Playing").to_string());
    }
    add_object(
        &mut state,
        name,
        ObjectType::Empty,
        Transform::default(),
        vec![TypedComponent::new(system)],
    );
    Ok(())
}

/// Writes a new system under the first free name. Returns the file,
/// from the project's folder, and the name of the system.
fn new_file(project: &Path) -> Result<(String, String), String> {
    /// Two quick clicks must not find the same free name.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);

    let folder = project.join(FOLDER);
    virtual_fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let is_free = |number: &u32| {
        let taken = virtual_fs::exists(&folder.join(file_name(*number)));
        // When it cannot be told, better not to write there.
        matches!(taken, Ok(false))
    };
    let number = (1..10_000).find(is_free).ok_or("no name is free")?;
    let name = t!("Orrery.Level.NewName", number = number).to_string();
    let mut system = provider::new_system(&name);
    system.ensure_id(&mut new_random());
    let text = orrery_core::to_text(&system);
    let text = text.map_err(|error| error.to_string())?;
    virtual_fs::write_file_atomically(&folder.join(file_name(number)), text.as_bytes())
        .map_err(|error| error.to_string())?;
    Ok((format!("{FOLDER}/{}", file_name(number)), name))
}

fn file_name(number: u32) -> String {
    format!("solar_system_{number}.{EXTENSION}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_system_never_takes_the_name_of_another() {
        let project = std::env::temp_dir().join(format!("orrery_new_{}", std::process::id()));
        let (first, _) = new_file(&project).unwrap();
        virtual_fs::write_file(&project.join(&first), b"mine").unwrap();
        let (second, name) = new_file(&project).unwrap();
        assert_eq!(second, "assets/systems/solar_system_2.starsystem");
        assert_eq!(
            virtual_fs::read_file(&project.join(&first)).unwrap(),
            b"mine"
        );
        let text = virtual_fs::read_file(&project.join(&second)).unwrap();
        let made = orrery_core::from_text(std::str::from_utf8(&text).unwrap()).unwrap();
        assert_eq!(made.system.name, name);
        virtual_fs::delete_path(&project).unwrap();
    }
}
