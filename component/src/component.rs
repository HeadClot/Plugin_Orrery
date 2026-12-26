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
/// moon and place.
#[engine_class(category = "Space", clone, debug, serialize, deserialize)]
#[category("Solar System", category_color = "#E8B04A")]
#[category("Time", category_color = "#6FB1E8")]
#[category("Light", category_color = "#F4C542")]
#[category("Jump Points", category_color = "#9B7BE8")]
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
    /// Which file that is, whatever it is called, so that it is found again after it is
    /// renamed or moved. Filled in by the editor, and not shown.
    pub system_id: String,
    /// The name or id of the body that sits at this object, with everything
    /// else placed around it. Choose the one the player is at: things near the
    /// middle of the world are the most exact. Empty: the middle of the system.
    #[property(category = "Solar System")]
    pub origin_body: String,
    /// Show the bodies large and close together while you edit, so that all of
    /// them can be seen. Only for looking: the game always has the real sizes and
    /// places, so do not put your own objects beside a planet with this on.
    #[property(category = "Solar System")]
    pub easy_to_see_in_editor: bool,
    /// Whether the bodies move along their orbits in the game.
    #[property(category = "Time")]
    pub planets_move: bool,
    /// How many days go by in one second of the game. The Earth needs 365 days to
    /// go round the Sun. Lower it when ships have trouble catching up with planets.
    #[property(min = 0.0, max = 1000.0, step = 0.01, category = "Time")]
    pub days_per_second: f32,
    /// Whether planets, moons and rocks turn round their own axis in the game.
    /// What stands on their ground turns with them. A body with a linked level or
    /// class, or with objects of your own under it, does not turn. Physics on
    /// turning ground has not been tried.
    #[property(category = "Time")]
    pub planets_turn: bool,
    /// How many hours of a body's own day go by in one second of the game. The
    /// Earth's day has 24: at 0.01 it turns once in 40 minutes, and its ground
    /// moves 17 km a second. In real time it is 0.00028.
    #[property(min = 0.0, max = 24.0, step = 0.001, category = "Time")]
    pub turn_hours_per_second: f32,
    /// Every star lights the bodies around it, in its own colour. This light
    /// casts no shadows. Turn it off to light the level yourself.
    #[property(category = "Light")]
    pub star_light: bool,
    /// How strong that light is at the body in the middle. Bodies farther from
    /// the star get less, nearer ones more, as in reality. 2 is dim; 6 is
    /// bright.
    #[property(min = 0.0, max = 100.0, step = 0.1, category = "Light")]
    pub light_strength: f32,
    /// How much planets and moons shine in their own colour, so that the side
    /// away from the star is not black. 0 is off, as in reality. 0.05 is a soft
    /// glow. A body with its own model or material does not change.
    #[property(min = 0.0, max = 1.0, step = 0.01, category = "Light")]
    pub night_light: f32,
    /// Less flashing and shaking in and around jump points.
    #[property(category = "Jump Points")]
    pub calm_jumps: bool,
    /// How finely jump points and their tunnel are drawn: 1 low, 2 medium, 3
    /// high. Lower it for slower graphics cards.
    #[property(min = 1.0, max = 3.0, step = 1.0, category = "Jump Points")]
    pub jump_quality: u32,
    /// The jump points the game locked, so that saved games keep them. Not shown.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub locked_jumps: Vec<String>,
    /// The hidden jump points the game revealed. Not shown.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub revealed_jumps: Vec<String>,
}

impl Default for StarSystemComponent {
    fn default() -> Self {
        Self {
            enabled: true,
            system_asset: StarSystemPath::default(),
            system_id: String::new(),
            origin_body: String::new(),
            // Off, so that levels made before these were there stay the same. New
            // systems from the Create menu have both on.
            easy_to_see_in_editor: false,
            planets_move: false,
            days_per_second: 1.0,
            planets_turn: false,
            turn_hours_per_second: 0.01,
            star_light: true,
            light_strength: 6.0,
            night_light: 0.05,
            calm_jumps: false,
            jump_quality: 3,
            locked_jumps: Vec::new(),
            revealed_jumps: Vec::new(),
        }
    }
}

#[world_component]
impl StarSystemComponent {}
