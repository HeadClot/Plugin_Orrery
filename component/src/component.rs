//! What a designer places in a level: a solar system.

use engine_class_derive::{engine_class, world_component};

/// The class name level files and scripts use.
pub const CLASS_NAME: &str = "StarSystemComponent";

pulsar_world_registry::asset_path_type! {
    /// A solar system file, project-relative.
    pub StarSystemPath,
    // `orrery_editor` draws it, with a button that opens the map.
    editor = elsewhere,
    extensions = ["starsystem"]
}

/// Lets the editor's file picker read and write it.
#[cfg(feature = "editor")]
impl ui_common::asset_path_editor::AssetPathValue for StarSystemPath {
    fn from_path(path: String) -> Self {
        Self(path)
    }

    fn path(&self) -> &str {
        &self.0
    }
}

/// Shows a solar system around this object: one object for each star, planet,
/// moon and place, at its real position at time zero.
#[engine_class(category = "Space", clone, debug, serialize, deserialize)]
#[category("Solar System", category_color = "#E8B04A")]
#[category("Light", category_color = "#F4C542")]
#[serde(default)]
pub struct StarSystemComponent {
    /// Whether the bodies are in the level. Turning it off removes them.
    #[property(category = "Solar System")]
    pub enabled: bool,
    /// The solar system to show, made in the Solar System editor. Saving that
    /// file updates every level that shows it.
    // The name has to end in `_asset`: that is how packaging knows that the
    // value is a file the game needs.
    #[property(category = "Solar System")]
    #[serde(alias = "system")]
    pub system_asset: StarSystemPath,
    /// The name or id of the body that sits at this object, with everything
    /// else placed around it. Choose the one the player is at: things near the
    /// middle of the world are the most exact. Empty: the middle of the system.
    #[property(category = "Solar System")]
    pub origin_body: String,
    /// Every star lights the bodies around it, in its own colour. This light
    /// casts no shadows. Turn it off to light the level yourself.
    #[property(category = "Light")]
    pub star_light: bool,
    /// How strong that light is at the body in the middle. Bodies farther from
    /// the star get less, nearer ones more, as in reality. A sunny level is
    /// about 2.
    #[property(min = 0.0, max = 100.0, step = 0.1, category = "Light")]
    pub light_strength: f32,
}

impl Default for StarSystemComponent {
    fn default() -> Self {
        Self {
            enabled: true,
            system_asset: StarSystemPath::default(),
            origin_body: String::new(),
            star_light: true,
            light_strength: 2.0,
        }
    }
}

#[world_component]
impl StarSystemComponent {}
