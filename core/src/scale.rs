//! Real values turned into game values, and how long a trip takes.
//!
//! Designers work in real values. A system then has one scale for sizes and one
//! for distances, because real distances are often too long to be fun.

use crate::constants::SECONDS_PER_DAY;
use crate::{Body, BodyId, System};
use glam::DVec3;

impl System {
    /// How big a body is in the game.
    pub fn game_radius_km(&self, body: &Body) -> Option<f64> {
        body.radius_km.map(|radius| radius * self.size_scale)
    }

    /// How long a real distance is in the game.
    pub fn game_distance_km(&self, real_km: f64) -> f64 {
        real_km * self.distance_scale
    }

    /// Where `of` is in the game, in metres, with `from` in the middle.
    pub fn game_position_m(&self, of: &BodyId, from: &BodyId, days: f64) -> Option<DVec3> {
        let seen = self.state_seen_from(of, from, days)?;
        // What stands on the ground is as far out as its planet is large, not as
        // far as distances are scaled.
        let ground = |id: &BodyId| {
            let body = self.body(id)?;
            self.ground_offset_km(body).map(|km| (body, km))
        };
        let off = |id: &BodyId| {
            ground(id).map_or(DVec3::ZERO, |(_, km)| {
                km * (self.size_scale - self.distance_scale)
            })
        };
        // A shared part of two chains leaves both out, as above.
        let off = if of == from {
            DVec3::ZERO
        } else {
            off(of) - off(from)
        };
        Some((seen.position_km * self.distance_scale + off) * 1000.0)
    }

    /// Seconds to cover a real distance at the cruise speed, in the game's
    /// scale. An estimate: it leaves out speeding up and slowing down. `None`
    /// without a speed.
    pub fn travel_seconds(&self, real_km: f64) -> Option<f64> {
        (self.cruise_speed_km_s > 0.0)
            .then(|| self.game_distance_km(real_km) / self.cruise_speed_km_s)
    }

    /// The same in days.
    pub fn travel_days(&self, real_km: f64) -> Option<f64> {
        self.travel_seconds(real_km)
            .map(|seconds| seconds / SECONDS_PER_DAY)
    }
}
