//! Orrery (`pulsar.orrery`): lays out solar systems. The plugin's root crate,
//! the one place it registers what it contributes: the `.starsystem` file type
//! and its editor.
//!
//! The crates:
//!
//! - `orrery_core`: the file, orbits, units and belts. No engine, no UI.
//! - `orrery_design`: the rules of editing. No engine, no UI.
//! - `orrery_editor`: the tab that opens a system.

// The descriptor and the build: linking the root installs the plugin.
pulsar_plugins::installed!("pulsar-plugin.toml", build);

/// Everything the plugin registers.
pub fn build(p: &mut pulsar_plugins::PluginBuilder) {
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
}

// Hosts and tests reach the plugin's crates through its root.
pub use orrery_core;
pub use orrery_editor;

// The plugin as a library of its own, loaded by the editor from `plugins/editor`
// (`cargo build -p <this package> --release --features dll`).
#[cfg(feature = "dll")]
plugin_editor_api::export_library_plugin!();

#[cfg(test)]
mod tests {
    #[test]
    fn every_registration_resolves_to_the_plugin() {
        let ours: Vec<_> = pulsar_plugins::contributions()
            .into_iter()
            .filter(|summary| summary.origin == pulsar_plugins::origin!())
            .collect();
        assert!(ours
            .iter()
            .any(|summary| summary.category == "editor.provider"));
        for summary in &ours {
            assert_eq!(
                pulsar_plugins::plugin_of(summary.origin).map(|plugin| plugin.id.as_str()),
                Some("pulsar.orrery"),
                "{summary:?}"
            );
        }
    }
}
