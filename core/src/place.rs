//! Where bodies are, seen from the middle of the system or from another body.

use crate::orbit::State;
use crate::{Body, BodyId, System};
use glam::DVec3;

impl System {
    /// Place and speed of `body` beside its parent, `days` after time zero.
    pub fn state_beside_parent(&self, body: &Body, days: f64) -> State {
        // On the ground: where it is on a planet that has not turned.
        if let Some(place) = self.ground_offset_km(body) {
            return State {
                position_km: place,
                velocity_km_s: DVec3::ZERO,
            };
        }
        match &body.orbit {
            Some(orbit) => orbit.state_at(self.orbit_time_days(body), days),
            None => State::default(),
        }
    }

    /// Place and speed of `of` seen from `from`, `days` after time zero. `None`
    /// when either is not in the system.
    ///
    /// Only the orbits below the first parent they share are added up. A moon
    /// seen from its planet keeps every digit, however far out the planet is.
    pub fn state_seen_from(&self, of: &BodyId, from: &BodyId, days: f64) -> Option<State> {
        let up = self.with_ancestors(of)?;
        let down = self.with_ancestors(from)?;
        let shared = up.iter().find(|a| down.iter().any(|b| a.id == b.id));
        let add = |chain: &[&Body]| {
            chain
                .iter()
                .take_while(|body| shared.is_none_or(|stop| stop.id != body.id))
                .map(|body| self.state_beside_parent(body, days))
                .fold(State::default(), |sum, next| State {
                    position_km: sum.position_km + next.position_km,
                    velocity_km_s: sum.velocity_km_s + next.velocity_km_s,
                })
        };
        let (of, from) = (add(&up), add(&down));
        Some(State {
            position_km: of.position_km - from.position_km,
            velocity_km_s: of.velocity_km_s - from.velocity_km_s,
        })
    }

    /// Place and speed of `id` from the middle of the system.
    pub fn state(&self, id: &BodyId, days: f64) -> Option<State> {
        let root = self.with_ancestors(id)?.last()?.id.clone();
        self.state_seen_from(id, &root, days)
    }

    /// Where `id` is, from the middle of the system.
    pub fn position_km(&self, id: &BodyId, days: f64) -> Option<DVec3> {
        self.state(id, days).map(|state| state.position_km)
    }

    /// The distance between two bodies.
    pub fn distance_km(&self, one: &BodyId, other: &BodyId, days: f64) -> Option<f64> {
        let seen = self.state_seen_from(one, other, days)?;
        Some(seen.position_km.length())
    }

    /// `id` and every parent above it, nearest first.
    fn with_ancestors(&self, id: &BodyId) -> Option<Vec<&Body>> {
        let mut chain = vec![self.body(id)?];
        chain.extend(self.ancestors(id));
        Some(chain)
    }
}
