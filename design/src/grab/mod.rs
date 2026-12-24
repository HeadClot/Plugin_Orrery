//! Working on the map with the mouse, without a window.
//!
//! - [`handles`]: the marks on a selected orbit that can be dragged.
//! - [`snap`]: round numbers and simple ratios, and which one it was.
//! - [`drag`]: what a drag does to a body, and the values to show meanwhile.
//! - [`land`]: where something that is dragged onto the map would go.

pub mod drag;
pub mod handles;
pub mod land;
pub mod snap;

pub use drag::{Drag, Line, Moved};
pub(crate) use drag::{MOST_ROUNDNESS, NEAREST_KM};
pub use handles::{handles, Handle, HandleSpot};
pub use land::{around, land, parent_at, Landing};
pub use snap::Snapped;
