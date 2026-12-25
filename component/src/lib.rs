//! Solar systems in a level.
//!
//! - [`component`]: what a designer places: a solar system and its file.
//! - [`library`]: the files in use, read in the background.
//! - [`wanted`]: what each body should be in the level. No engine objects.
//! - [`sync`]: makes the level match that, changing only what is different.
//! - [`parts`]: the sphere, the light and the linked content of a body.
//! - [`ask`]: where a body is, how fast it goes and what it is, for Rust.
//! - [`scripts`]: the same questions for scripts and Blueprints.
//!
//! The crate registers nothing: the plugin's root (`orrery_plugin`) does.

pub mod ask;
pub mod component;
pub mod library;
pub mod parts;
pub mod scripts;
pub mod sync;
pub mod wanted;

pub use ask::StarSystem;
pub use component::StarSystemComponent;
