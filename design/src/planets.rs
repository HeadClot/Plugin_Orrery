//! Bodies that wear a planet file, whose ground another plugin makes: what to
//! ask it about them, and what a new planet for a body begins with.

use crate::chart::Reach;
use glam::{DQuat, EulerRot};
use orrery_core::constants::AU_KM;
use orrery_core::ground::up;
use orrery_core::model::SurfaceClass;
use orrery_core::{Body, BodyId, Kind, System};
use std::collections::BTreeMap;

/// Parents above parents. A damaged file can have a loop.
const DEEPEST: usize = 64;
/// How warm a black ball is at the distance of the Earth from the Sun, in kelvin.
const BLACK_K: f64 = 278.5;
const ZERO_C_K: f64 = 273.15;
/// How much warmer air makes the ground. The first is for 1 bar; the second is
/// how fast that grows with the pressure. Together they give the Earth and Venus.
const AIR: (f64, f64) = (0.84, 1.12);
/// The share of light a body reflects when nobody said.
const USUAL_REFLECTIVITY: f64 = 0.3;

/// The planet file a body wears. `None` when something else is there instead.
pub fn planet_of(body: &Body) -> Option<&str> {
    let asset = body.look.as_ref()?.planet_asset.as_deref()?.trim();
    let worn = body.kind.can_have_ground() && !body.has_content() && !asset.is_empty();
    worn.then_some(asset)
}

/// What to ask about the planet file of one body.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub asset: String,
    /// 0 for the file's own.
    pub seed: u32,
    /// Its radius in the game.
    pub radius_km: f64,
    /// What stands on it, and where, as directions from its middle.
    pub places: Vec<(BodyId, [f64; 3])>,
}

/// The planets there is something to ask about: those with something on the
/// ground, and those with other land than their file.
pub fn asks(system: &System) -> BTreeMap<BodyId, Ask> {
    let mut asks = BTreeMap::new();
    for body in system.bodies.values() {
        let radius = system.game_radius_km(body);
        let radius = radius.filter(|km| km.is_finite() && *km > 0.0);
        let (Some(asset), Some(radius_km)) = (planet_of(body), radius) else {
            continue;
        };
        // The ground turns inside the body, and what stands on it does not.
        let turn = body.look.as_ref().map_or([0.0; 3], |look| look.turn_deg);
        let [x, y, z] = turn.map(f64::to_radians);
        let turned = DQuat::from_euler(EulerRot::YXZ, y, x, z).inverse();
        let children = system.children(Some(&body.id)).into_iter();
        let places: Vec<_> = children
            .filter(|child| system.stands_on(child).is_some())
            .filter_map(|child| {
                let ground = child.ground()?;
                let way = turned * up(ground.latitude_deg, ground.longitude_deg);
                way.is_finite().then(|| (child.id.clone(), way.to_array()))
            })
            .collect();
        let seed = body.look.as_ref().map_or(0, |look| look.planet_seed);
        if !places.is_empty() || seed != 0 {
            let ask = Ask {
                asset: asset.to_owned(),
                seed,
                radius_km,
                places,
            };
            asks.insert(body.id.clone(), ask);
        }
    }
    asks
}

/// How warm the light of the stars keeps the ground of a body on average, in
/// degrees Celsius. `None` without a star. A rule of thumb: it knows how much
/// light the body reflects and how dense its air is, not what the air is made of.
pub fn mean_c(system: &System, id: &BodyId) -> Option<f64> {
    let body = system.body(id)?;
    let mut light = 0.0;
    let own = way_up(system, id);
    for star in system.bodies.values().filter(|star| star.id != *id) {
        let suns = star.star.as_ref().map_or(0.0, |star| star.brightness_suns);
        if !suns.is_finite() || suns <= 0.0 {
            continue;
        }
        let far = apart(&own, &way_up(system, &star.id));
        if let Some(square) = far.filter(|square| *square > 0.0) {
            light += suns * AU_KM * AU_KM / square;
        }
    }
    let surface = body.surface.as_ref();
    let reflects = surface.map_or(USUAL_REFLECTIVITY, |surface| surface.reflectivity);
    let reflects = reflects.clamp(0.0, 0.99);
    let bar = surface.map_or(0.0, |surface| {
        let told = Some(surface.pressure_bar).filter(|bar| bar.is_finite() && *bar > 0.0);
        // Open water needs air, so there 0 means that nobody said how much.
        let wet = matches!(surface.class, SurfaceClass::Earthlike | SurfaceClass::Ocean);
        told.unwrap_or(if wet { 1.0 } else { 0.0 })
    });
    let air = 1.0 + 0.75 * AIR.0 * libm::pow(bar, AIR.1);
    let warm = BLACK_K * libm::pow(light * (1.0 - reflects) * air, 0.25);
    (light > 0.0 && warm.is_finite()).then_some(warm - ZERO_C_K)
}

/// What a body goes round, one after the other up to the middle of the system,
/// and the square of its average distance from each.
fn way_up(system: &System, id: &BodyId) -> Vec<(Option<BodyId>, f64)> {
    let mut way = vec![(Some(id.clone()), 0.0)];
    let mut far = 0.0;
    let mut at = system.body(id);
    while let Some(body) = at.filter(|_| way.len() < DEEPEST) {
        let step = Reach::of(body).average_km;
        far += step * step;
        way.push((body.parent.clone(), far));
        at = body.parent.as_ref().and_then(|id| system.body(id));
    }
    way
}

/// The square of the average distance between two bodies, from the first thing
/// that both go round.
fn apart(one: &[(Option<BodyId>, f64)], other: &[(Option<BodyId>, f64)]) -> Option<f64> {
    one.iter().find_map(|(id, near)| {
        let shared = other.iter().find(|(other, _)| other == id)?;
        Some(near + shared.1)
    })
}

/// The kind of planet a new file for a body begins from, by the name the plugin
/// that makes planets knows it by.
pub fn start_for(body: &Body) -> &'static str {
    match body.surface.as_ref().map(|surface| &surface.class) {
        Some(SurfaceClass::Desert) => "desert",
        Some(SurfaceClass::Ocean) => "ocean",
        Some(SurfaceClass::Earthlike) => "temperate",
        Some(SurfaceClass::Ice) => "ice",
        Some(SurfaceClass::Lava) => "volcanic",
        Some(SurfaceClass::Barren | SurfaceClass::Rocky | SurfaceClass::Dwarf) => "barren_moon",
        _ if body.kind == Kind::Planet => "temperate",
        _ => "barren_moon",
    }
}

/// Land of its own for a new planet: always the same for one body, and never 0.
pub fn seed_for(system: &System, body: &Body) -> u32 {
    // FNV-1a. The standard library may change its own.
    let mut hash = 0x811C_9DC5_u32;
    for byte in system.id.bytes().chain(body.id.as_str().bytes()) {
        hash = (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193);
    }
    hash.max(1)
}

/// A file name for the planet of a body, without its ending.
pub fn file_name(body: &Body) -> String {
    let fits = |letter: char| letter.is_alphanumeric() || " -_'".contains(letter);
    let name = body.name.chars();
    let name: String = name.map(|c| if fits(c) { c } else { ' ' }).collect();
    let name: Vec<&str> = name.split_whitespace().collect();
    let name: String = name.join(" ").chars().take(60).collect();
    let name = name.trim();
    if name.is_empty() {
        "Planet".to_owned()
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_core::Orbit;

    fn real() -> System {
        let text = include_str!("../../samples/real_sun.starsystem");
        orrery_core::from_text(text).unwrap().system
    }

    fn named(system: &System, name: &str) -> BodyId {
        let mut all = system.bodies.values();
        all.find(|body| body.name == name).unwrap().id.clone()
    }

    #[test]
    fn the_planets_of_the_sun_are_as_warm_as_they_are() {
        let mut system = real();
        for (name, bar, reflects) in [("Venus", 92.0, 0.76), ("Mars", 0.006, 0.25)] {
            let id = named(&system, name);
            let surface = system.bodies.get_mut(&id).unwrap().surface.as_mut();
            let surface = surface.unwrap();
            (surface.pressure_bar, surface.reflectivity) = (bar, reflects);
        }
        let mean = |name| mean_c(&system, &named(&system, name)).unwrap();
        assert!((mean("Earth") - 15.0).abs() < 8.0, "{}", mean("Earth"));
        assert!((mean("Mars") + 63.0).abs() < 12.0, "{}", mean("Mars"));
        assert!((mean("Venus") - 464.0).abs() < 60.0, "{}", mean("Venus"));
        // The Earth without its air would have 255 K. The Moon of the sample is
        // as far out, and reflects as much.
        assert!((mean("Moon") + 18.0).abs() < 1.0, "{}", mean("Moon"));
    }

    #[test]
    fn no_star_gives_no_warmth_and_farther_out_is_colder() {
        let mut system = real();
        let earth = named(&system, "Earth");
        let near = mean_c(&system, &earth).unwrap();
        let body = system.bodies.get_mut(&earth).unwrap();
        body.orbit = Some(Orbit::circle(2.0 * AU_KM, 0.0));
        assert!(mean_c(&system, &earth).unwrap() < near - 50.0);
        system.bodies.retain(|_, body| body.star.is_none());
        assert_eq!(mean_c(&system, &earth), None);
    }

    #[test]
    fn a_planet_file_gets_a_name_a_disk_takes() {
        let mut body = real().bodies.into_values().next().unwrap();
        for (name, file) in [
            ("Kepler: 22/b", "Kepler 22 b"),
            ("Ødegård's Rest", "Ødegård's Rest"),
            ("..", "Planet"),
            ("", "Planet"),
        ] {
            name.clone_into(&mut body.name);
            assert_eq!(file_name(&body), file);
        }
    }
}
