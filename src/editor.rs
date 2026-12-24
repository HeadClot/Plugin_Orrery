//! What the plugin adds to the editor (the `editor` feature).

use orrery_component::StarSystemComponent;
use rust_i18n::t;
use ui_level_editor::commands::{CommandResult, TypedComponent};
use ui_level_editor::extend::{add_object, CreateEntry};
use ui_level_editor::scene_edit::{ObjectType, Transform};
use ui_level_editor::LevelEditorState;

pub(crate) fn build(p: &mut pulsar_plugins::PluginBuilder) {
    // The icon the editor shows beside this plugin (Extensions window).
    p.add(pulsar_plugins::PluginIcon {
        origin: p.origin(),
        format: pulsar_plugins::IconFormat::Png,
        bytes: include_bytes!("../icon.png"),
    });
    p.add(plugin_manager::PluginEditorProvider {
        origin: p.origin(),
        id: orrery_editor::PROVIDER_ID,
        create: orrery_editor::StarSystemEditorProvider::create,
    });
    p.add(CreateEntry {
        origin: p.origin(),
        id: "star_system",
        menu_label: Some(label),
        environment_label: None,
        quick_add: None,
        offered: None,
        order: 350,
        create: add_star_system,
    });
}

fn label() -> String {
    t!("Orrery.Create.StarSystem").to_string()
}

/// An empty star system: the designer picks the file in the inspector.
fn add_star_system(state: &mut LevelEditorState) -> CommandResult {
    add_object(
        state,
        &label(),
        ObjectType::Empty,
        Transform::default(),
        vec![TypedComponent::new(StarSystemComponent::default())],
    )
}
