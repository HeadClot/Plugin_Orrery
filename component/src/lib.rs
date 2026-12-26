//! Solar systems in a level.
//!
//! - [`component`]: what a designer places: a solar system and its file.
//! - [`library`]: the files in use, read in the background.
//! - [`wanted`]: what each body should be in the level. No engine objects.
//! - [`sync`]: makes the level match that, changing only what is different.
//! - [`models`]: how large the models are that bodies wear, read in the background.
//! - [`parts`]: the sphere or model, the light and the linked content of a body.
//! - [`ball`]: the sphere of a body without a model, as one mesh for all.
//! - [`shapes`]: the stations and ships that come with the tool, as meshes.
//! - [`belts`]: the rocks of a belt or ring as one mesh.
//! - [`easy`]: sizes and places for looking at a system while editing.
//! - [`jump`]: jump points in a game: opening, the tunnel and the swap.
//! - [`ask`]: where a body is, how fast it goes and what it is, for Rust.
//! - [`scripts`]: the same questions for scripts and Blueprints.
//!
//! The crate registers nothing: the plugin's root (`orrery_plugin`) does.

pub mod ask;
pub mod ball;
pub mod belts;
pub mod component;
#[cfg(feature = "gpu")]
pub mod draw;
pub mod easy;
pub mod galaxy;
pub mod jump;
pub mod library;
pub mod models;
pub mod parts;
pub mod preview;
pub mod scripts;
pub mod shapes;
pub mod sync;
pub mod wanted;

pub use ask::StarSystem;
pub use component::StarSystemComponent;
