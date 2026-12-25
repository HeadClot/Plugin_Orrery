//! What goes round a planet, and the suns in the middle.

use crate::chart::Reach;
use crate::checks::{check, Check, Finding};
use crate::edits::{add, delete::delete, pair, room};
use crate::grab::around;
use crate::presets;
use orrery_core::constants::{AU_KM, SUN_MASS_KG};
use orrery_core::model::{FieldShape, Star};
use orrery_core::{Body, BodyId, Kind, Random, System};
use std::collections::BTreeSet;

/// The most moons the simple page gives a planet.
pub const MOST_MOONS: usize = 8;
/// How often a new moon is moved farther out before giving up.
const TRIES: usize = 6;
/// How far out a new ring lies, in radii of its planet.
const RING: f64 = 1.85;
/// The farthest two new suns are from each other.
const SUNS_APART_KM: f64 = 0.25 * AU_KM;
const SUN_RADIUS_KM: f64 = 695_700.0;

/// The moons of a planet, nearest first.
pub fn moons<'a>(system: &'a System, planet: &BodyId) -> Vec<&'a Body> {
    let children = system.children(Some(planet)).into_iter();
    let mut moons: Vec<&Body> = children.filter(|child| child.kind == Kind::Moon).collect();
    moons.sort_by(|a, b| {
        let km = |body| Reach::of(body).average_km;
        km(a).total_cmp(&km(b))
    });
    moons
}

/// Adds a moon outside the others. `false` when the planet has no room for one.
pub fn add_moon(system: &mut System, planet: &BodyId, days: f64, random: &mut Random) -> bool {
    let count = moons(system, planet).len();
    let kind = ["Rocky moon", "Icy moon"][count % 2];
    let moon = presets::named(kind)
        .filter(|_| count < MOST_MOONS)
        .and_then(|preset| around(system, preset, planet, days))
        .filter(|moon| room::is_free(system, planet, Reach::of(moon).average_km));
    let Some(moon) = moon else {
        return false;
    };
    let id = add(system, moon, random);
    // Preset moons are heavy for a small planet: push it out until all is calm.
    for _ in 0..TRIES {
        let found = check(system, &BTreeSet::new());
        let trouble = |finding: &&Finding| {
            finding.body == id
                && matches!(finding.check, Check::Crowded | Check::Cross | Check::Touch)
        };
        let Some(km) = found.iter().find(trouble).map(|finding| finding.km) else {
            break;
        };
        if let Some(moon) = system.bodies.get_mut(&id) {
            room::set_average_km(moon, km);
        }
    }
    let fits = system
        .body(&id)
        .is_some_and(|moon| !room::is_too_far_out(system, moon));
    if !fits {
        delete(system, &[id], false);
    }
    fits
}

/// Takes the outermost moon away.
pub fn remove_moon(system: &mut System, planet: &BodyId) {
    let last = moons(system, planet).last().map(|moon| moon.id.clone());
    if let Some(last) = last {
        delete(system, &[last], false);
    }
}

fn rings(system: &System, planet: &BodyId) -> Vec<BodyId> {
    let children = system.children(Some(planet)).into_iter();
    children
        .filter(|child| {
            let field = child.field.as_ref();
            field.is_some_and(|field| field.shape == FieldShape::Ring)
        })
        .map(|ring| ring.id.clone())
        .collect()
}

pub fn has_ring(system: &System, planet: &BodyId) -> bool {
    !rings(system, planet).is_empty()
}

/// Gives a planet a ring, or takes all of its rings away.
pub fn set_ring(system: &mut System, planet: &BodyId, on: bool, random: &mut Random) {
    let there = rings(system, planet);
    if !on {
        delete(system, &there, false);
        return;
    }
    let radius = system.body(planet).and_then(|body| body.radius_km);
    let ring = presets::named("Planet ring").filter(|_| there.is_empty());
    if let (Some(radius), Some(ring)) = (radius, ring) {
        let ring = ring.body_at(system, planet, RING * radius, 0.0, 0.0);
        add(system, ring, random);
    }
}

/// The kinds of sun the simple page offers. A real blue giant would need planets a
/// hundred times as far out, so this one is gentler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sun {
    Red,
    Yellow,
    White,
    Blue,
}

/// What a sun is like, compared with ours.
struct Like {
    brightness: f64,
    temperature_k: f64,
    radius: f64,
    mass: f64,
    color: &'static str,
}

impl Sun {
    pub const ALL: [Self; 4] = [Self::Red, Self::Yellow, Self::White, Self::Blue];

    fn like(self) -> Like {
        let (brightness, temperature_k, radius, mass, color) = match self {
            Self::Red => (0.08, 3500.0, 0.6, 0.6, "#ff8a5c"),
            Self::Yellow => (1.0, 5772.0, 1.0, 1.0, "#ffd978"),
            Self::White => (5.0, 8000.0, 1.5, 1.5, "#eaf1ff"),
            Self::Blue => (30.0, 11_000.0, 2.1, 2.5, "#9cc4ff"),
        };
        Like {
            brightness,
            temperature_k,
            radius,
            mass,
            color,
        }
    }

    /// The kind a star is nearest to.
    pub fn of(star: &Star) -> Option<Self> {
        let near = |sun: &Self| {
            let times = star.brightness_suns / sun.like().brightness;
            times > 0.5 && times < 2.0
        };
        Self::ALL.into_iter().find(near)
    }

    /// Turns a star into this. Its place and its name stay.
    fn shape(self, body: &mut Body) {
        let like = self.like();
        body.radius_km = Some(like.radius * SUN_RADIUS_KM);
        body.mass_kg = Some(like.mass * SUN_MASS_KG);
        body.color = Some(like.color.to_owned());
        let other = body.star.take().map(|star| star.other);
        body.star = Some(Star {
            temperature_k: like.temperature_k,
            brightness_suns: like.brightness,
            color_override: None,
            other: other.unwrap_or_default(),
        });
    }
}

/// The star in the middle, or the brighter one of two. `None` in a system that is
/// built in another way.
pub fn main_sun(system: &System) -> Option<&Body> {
    let middle = match system.children(None).as_slice() {
        [middle] => *middle,
        _ => return None,
    };
    if middle.star.is_some() {
        return Some(middle);
    }
    let bright = |body: &&Body| body.star.as_ref().map_or(0.0, |star| star.brightness_suns);
    system
        .children(Some(&middle.id))
        .into_iter()
        .filter(|body| body.star.is_some() && body.pair_with.is_some())
        .max_by(|a, b| bright(a).total_cmp(&bright(b)))
}

/// Changes the main star.
pub fn set_sun(system: &mut System, sun: Sun) {
    let Some(id) = main_sun(system).map(|star| star.id.clone()) else {
        return;
    };
    if let Some(star) = system.bodies.get_mut(&id) {
        sun.shape(star);
    }
    room::balance(system, &id);
}

pub fn has_two_suns(system: &System) -> bool {
    main_sun(system).is_some_and(|star| star.pair_with.is_some())
}

/// Gives the star in the middle a smaller companion, or takes it away again. The
/// planets stay where they are, and go round both.
pub fn set_two_suns(system: &mut System, on: bool, random: &mut Random) {
    let Some(star) = main_sun(system).cloned() else {
        return;
    };
    match (on, room::mate_of(system, &star.id)) {
        (false, Some(mate)) => {
            delete(system, &[mate], true);
        }
        (true, None) => {
            let children = system.children(Some(&star.id)).into_iter();
            let near = children.map(|child| Reach::of(child).inner_km);
            let gap = near.fold(f64::INFINITY, f64::min) / 5.0;
            let mut other = Body::new(BodyId::new("companion"), "Companion", Kind::Star);
            let sun = star.star.as_ref().and_then(Sun::of);
            match sun {
                Some(Sun::Red) | None => Sun::Red.shape(&mut other),
                Some(Sun::Yellow) => Sun::Red.shape(&mut other),
                Some(Sun::White | Sun::Blue) => Sun::Yellow.shape(&mut other),
            }
            let partner = pair::Partner::New(Box::new(other));
            pair::make_pair(system, &star.id, partner, gap.min(SUNS_APART_KM), random);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::Level;

    fn halcyon() -> System {
        let text = include_str!("../../../samples/halcyon.starsystem");
        orrery_core::from_text(text).unwrap().system
    }

    fn id(system: &System, name: &str) -> BodyId {
        let mut all = system.bodies.values();
        all.find(|body| body.name == name).unwrap().id.clone()
    }

    #[test]
    fn moons_come_and_go_one_by_one() {
        let mut system = halcyon();
        let kelda = id(&system, "Kelda");
        let before = system.clone();
        assert!(add_moon(&mut system, &kelda, 0.0, &mut Random::new(5)));
        assert_eq!(moons(&system, &kelda).len(), 3);
        // The new one troubles nobody. Notes are fine.
        let mut found = check(&system, &BTreeSet::new());
        found.retain(|finding| finding.level() != Level::Info);
        assert!(found.is_empty(), "{found:?}");
        remove_moon(&mut system, &kelda);
        assert_eq!(system, before);
    }

    #[test]
    fn a_planet_without_room_gets_no_moon() {
        // Veyra's outer moon is nearly as far out as Veyra can hold one.
        let mut system = halcyon();
        let veyra = id(&system, "Veyra");
        let before = system.clone();
        assert!(!add_moon(&mut system, &veyra, 0.0, &mut Random::new(5)));
        assert_eq!(system, before);
    }

    #[test]
    fn a_second_sun_leaves_the_planets_alone() {
        let mut system = halcyon();
        let osmund = id(&system, "Osmund");
        let was = Reach::of(system.body(&osmund).unwrap()).average_km;
        set_two_suns(&mut system, true, &mut Random::new(5));
        assert!(has_two_suns(&system));
        assert_eq!(Reach::of(system.body(&osmund).unwrap()).average_km, was);
        set_two_suns(&mut system, false, &mut Random::new(5));
        assert!(!has_two_suns(&system));
        assert_eq!(Reach::of(system.body(&osmund).unwrap()).average_km, was);
        assert_eq!(system.bodies.len(), halcyon().bodies.len());
    }

    #[test]
    fn every_sun_is_known_again() {
        let mut system = halcyon();
        for sun in Sun::ALL {
            set_sun(&mut system, sun);
            let star = main_sun(&system).unwrap().star.as_ref().unwrap();
            assert_eq!(Sun::of(star), Some(sun));
        }
    }
}
