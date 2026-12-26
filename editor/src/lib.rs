//! The solar system editor (`pulsar.orrery`): the tab that opens `.starsystem`
//! files.
//!
//! - [`provider`]: the file type and the editor's registration.
//! - `panel`: the tab.
//! - `layout`: where its panels are.
//! - `toolbar`, `menus`, `cards`: its buttons, right-click menu and small forms.
//! - `palette`, `outliner`, `inspector`: the panels beside the map.
//! - `library`: the project's own presets.
//! - `linking`: reading the project's systems and changing links between them.
//! - `connections`: the view of every system and the links between them.
//! - `actions`: every command, with the keys it has at first.
//! - `pointer`: what the mouse does to the map.
//! - `editing`: what can be done to the system, each one step to undo.
//! - `assistant`: the tools with which an assistant works on an open system.
//! - `level`: what the plugin does in the level editor: Create, and the ways to
//!   the map and back.
//! - `open`: opens a file in a tab, from anywhere.
//! - `gaea`: what the plugin that makes planets does for a system, if it is there.
//! - `file`: saving, changes from outside and the recovery copy.
//! - `time`: the time bar below the map.
//! - `pictures`: small pictures of bodies and starting points.
//! - `speak`: values and edits as text.
//! - `map`: the map itself, drawn on the graphics card.
//!
//! What a system is and how it moves lives in `orrery_core`. The map's maths and
//! the rules of editing are in `orrery_design`. Both are tested without a window.

rust_i18n::i18n!("locales", fallback = "en");

mod actions;
mod assistant;
mod cards;
mod connections;
mod editing;
mod file;
mod gaea;
mod galaxy;
mod inspector;
mod layout;
pub mod level;
mod library;
mod linking;
mod map;
mod menus;
mod open;
mod outliner;
mod palette;
mod panel;
pub mod pictures;
mod pointer;
mod problems;
pub mod provider;
mod speak;
mod time;
mod toolbar;

pub use panel::StarSystemEditor;
pub use provider::{StarSystemEditorProvider, PROVIDER_ID};
