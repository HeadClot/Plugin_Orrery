//! Bodies round the same parent, next to each other.

use super::sense::makes_sense;
use super::{goes_backwards, is_solid, moves, Check, Family, Finding, Fix, LARGE_KM};
use crate::chart::Reach;
use orrery_core::{Body, Kind};

/// Two planets nearer than this many shared Hill radii do not stay in their
/// orbits: twice the square root of 3.
const LEAST_GAP: f64 = 3.464_101_615_137_754;
/// Below this they disturb each other a little. Jupiter and Saturn are 7.9 apart.
const FAIR_GAP: f64 = 10.0;
/// Bodies as equally far out as this share one orbit, and never meet.
const SAME_ORBIT: f64 = 1e-9;

pub(super) fn check(family: &Family, parent: &Body, found: &mut Vec<Finding>) {
    let children = family.children(&parent.id);
    let single = |body: &&&Body| body.pair_with.is_none() && makes_sense(body);
    standing(family, children, found);
    for backwards in [false, true] {
        let same_way = |body: &&&Body| goes_backwards(body) == backwards;
        let bodies = children.iter().filter(single).filter(same_way);
        let mut bodies: Vec<&Body> = bodies.copied().filter(|body| counts(body)).collect();
        bodies.sort_by(|a, b| {
            let far = |body: &Body| Reach::of(body).average_km;
            far(a).total_cmp(&far(b))
        });
        let several = bodies.len() > 2;
        for two in bodies.windows(2) {
            found.extend(next_to(family, parent, two[0], two[1], several));
        }
    }
}

/// Large enough to disturb others, and on its way round.
fn counts(body: &Body) -> bool {
    let large = body.radius_km.is_some_and(|radius| radius >= LARGE_KM);
    moves(body) && ((is_solid(body) && large) || body.kind == Kind::Barycentre)
}

/// Two neighbours that go round the same way, the inner one first.
fn next_to(
    family: &Family,
    parent: &Body,
    inner: &Body,
    outer: &Body,
    several: bool,
) -> Option<Finding> {
    let system = family.system;
    let (near, far) = (Reach::of(inner), Reach::of(outer));
    let masses = system.mass_kg(inner) + system.mass_kg(outer);
    let held_by = system.mass_kg(parent);
    if held_by <= 0.0 {
        return None;
    }
    // The shared Hill radius as a share of the average distance of the two.
    let zone = libm::cbrt(masses / (3.0 * held_by));
    let middle = 0.5 * (near.average_km + far.average_km);
    let gap = (far.average_km - near.average_km) / (middle * zone);
    let round = outer.orbit.as_ref().map_or(0.0, |orbit| orbit.roundness);
    // On average this far out, neither would be a problem.
    let half = 0.5 * LEAST_GAP * zone;
    let clear = near.outer_km / (1.0 - round);
    let apart = if half < 1.0 {
        near.average_km * (1.0 + half) / (1.0 - half)
    } else {
        near.average_km * 10.0
    };
    let finding = |check| {
        let finding = Finding::new(check, outer).with(inner);
        finding.at(far.average_km, 1.05 * clear.max(apart))
    };
    let shared = (far.average_km - near.average_km) < SAME_ORBIT * far.average_km;
    if near.outer_km > far.inner_km && !shared {
        Some(finding(Check::Cross).fixed_by(Fix::Apart))
    } else if !shared && far.inner_km - near.outer_km < touching_km(family, inner, outer) {
        Some(finding(Check::Touch).fixed_by(Fix::Apart))
    } else if gap < LEAST_GAP {
        Some(finding(Check::Crowded).fixed_by(Fix::Apart))
    } else if gap < FAIR_GAP && several {
        Some(finding(Check::Close))
    } else {
        None
    }
}

/// The real distance at which two bodies touch in the game.
fn touching_km(family: &Family, one: &Body, other: &Body) -> f64 {
    let system = family.system;
    let radii = one.radius_km.unwrap_or(0.0) + other.radius_km.unwrap_or(0.0);
    radii * system.size_scale / system.distance_scale
}

/// Bodies that stand still inside each other.
fn standing(family: &Family, children: &[&Body], found: &mut Vec<Finding>) {
    let stands = |body: &&&Body| is_solid(body) && !moves(body) && makes_sense(body);
    let bodies: Vec<&Body> = children.iter().filter(stands).copied().collect();
    let place = |body: &Body| family.system.state_beside_parent(body, 0.0).position_km;
    for (at, body) in bodies.iter().enumerate() {
        let inside = bodies[..at].iter().find(|other| {
            let away = (place(body) - place(other)).length();
            away < touching_km(family, body, other)
        });
        if let Some(other) = inside {
            let clear = touching_km(family, body, other);
            let finding = Finding::new(Check::Touch, body).with(other);
            let (now, there) = (Reach::of(body).average_km, Reach::of(other).average_km);
            found.push(finding.at(now, there + clear).fixed_by(Fix::Apart));
        }
    }
}
