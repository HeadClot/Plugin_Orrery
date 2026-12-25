//! The designer's own values on a body, such as a faction or a number of docks.
//! Orrery keeps them and gives them to the game; it does nothing with them itself.

use serde::{Deserialize, Serialize};

/// How many one body can have.
pub const MOST: usize = 32;
/// The longest name, in letters.
pub const LETTERS: usize = 32;

/// One value. In a file it is a plain `true`, number or text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum OwnValue {
    Flag(bool),
    Number(f64),
    Text(String),
}

/// Whether a name is lower case letters, digits and underscores, and not too long.
pub fn is_good_name(name: &str) -> bool {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    !name.is_empty() && name.len() <= LETTERS && name.chars().all(allowed)
}
