//! What stands on a planet file, and other land than one is made for. Only the
//! plugin that makes the ground knows it, so its answers come from outside.

use super::{intended, Check, Finding, Fix};
use crate::fields::{floor_is_known, floor_m};
use orrery_core::{BodyId, System};
use std::collections::{BTreeMap, BTreeSet};

/// Nobody sees less than this many metres.
const SEEN_M: f64 = 1.0;
const UNKNOWN_M: f64 = 100.0;

/// What was said about the planets of [`crate::planets::asks`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grounds {
    /// How high the ground is under each thing that stands on it, in metres above
    /// the radius of its planet.
    pub heights_m: BTreeMap<BodyId, f64>,
    /// The planets with paint on them, and other land than they were painted for.
    pub painted_elsewhere: BTreeSet<BodyId>,
}

/// What is wrong on planets with ground of their own.
pub fn on_planets(system: &System, grounds: &Grounds) -> Vec<Finding> {
    let mut found = Vec::new();
    for (id, ground_m) in &grounds.heights_m {
        let Some(body) = system.body(id) else {
            continue;
        };
        let (Some(planet), Some(ground)) = (system.stands_on(body), body.ground()) else {
            continue;
        };
        let right_m = ground_m + floor_m(body);
        let off_m = (ground.height_m - right_m).abs();
        // How high the middle of a model lies above its floor only its file knows.
        let may_m = if floor_is_known(body) {
            SEEN_M
        } else {
            UNKNOWN_M
        };
        if off_m > may_m {
            let finding = Finding::new(Check::OffGround, body).with(planet);
            let finding = finding.at(off_m / 1000.0, right_m / 1000.0);
            found.push(finding.fixed_by(Fix::Land));
        }
    }
    let painted = grounds.painted_elsewhere.iter();
    let painted = painted.filter_map(|id| system.body(id));
    found.extend(painted.map(|body| Finding::new(Check::Painted, body).fixed_by(Fix::OwnLand)));
    for finding in &mut found {
        finding.intended = intended::reason(system, finding);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::super::{accept, fix};
    use super::*;
    use crate::planets::asks;
    use orrery_core::model::{Ground, OwnLook, Structure};
    use orrery_core::{Body, Kind, Random};

    /// A planet with a file, and a base on it.
    fn settled() -> (System, BodyId, BodyId) {
        let text = include_str!("../../../samples/real_sun.starsystem");
        let mut system = orrery_core::from_text(text).unwrap().system;
        let earth = system.bodies.values().find(|b| b.name == "Earth").unwrap();
        let earth = earth.id.clone();
        let planet = system.bodies.get_mut(&earth).unwrap();
        planet.look = Some(OwnLook {
            planet_asset: Some("assets/earth.planet".to_owned()),
            ..OwnLook::default()
        });
        let mut base: Body = planet.clone();
        base.id = BodyId::new("base0001");
        "Base".clone_into(&mut base.name);
        base.kind = Kind::Structure;
        base.parent = Some(earth.clone());
        base.look = Some(OwnLook {
            shape: Some("base".to_owned()),
            ..OwnLook::default()
        });
        base.structure = Some(Structure {
            ground: Some(Ground {
                latitude_deg: 90.0,
                ..Ground::default()
            }),
            ..Structure::default()
        });
        let id = base.id.clone();
        system.insert(base);
        (system, earth, id)
    }

    #[test]
    fn a_base_above_a_valley_is_found_and_put_down() {
        let (mut system, earth, base) = settled();
        let asked = asks(&system);
        let place = &asked[&earth].places[0];
        assert_eq!(place.0, base);
        assert!((place.1[1] - 1.0).abs() < 1e-12);

        let grounds = |height: f64| Grounds {
            heights_m: BTreeMap::from([(base.clone(), height)]),
            ..Grounds::default()
        };
        assert_eq!(on_planets(&system, &grounds(0.5)), []);
        let found = on_planets(&system, &grounds(-250.0));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].check, Check::OffGround);
        assert_eq!(fix(&mut system, &found[0], &mut Random::new(1)), Ok(()));
        let height = system.body(&base).unwrap().ground().unwrap().height_m;
        assert_eq!(height, -250.0);
        assert_eq!(on_planets(&system, &grounds(-250.0)), []);
        // Its height counts from the exact ball, where the ground's does too.
        let body = system.body(&base).unwrap();
        let radius = system.body(&earth).unwrap().radius_km.unwrap();
        let out = system.ground_offset_km(body).unwrap().length();
        assert!((out - (radius - 0.25 / system.size_scale)).abs() < 1e-6);
    }

    #[test]
    fn one_kept_in_the_air_stays_quiet_until_it_moves() {
        let (mut system, earth, base) = settled();
        let grounds = Grounds {
            heights_m: BTreeMap::from([(base.clone(), -250.0)]),
            ..Grounds::default()
        };
        let found = on_planets(&system, &grounds);
        accept(&mut system, &found[0], "On stilts");
        let kept = |system: &System| on_planets(system, &grounds)[0].intended.clone();
        assert_eq!(kept(&system).as_deref(), Some("On stilts"));
        let body = system.bodies.get_mut(&base).unwrap();
        body.structure
            .as_mut()
            .unwrap()
            .ground
            .as_mut()
            .unwrap()
            .height_m = 40.0;
        assert_eq!(kept(&system), None);

        // Other land below it is another matter too.
        let found = on_planets(&system, &grounds);
        accept(&mut system, &found[0], "On stilts");
        assert!(kept(&system).is_some());
        let look = system.bodies.get_mut(&earth).unwrap().look.as_mut();
        look.unwrap().planet_seed = 4;
        assert_eq!(kept(&system), None);
    }

    #[test]
    fn a_turned_planet_is_asked_about_the_place_below_the_base() {
        let (mut system, earth, _) = settled();
        let look = system.bodies.get_mut(&earth).unwrap().look.as_mut();
        // The north pole of the file goes to +Z, and its -Z comes up.
        look.unwrap().turn_deg = [90.0, 0.0, 0.0];
        let way = asks(&system)[&earth].places[0].1;
        assert!((way[2] + 1.0).abs() < 1e-12, "{way:?}");
    }

    #[test]
    fn a_painted_planet_with_other_land_goes_back_to_its_own() {
        let (mut system, earth, _) = settled();
        let look = system.bodies.get_mut(&earth).unwrap().look.as_mut();
        look.unwrap().planet_seed = 9;
        assert_eq!(asks(&system)[&earth].seed, 9);
        let grounds = Grounds {
            painted_elsewhere: BTreeSet::from([earth.clone()]),
            ..Grounds::default()
        };
        let found = on_planets(&system, &grounds);
        assert_eq!(found[0].check, Check::Painted);
        assert_eq!(fix(&mut system, &found[0], &mut Random::new(1)), Ok(()));
        assert_eq!(asks(&system)[&earth].seed, 0);
    }
}
