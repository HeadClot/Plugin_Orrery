//! The rules of editing a solar system, with no engine and no UI. The map,
//! edits, presets, checks and the generator.
//!
//! What is drawn and what is clicked come from the same numbers:
//!
//! - [`chart`]: where every body is at one moment, and the "Spread out" curves.
//! - [`camera`]: where the map looks, and flights from one view to another.
//! - [`view`]: one frame: places turned into pixels and back.
//! - [`cut`]: smooth lines cut into straight pieces, only as fine as needed.
//! - [`picture`]: everything the map shows, as plain shapes and names.
//! - [`pick`]: what is under the pointer.
//! - [`shape`]: the plain shapes and names of that picture.
//! - [`overlay`]: what is drawn on top while editing: handles, previews, zones.
//! - [`grab`]: handles, snapping, dragging and dropping.
//! - [`checks`]: what is wrong with a system, and how to put it right.
//! - [`generate`]: new planets and moons from a seed.
//! - [`edits`]: every change to a system, and undoing it.
//! - [`fields`]: every value of a body, for the inspector.
//! - [`outline`]: the bodies as a tree.
//! - [`planets`]: bodies with a planet file, and how warm their stars keep them.
//! - [`presets`]: ready-made bodies.
//! - [`simple`]: the simple choices: look, size, climate, trip, moons and suns.
//! - [`starts`]: starting points for a new system.
//! - [`tile`]: small pictures of a system or a body.
//! - [`words`]: distances and times as people read them.
//! - [`assist`]: what an assistant can ask and change, as JSON.
//! - [`calendar`]: dates, counted from the date of time zero.
//! - [`measure`]: how far apart two bodies are, now and over a span of time.
//! - [`zones`]: what can be laid over the map, such as the habitable zone.
//!
//! Map axes: X is where angles start, Y is a quarter turn further along seen
//! from above, Z is up. (The core and the engine have Y up.)

pub mod assist;
pub mod calendar;
pub mod camera;
pub mod chart;
pub mod checks;
pub mod cut;
pub mod edits;
pub mod fields;
pub mod galaxy;
pub mod generate;
pub mod grab;
pub mod linking;
pub mod measure;
pub mod network;
pub mod outline;
pub mod overlay;
pub mod pick;
pub mod picture;
pub mod planets;
pub mod presets;
pub mod shape;
pub mod sign;
pub mod simple;
pub mod starts;
pub mod tile;
pub mod view;
pub mod words;
pub mod zones;

pub use camera::{Camera, Motion};
pub use chart::Chart;
pub use pick::{pick, Hit};
pub use picture::{picture, Highlight, Picture};
pub use view::View;
pub use zones::Overlays;
