//! Belts, rings and clusters: a recipe with a seed, never a list of rocks. The
//! same field always gives the same rocks, in the editor and in the game.

use crate::constants::{GRAVITY, SECONDS_PER_DAY};
use crate::model::{Field, FieldShape};
use crate::Random;
use glam::{DQuat, DVec3};
use std::f64::consts::TAU;

/// How fast rocks get rarer as they get bigger. Measured belts have a slope near
/// this one: for every rock of 10 km there are about 300 of 1 km.
const SIZE_SLOPE: f64 = 2.5;

/// One rock of a field.
#[derive(Clone, Debug, PartialEq)]
pub struct Rock {
    /// Its distance from the middle of the field.
    pub distance_km: f64,
    /// How far round it starts, in radians.
    pub angle: f64,
    /// Its place above the field's flat plane.
    pub height_km: f64,
    pub size_m: f64,
    /// Its material, when the recipe names any.
    pub material: Option<String>,
}

impl Field {
    /// The first `count` rocks. Asking for more later keeps the first ones.
    pub fn sample(&self, count: usize) -> Vec<Rock> {
        let bands = self.bands();
        let mut random = Random::new(self.seed);
        // Every rock uses the same count of random numbers, whatever it is.
        (0..count).map(|_| self.rock(&bands, &mut random)).collect()
    }

    fn rock(&self, bands: &[[f64; 2]], random: &mut Random) -> Rock {
        let (place, angle, height) = (random.unit(), random.unit(), random.unit());
        let (size, material) = (random.unit(), random.unit());
        let (distance_km, height_km) = if self.shape == FieldShape::Cluster {
            // Evenly through a ball.
            let from_middle = self.outer_km * libm::cbrt(place);
            let up = 2.0 * height - 1.0;
            (from_middle * (1.0 - up * up).sqrt(), from_middle * up)
        } else {
            (
                distance_in(bands, place),
                self.thickness_km * (height - 0.5),
            )
        };
        Rock {
            distance_km,
            angle: TAU * angle,
            height_km,
            size_m: self.size_m(size),
            material: self.material(material),
        }
    }

    /// The bands that hold rocks: the whole width without the gaps.
    fn bands(&self) -> Vec<[f64; 2]> {
        let mut gaps = self.gaps_km.clone();
        gaps.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut bands = Vec::new();
        let mut from = self.inner_km;
        for [start, end] in gaps {
            if start > from {
                bands.push([from, start.min(self.outer_km)]);
            }
            from = from.max(end);
        }
        bands.push([from, self.outer_km]);
        bands.retain(|[start, end]| end > start);
        if bands.is_empty() {
            // Gaps over everything: better a thin line than no field at all.
            bands.push([self.outer_km, self.outer_km]);
        }
        bands
    }

    /// Many small rocks, few big ones.
    fn size_m(&self, unit: f64) -> f64 {
        let (small, large) = (self.smallest_rock_m, self.largest_rock_m);
        if !(small > 0.0 && large > small) {
            return small;
        }
        let rarest = libm::pow(small / large, SIZE_SLOPE);
        small * libm::pow(1.0 - unit * (1.0 - rarest), -1.0 / SIZE_SLOPE)
    }

    fn material(&self, unit: f64) -> Option<String> {
        let share = |value: &f64| value.max(0.0);
        let total: f64 = self.materials.values().map(share).sum();
        let mut left = unit * total;
        let mut last = None;
        for (name, value) in self.materials.iter().filter(|(_, value)| **value > 0.0) {
            last = Some(name.clone());
            left -= share(value);
            if left < 0.0 {
                break;
            }
        }
        last
    }

    /// Where `rock` is beside the field's middle, `days` after time zero.
    /// `parent_mass_kg` holds the rocks of a belt or ring: near ones go round
    /// faster. The rocks of a cluster stay where they are in it.
    pub fn rock_position_km(&self, rock: &Rock, parent_mass_kg: f64, days: f64) -> DVec3 {
        let goes_round =
            self.shape != FieldShape::Cluster && parent_mass_kg > 0.0 && rock.distance_km > 0.0;
        let turned = if goes_round {
            let cube = rock.distance_km * rock.distance_km * rock.distance_km;
            let rate = (GRAVITY * parent_mass_kg / cube).sqrt();
            (rate * days * SECONDS_PER_DAY) % TAU
        } else {
            0.0
        };
        let (sin, cos) = libm::sincos(rock.angle + turned);
        let flat = DVec3::new(
            rock.distance_km * cos,
            rock.height_km,
            -rock.distance_km * sin,
        );
        self.tilt() * flat
    }

    /// Turns the flat plane into the field's own.
    pub fn tilt(&self) -> DQuat {
        let half = |degrees: f64| libm::sincos(0.5 * degrees.to_radians());
        let (sin, cos) = half(self.tilt_direction_deg);
        let turn = DQuat::from_xyzw(0.0, sin, 0.0, cos);
        let (sin, cos) = half(self.tilt_deg);
        turn * DQuat::from_xyzw(sin, 0.0, 0.0, cos)
    }
}

/// The distance at `unit` of the way through the area of all `bands`, so rocks
/// are equally thick on the ground near and far.
fn distance_in(bands: &[[f64; 2]], unit: f64) -> f64 {
    let area = |[from, to]: &[f64; 2]| to * to - from * from;
    let mut left = unit * bands.iter().map(area).sum::<f64>();
    for band in bands {
        if left < area(band) {
            return (band[0] * band[0] + left).sqrt();
        }
        left -= area(band);
    }
    bands.last().map_or(0.0, |band| band[1])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::SUN_MASS_KG;
    use crate::Orbit;
    use serde_json::Map;
    use std::collections::BTreeMap;

    fn belt() -> Field {
        Field {
            shape: FieldShape::Belt,
            inner_km: 100.0,
            outer_km: 300.0,
            thickness_km: 10.0,
            tilt_deg: 0.0,
            tilt_direction_deg: 0.0,
            amount: 100_000,
            smallest_rock_m: 10.0,
            largest_rock_m: 1000.0,
            gaps_km: vec![[150.0, 200.0]],
            materials: BTreeMap::from([("ice".into(), 1.0), ("rock".into(), 3.0)]),
            seed: 42,
            other: Map::new(),
        }
    }

    #[test]
    fn a_seed_always_gives_the_same_rocks() {
        let rocks = belt().sample(500);
        assert_eq!(rocks, belt().sample(500));
        assert_eq!(rocks[..100], belt().sample(100)[..]);
        let mut other = belt();
        other.seed = 43;
        assert_ne!(rocks, other.sample(500));
    }

    #[test]
    fn rocks_keep_to_the_recipe() {
        let rocks = belt().sample(20_000);
        for rock in &rocks {
            assert!((100.0..=300.0).contains(&rock.distance_km));
            assert!(!(150.1..199.9).contains(&rock.distance_km), "in the gap");
            assert!(rock.height_km.abs() <= 5.0);
            assert!((10.0..=1000.1).contains(&rock.size_m));
        }
        let share = |hit: &dyn Fn(&Rock) -> bool| {
            rocks.iter().filter(|rock| hit(rock)).count() as f64 / rocks.len() as f64
        };
        let rocky = share(&|rock| rock.material.as_deref() == Some("rock"));
        assert!((rocky - 0.75).abs() < 0.02, "{rocky}");
        // By area: (150^2 - 100^2) of (150^2 - 100^2) + (300^2 - 200^2).
        let near = share(&|rock| rock.distance_km < 175.0);
        assert!((near - 0.2).abs() < 0.02, "{near}");
        assert!(share(&|rock| rock.size_m < 50.0) > 0.9);
    }

    #[test]
    fn a_cluster_is_a_ball() {
        let mut field = belt();
        field.shape = FieldShape::Cluster;
        for rock in field.sample(5000) {
            let place = field.rock_position_km(&rock, 0.0, 100.0);
            assert!(place.length() <= 300.0 + 1e-9);
        }
    }

    #[test]
    fn a_rock_moves_like_a_body_on_the_same_orbit() {
        let mut field = belt();
        (field.tilt_deg, field.tilt_direction_deg) = (25.0, 70.0);
        let rock = Rock {
            distance_km: 1.5e8,
            angle: 1.0,
            height_km: 0.0,
            size_m: 1.0,
            material: None,
        };
        let mut orbit = Orbit::circle(1.5e8, 1f64.to_degrees());
        (orbit.tilt_deg, orbit.tilt_direction_deg) = (25.0, 70.0);
        let year = TAU * (1.5e8f64.powi(3) / (GRAVITY * SUN_MASS_KG)).sqrt() / SECONDS_PER_DAY;
        for days in [0.0, 50.0, 1000.0] {
            let rock = field.rock_position_km(&rock, SUN_MASS_KG, days);
            let body = orbit.state_at(year, days).position_km;
            assert!(rock.distance(body) < 0.01, "day {days}: {rock} {body}");
        }
    }

    #[test]
    fn odd_recipes_still_give_rocks() {
        let mut field = belt();
        field.gaps_km = vec![[0.0, 1000.0], [120.0, 90.0]];
        field.largest_rock_m = 1.0;
        field.materials.clear();
        assert!(field
            .sample(50)
            .iter()
            .all(|rock| rock.distance_km.is_finite()));
    }
}
