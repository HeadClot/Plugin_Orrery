//! Duplicate, copy and paste. A body always takes everything round it along.

use super::names::free_name;
use super::parent::can_hold;
use super::room;
use crate::chart::Reach;
use crate::fields::length_m;
use crate::presets::{self, Preset};
use orrery_core::orbit::wrap_degrees;
use orrery_core::{Body, BodyId, FileError, Kind, OrbitMode, Random, System};
use std::collections::BTreeMap;
use std::f64::consts::TAU;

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
        let km = Reach::of(body).average_km;
        // There is room for many structures on one orbit: the copy is only turned.
        let stands = body.orbit.as_ref();
        let stands = stands.is_some_and(|orbit| orbit.mode == OrbitMode::Fixed);
        let km = if body.kind == Kind::Structure && !stands {
            km
        } else {
            room::next_free_km(system, &parent, km)
        };
        let from = system.clone();
        let copy = graft(system, &from, &id, (&parent, km), random);
        // A copy of a base goes beside it, not into it.
        if let Some(id) = &copy {
            step_aside(system, id);
        }
        made.extend(copy);
    }
    made
}

/// Moves what stands on the ground east by a little more than its own length.
fn step_aside(system: &mut System, id: &BodyId) {
    let step = system.body(id).and_then(|body| {
        let planet = system.stands_on(body)?;
        let around = TAU * system.game_radius_km(planet)? * 1000.0;
        let across = around * body.ground()?.latitude_deg.to_radians().cos().max(0.05);
        Some(1.2 * length_m(body).unwrap_or(100.0) / across * 360.0)
    });
    let ground = system.bodies.get_mut(id).and_then(|body| {
        let structure = body.structure.as_mut()?;
        structure.ground.as_mut()
    });
    if let Some((ground, step)) = ground.zip(step) {
        ground.longitude_deg = (ground.longitude_deg + step + 180.0).rem_euclid(360.0) - 180.0;
    }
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

/// The bodies of a copy that go round nothing else in it.
fn tops(from: &System) -> Vec<&Body> {
    let is_top = |body: &&Body| {
        let parent = body.parent.as_ref();
        parent.is_none_or(|parent| from.body(parent).is_none())
    };
    from.bodies.values().filter(is_top).collect()
}

/// Whether everything in copied text may go round `parent`.
pub fn can_paste(system: &System, text: &str, parent: &BodyId) -> bool {
    let (Ok(loaded), Some(around)) = (orrery_core::from_text(text), system.body(parent)) else {
        return false;
    };
    let tops = tops(&loaded.system);
    tops.iter().all(|body| can_hold(around, &body.kind))
}

/// Pastes copied text round `parent`. Each body keeps its distance where there
/// is room for it. Nothing for text that is not a system.
pub fn paste(system: &mut System, text: &str, parent: &BodyId, random: &mut Random) -> Vec<BodyId> {
    let Ok(loaded) = orrery_core::from_text(text) else {
        return Vec::new();
    };
    let from = loaded.system;
    let tops: Vec<BodyId> = tops(&from).iter().map(|body| body.id.clone()).collect();
    let mut made = Vec::new();
    for top in tops {
        let (Some(body), Some(around)) = (from.body(&top), system.body(parent)) else {
            continue;
        };
        if !can_hold(around, &body.kind) {
            continue;
        }
        let mut km = Reach::of(body).average_km;
        if let Some(safe) = room::safe_distance_km(system, around, false) {
            if km > safe {
                km = 0.5 * safe;
            }
        }
        let least = room::lowest_km(around, &body.kind);
        km = km.max(least);
        if body.kind != Kind::Structure {
            km = km.max(around.radius_km.unwrap_or(0.0) * 2.0);
        }
        if body.kind.takes_up_room() && !room::is_free(system, parent, km) {
            km = room::next_free_km(system, parent, km);
        }
        made.extend(graft(system, &from, &top, (parent, km), random));
    }
    made
}

/// Adds what a preset keeps round its body, round `top`, which was made from it
/// just now. What carried the preset's name gets the body's, and what carried the
/// name of a moon that got another one follows it. Returns the new ones.
pub fn add_family(
    system: &mut System,
    top: &BodyId,
    preset: &Preset,
    random: &mut Random,
) -> Vec<BodyId> {
    let Some(name) = system.body(top).map(|body| body.name.clone()) else {
        return Vec::new();
    };
    let mut ids = BTreeMap::from([(BodyId::new(presets::TOP), top.clone())]);
    for other in &preset.others {
        ids.insert(other.id.clone(), system.free_id(random));
    }
    let mut made = Vec::new();
    // The old and new name of each body that was renamed, by its new id.
    let mut renamed: BTreeMap<BodyId, (String, String)> = BTreeMap::new();
    for other in &preset.others {
        let Some(parent) = other.parent.as_ref().and_then(|id| ids.get(id)) else {
            continue;
        };
        let mut body = other.clone();
        body.id = ids[&other.id].clone();
        body.parent = Some(parent.clone());
        body.pair_with = body.pair_with.as_ref().and_then(|id| ids.get(id).cloned());
        let above = renamed.get(parent);
        if let Some(rest) = other.name.strip_prefix(&preset.name) {
            body.name = format!("{name}{rest}");
        } else if let Some((old, new)) = above {
            if let Some(rest) = other.name.strip_prefix(old.as_str()) {
                body.name = format!("{new}{rest}");
            }
        }
        if system.bodies.values().any(|used| used.name == body.name) {
            body.name = free_name(system, &body.name, &body.kind, system.body(parent));
        }
        body.order = room::next_order(system);
        if let Some(field) = &mut body.field {
            field.seed = random.next() >> 32;
        }
        if body.name != other.name {
            renamed.insert(body.id.clone(), (other.name.clone(), body.name.clone()));
        }
        made.push(body.id.clone());
        system.insert(body);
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
        // A far end belongs to one point: a copy leads nowhere until linked.
        copy.jump = None;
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
    fn a_copied_station_stays_on_its_orbit_and_goes_round_rocks() {
        let mut system = halcyon();
        let veyra = named(&system, "Veyra");
        let radius = veyra.radius_km.unwrap();
        let mut yard = Body::new(BodyId::new("yard0000"), "Yard", Kind::Structure);
        yard.parent = Some(veyra.id.clone());
        yard.orbit = Some(orrery_core::Orbit::circle(1.05 * radius, 10.0));
        system.insert(yard.clone());
        let made = duplicate(&mut system, &[yard.id.clone()], &mut Random::new(4));
        let twin = system.body(&made[0]).unwrap().orbit.clone().unwrap();
        assert_eq!(twin.average_distance_km, 1.05 * radius);
        assert_ne!(twin.phase_deg, 10.0);
        let text = copy(&system, &[yard.id]).unwrap().unwrap();
        let comet = system.bodies.values().find(|b| b.kind == Kind::Comet);
        let comet = comet.unwrap().id.clone();
        assert_eq!(
            paste(&mut system, &text, &comet, &mut Random::new(5)).len(),
            1
        );
        assert!(paste(&mut system, &text, &made[0], &mut Random::new(5)).is_empty());
    }

    #[test]
    fn the_middle_and_other_text_are_not_copied() {
        let mut system = halcyon();
        let star = named(&system, "Halcyon").id;
        assert_eq!(copy(&system, std::slice::from_ref(&star)).unwrap(), None);
        assert!(paste(&mut system, "hello", &star, &mut Random::new(3)).is_empty());
    }
}
