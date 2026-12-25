//! What the plugin adds to the editor (the `editor` feature).

use rust_i18n::t;
use ui_common::asset_thumbnails::ThumbnailRendererRegistration;
use ui_level_editor::extend::{CameraFraming, CreateEntry};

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
        create: orrery_editor::level::create_solar_system,
    });
    // The planet button in the header of the Hierarchy: always in view, for a
    // planet's inspector can only show one after scrolling. The engine has buttons
    // there only as create entries; this one makes nothing.
    p.add(CreateEntry {
        origin: p.origin(),
        id: "orrery_open",
        menu_label: None,
        environment_label: None,
        quick_add: Some((|| ui::IconName::PlanetSat, open_label)),
        offered: None,
        order: 351,
        create: orrery_editor::level::open_selected,
    });
    // The picture of a solar system in the content browser.
    p.add(ThumbnailRendererRegistration {
        origin: p.origin(),
        extension: orrery_core::EXTENSION,
        render: orrery_editor::pictures::of_file,
    });
    // How Focus, and "Show in the level", look at a planet.
    p.add(CameraFraming {
        origin: p.origin(),
        id: "orrery.bodies",
        frame: orrery_editor::level::frame,
    });
}

fn label() -> String {
    t!("Orrery.Create.StarSystem").to_string()
}

fn open_label() -> String {
    t!("Orrery.Open.Selected").to_string()
}
