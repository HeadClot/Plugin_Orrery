//! The solar system editor (`pulsar.orrery`): the tab that opens `.starsystem`
//! files.
//!
//! - [`provider`]: the file type and the editor's registration.
//! - `panel`: the tab.
//!
//! What a system is and how it moves lives in `orrery_core`, tested without a
//! window.

rust_i18n::i18n!("locales", fallback = "en");

mod panel;
pub mod provider;

pub use panel::StarSystemEditor;
pub use provider::{StarSystemEditorProvider, PROVIDER_ID};
