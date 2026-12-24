//! What a designer places in a level: a star system.

use engine_class_derive::{engine_class, world_component};

/// The class name level files and scripts use.
pub const CLASS_NAME: &str = "StarSystemComponent";

pulsar_world_registry::asset_path_type! {
    /// A solar system file, project-relative.
    pub StarSystemPath,
    empty = "No star system",
    extensions = ["starsystem"]
}

/// Shows a solar system around this object: one object for each star, planet,
/// moon and place, at its real position at time zero.
#[engine_class(category = "Space", clone, debug, serialize, deserialize)]
#[category("Star System", category_color = "#E8B04A")]
#[category("Light", category_color = "#F4C542")]
#[serde(default)]
pub struct StarSystemComponent {
    /// Whether the bodies are in the level. Turning it off removes them.
    #[property(category = "Star System")]
    pub enabled: bool,
    /// The solar system to show, made in the Star System editor. Saving that
    /// file updates every level that shows it.
    // The name has to end in `_asset`: that is how packaging knows that the
    // value is a file the game needs.
    #[property(category = "Star System")]
    #[serde(alias = "system")]
    pub system_asset: StarSystemPath,
    /// The name or id of the body that sits at this object, with everything
    /// else placed around it. Choose the one the player is at: things near the
    /// middle of the world are the most exact. Empty: the middle of the system.
    #[property(category = "Star System")]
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
