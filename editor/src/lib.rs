//! The solar system editor (`pulsar.orrery`): the tab that opens `.starsystem`
//! files.
//!
//! - [`provider`]: the file type and the editor's registration.
//! - `panel`: the tab.
//! - `toolbar`, `palette`, `menus`, `cards`: its buttons, presets, right-click
//!   menu and small forms.
//! - `pointer`: what the mouse and the keys do to the map.
//! - `editing`: what can be done to the system, each one step to undo.
//! - `speak`: values and edits as text.
//! - `map`: the map itself, drawn on the graphics card.
//!
//! What a system is and how it moves lives in `orrery_core`. The map's maths and
//! the rules of editing are in `orrery_design`. Both are tested without a window.

rust_i18n::i18n!("locales", fallback = "en");

mod cards;
mod editing;
mod map;
mod menus;
mod palette;
mod panel;
mod pointer;
pub mod provider;
mod speak;
mod toolbar;

pub use panel::StarSystemEditor;
pub use provider::{StarSystemEditorProvider, PROVIDER_ID};
