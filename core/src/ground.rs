//! Structures on the ground, and planets that turn.
//!
//! The poles of a planet are along +Y. Longitude 0 is at +X and grows to the east,
//! which is the way a planet turns. A map of a planet lies on the drawn sphere to
//! match.
//!
//! A planet turns by a clock of its own, so the places worked out from days alone
//! are those of a planet that has not turned: the level adds the turn.

use crate::model::Ground;
use crate::{Body, BodyId, Facing, Kind, Structure, System};
use glam::{DMat3, DQuat, DVec3};
use std::f64::consts::{PI, TAU};

/// How many sides the drawn sphere has round its middle.
pub const SIDES: u32 = 160;
/// Its rows from pole to pole.
pub const ROWS: u32 = SIDES / 2;

/// Straight up at a place on a planet that has not turned.
pub fn up(latitude_deg: f64, longitude_deg: f64) -> DVec3 {
    let (up, across) = latitude_deg.to_radians().sin_cos();
    let (east, ahead) = longitude_deg.to_radians().sin_cos();
    DVec3::new(across * ahead, up, -across * east)
}

/// A corner of the drawn sphere, 1 from its middle.
fn corner(row: u32, side: u32) -> DVec3 {
    let latitude = (f64::from(row) / f64::from(ROWS) - 0.5) * 180.0;
    let longitude = 180.0 - f64::from(side) / f64::from(SIDES) * 360.0;
    up(latitude, longitude)
}

/// How far from the middle the drawn sphere is at a place, where 1 is its radius.
/// Between its corners it is flat, which is lower: by 1.2 km on an Earth.
pub fn drawn(latitude_deg: f64, longitude_deg: f64) -> f64 {
    let way = up(latitude_deg, longitude_deg);
    let rows = f64::from(ROWS);
    let row = ((latitude_deg.clamp(-90.0, 90.0) / 180.0 + 0.5) * rows).floor();
    let round = (0.5 - longitude_deg / 360.0).rem_euclid(1.0);
    let side = (round * f64::from(SIDES)).floor();
    let (row, side) = (
        (row.max(0.0) as u32).min(ROWS - 1),
        (side.max(0.0) as u32).min(SIDES - 1),
    );
    let [a, b] = [corner(row, side), corner(row, side + 1)];
    let [c, d] = [corner(row + 1, side), corner(row + 1, side + 1)];
    // The two halves of the face, as the mesh has them: see `ball` in the component.
    let halves = [(row + 1 < ROWS, [a, c, d]), (row > 0, [a, d, b])];
    let hit = |[p, q, r]: [DVec3; 3]| {
        let normal = (q - p).cross(r - p);
        let facing = normal.dot(way);
        let far = normal.dot(p) / facing;
        let place = way * far;
        // Inside when it is on the same side of all three edges.
        let sides =
            [(p, q), (q, r), (r, p)].map(|(from, to)| (to - from).cross(place - from).dot(normal));
        let inside =
            sides.iter().all(|side| *side >= -1e-12) || sides.iter().all(|side| *side <= 1e-12);
        (far.is_finite() && far > 0.0).then_some((inside, far))
    };
    let hits: Vec<(bool, f64)> = halves
        .into_iter()
        .filter(|(there, _)| *there)
        .filter_map(|(_, half)| hit(half))
        .collect();
    let found = hits.iter().find(|(inside, _)| *inside).or(hits.first());
    found.map_or(1.0, |(_, far)| far.min(1.0))
}

/// How something at `ground` is turned on a planet that has not turned: upright,
/// with its front the way its heading says.
pub fn upright(ground: &Ground) -> DQuat {
    let top = up(ground.latitude_deg, ground.longitude_deg);
    let (sin, cos) = ground.longitude_deg.to_radians().sin_cos();
    let east = DVec3::new(-sin, 0.0, -cos);
    let north = top.cross(east);
    let (to_east, to_north) = ground.heading_deg.to_radians().sin_cos();
    let front = north * to_north + east * to_east;
    let back = -front;
    DQuat::from_mat3(&DMat3::from_cols(top.cross(back), top, back))
}

impl Body {
    /// Where it stands, if it is a structure that is set on the ground. Whether
    /// it can stand there depends on what it goes round: see
    /// [`System::stands_on`].
    pub fn ground(&self) -> Option<&Ground> {
        let own = self
            .structure
            .as_ref()
            .filter(|_| self.kind == Kind::Structure)?;
        own.ground.as_ref()
    }
}

impl System {
    /// What `body` stands on. `None` when it is in orbit.
    pub fn stands_on(&self, body: &Body) -> Option<&Body> {
        body.ground()?;
        let parent = self.body(body.parent.as_ref()?)?;
        let solid = parent.kind.has_substance() && parent.radius_km.is_some_and(|km| km > 0.0);
        solid.then_some(parent)
    }

    /// Where something on the ground is beside the middle of its planet, in real
    /// kilometres, before the planet turns. Its height is in metres of the game.
    pub fn ground_offset_km(&self, body: &Body) -> Option<DVec3> {
        let parent = self.stands_on(body)?;
        let ground = body.ground()?;
        // What a model, a planet file or linked content of the project looks like is
        // not known, so there the height counts from the exact ball.
        let own_model = parent.has_content()
            || parent
                .look
                .as_ref()
                .is_some_and(|look| look.mesh_asset.is_some() || look.has_planet());
        let face = if own_model {
            1.0
        } else {
            drawn(ground.latitude_deg, ground.longitude_deg)
        };
        let scale = if self.size_scale > 0.0 {
            self.size_scale
        } else {
            1.0
        };
        let km = parent.radius_km? * face + ground.height_m / 1000.0 / scale;
        Some(up(ground.latitude_deg, ground.longitude_deg) * km)
    }

    /// Whether `body` turns round its own axis when planets are switched to turn.
    /// One that carries a level or a class does not: it was not tried with them.
    pub fn can_turn(&self, body: &Body) -> bool {
        body.kind.has_substance() && body.spin.is_some() && !body.has_content()
    }

    /// How `body` has turned, `days` after time zero, when `hours` of its own day
    /// have gone by. One that always shows its parent the same side follows its
    /// place instead.
    pub fn spin_turn(&self, body: &Body, days: f64, hours: f64) -> DQuat {
        let Some(spin) = body.spin.as_ref().filter(|_| self.can_turn(body)) else {
            return DQuat::IDENTITY;
        };
        let start = spin.start_deg.to_radians();
        let angle = if spin.tidally_locked {
            let beside = self.state_beside_parent(body, days).position_km;
            // Longitude 0 looks at the parent.
            if beside.x == 0.0 && beside.z == 0.0 {
                start
            } else {
                libm::atan2(beside.z, -beside.x) + start
            }
        } else if spin.day_hours != 0.0 {
            // Whole turns change nothing, and dropping them keeps the digits.
            start + TAU * (hours / spin.day_hours).fract()
        } else {
            start
        };
        let tilt = spin.axial_tilt_deg.to_radians().rem_euclid(2.0 * PI);
        let (sin, cos) = libm::sincos(0.5 * angle);
        DQuat::from_rotation_x(tilt) * DQuat::from_xyzw(0.0, sin, 0.0, cos)
    }

    /// How fast the ground of `body` moves at its equator, in metres per second,
    /// when `hours_per_second` of its day go by in a second.
    pub fn ground_speed_m_s(&self, body: &Body, hours_per_second: f64) -> Option<f64> {
        let spin = body.spin.as_ref().filter(|_| self.can_turn(body))?;
        if spin.tidally_locked || spin.day_hours == 0.0 {
            return None;
        }
        let metres = self.game_radius_km(body)? * 1000.0;
        Some(TAU * metres * (hours_per_second / spin.day_hours).abs())
    }

    /// How something on the ground is turned, before its planet turns. One that
    /// turns by itself also turns round its own upright axis.
    pub(crate) fn ground_facing(&self, body: &Body, seconds: f64) -> Option<DQuat> {
        self.stands_on(body)?;
        let turn = upright(body.ground()?);
        Some(match body.facing() {
            Facing::Itself => turn * crate::facing::turned(body, seconds),
            _ => turn,
        })
    }

    /// Whether any body asks to be left out while the camera is far.
    pub fn has_far_structures(&self) -> bool {
        let far = |body: &Body| {
            body.structure
                .as_ref()
                .is_some_and(Structure::is_hidden_far)
        };
        self.bodies.values().any(far)
    }

    /// Whether the structure with this id may be left out while the camera is far.
    pub fn seen_within_m(&self, id: &BodyId) -> Option<f64> {
        let own = self.body(id)?.structure.as_ref()?;
        own.seen_within_km
            .filter(|_| own.is_hidden_far())
            .map(|km| km * 1000.0)
    }
}

impl Structure {
    fn is_hidden_far(&self) -> bool {
        self.seen_within_km.is_some_and(|km| km > 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Orbit;

    fn base(latitude_deg: f64, longitude_deg: f64) -> (System, BodyId) {
        let mut system = System::with_one_star("One", BodyId::new("star0000"));
        let mut planet = Body::new(BodyId::new("planet00"), "Planet", Kind::Planet);
        planet.parent = Some(BodyId::new("star0000"));
        planet.orbit = Some(Orbit::circle(1.5e8, 30.0));
        planet.radius_km = Some(1000.0);
        system.insert(planet);
        let mut body = Body::new(BodyId::new("base0000"), "Base", Kind::Structure);
        body.parent = Some(BodyId::new("planet00"));
        body.structure = Some(Structure {
            ground: Some(Ground {
                latitude_deg,
                longitude_deg,
                height_m: 10.0,
                ..Default::default()
            }),
            ..Default::default()
        });
        system.insert(body);
        (system, BodyId::new("base0000"))
    }

    #[test]
    fn the_drawn_sphere_is_flat_between_its_corners() {
        assert!((drawn(0.0, 0.0) - 1.0).abs() < 1e-9);
        assert!((drawn(90.0, 17.0) - 1.0).abs() < 1e-9);
        let middle = drawn(1.125, 1.125);
        assert!(middle < 1.0 && middle > 0.9995, "{middle}");
    }

    #[test]
    fn a_base_stands_upright_where_it_was_put() {
        for (latitude, longitude) in [(0.0, 0.0), (52.0, 13.0), (-89.0, -170.0), (90.0, 0.0)] {
            let (system, id) = base(latitude, longitude);
            let body = system.body(&id).unwrap();
            let top = up(latitude, longitude);
            let turn = system.facing(body, 0.0, 0.0);
            assert!((turn * DVec3::Y).distance(top) < 1e-9);
            let place = system.state_beside_parent(body, 0.0).position_km;
            let out = 1000.0 * drawn(latitude, longitude) + 0.01;
            assert!(place.distance(top * out) < 1e-9);
        }
    }

    #[test]
    fn heading_zero_is_north_and_ninety_is_east() {
        let (mut system, id) = base(0.0, 0.0);
        let body = system.bodies.get_mut(&id).unwrap();
        let north = system_front(body);
        assert!(north.distance(DVec3::Y) < 1e-9);
        body.structure
            .as_mut()
            .unwrap()
            .ground
            .as_mut()
            .unwrap()
            .heading_deg = 90.0;
        assert!(system_front(body).distance(DVec3::NEG_Z) < 1e-9);
    }

    fn system_front(body: &Body) -> DVec3 {
        upright(body.ground().unwrap()) * DVec3::NEG_Z
    }

    #[test]
    fn the_height_is_in_metres_of_the_game() {
        let (mut system, id) = base(0.0, 0.0);
        system.size_scale = 0.1;
        system.distance_scale = 0.5;
        let planet = BodyId::new("planet00");
        let place = system.game_position_m(&id, &planet, 0.0).unwrap();
        assert!(
            (place.length() - (100_000.0 + 10.0)).abs() < 1e-6,
            "{place}"
        );
        let back = system.game_position_m(&planet, &id, 0.0).unwrap();
        assert!(back.distance(-place) < 1e-6);
    }
}
