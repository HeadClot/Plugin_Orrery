//! Man-made things. The rules about orbits are not for them: only what would look
//! wrong in the game is said.

use super::sense::{is_in_loop, makes_sense};
use super::{Check, Family, Finding, Fix};
use crate::chart::Reach;
use crate::edits::room;
use crate::fields::length_m;
use orrery_core::{Body, BodyId, Kind, OrbitMode, System};
use std::collections::BTreeMap;

/// Rounding must not put one that just touches the ground inside.
const TOUCH: f64 = 1.0 - 1e-9;
/// How long one is taken to be when only its file knows.
const USUAL_M: f64 = 100.0;

/// The findings about a structure and what it goes round.
pub(super) fn check(family: &Family, body: &Body) -> Vec<Finding> {
    let system = family.system;
    let parent = body.parent.as_ref().and_then(|id| system.body(id));
    let Some(parent) = parent.filter(|parent| makes_sense(parent) && makes_sense(body)) else {
        return Vec::new();
    };
    // On the ground it is neither too low nor too far out.
    if is_in_loop(system, body) || system.stands_on(body).is_some() {
        return Vec::new();
    }
    let reach = Reach::of(body);
    // Fixed in the very middle, it is built round its parent.
    let stands = body.orbit.as_ref();
    let stands = stands.is_none_or(|orbit| orbit.mode == OrbitMode::Fixed);
    let surrounds = stands && reach.average_km == 0.0;
    let clear = super::parent::clear_km(family, parent, body);
    if !surrounds && reach.inner_km < clear * TOUCH {
        let finding = Finding::new(Check::Inside, body).with(parent);
        return vec![finding.at(reach.inner_km, clear).fixed_by(Fix::Up)];
    }
    if !stands && room::is_too_far_out(system, body) {
        if let Some(safe) = room::safe_distance_km(system, parent, super::goes_backwards(body)) {
            let finding = Finding::new(Check::Loose, body).with(parent);
            return vec![finding.at(reach.outer_km, safe).fixed_by(Fix::In)];
        }
    }
    Vec::new()
}

/// Half the longest side in the game, as real kilometres of the system.
fn half_km(system: &System, body: &Body) -> f64 {
    0.5 * length_m(body).unwrap_or(USUAL_M) / 1000.0 / system.distance_scale
}

/// Whether two structures round the same parent are in each other.
pub(super) fn overlap(system: &System, one: &Body, other: &Body) -> bool {
    let mode = |body: &Body| body.orbit.as_ref().map(|orbit| orbit.mode.clone());
    let moves = |body: &Body| mode(body) == Some(OrbitMode::Moving);
    // One that moves only passes one that is held. What stands on the ground
    // stays there, whatever its orbit says.
    let grounded = (
        system.stands_on(one).is_some(),
        system.stands_on(other).is_some(),
    );
    if grounded.0 != grounded.1 || (!grounded.0 && moves(one) != moves(other)) {
        return false;
    }
    let place = |body: &Body| system.state_beside_parent(body, 0.0).position_km;
    let away = (place(one) - place(other)).length();
    // Not their whole reach: ships may well dock.
    away < 0.5 * (half_km(system, one) + half_km(system, other))
}

/// Structures round one parent that are in the same place.
pub(super) fn same_place(system: &System, children: &[&Body], found: &mut Vec<Finding>) {
    let fits = |body: &&&Body| body.kind == Kind::Structure && makes_sense(body);
    let mut all: Vec<&Body> = children.iter().filter(fits).copied().collect();
    all.sort_by(|a, b| a.order.total_cmp(&b.order));
    for (at, body) in all.iter().enumerate() {
        let first = all[..at].iter().find(|other| overlap(system, body, other));
        if let Some(other) = first {
            let finding = Finding::new(Check::SamePlace, body).with(other);
            found.push(finding.fixed_by(Fix::Aside));
        }
    }
}

/// Levels that are linked to more than one body: the engine shows a level only once.
pub(super) fn shared_levels(system: &System, found: &mut Vec<Finding>) {
    let mut first: BTreeMap<String, &BodyId> = BTreeMap::new();
    let mut bodies: Vec<&Body> = system.bodies.values().collect();
    bodies.sort_by(|a, b| a.order.total_cmp(&b.order));
    for body in bodies {
        let link = body.content.as_deref().unwrap_or_default().trim();
        let link = link.replace('\\', "/").to_ascii_lowercase();
        if !link.ends_with(".level") {
            continue;
        }
        match first.get(&link).and_then(|id| system.body(id)) {
            Some(other) => {
                let what = body.content.as_deref().unwrap_or_default().trim();
                found.push(
                    Finding::new(Check::SharedLevel, body)
                        .with(other)
                        .what(what),
                );
            }
            None => {
                first.insert(link, &body.id);
            }
        }
    }
}
