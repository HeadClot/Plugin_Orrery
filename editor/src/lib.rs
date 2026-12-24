//! The solar system editor (`pulsar.orrery`): the tab that opens `.starsystem`
//! files.
//!
//! - [`provider`]: the file type and the editor's registration.
//! - `panel`: the tab.
//! - `pointer`: what the mouse and the keys do to the map.
//! - `map`: the map itself, drawn on the graphics card.
//!
//! What a system is and how it moves lives in `orrery_core`, and the map's
//! maths in `orrery_design`. Both are tested without a window.

rust_i18n::i18n!("locales", fallback = "en");

mod map;
mod panel;
mod pointer;
pub mod provider;

pub use panel::StarSystemEditor;
pub use provider::{StarSystemEditorProvider, PROVIDER_ID};
