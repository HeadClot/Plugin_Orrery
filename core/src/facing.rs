//! How structures are turned. Like a place, a direction depends only on the file
//! and the time asked for, so nothing drifts and every computer agrees.
//!
//! The front of a structure is -Z and its top is +Y, as for everything in the
//! engine.

use crate::model::Structure;
use crate::{Body, BodyId, Facing, Kind, OrbitMode, System};
use glam::{DMat3, DQuat, DVec3};
use std::f64::consts::TAU;

/// Shorter than this, a direction says nothing.
const NOTHING: f64 = 1e-9;

/// The turn that points the front along `towards` and keeps the top as near to
/// `up` as it can.
fn looking(towards: DVec3, up: DVec3) -> DQuat {
    let Some(back) = (-towards).try_normalize() else {
        return DQuat::IDENTITY;
    };
    // Looking straight up or down, any side can be the top.
    let side = [up, DVec3::X, DVec3::Z]
        .into_iter()
        .map(|up| up.cross(back))
        .find(|side| side.length() > 1e-6);
    let side = side.unwrap_or(DVec3::X).normalize();
    DQuat::from_mat3(&DMat3::from_cols(side, back.cross(side), back))
}

impl System {
    /// How `body` is turned, `days` after time zero, when the game has run for
    /// `seconds`. Turning by itself goes by the seconds: by the days of a fast
    /// system a station would be a blur. Anything but a structure is not turned.
    pub fn facing(&self, body: &Body, days: f64, seconds: f64) -> DQuat {
        if body.kind != Kind::Structure {
            return DQuat::IDENTITY;
        }
        // On the ground it stands upright, whatever it would face in orbit.
        if let Some(turn) = self.ground_facing(body, seconds) {
            return turn;
        }
        let round_parent = self.state_beside_parent(body, days).position_km;
        let towards = match body.facing() {
            Facing::Itself => return turned(body, seconds),
            Facing::Star => self.towards_star(&body.id, days),
            Facing::Forward => forward(body, self, days, round_parent),
            Facing::Parent | Facing::Other(_) => Some(-round_parent),
        };
        match towards.filter(|way| way.length() > NOTHING) {
            Some(way) => looking(way, DVec3::Y),
            None => DQuat::IDENTITY,
        }
    }

    /// The way to the star that is brightest at `id`.
    fn towards_star(&self, id: &BodyId, days: f64) -> Option<DVec3> {
        let seen = self.bodies.values().filter_map(|other| {
            let suns = other.star.as_ref()?.brightness_suns.max(0.0);
            let way = self.state_seen_from(&other.id, id, days)?.position_km;
            let far = way.length_squared();
            (far > 0.0).then_some((suns / far, way))
        });
        seen.max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, way)| way)
    }
}

/// The turn of a structure that turns by itself, round its own upright axis.
pub(crate) fn turned(body: &Body, seconds: f64) -> DQuat {
    let one = body.structure.as_ref().and_then(|own| own.turn_seconds);
    let one = one.unwrap_or(Structure::TURN_SECONDS);
    if one == 0.0 || !one.is_finite() {
        return DQuat::IDENTITY;
    }
    // Whole turns change nothing, and dropping them keeps the digits.
    let (sin, cos) = libm::sincos(0.5 * TAU * (seconds / one).fract());
    DQuat::from_xyzw(0.0, sin, 0.0, cos)
}

/// The line of the orbit, the way the body goes round. One that is held has no
/// speed, so it is taken from the path, not from the movement.
fn forward(body: &Body, system: &System, days: f64, place: DVec3) -> Option<DVec3> {
    let orbit = body.orbit.as_ref()?;
    match orbit.mode {
        OrbitMode::Fixed => Some(DVec3::Y.cross(place)),
        OrbitMode::Moving => {
            let speed = system.state_beside_parent(body, days).velocity_km_s;
            // Nothing holds it, so it has a path but no speed.
            Some(speed).filter(|speed| speed.length() > 0.0)
        }
        _ => None,
    }
    .or_else(|| {
        let mut path = orbit.clone();
        path.mode = OrbitMode::Moving;
        Some(path.state_at(1.0, 0.0).velocity_km_s)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Orbit;

    fn station(facing: Facing, mode: OrbitMode) -> (System, BodyId) {
        let mut system = System::with_one_star("One", BodyId::new("star0000"));
        let mut planet = Body::new(BodyId::new("planet00"), "Planet", Kind::Planet);
        planet.parent = Some(BodyId::new("star0000"));
        planet.orbit = Some(Orbit::circle(1.5e8, 30.0));
        planet.mass_kg = Some(6e24);
        planet.radius_km = Some(6371.0);
        system.insert(planet);
        let mut body = Body::new(BodyId::new("station0"), "Station", Kind::Structure);
        body.parent = Some(BodyId::new("planet00"));
        let mut orbit = Orbit::circle(7000.0, 77.0);
        orbit.tilt_deg = 20.0;
        orbit.mode = mode;
        body.orbit = Some(orbit);
        body.structure = Some(Structure {
            facing: Some(facing),
            turn_seconds: Some(8.0),
            ..Default::default()
        });
        system.insert(body);
        (system, BodyId::new("station0"))
    }

    fn front(system: &System, id: &BodyId, days: f64, seconds: f64) -> DVec3 {
        system.facing(system.body(id).unwrap(), days, seconds) * DVec3::NEG_Z
    }

    #[test]
    fn the_front_points_where_it_should() {
        for mode in [OrbitMode::Held, OrbitMode::Moving] {
            for days in [0.0, 12.3] {
                let (system, id) = station(Facing::Parent, mode.clone());
                let beside = system.state_beside_parent(system.body(&id).unwrap(), days);
                let front_is = front(&system, &id, days, 5.0);
                assert!(front_is.distance(-beside.position_km.normalize()) < 1e-9);

                let (system, id) = station(Facing::Star, mode.clone());
                let place = system.position_km(&id, days).unwrap();
                let front_is = front(&system, &id, days, 5.0);
                assert!(front_is.distance(-place.normalize()) < 1e-9);

                let (system, id) = station(Facing::Forward, mode.clone());
                let front_is = front(&system, &id, days, 5.0);
                let beside = system.state_beside_parent(system.body(&id).unwrap(), days);
                assert!(front_is.dot(beside.position_km.normalize()).abs() < 1e-9);
                if mode == OrbitMode::Moving {
                    assert!(front_is.distance(beside.velocity_km_s.normalize()) < 1e-9);
                }
            }
        }
    }

    #[test]
    fn it_turns_by_the_seconds_and_not_by_the_days() {
        let (system, id) = station(Facing::Itself, OrbitMode::Held);
        assert!(front(&system, &id, 9.0, 0.0).distance(DVec3::NEG_Z) < 1e-12);
        assert!(front(&system, &id, 0.0, 2.0).distance(DVec3::NEG_X) < 1e-12);
        assert!(front(&system, &id, 0.0, 8.0e6).distance(DVec3::NEG_Z) < 1e-9);
    }

    #[test]
    fn straight_above_and_nowhere_are_no_trouble() {
        let (mut system, id) = station(Facing::Parent, OrbitMode::Fixed);
        for place in [[0.0, 5000.0, 0.0], [0.0, -5000.0, 0.0], [0.0; 3]] {
            let orbit = system.bodies.get_mut(&id).unwrap().orbit.as_mut().unwrap();
            orbit.fixed_position_km = Some(place);
            let turn = system.facing(system.body(&id).unwrap(), 0.0, 0.0);
            assert!(turn.is_normalized() && turn.is_finite());
        }
    }
}
