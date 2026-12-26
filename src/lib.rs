//! Orrery (`pulsar.orrery`): lays out solar systems. The plugin's root crate,
//! the one place it registers what it contributes.
//!
//! The crates:
//!
//! - `orrery_core`: the file, orbits, units and belts. No engine, no UI.
//! - `orrery_component`: a solar system in a level. Games link it.
//! - `orrery_design`: the rules of editing. No engine, no UI.
//! - `orrery_editor`: the tab that opens a system.

// The descriptor and the build: linking the root installs the plugin.
pulsar_plugins::installed!("pulsar-plugin.toml", build);

// The level editor's text (`locales/`).
#[cfg(feature = "editor")]
rust_i18n::i18n!("locales", fallback = "en");

#[cfg(feature = "editor")]
mod editor;
mod events;
#[cfg(feature = "editor")]
// The tool takes one argument for each thing it can do, and its macro drops an
// allow on the function itself.
#[allow(clippy::too_many_arguments)]
mod probe;
#[cfg(feature = "gpu")]
mod rendering;
mod runtime;

/// Everything the plugin registers.
pub fn build(p: &mut pulsar_plugins::PluginBuilder) {
    runtime::build(p);
    #[cfg(feature = "gpu")]
    rendering::build(p);
    #[cfg(feature = "editor")]
    editor::build(p);
    #[cfg(feature = "editor")]
    probe::build(p);
}

// Hosts and tests reach the plugin's crates through its root. Game code asks
// about solar systems through `orrery_component`.
pub use orrery_component;
pub use orrery_core;
#[cfg(feature = "editor")]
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
            .any(|summary| summary.category == "component.class"));
        for summary in &ours {
            assert_eq!(
                pulsar_plugins::plugin_of(summary.origin).map(|plugin| plugin.id.as_str()),
                Some("pulsar.orrery"),
                "{summary:?}"
            );
        }
    }
}
