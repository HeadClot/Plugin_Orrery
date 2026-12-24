//! Permanent ids of bodies.

use serde::{Deserialize, Serialize};

const LETTERS: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
const LETTERS_AND_DIGITS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
const LENGTH: usize = 8;

/// A body's id: 8 random letters and digits, starting with a letter. It stays
/// the same when the body is renamed, moved or given another parent.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct BodyId(String);

impl BodyId {
    /// An id with the text `id`, for ids that already exist.
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// An id made from a random number.
    pub fn from_random(mut number: u64) -> Self {
        let mut pick = |from: &[u8]| {
            let count = from.len() as u64;
            let letter = from[(number % count) as usize];
            number /= count;
            char::from(letter)
        };
        let mut id = String::with_capacity(LENGTH);
        id.push(pick(LETTERS));
        while id.len() < LENGTH {
            id.push(pick(LETTERS_AND_DIGITS));
        }
        Self(id)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for BodyId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::BodyId;
    use crate::Random;
    use std::collections::BTreeSet;

    #[test]
    fn random_ids_have_the_right_shape_and_differ() {
        let mut random = Random::new(1);
        let ids: BTreeSet<BodyId> = (0..10_000)
            .map(|_| BodyId::from_random(random.next()))
            .collect();
        assert_eq!(ids.len(), 10_000);
        assert!(ids.iter().all(|id| id.as_str().len() == 8
            && id.as_str().starts_with(|c: char| c.is_ascii_lowercase())));
    }
}
