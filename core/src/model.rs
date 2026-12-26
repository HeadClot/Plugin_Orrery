//! What a solar system and its bodies hold, as saved in the file.
//!
//! Only what the designer decided is here. What follows from it (gravity,
//! density, orbit time) is worked out by [`crate::links`], so the two can never
//! disagree. Each part keeps the fields it does not know in `other` and writes
//! them back, so a file from a newer version loses nothing.

use crate::{BodyId, Random};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The version of the file format this code writes.
pub const FORMAT: u32 = 1;

/// A list of names saved as text. A name this version does not know is kept.
macro_rules! names {
    ($(#[$about:meta])* $name:ident { $($(#[$each:meta])* $variant:ident = $text:literal,)* }) => {
        $(#[$about])*
        #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(from = "String", into = "String")]
        pub enum $name {
            $($(#[$each])* $variant,)*
            /// A name from a newer version of the tool.
            Other(String),
        }

        impl $name {
            /// Every name this version knows.
            pub const ALL: &'static [$name] = &[$($name::$variant),*];

            /// The name as the file holds it.
            pub fn as_str(&self) -> &str {
                match self {
                    $(Self::$variant => $text,)*
                    Self::Other(name) => name,
                }
            }
        }

        impl From<String> for $name {
            fn from(name: String) -> Self {
                match name.as_str() {
                    $($text => Self::$variant,)*
                    _ => Self::Other(name),
                }
            }
        }

        impl From<$name> for String {
            fn from(name: $name) -> Self {
                name.as_str().to_owned()
            }
        }
    };
}

names! {
    /// What a body is.
    Kind {
        Star = "star",
        Planet = "planet",
        Moon = "moon",
        Asteroid = "asteroid",
        Comet = "comet",
        /// Many small rocks described by one recipe: a belt, a ring or a cluster.
        Field = "field",
        /// The invisible balance point a pair goes round. Its mass is its members'.
        Barycentre = "barycentre",
        /// A place, not a rock: a station, beacon or jump point.
        Marker = "marker",
        Cloud = "cloud",
        /// Anything man-made with a shape: a station, satellite, gate or wreck.
        Structure = "structure",
    }
}

/// What a kind is and may do, one function for each question. Ask these instead of
/// comparing kinds, so that a new kind is decided here and nowhere else.
impl Kind {
    /// Has a radius and a mass of its own.
    pub fn has_substance(&self) -> bool {
        matches!(
            self,
            Self::Star | Self::Planet | Self::Moon | Self::Asteroid | Self::Comet
        )
    }

    /// Has a surface with air, water and weather.
    pub fn has_ground(&self) -> bool {
        matches!(self, Self::Planet | Self::Moon)
    }

    /// Can have natural bodies round it.
    pub fn holds_bodies(&self) -> bool {
        matches!(
            self,
            Self::Star | Self::Planet | Self::Moon | Self::Barycentre
        )
    }

    /// Can have at least something round it: structures go round small rocks too.
    pub fn holds_anything(&self) -> bool {
        self.holds_bodies() || self.has_substance()
    }

    /// Whether something of this kind may go round `parent`.
    pub fn may_go_round(&self, parent: &Kind) -> bool {
        parent.holds_bodies() || (*self == Self::Structure && parent.has_substance())
    }

    /// Others keep out of its way when a free orbit is looked for. Belts leave
    /// room for planets, and structures are too small to be in the way.
    pub fn takes_up_room(&self) -> bool {
        !matches!(self, Self::Field | Self::Structure)
    }

    /// Its mass pulls at others.
    pub fn attracts(&self) -> bool {
        *self != Self::Structure
    }

    /// Can wear a model, a class or a level.
    pub fn can_have_look(&self) -> bool {
        self.has_substance() || *self == Self::Structure
    }

    /// Can have the ground of a planet file. Stars and man-made things cannot.
    pub fn can_have_ground(&self) -> bool {
        self.has_substance() && *self != Self::Star
    }

    /// Is only a place or a thin cloud: the rules about orbits do not apply.
    pub fn is_loose(&self) -> bool {
        matches!(self, Self::Marker | Self::Cloud | Self::Structure)
    }
}

names! {
    /// Where the front of a structure points.
    Facing {
        /// At what it goes round.
        Parent = "parent",
        /// At the star that is brightest there.
        Star = "star",
        /// Along its orbit.
        Forward = "forward",
        /// Nowhere for long: it turns by itself.
        Itself = "itself",
    }
}

names! {
    /// How a body gets its place.
    OrbitMode {
        /// Goes round its parent as time passes.
        Moving = "moving",
        /// Stays where its orbit puts it at time zero.
        Held = "held",
        /// Has no orbit, only a plain position beside its parent.
        Fixed = "fixed",
    }
}

names! {
    /// The broad type of a planet or moon.
    SurfaceClass {
        Barren = "barren",
        Rocky = "rocky",
        Desert = "desert",
        Ocean = "ocean",
        Earthlike = "earthlike",
        Ice = "ice",
        Lava = "lava",
        GasGiant = "gas_giant",
        IceGiant = "ice_giant",
        Dwarf = "dwarf",
    }
}

names! {
    /// How a field's rocks are spread.
    FieldShape {
        /// A wide band round a star.
        Belt = "belt",
        /// A flat disc round a planet.
        Ring = "ring",
        /// A ball of rocks at the field's own place.
        Cluster = "cluster",
    }
}

fn one() -> f64 {
    1.0
}

fn is_off(value: &bool) -> bool {
    !value
}

fn is_file_seed(seed: &u32) -> bool {
    *seed == 0
}

fn is_zero(value: &[f64; 3]) -> bool {
    *value == [0.0; 3]
}

/// One solar system: the whole file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct System {
    /// The version of the file format. A newer file keeps its own number.
    pub format: u32,
    /// Tells this file from all others, so that levels find it after it was renamed
    /// or moved. Empty until the editor saves the file.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    pub name: String,
    /// The calendar date of time zero, such as `2950-01-01`. Only for show.
    #[serde(default)]
    pub epoch: String,
    /// Sizes in the game compared with real sizes. 1 is real.
    #[serde(default = "one")]
    pub size_scale: f64,
    /// Distances in the game compared with real distances. 1 is real.
    #[serde(default = "one")]
    pub distance_scale: f64,
    /// The speed travel times are worked out from.
    #[serde(default = "default_cruise_speed")]
    pub cruise_speed_km_s: f64,
    /// Every body by id. In the file, a list in id order.
    #[serde(default, with = "body_list")]
    pub bodies: BTreeMap<BodyId, Body>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

fn default_cruise_speed() -> f64 {
    50_000.0
}

/// One body: a star, planet, moon, rock, field, balance point or marker.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Body {
    pub id: BodyId,
    pub name: String,
    pub kind: Kind,
    /// The body it goes round. Only the middle of the system has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<BodyId>,
    /// Its place among its siblings in the outliner, smallest first.
    #[serde(default)]
    pub order: f64,
    /// The other half of a pair that goes round the same balance point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair_with: Option<BodyId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orbit: Option<Orbit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius_km: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass_kg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spin: Option<Spin>,
    /// Its colour on the map, as `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub star: Option<Star>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<Surface>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rock: Option<Rock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<Field>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marker: Option<Marker>,
    /// Where it leads, when it is a jump point into another system.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jump: Option<Jump>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cloud: Option<Cloud>,
    /// What only man-made things have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structure: Option<Structure>,
    /// The designer's own word for what it is, such as "Shipyard".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub type_name: Option<String>,
    /// The designer's own values, by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, crate::values::OwnValue>,
    /// The level or class that appears at this body in the game.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// A model or material of the project instead of the plain sphere. Not used
    /// while there is `content`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<OwnLook>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    #[serde(default, skip_serializing_if = "is_off")]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "is_off")]
    pub hidden_in_editor: bool,
    /// Values that Generate leaves as they are, by the key of their field.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub locked_values: BTreeSet<String>,
    /// Warnings the designer wants to keep as they are, by the key of the check.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub intended: BTreeMap<String, Intended>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// A look that the project brings along.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OwnLook {
    /// The model that stands in place of the sphere, as large as the body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh_asset: Option<String>,
    /// The planet file that gives a planet, moon or rock its ground, in place of
    /// the sphere. It goes before a model and materials.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planet_asset: Option<String>,
    /// Gives the ground of `planet_asset` other land than the file's, so that one
    /// file serves several bodies. 0 is the file's own.
    #[serde(default, skip_serializing_if = "is_file_seed")]
    pub planet_seed: u32,
    /// The materials it wears. One is worn by the whole model, or by the sphere if
    /// there is no model. Several go to the parts of the model in their order, and
    /// an empty one leaves its part as the model has it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub material_assets: Vec<String>,
    /// One of the shapes that come with the tool, for a structure without a model.
    /// An unknown one shows as a plain box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
    /// Turns it upright: degrees about X, Y and Z, as objects of a level turn.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn_deg: [f64; 3],
    /// Moves a model that is not in its own middle, in metres of the model itself.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub move_m: [f64; 3],
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl OwnLook {
    /// Whether it names a planet file.
    pub fn has_planet(&self) -> bool {
        let planet = self.planet_asset.as_deref();
        planet.is_some_and(|planet| !planet.trim().is_empty())
    }

    /// The files it needs: the planet, the model and the materials.
    pub fn files(&self) -> impl Iterator<Item = &str> {
        let materials = self.material_assets.iter();
        let all = self.planet_asset.iter().chain(&self.mesh_asset);
        let all = all.chain(materials);
        all.map(|file| file.trim()).filter(|file| !file.is_empty())
    }

    /// Takes one file out. The materials of the other parts keep their places.
    pub fn forget(&mut self, file: &str) {
        self.mesh_asset.take_if(|asset| asset.trim() == file);
        if self
            .planet_asset
            .take_if(|asset| asset.trim() == file)
            .is_some()
        {
            self.planet_seed = 0;
        }
        for material in &mut self.material_assets {
            if material.trim() == file {
                material.clear();
            }
        }
        if self.material_assets.iter().all(|one| one.trim().is_empty()) {
            self.material_assets.clear();
        }
    }

    /// Whether it says nothing, so that it does not have to be saved.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// A warning that was accepted.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Intended {
    /// Stands for the orbits and sizes it was accepted for. The warning is back
    /// when they no longer give the same mark.
    pub mark: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// The path a body follows round its parent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Orbit {
    pub mode: OrbitMode,
    /// Halfway between the closest and farthest points (semi-major axis).
    pub average_distance_km: f64,
    /// 0 is a circle; always below 1 (eccentricity).
    #[serde(default)]
    pub roundness: f64,
    /// 0 to 180. Above 90 the body goes round backwards (inclination).
    #[serde(default)]
    pub tilt_deg: f64,
    /// Where the orbit climbs through the flat plane (longitude of ascending node).
    #[serde(default)]
    pub tilt_direction_deg: f64,
    /// Which way the closest point lies (argument of periapsis).
    #[serde(default)]
    pub orbit_direction_deg: f64,
    /// How far round the body is at time zero (mean anomaly).
    #[serde(default)]
    pub phase_deg: f64,
    /// An orbit time chosen by the designer instead of the worked-out one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orbit_time_days: Option<f64>,
    /// The place beside the parent when the mode is `fixed`. Y is up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_position_km: Option<[f64; 3]>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// How a body turns.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Spin {
    /// One full turn. Not used while tidally locked.
    pub day_hours: f64,
    #[serde(default)]
    pub axial_tilt_deg: f64,
    #[serde(default)]
    pub start_deg: f64,
    /// Always shows its parent the same side.
    #[serde(default, skip_serializing_if = "is_off")]
    pub tidally_locked: bool,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Star {
    pub temperature_k: f64,
    /// Light given off, compared with the Sun.
    pub brightness_suns: f64,
    /// Replaces the colour that follows from the temperature.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_override: Option<String>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    pub class: SurfaceClass,
    /// Air pressure at the ground. The Earth's is about 1.
    #[serde(default)]
    pub pressure_bar: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub air: String,
    /// The share of light it reflects, 0 to 1.
    #[serde(default)]
    pub reflectivity: f64,
    #[serde(default)]
    pub cloud_cover: f64,
    #[serde(default)]
    pub ocean_cover: f64,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// What only asteroids and comets have.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rock {
    /// Length compared with width. 1 is round.
    #[serde(default = "one")]
    pub stretch: f64,
    #[serde(default)]
    pub wobble_deg: f64,
    #[serde(default, skip_serializing_if = "is_off")]
    pub tail: bool,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// The recipe of a belt, ring or cluster. Belts and rings lie round their
/// parent; a cluster lies round its own place and reaches out to `outer_km`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub shape: FieldShape,
    #[serde(default)]
    pub inner_km: f64,
    pub outer_km: f64,
    #[serde(default)]
    pub thickness_km: f64,
    #[serde(default)]
    pub tilt_deg: f64,
    #[serde(default)]
    pub tilt_direction_deg: f64,
    /// How many rocks the whole field has.
    pub amount: u64,
    pub smallest_rock_m: f64,
    pub largest_rock_m: f64,
    /// Bands without rocks, as `[inner, outer]` distances.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gaps_km: Vec<[f64; 2]>,
    /// What the rocks are made of: material names with their shares.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub materials: BTreeMap<String, f64>,
    /// The same seed always gives the same rocks.
    pub seed: u64,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    pub icon: String,
    /// How near a ship must be to count as arrived.
    #[serde(default)]
    pub capture_radius_km: f64,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// The way from this point to another one. The far end is named by its system file
/// and its body, so that it is found again after the file is renamed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Jump {
    /// The other system's own id. Empty while that file has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub to_system_id: String,
    /// The other system file, project-relative. The name ends in `_asset`, which
    /// tells packaging that the game needs the file.
    pub to_system_asset: String,
    /// The body at the far end.
    pub to_body: BodyId,
    /// Whether the far end leads back here.
    #[serde(default = "yes")]
    pub two_way: bool,
    /// How wide the ball of space is that a ship flies into, in metres. Never
    /// scaled: it is a size a ship meets.
    #[serde(default = "Jump::mouth", skip_serializing_if = "Jump::is_mouth")]
    pub mouth_m: f64,
    /// How long a ship is in the tunnel.
    #[serde(default = "Jump::tunnel", skip_serializing_if = "Jump::is_tunnel")]
    pub tunnel_seconds: f64,
    #[serde(default, skip_serializing_if = "JumpStart::is_fly_in")]
    pub start: JumpStart,
    /// The fastest a ship comes out, in metres per second. It keeps the speed it
    /// came with up to this.
    #[serde(
        default = "Jump::exit_speed",
        skip_serializing_if = "Jump::is_exit_speed"
    )]
    pub exit_speed_m_s: f64,
    /// Which way a ship comes out, turned from facing the middle of the system:
    /// round to the side, in degrees.
    #[serde(default, skip_serializing_if = "is_no_turn")]
    pub exit_turn_deg: f64,
    /// The same, up (above 0) or down.
    #[serde(default, skip_serializing_if = "is_no_turn")]
    pub exit_tilt_deg: f64,
    /// The game has to reveal it before it can be used.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden_at_first: bool,
    /// The colour of this point, `#rrggbb`: its gas and ball, the tunnel on this
    /// side and the cloud a ship comes out into. Without one, the colour of the
    /// system's star.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// How large the gas cloud round the point is, against its usual size. 0 is
    /// no cloud. It does not change the ball a ship flies into.
    #[serde(default = "Jump::cloud", skip_serializing_if = "Jump::is_cloud")]
    pub cloud_scale: f64,
    /// What surrounds the opening of the ball. It changes only the look.
    #[serde(default, skip_serializing_if = "Opening::is_clear_glass")]
    pub opening: Opening,
    /// How many pairs of buoys lead to the mouth, from the side ships come out
    /// on. 0 is none. They are scenery.
    #[serde(default = "Jump::buoy_pairs", skip_serializing_if = "Jump::is_buoys")]
    pub buoys: u32,
    /// The sound of this point as it opens, and the one heard in the tunnel
    /// entered through it: project-relative files. The names end in `_asset`,
    /// which tells packaging that the game needs them. Empty is silent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub open_sound_asset: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tunnel_sound_asset: String,
    /// It opens and shuts, and its tunnel is dangerous. Each end has its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unstable: bool,
    /// How unstable, 0 to 100: how much comes at a ship, and how hard it hits.
    #[serde(
        default = "Jump::instability",
        skip_serializing_if = "Jump::is_instability"
    )]
    pub instability: f64,
    /// How long it stays open, and then shut.
    #[serde(default = "Jump::open", skip_serializing_if = "Jump::is_open")]
    pub open_seconds: f64,
    #[serde(default = "Jump::shut", skip_serializing_if = "Jump::is_shut")]
    pub shut_seconds: f64,
    /// What happens to a ship in the tunnel when the point shuts.
    #[serde(default, skip_serializing_if = "OnShut::is_off_course")]
    pub on_shut: OnShut,
    /// The damage of one hit, of 100. 0 is what follows from how unstable it is.
    #[serde(default, skip_serializing_if = "is_no_turn")]
    pub hit_damage: f64,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// What surrounds the opening of a jump point's ball, where the ride is seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Opening {
    /// The cloud behind, bent by the ball as by a glass marble.
    #[default]
    ClearGlass,
    /// A bright skin that glows in the point's colour.
    GlowingSkin,
    /// No ball at all: a hole torn in the cloud.
    NoBall,
    /// Threads of light winding into the hole.
    SwirlingThreads,
    /// A dark, slowly swirling skin.
    DarkRing,
}

impl Opening {
    fn is_clear_glass(&self) -> bool {
        *self == Self::ClearGlass
    }
}

/// What a point that shuts does to a ship already in its tunnel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnShut {
    /// It comes out some way from the far point.
    #[default]
    OffCourse,
    /// Nothing changes.
    Normal,
    /// It comes out where it went in.
    ThrownBack,
}

impl OnShut {
    fn is_off_course(&self) -> bool {
        *self == Self::OffCourse
    }
}

/// How a jump starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JumpStart {
    /// By flying into the mouth.
    #[default]
    FlyIn,
    /// The game starts it: for permits and toll gates.
    Ask,
}

impl JumpStart {
    fn is_fly_in(&self) -> bool {
        *self == Self::FlyIn
    }
}

impl Jump {
    pub const MOUTH_M: f64 = 200.0;
    pub const TUNNEL_SECONDS: f64 = 12.0;
    pub const EXIT_SPEED_M_S: f64 = 500.0;
    pub const CLOUD_SCALE: f64 = 1.0;

    pub const BUOYS: u32 = 5;
    /// The longest lane there is.
    pub const MOST_BUOYS: u32 = 12;

    pub const INSTABILITY: f64 = 50.0;
    pub const OPEN_SECONDS: f64 = 20.0;
    pub const SHUT_SECONDS: f64 = 8.0;

    fn instability() -> f64 {
        Self::INSTABILITY
    }

    fn open() -> f64 {
        Self::OPEN_SECONDS
    }

    fn shut() -> f64 {
        Self::SHUT_SECONDS
    }

    fn is_instability(value: &f64) -> bool {
        *value == Self::INSTABILITY
    }

    fn is_open(value: &f64) -> bool {
        *value == Self::OPEN_SECONDS
    }

    fn is_shut(value: &f64) -> bool {
        *value == Self::SHUT_SECONDS
    }

    fn cloud() -> f64 {
        Self::CLOUD_SCALE
    }

    fn is_cloud(value: &f64) -> bool {
        *value == Self::CLOUD_SCALE
    }

    fn buoy_pairs() -> u32 {
        Self::BUOYS
    }

    fn is_buoys(value: &u32) -> bool {
        *value == Self::BUOYS
    }

    fn mouth() -> f64 {
        Self::MOUTH_M
    }

    fn tunnel() -> f64 {
        Self::TUNNEL_SECONDS
    }

    fn exit_speed() -> f64 {
        Self::EXIT_SPEED_M_S
    }

    fn is_mouth(value: &f64) -> bool {
        *value == Self::MOUTH_M
    }

    fn is_tunnel(value: &f64) -> bool {
        *value == Self::TUNNEL_SECONDS
    }

    fn is_exit_speed(value: &f64) -> bool {
        *value == Self::EXIT_SPEED_M_S
    }
}

/// A two-way link that leads nowhere yet, with the usual settings.
impl Default for Jump {
    fn default() -> Self {
        Self {
            to_system_id: String::new(),
            to_system_asset: String::new(),
            to_body: BodyId::new(""),
            two_way: true,
            mouth_m: Self::MOUTH_M,
            tunnel_seconds: Self::TUNNEL_SECONDS,
            start: JumpStart::FlyIn,
            exit_speed_m_s: Self::EXIT_SPEED_M_S,
            exit_turn_deg: 0.0,
            exit_tilt_deg: 0.0,
            hidden_at_first: false,
            color: None,
            cloud_scale: Self::CLOUD_SCALE,
            opening: Opening::ClearGlass,
            buoys: Self::BUOYS,
            open_sound_asset: String::new(),
            tunnel_sound_asset: String::new(),
            unstable: false,
            instability: Self::INSTABILITY,
            open_seconds: Self::OPEN_SECONDS,
            shut_seconds: Self::SHUT_SECONDS,
            on_shut: OnShut::OffCourse,
            hit_damage: 0.0,
            other: Map::new(),
        }
    }
}

fn yes() -> bool {
    true
}

fn is_no_turn(value: &f64) -> bool {
    *value == 0.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cloud {
    pub size_km: f64,
    /// 0 is empty, 1 is as thick as it gets.
    pub density: f64,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// What only structures have.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Structure {
    /// Left out: at what it goes round.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facing: Option<Facing>,
    /// Seconds of the game for one turn, when it turns by itself. Below 0 it turns
    /// the other way. Left out: [`Structure::TURN_SECONDS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_seconds: Option<f64>,
    /// Makes its look this long, in metres. Left out: the size it was made in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub longest_side_m: Option<f64>,
    /// How high above the ground a preset starts, in radii of what it goes round.
    /// Not used once it is placed. Left out: [`Structure::HEIGHT_RADII`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_radii: Option<f64>,
    /// Where it stands on the ground of what it goes round. Left out: it is in
    /// orbit. The orbit stays in the file, for an older version of this tool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<Ground>,
    /// In a running game its look is left out until the camera is this near, in
    /// kilometres. Left out: it is always shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen_within_km: Option<f64>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

/// A place on the ground.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ground {
    /// North of the equator, -90 to 90.
    #[serde(default)]
    pub latitude_deg: f64,
    /// East of where the map of the planet has its middle.
    #[serde(default)]
    pub longitude_deg: f64,
    /// From the ball of its planet to the middle of the model, in metres of the
    /// game. On hills this holds how high they are, so a game need not ask.
    #[serde(default)]
    pub height_m: f64,
    /// From the ground right below it to the middle of the model, in metres of the
    /// game. The editor keeps `height_m` right by this when the ground is another.
    /// `None` in older files: there `height_m` stays as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub above_m: Option<f64>,
    /// Where its front points: 0 is north, 90 is east.
    #[serde(default)]
    pub heading_deg: f64,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Structure {
    /// One turn takes this long unless the file says otherwise.
    pub const TURN_SECONDS: f64 = 60.0;
    /// Low above the ground, as the first space stations were.
    pub const HEIGHT_RADII: f64 = 0.06;
}

impl Orbit {
    /// A circle at `distance_km`, starting `phase_deg` round.
    pub fn circle(distance_km: f64, phase_deg: f64) -> Self {
        Self {
            mode: OrbitMode::Moving,
            average_distance_km: distance_km,
            roundness: 0.0,
            tilt_deg: 0.0,
            tilt_direction_deg: 0.0,
            orbit_direction_deg: 0.0,
            phase_deg,
            orbit_time_days: None,
            fixed_position_km: None,
            other: Map::new(),
        }
    }
}

impl Body {
    /// Where its front points. Only for structures.
    pub fn facing(&self) -> Facing {
        let chosen = self.structure.as_ref();
        let chosen = chosen.and_then(|structure| structure.facing.clone());
        chosen.unwrap_or(Facing::Parent)
    }

    /// Whether a level or class is linked, which then stands in for its look.
    pub fn has_content(&self) -> bool {
        let link = self.content.as_deref().unwrap_or_default();
        !link.trim().is_empty()
    }

    /// A body with nothing but a name and a kind.
    pub fn new(id: BodyId, name: impl Into<String>, kind: Kind) -> Self {
        Self {
            id,
            name: name.into(),
            kind,
            parent: None,
            order: 0.0,
            pair_with: None,
            orbit: None,
            radius_km: None,
            mass_kg: None,
            spin: None,
            color: None,
            star: None,
            surface: None,
            rock: None,
            field: None,
            marker: None,
            jump: None,
            cloud: None,
            structure: None,
            type_name: None,
            values: BTreeMap::new(),
            content: None,
            look: None,
            tags: Vec::new(),
            notes: String::new(),
            locked: false,
            hidden_in_editor: false,
            locked_values: BTreeSet::new(),
            intended: BTreeMap::new(),
            other: Map::new(),
        }
    }
}

impl System {
    /// A system with no bodies.
    pub fn empty(name: impl Into<String>) -> Self {
        Self {
            format: FORMAT,
            id: String::new(),
            name: name.into(),
            epoch: "2950-01-01".to_owned(),
            size_scale: 1.0,
            distance_scale: 1.0,
            cruise_speed_km_s: default_cruise_speed(),
            bodies: BTreeMap::new(),
            other: Map::new(),
        }
    }

    /// What a new file holds: one star like the Sun.
    pub fn with_one_star(name: impl Into<String>, star: BodyId) -> Self {
        use crate::constants::{SUN_MASS_KG, SUN_RADIUS_KM};
        let mut system = Self::empty(name);
        let mut body = Body::new(star, "Star", Kind::Star);
        body.radius_km = Some(SUN_RADIUS_KM);
        body.mass_kg = Some(SUN_MASS_KG);
        body.color = Some("#ffd27a".to_owned());
        body.star = Some(Star {
            temperature_k: 5_772.0,
            brightness_suns: 1.0,
            color_override: None,
            other: Map::new(),
        });
        system.insert(body);
        system
    }

    /// Adds `body`, or replaces the one with its id.
    pub fn insert(&mut self, body: Body) {
        self.bodies.insert(body.id.clone(), body);
    }

    pub fn body(&self, id: &BodyId) -> Option<&Body> {
        self.bodies.get(id)
    }

    /// An id no body here has.
    pub fn free_id(&self, random: &mut Random) -> BodyId {
        loop {
            let id = BodyId::from_random(random.next());
            if !self.bodies.contains_key(&id) {
                return id;
            }
        }
    }

    /// Gives the file an id if it has none.
    pub fn ensure_id(&mut self, random: &mut Random) {
        if self.id.is_empty() {
            self.id = format!("{:016x}{:016x}", random.next(), random.next());
        }
    }

    /// The bodies directly round `parent` (`None`: the middle of the system),
    /// in outliner order.
    pub fn children(&self, parent: Option<&BodyId>) -> Vec<&Body> {
        let mut children: Vec<&Body> = self
            .bodies
            .values()
            .filter(|body| body.parent.as_ref() == parent)
            .collect();
        children.sort_by(|a, b| a.order.total_cmp(&b.order));
        children
    }

    /// The parents above `id`, nearest first. It ends at a parent that is not in
    /// the file, and at a loop, so a damaged file cannot hang the tool.
    pub fn ancestors(&self, id: &BodyId) -> Vec<&Body> {
        let mut seen = BTreeSet::from([id]);
        let mut above = Vec::new();
        let mut next = self.body(id).and_then(|body| body.parent.as_ref());
        while let Some(parent) = next.and_then(|id| self.body(id)) {
            if !seen.insert(&parent.id) {
                break;
            }
            above.push(parent);
            next = parent.parent.as_ref();
        }
        above
    }
}

/// Bodies in the file: a list in id order. Two people adding bodies then rarely
/// touch the same lines, so their files merge.
mod body_list {
    use super::{Body, BodyId};
    use serde::{de::Error as _, Deserialize as _, Deserializer, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<S: Serializer>(
        bodies: &BTreeMap<BodyId, Body>,
        to: S,
    ) -> Result<S::Ok, S::Error> {
        to.collect_seq(bodies.values())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        from: D,
    ) -> Result<BTreeMap<BodyId, Body>, D::Error> {
        let mut bodies = BTreeMap::new();
        for body in Vec::<Body>::deserialize(from)? {
            let id = body.id.clone();
            if bodies.insert(id.clone(), body).is_some() {
                return Err(D::Error::custom(format!("two bodies have the id \"{id}\"")));
            }
        }
        Ok(bodies)
    }
}
