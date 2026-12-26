//! The `.starsystem` file type and the editor that opens it.

use crate::assistant;
use crate::panel::StarSystemEditor;
use gpui::{App, AppContext as _, Window};
use orrery_core::{galaxy, BodyId, System, EXTENSION};
use orrery_design::starts::Start;
use plugin_editor_api::*;
use plugin_manager::{BuiltinEditorProvider, EditorContext};
use rust_i18n::t;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use ui::dock::PanelView;
use ui::IconName;

/// The provider's id (the registration's).
pub const PROVIDER_ID: &str = "com.pulsar.star-system-editor";
const EDITOR_ID: &str = "star-system-editor";
pub(crate) const ICON: IconName = IconName::PlanetSat;

/// Opens `.starsystem` files.
pub struct StarSystemEditorProvider;

impl StarSystemEditorProvider {
    /// The registration's factory.
    pub fn create() -> Arc<dyn BuiltinEditorProvider> {
        Arc::new(Self)
    }
}

/// The name of a system from the content browser's New menu.
const NEW: &str = "New system";

/// What a new file holds: the first starting point. The map offers the others
/// until something is changed. Ids only have to differ inside one file, so every
/// new file may have the same ones.
pub(crate) fn new_system(name: &str) -> System {
    let mut system = System::with_one_star(name, BodyId::new("star0000"));
    Start::QuietFamily.apply(&mut system);
    system
}

/// Packs a system as it is, and says which models and materials it needs, so that
/// a packaged game has them too.
fn cook(context: &CookContext<'_>) -> Result<CookOutput, String> {
    let copy = file_types::copy_file_for_cook(context)?;
    let galaxy = context.project_root.join(galaxy::PATH);
    let has_galaxy = engine_fs::virtual_fs::exists(&galaxy).unwrap_or(false);
    let text = copy.files.first().map(|file| file.bytes.as_slice());
    let text = std::str::from_utf8(text.unwrap_or_default()).map_err(|error| error.to_string())?;
    let mut needed: BTreeSet<String> = match orrery_core::from_text(text) {
        Ok(loaded) => {
            let looks = loaded
                .system
                .bodies
                .values()
                .filter_map(|b| b.look.as_ref());
            // The systems its jump points lead to are needed too. Each of them
            // names its own, so the whole network is packed.
            let bodies = loaded.system.bodies.values();
            let far = bodies.filter_map(|b| b.jump.as_ref());
            looks
                .flat_map(|look| look.files().map(str::to_owned))
                .chain(far.flat_map(|jump| {
                    let files = [
                        &jump.to_system_asset,
                        &jump.open_sound_asset,
                        &jump.tunnel_sound_asset,
                    ];
                    files.into_iter().filter(|file| !file.is_empty()).cloned()
                }))
                .collect()
        }
        Err(error) => {
            // The game says the same, and shows nothing for it.
            tracing::warn!("a solar system is packed that cannot be read: {error}");
            BTreeSet::new()
        }
    };
    // The game asks it where the systems are.
    if has_galaxy {
        needed.insert(galaxy::PATH.to_owned());
    }
    Ok(CookOutput::new(copy.files, needed.into_iter().collect()))
}

/// Packs the galaxy file as it is.
fn cook_galaxy(context: &CookContext<'_>) -> Result<CookOutput, String> {
    let copy = file_types::copy_file_for_cook(context)?;
    Ok(CookOutput::new(copy.files, Vec::new()))
}

impl BuiltinEditorProvider for StarSystemEditorProvider {
    fn provider_id(&self) -> &str {
        PROVIDER_ID
    }

    fn file_types(&self) -> Vec<FileTypeDefinition> {
        vec![
            FileTypeDefinition {
                id: FileTypeId::new(EXTENSION),
                extension: EXTENSION.to_owned(),
                display_name: t!("Orrery.Tab.Name").to_string(),
                icon: ICON,
                color: gpui::rgb(0x5B9EE0).into(),
                structure: FileStructure::Standalone,
                default_content: serde_json::to_value(new_system(NEW)).unwrap_or_default(),
                creation_directory: None,
                cook,
                categories: vec!["World".to_owned()],
            },
            // Written by the *Connections* view, never created from the menu, and
            // no tab of its own. It is a file type so that a game gets it.
            FileTypeDefinition {
                id: FileTypeId::new(galaxy::EXTENSION),
                extension: galaxy::EXTENSION.to_owned(),
                display_name: t!("Orrery.Net.File").to_string(),
                icon: ICON,
                color: gpui::rgb(0x5B9EE0).into(),
                structure: FileStructure::Standalone,
                default_content: serde_json::Value::String(String::new()),
                creation_directory: None,
                cook: cook_galaxy,
                categories: vec!["World".to_owned()],
            },
        ]
    }

    fn editors(&self) -> Vec<EditorMetadata> {
        vec![EditorMetadata {
            id: EditorId::new(EDITOR_ID),
            display_name: "Solar System Editor".into(),
            supported_file_types: vec![FileTypeId::new(EXTENSION)],
        }]
    }

    fn can_handle(&self, editor_id: &EditorId) -> bool {
        editor_id.as_str() == EDITOR_ID
    }

    fn create_editor(
        &self,
        file_path: PathBuf,
        editor_context: &EditorContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<Arc<dyn PanelView>, PluginError> {
        let project = editor_context.project_root.clone();
        let undo = &editor_context.services.undo;
        let panel = cx.new(|cx| StarSystemEditor::new(file_path, project, undo, window, cx));
        assistant::remember(&panel, cx);
        Ok(Arc::new(panel))
    }

    fn ai_tools(&self) -> Vec<AiToolDefinition> {
        assistant::tools()
    }

    fn execute_ai_tool(
        &self,
        file_path: &Path,
        tool_name: &str,
        tool_args: serde_json::Value,
    ) -> Result<serde_json::Value, PluginError> {
        assistant::run(file_path, tool_name, tool_args)
            .map_err(|message| PluginError::Other { message })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_file_reads_back() {
        let types = StarSystemEditorProvider.file_types();
        assert_eq!(types.len(), 2);
        assert!(!types[1].is_creatable());
        assert!(types[0].is_creatable());
        let text = types[0].default_content.to_string();
        let loaded = orrery_core::from_text(&text).expect("the new file reads back");
        assert_eq!(loaded.system, new_system(NEW));
        assert_eq!(loaded.notes, []);
    }
}
