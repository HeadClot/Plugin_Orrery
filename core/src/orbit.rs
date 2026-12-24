//! Where one orbit puts its body. A place depends only on the orbit and the
//! time asked for, never on what was asked before, so no error builds up.

use crate::constants::SECONDS_PER_DAY;
use crate::model::{Orbit, OrbitMode};
use glam::DVec3;
use std::f64::consts::{PI, TAU};

/// The most steps the solver takes. It normally needs under ten.
const MAX_STEPS: usize = 50;

/// Where a body is beside its parent, and how fast it moves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub position_km: DVec3,
    pub velocity_km_s: DVec3,
}

/// An angle in degrees, brought into 0 to 360.
pub fn wrap_degrees(degrees: f64) -> f64 {
    let wrapped = degrees.rem_euclid(360.0);
    // Rounding can turn a tiny negative angle into exactly 360.
    if wrapped >= 360.0 {
        0.0
    } else {
        wrapped
    }
}

/// Solves Kepler's equation: from time as an angle (mean anomaly) to the angle
/// that gives the place (eccentric anomaly). Both in radians, from -pi to pi.
///
/// Newton's method inside a range that only shrinks, so it always ends.
pub fn eccentric_anomaly(mean: f64, roundness: f64) -> f64 {
    let wanted = mean.abs();
    // The answer always lies between these two.
    let (mut low, mut high) = (wanted, (wanted + roundness).min(PI));
    let mut angle = if roundness < 0.8 { wanted } else { high };
    for _ in 0..MAX_STEPS {
        let over = angle - roundness * libm::sin(angle) - wanted;
        if over > 0.0 {
            high = angle;
        } else {
            low = angle;
        }
        let mut next = angle - over / (1.0 - roundness * libm::cos(angle));
        if !(next >= low && next <= high) {
            next = 0.5 * (low + high);
        }
        if next == angle {
            break;
        }
        angle = next;
    }
    angle.copysign(mean)
}

impl Orbit {
    /// The nearest it comes to its parent.
    pub fn closest_km(&self) -> f64 {
        self.average_distance_km * (1.0 - self.roundness)
    }

    /// The farthest it goes from its parent.
    pub fn farthest_km(&self) -> f64 {
        self.average_distance_km * (1.0 + self.roundness)
    }

    /// Sets the size and roundness from the two ends, given in either order.
    pub fn set_ends(&mut self, one_km: f64, other_km: f64) {
        let sum = one_km + other_km;
        self.average_distance_km = 0.5 * sum;
        self.roundness = if sum > 0.0 {
            (one_km - other_km).abs() / sum
        } else {
            0.0
        };
    }

    /// Two directions of length one that span the orbit: towards its closest
    /// point, and a quarter turn further along.
    pub fn directions(&self) -> (DVec3, DVec3) {
        let (sin_node, cos_node) = libm::sincos(self.tilt_direction_deg.to_radians());
        let (sin_end, cos_end) = libm::sincos(self.orbit_direction_deg.to_radians());
        let (sin_tilt, cos_tilt) = libm::sincos(self.tilt_deg.to_radians());
        // Textbooks use Z for up. Y is up here, so (x, y, z) becomes (x, z, -y).
        let towards = DVec3::new(
            cos_node * cos_end - sin_node * sin_end * cos_tilt,
            sin_end * sin_tilt,
            -(sin_node * cos_end + cos_node * sin_end * cos_tilt),
        );
        let along = DVec3::new(
            -cos_node * sin_end - sin_node * cos_end * cos_tilt,
            cos_end * sin_tilt,
            sin_node * sin_end - cos_node * cos_end * cos_tilt,
        );
        (towards, along)
    }

    /// The place on the orbit at an eccentric anomaly, in radians. Going from 0
    /// to a full turn draws the whole line.
    pub fn point_at(&self, eccentric: f64) -> DVec3 {
        let (sin, cos) = libm::sincos(eccentric);
        let (towards, along) = self.directions();
        towards * (self.average_distance_km * (cos - self.roundness))
            + along * (self.half_width_km() * sin)
    }

    /// Half the width across the middle (semi-minor axis).
    fn half_width_km(&self) -> f64 {
        self.average_distance_km * ((1.0 - self.roundness) * (1.0 + self.roundness)).sqrt()
    }

    /// Place and speed beside the parent, `days` after time zero, when a full
    /// round takes `orbit_time_days`.
    pub fn state_at(&self, orbit_time_days: f64, days: f64) -> State {
        if self.mode == OrbitMode::Fixed {
            return State {
                position_km: DVec3::from_array(self.fixed_position_km.unwrap_or_default()),
                velocity_km_s: DVec3::ZERO,
            };
        }
        let moves = self.mode == OrbitMode::Moving && orbit_time_days > 0.0;
        // An orbit time of infinity gives 0 rounds: the body stays put.
        let rounds = if moves { days / orbit_time_days } else { 0.0 };
        // Whole rounds change nothing, and dropping them keeps the digits.
        let mut turns = rounds.fract() + self.phase_deg / 360.0;
        turns -= turns.round();
        let eccentric = eccentric_anomaly(TAU * turns, self.roundness);

        let (sin, cos) = libm::sincos(eccentric);
        let (towards, along) = self.directions();
        let (length, width) = (self.average_distance_km, self.half_width_km());
        let position_km = towards * (length * (cos - self.roundness)) + along * (width * sin);
        if !moves {
            return State {
                position_km,
                velocity_km_s: DVec3::ZERO,
            };
        }
        let rate = TAU / (orbit_time_days * SECONDS_PER_DAY) / (1.0 - self.roundness * cos);
        State {
            position_km,
            velocity_km_s: towards * (-length * sin * rate) + along * (width * cos * rate),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_solver_answers_every_roundness_and_angle() {
        for e in [0.0, 0.1, 0.5, 0.79, 0.8, 0.95, 0.99, 0.9999] {
            for k in -500..=500 {
                let mean = PI * f64::from(k) / 500.0;
                let found = eccentric_anomaly(mean, e);
                let back = found - e * found.sin();
                assert!((back - mean).abs() < 2e-15, "e {e}, mean {mean}: {back}");
            }
        }
    }

    #[test]
    fn a_flat_circle_goes_anticlockwise_seen_from_above() {
        let orbit = Orbit::circle(100.0, 0.0);
        let start = orbit.state_at(4.0, 0.0).position_km;
        let quarter = orbit.state_at(4.0, 1.0).position_km;
        assert!(start.distance(DVec3::new(100.0, 0.0, 0.0)) < 1e-12);
        // From above, with X to the right, up on the page is -Z.
        assert!(quarter.distance(DVec3::new(0.0, 0.0, -100.0)) < 1e-12);
    }

    #[test]
    fn a_tilt_of_ninety_degrees_goes_over_the_top() {
        let mut orbit = Orbit::circle(100.0, 90.0);
        orbit.tilt_deg = 90.0;
        let top = orbit.state_at(4.0, 0.0).position_km;
        assert!(top.distance(DVec3::new(0.0, 100.0, 0.0)) < 1e-12);
    }

    #[test]
    fn the_ends_set_the_size_and_roundness() {
        let mut orbit = Orbit::circle(1.0, 0.0);
        orbit.set_ends(300.0, 100.0);
        assert_eq!((orbit.average_distance_km, orbit.roundness), (200.0, 0.5));
        assert_eq!((orbit.closest_km(), orbit.farthest_km()), (100.0, 300.0));
    }

    #[test]
    fn speed_is_the_change_of_place() {
        let mut orbit = Orbit::circle(1.5e8, 77.0);
        (orbit.roundness, orbit.tilt_deg, orbit.orbit_direction_deg) = (0.6, 30.0, 50.0);
        let step = 1e-3;
        for day in [0.0, 40.0, 180.0, 300.0] {
            let before = orbit.state_at(365.25, day - step).position_km;
            let after = orbit.state_at(365.25, day + step).position_km;
            let measured = (after - before) / (2.0 * step * SECONDS_PER_DAY);
            let speed = orbit.state_at(365.25, day).velocity_km_s;
            assert!(measured.distance(speed) < 1e-5, "day {day}");
        }
    }

    #[test]
    fn held_and_fixed_bodies_do_not_move() {
        let mut orbit = Orbit::circle(100.0, 30.0);
        let start = orbit.state_at(10.0, 0.0).position_km;
        orbit.mode = OrbitMode::Held;
        let held = orbit.state_at(10.0, 3.0);
        assert_eq!((held.position_km, held.velocity_km_s), (start, DVec3::ZERO));
        orbit.mode = OrbitMode::Fixed;
        orbit.fixed_position_km = Some([1.0, 2.0, 3.0]);
        let fixed = orbit.state_at(10.0, 3.0).position_km;
        assert_eq!(fixed, DVec3::new(1.0, 2.0, 3.0));
    }

    #[test]
    fn angles_wrap() {
        assert_eq!(wrap_degrees(-90.0), 270.0);
        assert_eq!(wrap_degrees(720.0), 0.0);
        assert_eq!(wrap_degrees(-1e-20), 0.0);
    }
}
