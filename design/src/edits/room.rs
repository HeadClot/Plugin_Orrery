//! Distances, free orbits and balanced pairs.

use crate::chart::{hold_distance_km, Reach};
use crate::fields::round_to;
use orrery_core::constants::MAX_DISTANCE_KM;
use orrery_core::model::{FieldShape, Structure};
use orrery_core::orbit::wrap_degrees;
use orrery_core::{Body, BodyId, Kind, Orbit, OrbitMode, System};
use std::f64::consts::TAU;

/// Bodies closer together than this share of their distance share an orbit.
const CROWDED: f64 = 0.12;

/// Below everything else in the outliner.
pub fn next_order(system: &System) -> f64 {
    let orders = system.bodies.values().map(|body| body.order);
    orders.fold(0.0, f64::max) + 1.0
}

/// The outermost distance a body can hold a moon at: half its zone, or more for
/// one that goes round backwards. `None` when nothing limits it.
pub fn safe_distance_km(system: &System, parent: &Body, backwards: bool) -> Option<f64> {
    let share = if backwards { 0.7 } else { 0.5 };
    hold_distance_km(system, parent).map(|hold| hold * share)
}

/// Whether a body is too far out for its parent to keep it.
pub fn is_too_far_out(system: &System, body: &Body) -> bool {
    let parent = body.parent.as_ref().and_then(|id| system.body(id));
    let backwards = body.orbit.as_ref().is_some_and(|o| o.tilt_deg > 90.0);
    parent
        .and_then(|parent| safe_distance_km(system, parent, backwards))
        .is_some_and(|safe| Reach::of(body).outer_km > safe)
}

/// The lowest orbit something new gets, in radii of what it goes round: just above
/// the ground for a structure.
pub fn lowest_km(parent: &Body, kind: &Kind) -> f64 {
    let radius = parent.radius_km.unwrap_or(0.0);
    if *kind == Kind::Structure {
        (1.02 * radius).max(1.0)
    } else {
        (1.5 * radius).max(100.0)
    }
}

/// Where a structure from a preset starts, from the middle of `parent`.
pub fn start_km(parent: &Body, preset: &Body) -> f64 {
    let structure = preset.structure.as_ref();
    let height = structure.and_then(|structure| structure.height_radii);
    let radii = 1.0 + height.unwrap_or(Structure::HEIGHT_RADII);
    let km = radii * parent.radius_km.unwrap_or(0.0);
    round_to(km, 5).max(lowest_km(parent, &preset.kind))
}

/// Moves a body in or out and keeps its shape.
pub fn set_average_km(body: &mut Body, km: f64) {
    let km = km.clamp(1.0, MAX_DISTANCE_KM);
    let was = Reach::of(body).average_km;
    let grown = if was > 0.0 { km / was } else { 1.0 };
    if let Some(orbit) = &mut body.orbit {
        orbit.average_distance_km = km;
        if let Some(place) = &mut orbit.fixed_position_km {
            *place = place.map(|part| part * grown);
        }
    } else if let Some(field) = &mut body.field {
        field.inner_km *= grown;
        field.outer_km *= grown;
        field.gaps_km = field
            .gaps_km
            .iter()
            .map(|g| g.map(|km| km * grown))
            .collect();
        if field.shape == FieldShape::Belt {
            field.thickness_km *= grown;
        }
    }
}

/// How far out the bodies round `parent` are, nearest first. Without fields: a
/// belt leaves room for planets.
fn taken_km(system: &System, parent: &BodyId) -> Vec<f64> {
    let children = system.children(Some(parent));
    let solid = children.iter().filter(|child| child.kind.takes_up_room());
    let mut taken: Vec<f64> = solid.map(|child| Reach::of(child).average_km).collect();
    taken.sort_by(f64::total_cmp);
    taken
}

/// Whether nothing else is near this distance.
pub fn is_free(system: &System, parent: &BodyId, km: f64) -> bool {
    let near = |taken: &f64| (taken - km).abs() < CROWDED * km;
    !taken_km(system, parent).iter().any(near)
}

/// The next free orbit outward from `km`, spaced like the neighbours.
pub fn next_free_km(system: &System, parent: &BodyId, km: f64) -> f64 {
    let taken = taken_km(system, parent);
    let here = taken.iter().position(|taken| (taken - km).abs() < 1.0);
    let step = match here {
        Some(k) if k > 0 => (taken[k] / taken[k - 1]).clamp(1.25, 2.2),
        _ => 1.55,
    };
    let mut free = km * step;
    for _ in 0..60 {
        if is_free(system, parent, free) {
            break;
        }
        free *= 1.15;
    }
    free.min(MAX_DISTANCE_KM)
}

/// The phase that puts a body at `angle_deg` (its mean anomaly) at a time.
pub fn phase_deg(system: &System, body: &Body, angle_deg: f64, days: f64) -> f64 {
    let moving = body
        .orbit
        .as_ref()
        .is_some_and(|o| o.mode == OrbitMode::Moving);
    let round = system.orbit_time_days(body);
    if moving && round.is_finite() && round > 0.0 {
        wrap_degrees(angle_deg - 360.0 * (days / round).fract())
    } else {
        wrap_degrees(angle_deg)
    }
}

/// Where a body is along its orbit at a time: the other way round.
pub fn angle_deg(system: &System, body: &Body, days: f64) -> f64 {
    let Some(orbit) = &body.orbit else {
        return 0.0;
    };
    let round = system.orbit_time_days(body);
    let gone = if orbit.mode == OrbitMode::Moving && round.is_finite() && round > 0.0 {
        360.0 * (days / round).fract()
    } else {
        0.0
    };
    wrap_degrees(orbit.phase_deg + gone)
}

/// From the angle seen from the parent (true anomaly, radians) to the angle that
/// time turns evenly (mean anomaly, degrees).
pub fn angle_from_direction(direction: f64, roundness: f64) -> f64 {
    let half = 0.5 * direction;
    let eccentric =
        2.0 * ((1.0 - roundness).sqrt() * half.sin()).atan2((1.0 + roundness).sqrt() * half.cos());
    wrap_degrees((eccentric - roundness * eccentric.sin()) / TAU * 360.0)
}

/// After an edit to one half of a pair, moves the other so that they balance.
pub fn balance(system: &mut System, id: &BodyId) {
    let Some(mate) = mate_of(system, id) else {
        return;
    };
    let (Some(body), Some(other)) = (system.body(id), system.body(&mate)) else {
        return;
    };
    let (own, others) = (system.mass_kg(body), system.mass_kg(other));
    let Some(orbit) = body.orbit.as_ref().filter(|_| own > 0.0 && others > 0.0) else {
        return;
    };
    let kept = other.orbit.as_ref().map(|orbit| orbit.other.clone());
    let balanced = Orbit {
        average_distance_km: orbit.average_distance_km * own / others,
        orbit_direction_deg: wrap_degrees(orbit.orbit_direction_deg + 180.0),
        fixed_position_km: orbit
            .fixed_position_km
            .map(|place| place.map(|part| -part * own / others)),
        other: kept.unwrap_or_default(),
        ..orbit.clone()
    };
    if let Some(other) = system.bodies.get_mut(&mate) {
        other.orbit = Some(balanced);
    }
}

/// The other half of a pair, when both go round the same balance point.
pub fn mate_of(system: &System, id: &BodyId) -> Option<BodyId> {
    let body = system.body(id)?;
    let mate = system.body(body.pair_with.as_ref()?)?;
    (mate.parent == body.parent && mate.id != body.id).then(|| mate.id.clone())
}

/// Everything below a body, itself first.
pub fn with_everything_below(system: &System, id: &BodyId) -> Vec<BodyId> {
    let mut found = vec![id.clone()];
    let mut next = 0;
    while next < found.len() {
        for child in system.children(Some(&found[next])) {
            // A damaged file can have a loop.
            if !found.contains(&child.id) {
                found.push(child.id.clone());
            }
        }
        next += 1;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_and_angle_agree_with_the_orbit() {
        let mut orbit = Orbit::circle(1000.0, 77.0);
        orbit.roundness = 0.6;
        let place = orbit.state_at(1.0, 0.0).position_km;
        let (towards, along) = orbit.directions();
        let direction = place.dot(along).atan2(place.dot(towards));
        assert!((angle_from_direction(direction, 0.6) - 77.0).abs() < 1e-9);
    }

    #[test]
    fn a_pair_stays_balanced() {
        let text = include_str!("../../../samples/twin_suns.starsystem");
        let mut system = orrery_core::from_text(text).unwrap().system;
        let half = |system: &System| {
            let halves = system.bodies.values().filter(|b| b.pair_with.is_some());
            halves.cloned().collect::<Vec<_>>()
        };
        let id = half(&system)[0].id.clone();
        set_average_km(system.bodies.get_mut(&id).unwrap(), 5e7);
        balance(&mut system, &id);
        let turns = half(&system).into_iter().map(|body| {
            let place = system.state_beside_parent(&body, 12.0).position_km;
            place * body.mass_kg.unwrap()
        });
        let left: glam::DVec3 = turns.sum();
        assert!(left.length() < 1e-6 * 5e7 * 1e30);
    }
}
