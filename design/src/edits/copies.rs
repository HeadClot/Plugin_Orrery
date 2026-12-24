//! Duplicate, copy and paste. A body always takes everything round it along.

use super::names::free_name;
use super::room;
use crate::chart::Reach;
use orrery_core::orbit::wrap_degrees;
use orrery_core::{Body, BodyId, FileError, Kind, Random, System};
use std::collections::BTreeMap;

/// How far round its orbit a copy starts from the original, in degrees. The
/// golden angle: copies of copies never line up.
const TURNED: f64 = 137.5;

/// Those of `ids` that can be copied: not the middle of the system, not one half
/// of a pair, and not a body that comes along with another one anyway.
pub fn can_be_copied(system: &System, ids: &[BodyId]) -> Vec<BodyId> {
    let alone = |id: &&BodyId| {
        let Some(body) = system.body(id) else {
            return false;
        };
        let above = system.ancestors(id);
        body.parent.is_some()
            && body.pair_with.is_none()
            && !above.iter().any(|above| ids.contains(&above.id))
    };
    ids.iter().filter(alone).cloned().collect()
}

/// Copies bodies to the next free orbits outward. Returns the copies.
pub fn duplicate(system: &mut System, ids: &[BodyId], random: &mut Random) -> Vec<BodyId> {
    let mut made = Vec::new();
    for id in can_be_copied(system, ids) {
        let Some(body) = system.body(&id) else {
            continue;
        };
        let Some(parent) = body.parent.clone() else {
            continue;
        };
        let km = room::next_free_km(system, &parent, Reach::of(body).average_km);
        let from = system.clone();
        made.extend(graft(system, &from, &id, (&parent, km), random));
    }
    made
}

/// Bodies and everything round them as text for the clipboard: a small system.
pub fn copy(system: &System, ids: &[BodyId]) -> Result<Option<String>, FileError> {
    let roots = can_be_copied(system, ids);
    if roots.is_empty() {
        return Ok(None);
    }
    let mut part = System::empty(&system.name);
    for root in &roots {
        for id in room::with_everything_below(system, root) {
            if let Some(body) = system.body(&id) {
                part.insert(body.clone());
            }
        }
    }
    orrery_core::to_text(&part).map(Some)
}

/// Pastes copied text round `parent`. Each body keeps its distance where there
/// is room for it. Nothing for text that is not a system.
pub fn paste(system: &mut System, text: &str, parent: &BodyId, random: &mut Random) -> Vec<BodyId> {
    let Ok(loaded) = orrery_core::from_text(text) else {
        return Vec::new();
    };
    let from = loaded.system;
    let is_top = |body: &&Body| {
        let parent = body.parent.as_ref();
        parent.is_none_or(|parent| from.body(parent).is_none())
    };
    let tops: Vec<BodyId> = from
        .bodies
        .values()
        .filter(is_top)
        .map(|b| b.id.clone())
        .collect();
    let mut made = Vec::new();
    for top in tops {
        let (Some(body), Some(around)) = (from.body(&top), system.body(parent)) else {
            continue;
        };
        let mut km = Reach::of(body).average_km;
        if let Some(safe) = room::safe_distance_km(system, around, false) {
            if km > safe {
                km = 0.5 * safe;
            }
        }
        km = km.max(around.radius_km.unwrap_or(0.0) * 2.0).max(100.0);
        if body.kind != Kind::Field && !room::is_free(system, parent, km) {
            km = room::next_free_km(system, parent, km);
        }
        made.extend(graft(system, &from, &top, (parent, km), random));
    }
    made
}

/// Adds a copy of `top` and everything round it, `km` from `parent`.
fn graft(
    system: &mut System,
    from: &System,
    top: &BodyId,
    (parent, km): (&BodyId, f64),
    random: &mut Random,
) -> Option<BodyId> {
    let original = from.body(top)?;
    let name = free_name(system, &original.name, &original.kind, system.body(parent));
    let ids = room::with_everything_below(from, top);
    let mut new_ids = BTreeMap::new();
    for id in &ids {
        new_ids.insert(id.clone(), system.free_id(random));
    }
    let made = new_ids.get(top).cloned();
    for id in &ids {
        let Some(body) = from.body(id) else { continue };
        let mut copy = body.clone();
        copy.id = new_ids.get(id)?.clone();
        copy.order = room::next_order(system);
        copy.pair_with = body
            .pair_with
            .as_ref()
            .and_then(|m| new_ids.get(m).cloned());
        if id == top {
            copy.parent = Some(parent.clone());
            copy.name.clone_from(&name);
            room::set_average_km(&mut copy, km);
            if let Some(orbit) = &mut copy.orbit {
                orbit.phase_deg = wrap_degrees(orbit.phase_deg + TURNED);
            }
        } else {
            copy.parent = body.parent.as_ref().and_then(|p| new_ids.get(p).cloned());
            // `Osmund I` round the copy `Kelda` is `Kelda I`.
            if let Some(rest) = body.name.strip_prefix(&original.name) {
                copy.name = format!("{name}{rest}");
            }
        }
        system.insert(copy);
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halcyon() -> System {
        let text = include_str!("../../../samples/halcyon.starsystem");
        orrery_core::from_text(text).unwrap().system
    }

    fn named(system: &System, name: &str) -> Body {
        let mut all = system.bodies.values();
        all.find(|body| body.name == name).unwrap().clone()
    }

    #[test]
    fn a_copy_brings_its_moons_and_changes_nothing_else() {
        let start = halcyon();
        let mut system = start.clone();
        let osmund = named(&system, "Osmund").id;
        let made = duplicate(
            &mut system,
            std::slice::from_ref(&osmund),
            &mut Random::new(1),
        );
        let below = |id: &BodyId| room::with_everything_below(&system, id).len();
        assert_eq!(made.len(), 1);
        assert_eq!(below(&made[0]), below(&osmund));
        assert!(start
            .bodies
            .iter()
            .all(|(id, body)| system.body(id) == Some(body)));
        let copy = system.body(&made[0]).unwrap();
        assert!(Reach::of(copy).average_km > Reach::of(&named(&start, "Osmund")).average_km);
        assert!(system
            .children(Some(&copy.id))
            .iter()
            .any(|c| c.name == format!("{} I", copy.name)));
    }

    #[test]
    fn pasting_round_a_planet_stays_where_it_can_be_held() {
        let mut system = halcyon();
        let text = copy(&system, &[named(&system, "Tarsis").id])
            .unwrap()
            .unwrap();
        let osmund = named(&system, "Osmund").id;
        let made = paste(&mut system, &text, &osmund, &mut Random::new(2));
        let body = system.body(&made[0]).unwrap();
        assert_eq!(body.parent, Some(osmund));
        assert!(!room::is_too_far_out(&system, body));
    }

    #[test]
    fn the_middle_and_other_text_are_not_copied() {
        let mut system = halcyon();
        let star = named(&system, "Halcyon").id;
        assert_eq!(copy(&system, std::slice::from_ref(&star)).unwrap(), None);
        assert!(paste(&mut system, "hello", &star, &mut Random::new(3)).is_empty());
    }
}
