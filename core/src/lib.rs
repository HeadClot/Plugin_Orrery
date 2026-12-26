//! The `.starsystem` file and the maths of its orbits, with no engine and no UI.
//! The editor and the game both use this crate, so both put a body in exactly
//! the same place.
//!
//! - [`model`]: what a system and its bodies hold.
//! - [`id`]: the permanent ids of bodies.
//! - [`io`]: reading and writing the file.
//! - [`orbit`]: where one orbit puts its body at a time.
//! - [`place`]: where bodies are, seen from any other body.
//! - [`craft`]: the shapes of stations and ships that come with the tool.
//! - [`facing`]: how structures are turned at a time.
//! - [`links`]: values that follow from others (gravity, density, orbit time).
//! - [`units`]: typed numbers such as `1.5 AU` or `*1.2`.
//! - [`belt`]: belts, rings and clusters, made from a seed.
//! - [`scale`]: real values turned into game values, and travel time.
//!
//! Units everywhere: kilometres, kilograms, days, degrees and km/s, unless a
//! name says otherwise.
//!
//! Axes: Y is up (north of the system's flat plane), as in the engine. X is the
//! direction angles start from. Seen from above, bodies go round anticlockwise.

pub mod belt;
pub mod color;
pub mod constants;
pub mod craft;
pub mod facing;
pub mod galaxy;
pub mod ground;
pub mod id;
pub mod io;
pub mod jump;
pub mod links;
pub mod model;
pub mod orbit;
pub mod place;
pub mod scale;
pub mod storm;
pub mod units;
pub mod values;

mod random;

pub use id::BodyId;
pub use io::{from_text, to_text, FileError, FileNote, Loaded};
pub use model::{Body, Facing, Ground, Kind, Orbit, OrbitMode, OwnLook, Structure, System};
pub use random::Random;
pub use values::OwnValue;

/// The file extension of a solar system.
pub const EXTENSION: &str = "starsystem";
