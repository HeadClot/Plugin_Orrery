//! "Fill" for a structure: copies of it spread evenly along its orbit, or along
//! several tilted ones.

use super::{names::free_name, room};
use orrery_core::orbit::wrap_degrees;
use orrery_core::{Body, BodyId, OrbitMode, Random, System};

/// The most of them at once, counting the one that is there.
pub const MOST: usize = 200;
/// From here on the card says what so many do to a level.
pub const MANY: usize = 100;
/// The most orbits.
pub const ORBITS: usize = 12;
/// How far several orbits lean when the one that is there is level: orbits in one
/// plane would lie on top of each other.
const TILT: f64 = 53.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spread {
    /// How many there are afterwards, counting the one that is there.
    pub count: usize,
    pub orbits: usize,
}

impl Spread {
    pub const USUAL: Self = Self {
        count: 24,
        orbits: 1,
    };

    /// Whether `id` can be spread: a structure that has an orbit to go along.
    /// One with a linked level cannot: the engine shows a level only once.
    pub fn can(system: &System, id: &BodyId) -> bool {
        system.body(id).is_some_and(|body| {
            let level = body.content.as_deref().unwrap_or_default().trim();
            let goes = body.orbit.as_ref();
            body.kind == orrery_core::Kind::Structure
                && body.parent.is_some()
                && body.ground().is_none()
                && goes.is_some_and(|orbit| orbit.mode != OrbitMode::Fixed)
                && !level.to_ascii_lowercase().ends_with(".level")
        })
    }

    /// The copies that would be added round `id`, which stays as it is.
    pub fn preview(&self, system: &System, id: &BodyId) -> Vec<Body> {
        let Some(body) = system.body(id).filter(|_| Self::can(system, id)) else {
            return Vec::new();
        };
        let count = self.count.clamp(1, MOST);
        let orbits = self.orbits.clamp(1, ORBITS.min(count));
        let Some(first) = body.orbit.clone() else {
            return Vec::new();
        };
        let tilt = if orbits > 1 && first.tilt_deg.abs() < 1.0 {
            TILT
        } else {
            first.tilt_deg
        };
        let mut made = Vec::with_capacity(count - 1);
        for plane in 0..orbits {
            // The first orbits take what does not divide evenly.
            let on_it = count / orbits + usize::from(plane < count % orbits);
            for slot in 0..on_it {
                if plane == 0 && slot == 0 {
                    continue;
                }
                let mut copy = body.clone();
                copy.locked = false;
                if let Some(orbit) = &mut copy.orbit {
                    let around = 360.0 * slot as f64 / on_it as f64;
                    // Neighbouring orbits are a step apart, so that they do not
                    // all cross at once.
                    let step = 360.0 * plane as f64 / count as f64;
                    orbit.phase_deg = wrap_degrees(first.phase_deg + around + step);
                    orbit.tilt_direction_deg = wrap_degrees(
                        first.tilt_direction_deg + 360.0 * plane as f64 / orbits as f64,
                    );
                    orbit.tilt_deg = tilt;
                }
                made.push(copy);
            }
        }
        made
    }

    /// Adds them, and leans the one that is there when several orbits need it.
    /// Returns the new bodies.
    pub fn apply(&self, system: &mut System, id: &BodyId, random: &mut Random) -> Vec<BodyId> {
        let copies = self.preview(system, id);
        let lean = self.orbits > 1 && !copies.is_empty();
        let body = system
            .bodies
            .get_mut(id)
            .and_then(|body| body.orbit.as_mut());
        if let Some(orbit) = body.filter(|orbit| lean && orbit.tilt_deg.abs() < 1.0) {
            orbit.tilt_deg = TILT;
        }
        let mut made = Vec::with_capacity(copies.len());
        for mut copy in copies {
            let parent = copy.parent.as_ref().and_then(|id| system.body(id));
            copy.name = free_name(system, &copy.name, &copy.kind, parent);
            copy.id = system.free_id(random);
            copy.order = room::next_order(system);
            made.push(copy.id.clone());
            system.insert(copy);
        }
        made
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_core::{Kind, Orbit};

    fn with_satellite() -> (System, BodyId) {
        let text = include_str!("../../../samples/halcyon.starsystem");
        let mut system = orrery_core::from_text(text).unwrap().system;
        let planet = system.bodies.values().find(|b| b.name == "Veyra").unwrap();
        let (planet, radius) = (planet.id.clone(), planet.radius_km.unwrap());
        let mut body = Body::new(BodyId::new("satel000"), "Veyra Relay", Kind::Structure);
        body.parent = Some(planet);
        body.orbit = Some(Orbit::circle(1.1 * radius, 40.0));
        system.insert(body);
        (system, BodyId::new("satel000"))
    }

    fn orbit(system: &System, id: &BodyId) -> Orbit {
        system.body(id).unwrap().orbit.clone().unwrap()
    }

    #[test]
    fn twenty_four_on_one_orbit_are_fifteen_degrees_apart() {
        let (mut system, id) = with_satellite();
        let made = Spread::USUAL.apply(&mut system, &id, &mut Random::new(1));
        assert_eq!(made.len(), 23);
        for (k, other) in made.iter().enumerate() {
            let phase = orbit(&system, other).phase_deg;
            let wanted = wrap_degrees(40.0 + 15.0 * (k + 1) as f64);
            assert!((phase - wanted).abs() < 1e-9, "{phase} {wanted}");
            assert_eq!(orbit(&system, other).tilt_deg, orbit(&system, &id).tilt_deg);
        }
        let names: std::collections::BTreeSet<_> = made
            .iter()
            .map(|id| &system.body(id).unwrap().name)
            .collect();
        assert_eq!(names.len(), 23);
    }

    #[test]
    fn four_orbits_lean_and_turn_a_quarter_from_each_other() {
        let (mut system, id) = with_satellite();
        let spread = Spread {
            count: 24,
            orbits: 4,
        };
        let made = spread.apply(&mut system, &id, &mut Random::new(1));
        assert_eq!(made.len(), 23);
        let mut all = vec![id];
        all.extend(made);
        let mut directions: Vec<i64> = all
            .iter()
            .map(|id| orbit(&system, id).tilt_direction_deg.round() as i64)
            .collect();
        directions.sort_unstable();
        for quarter in [0, 90, 180, 270] {
            assert_eq!(directions.iter().filter(|d| **d == quarter).count(), 6);
        }
        assert!(all.iter().all(|id| orbit(&system, id).tilt_deg == TILT));
    }

    #[test]
    fn a_linked_level_and_a_base_are_not_spread() {
        let (mut system, id) = with_satellite();
        system.bodies.get_mut(&id).unwrap().content = Some("levels/inside.level".into());
        assert!(!Spread::can(&system, &id));
        assert!(Spread::USUAL.preview(&system, &id).is_empty());
    }
}
