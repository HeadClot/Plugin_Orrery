//! Moving a body to another parent.

use super::room;
use crate::chart::map_axes;
use glam::DVec3;
use orrery_core::orbit::wrap_degrees;
use orrery_core::{Body, BodyId, Kind, Orbit, OrbitMode, System};

/// What stays the same when a body gets another parent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Keep {
    /// Its place in space. The new orbit is a circle through it.
    #[default]
    Place,
    /// Its distance, shape and direction, now measured from the new parent.
    Numbers,
}

/// Why a body cannot go round another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Itself,
    /// The other one goes round it, directly or not.
    Loop,
    /// It is half of a pair. The balance point can move instead.
    HalfOfPair,
    /// Everything goes round it.
    Middle,
    /// Belts, rocks and markers hold nothing.
    HoldsNothing,
}

/// Whether something of `kind` can go round `body`.
pub fn can_hold(body: &Body, kind: &Kind) -> bool {
    kind.may_go_round(&body.kind)
}

/// Whether `id` may go round `to`.
pub fn may_reparent(system: &System, id: &BodyId, to: &BodyId) -> Result<(), Refusal> {
    let (Some(body), Some(parent)) = (system.body(id), system.body(to)) else {
        return Err(Refusal::HoldsNothing);
    };
    if id == to {
        Err(Refusal::Itself)
    } else if body.parent.is_none() {
        Err(Refusal::Middle)
    } else if system.ancestors(to).iter().any(|above| above.id == *id) {
        Err(Refusal::Loop)
    } else if room::mate_of(system, id).is_some() {
        Err(Refusal::HalfOfPair)
    } else if !can_hold(parent, &body.kind) {
        Err(Refusal::HoldsNothing)
    } else {
        Ok(())
    }
}

/// Makes `id` go round `to`, at the moment `days`.
pub fn reparent(
    system: &mut System,
    id: &BodyId,
    to: &BodyId,
    keep: Keep,
    days: f64,
) -> Result<(), Refusal> {
    may_reparent(system, id, to)?;
    let seen = system.state_seen_from(id, to, days);
    let Some(mut body) = system.body(id).cloned() else {
        return Ok(());
    };
    body.parent = Some(to.clone());
    if let (Keep::Place, Some(seen), Some(orbit)) = (keep, seen, &mut body.orbit) {
        let place = seen.position_km;
        if orbit.mode == OrbitMode::Fixed {
            orbit.fixed_position_km = Some(place.to_array());
        } else {
            let circle = circle_through(map_axes(place));
            *orbit = Orbit {
                mode: orbit.mode.clone(),
                other: std::mem::take(&mut orbit.other),
                ..circle
            };
            let angle = orbit.phase_deg;
            let phase = room::phase_deg(system, &body, angle, days);
            if let Some(orbit) = &mut body.orbit {
                orbit.phase_deg = phase;
            }
        }
    }
    system.insert(body);
    Ok(())
}

/// A circle round the middle through `place`, in map axes. For a place above or
/// below the flat plane the circle is tilted, with the place at its top or bottom.
fn circle_through(place: DVec3) -> Orbit {
    let km = place.length().max(1.0);
    let around = place.y.atan2(place.x).to_degrees();
    let height = (place.z / km).clamp(-1.0, 1.0).asin().to_degrees();
    if height.abs() < 1e-7 {
        return Orbit::circle(km, wrap_degrees(around));
    }
    let quarter = if height > 0.0 { 90.0 } else { 270.0 };
    let mut orbit = Orbit::circle(km, quarter);
    orbit.tilt_deg = height.abs();
    orbit.tilt_direction_deg = wrap_degrees(around - quarter);
    orbit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halcyon() -> (System, impl Fn(&str) -> BodyId) {
        let text = include_str!("../../../samples/halcyon.starsystem");
        let system = orrery_core::from_text(text).unwrap().system;
        let names: Vec<_> = system
            .bodies
            .values()
            .map(|b| (b.name.clone(), b.id.clone()))
            .collect();
        let find = move |name: &str| names.iter().find(|n| n.0 == name).unwrap().1.clone();
        (system, find)
    }

    #[test]
    fn keeping_the_place_keeps_it_exactly() {
        for (name, to) in [
            ("Osmund II", "Veyra"),
            ("Osmund IV", "Halcyon"),
            ("Lantern", "Kelda"),
        ] {
            for days in [0.0, 812.5] {
                let (mut system, id) = halcyon();
                let (id, to) = (id(name), id(to));
                let before = system.state_seen_from(&id, &to, days).unwrap().position_km;
                reparent(&mut system, &id, &to, Keep::Place, days).unwrap();
                let after = system.state_seen_from(&id, &to, days).unwrap().position_km;
                assert!((after - before).length() < 1e-6 * before.length(), "{name}");
                assert_eq!(
                    system.body(&id).unwrap().orbit.as_ref().unwrap().roundness,
                    0.0
                );
            }
        }
    }

    #[test]
    fn keeping_the_numbers_changes_only_the_parent() {
        let (mut system, id) = halcyon();
        let mut wanted = system.body(&id("Osmund I")).unwrap().clone();
        wanted.parent = Some(id("Kelda"));
        reparent(&mut system, &wanted.id, &id("Kelda"), Keep::Numbers, 0.0).unwrap();
        assert_eq!(system.body(&wanted.id), Some(&wanted));
    }

    #[test]
    fn loops_and_the_middle_are_refused() {
        let (system, id) = halcyon();
        let ask = |a: &str, b: &str| may_reparent(&system, &id(a), &id(b));
        assert_eq!(ask("Osmund", "Osmund I"), Err(Refusal::Loop));
        assert_eq!(ask("Osmund", "Osmund"), Err(Refusal::Itself));
        assert_eq!(ask("Halcyon", "Osmund"), Err(Refusal::Middle));
        assert_eq!(ask("Osmund", "The Shoals"), Err(Refusal::HoldsNothing));
        assert_eq!(ask("Osmund I", "Kelda"), Ok(()));
    }

    #[test]
    fn only_structures_go_round_rocks_and_nothing_goes_round_a_structure() {
        let (mut system, id) = halcyon();
        let mut yard = Body::new(BodyId::new("yard0000"), "Yard", Kind::Structure);
        yard.parent = Some(id("Veyra"));
        yard.orbit = Some(Orbit::circle(9000.0, 0.0));
        system.insert(yard.clone());
        let comet = system.bodies.values().find(|b| b.kind == Kind::Comet);
        let comet = comet.unwrap().id.clone();
        let ask = |a: &BodyId, b: &BodyId| may_reparent(&system, a, b);
        assert_eq!(ask(&yard.id, &comet), Ok(()));
        assert_eq!(ask(&id("Osmund I"), &comet), Err(Refusal::HoldsNothing));
        assert_eq!(ask(&id("Osmund I"), &yard.id), Err(Refusal::HoldsNothing));
    }
}
