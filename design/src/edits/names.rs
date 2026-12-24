//! Names for new bodies that nobody has yet.

use orrery_core::{Body, Kind, System};
use std::collections::BTreeSet;

/// For planets, in the order they are given out.
const NAMES: &[&str] = &[
    "Veyra", "Osmund", "Tarsis", "Kelda", "Brannoc", "Ilyra", "Morrow", "Sable", "Quill", "Harrow",
    "Pelane", "Esker", "Fenwick", "Orla", "Cinder", "Lumen", "Tamsin", "Wick", "Arden", "Corven",
    "Hesper", "Ondine", "Rook", "Saffron", "Thessaly",
];
const NUMERALS: &[&str] = &[
    "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII", "XIII", "XIV", "XV",
    "XVI", "XVII", "XVIII", "XIX", "XX",
];

/// A free name for a new body. Moons are numbered after their planet, planets
/// get a name from the list, and other things are numbered after `wanted`.
pub fn free_name(system: &System, wanted: &str, kind: &Kind, parent: Option<&Body>) -> String {
    let used: BTreeSet<&str> = system.bodies.values().map(|b| b.name.as_str()).collect();
    let free = |name: &String| !used.contains(name.as_str());
    let numbered = |base: &str| {
        let first = std::iter::once(base.to_owned());
        let more = NUMERALS[1..].iter().map(|n| format!("{base} {n}"));
        first.chain(more).find(free)
    };
    let of_a_moon = |parent: &Body| {
        if parent.kind == Kind::Moon {
            let mut letters = ('a'..='z').map(|letter| format!("{}{letter}", parent.name));
            letters.find(free)
        } else {
            let mut numbers = NUMERALS.iter().map(|n| format!("{} {n}", parent.name));
            numbers.find(free)
        }
    };
    let holds_planets = |parent: &Body| matches!(parent.kind, Kind::Star | Kind::Barycentre);
    let base = without_numeral(wanted);
    let name = match (kind, parent) {
        (Kind::Star, None) => numbered("Star"),
        (Kind::Star, Some(_)) => numbered("Companion"),
        (Kind::Planet | Kind::Moon, Some(parent)) if !holds_planets(parent) => of_a_moon(parent),
        (Kind::Planet | Kind::Moon, _) => {
            let mut names = NAMES.iter().map(|name| (*name).to_owned());
            names.find(free)
        }
        _ => numbered(base),
    };
    name.or_else(|| (2..).map(|n| format!("{base} {n}")).find(free))
        .unwrap_or_else(|| base.to_owned())
}

/// `Lantern II` as `Lantern`, so that copies of copies stay readable.
fn without_numeral(name: &str) -> &str {
    match name.rsplit_once(' ') {
        Some((base, last)) if NUMERALS.contains(&last) => base,
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_core::BodyId;

    #[test]
    fn names_follow_the_parent_and_are_never_used_twice() {
        let mut system = System::with_one_star("One", BodyId::new("star0000"));
        let star = system.bodies.values().next().unwrap().clone();
        let mut planet = Body::new(BodyId::new("p"), "Osmund", Kind::Planet);
        system.insert(planet.clone());
        let name = |system: &System, wanted: &str, kind, parent: &Body| {
            free_name(system, wanted, &kind, Some(parent))
        };
        assert_eq!(name(&system, "Ocean", Kind::Planet, &star), "Veyra");
        assert_eq!(name(&system, "Icy moon", Kind::Moon, &planet), "Osmund I");
        assert_eq!(name(&system, "Comet", Kind::Comet, &star), "Comet");
        planet.id = BodyId::new("c");
        planet.name = "Comet".to_owned();
        system.insert(planet);
        assert_eq!(name(&system, "Comet II", Kind::Comet, &star), "Comet II");
    }
}
