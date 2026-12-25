//! Prints one of the sample systems. `samples/make.sh` writes them all.
//!
//!     cargo run -p orrery_core --example make_samples -- halcyon

use orrery_core::constants::*;
use orrery_core::model::{
    Field, FieldShape, Jump, Marker, OwnLook, Star, Structure, Surface, SurfaceClass,
};
use orrery_core::{to_text, Body, BodyId, Facing, Kind, Orbit, OrbitMode, Random, System};
use std::collections::BTreeMap;

/// Builds a system body by body, with ids that are the same every time.
struct Maker {
    system: System,
    random: Random,
    order: f64,
}

impl Maker {
    fn new(name: &str, seed: u64) -> Self {
        Self {
            system: System::empty(name),
            random: Random::new(seed),
            order: 0.0,
        }
    }

    /// A body on `orbit` round `parent`; returns its id.
    fn add(&mut self, name: &str, look: &Look, parent: Option<&BodyId>, orbit: Orbit) -> BodyId {
        let id = self.system.free_id(&mut self.random);
        let mut body = Body::new(id.clone(), name, look.kind.clone());
        self.order += 1.0;
        body.order = self.order;
        body.orbit = parent.is_some().then_some(orbit);
        body.parent = parent.cloned();
        body.radius_km = Some(look.radius_km);
        body.mass_kg = Some(look.mass_kg);
        body.color = Some(look.color.to_owned());
        body.star = look.star.map(|(temperature_k, brightness_suns)| Star {
            temperature_k,
            brightness_suns,
            color_override: None,
            other: Default::default(),
        });
        body.surface = look.class.clone().map(|class| Surface {
            class,
            pressure_bar: 0.0,
            air: String::new(),
            reflectivity: 0.3,
            cloud_cover: 0.0,
            ocean_cover: 0.0,
            other: Default::default(),
        });
        self.system.insert(body);
        id
    }

    fn change(&mut self, id: &BodyId, change: impl FnOnce(&mut Body)) {
        if let Some(body) = self.system.bodies.get_mut(id) {
            change(body);
        }
    }

    /// Turns `point` into a balance point with two like `look` round it, `gap_km`
    /// apart.
    fn halves(&mut self, point: &BodyId, look: &Look, gap_km: f64) -> [BodyId; 2] {
        self.change(point, |body| {
            body.kind = Kind::Barycentre;
            body.radius_km = None;
            body.mass_kg = None;
            body.surface = None;
        });
        let halves = [("One", 0.0), ("Other", 180.0)].map(|(name, turned)| {
            let mut path = orbit(0.5 * gap_km, 0.0, 0.0, 0.0);
            path.orbit_direction_deg = turned;
            self.add(name, look, Some(point), path)
        });
        for (half, mate) in [(0, 1), (1, 0)] {
            let mate = halves[mate].clone();
            self.change(&halves[half], |body| body.pair_with = Some(mate));
        }
        halves
    }

    fn field(&mut self, name: &str, parent: &BodyId, shape: FieldShape, edges_km: [f64; 2]) {
        let id = self.system.free_id(&mut self.random);
        let mut body = Body::new(id, name, Kind::Field);
        self.order += 1.0;
        body.order = self.order;
        body.parent = Some(parent.clone());
        body.color = Some("#a8957f".to_owned());
        let ring = shape == FieldShape::Ring;
        body.field = Some(Field {
            shape,
            inner_km: edges_km[0],
            outer_km: edges_km[1],
            thickness_km: if ring { 0.1 } else { 0.02 * edges_km[1] },
            tilt_deg: 0.0,
            tilt_direction_deg: 0.0,
            amount: if ring { 5_000_000 } else { 200_000 },
            smallest_rock_m: if ring { 0.1 } else { 20.0 },
            largest_rock_m: if ring { 20.0 } else { 50_000.0 },
            gaps_km: Vec::new(),
            materials: if ring {
                BTreeMap::from([("ice".to_owned(), 0.9), ("rock".to_owned(), 0.1)])
            } else {
                BTreeMap::from([("rock".to_owned(), 0.8), ("metal".to_owned(), 0.2)])
            },
            seed: self.random.next() >> 32,
            other: Default::default(),
        });
        self.system.insert(body);
    }
}

impl Maker {
    /// Something man-made that keeps its place `km` from the middle of `parent`.
    fn build(&mut self, name: &str, shape: &str, parent: &BodyId, km: f64, phase: f64) -> BodyId {
        let id = self.system.free_id(&mut self.random);
        let mut body = Body::new(id.clone(), name, Kind::Structure);
        self.order += 1.0;
        body.order = self.order;
        body.parent = Some(parent.clone());
        let mut path = orbit(km, 0.0, 0.0, phase);
        path.mode = OrbitMode::Held;
        body.orbit = Some(path);
        body.look = Some(OwnLook {
            shape: Some(shape.to_owned()),
            ..Default::default()
        });
        self.system.insert(body);
        id
    }
}

/// What a body looks like and weighs.
struct Look {
    kind: Kind,
    radius_km: f64,
    mass_kg: f64,
    color: &'static str,
    class: Option<SurfaceClass>,
    /// Temperature and brightness.
    star: Option<(f64, f64)>,
}

fn star(radius: f64, mass: f64, color: &'static str, light: (f64, f64)) -> Look {
    Look {
        kind: Kind::Star,
        radius_km: radius * SUN_RADIUS_KM,
        mass_kg: mass * SUN_MASS_KG,
        color,
        class: None,
        star: Some(light),
    }
}

fn world(
    kind: Kind,
    class: SurfaceClass,
    radius_km: f64,
    mass_kg: f64,
    color: &'static str,
) -> Look {
    Look {
        kind,
        radius_km,
        mass_kg,
        color,
        class: Some(class),
        star: None,
    }
}

fn yellow_star() -> Look {
    star(1.0, 1.0, "#ffd27a", (5772.0, 1.0))
}
fn rocky() -> Look {
    world(Kind::Planet, SurfaceClass::Rocky, 5200.0, 2.9e24, "#b08d74")
}
fn desert() -> Look {
    world(
        Kind::Planet,
        SurfaceClass::Desert,
        4100.0,
        1.1e24,
        "#d08c52",
    )
}
fn earthlike() -> Look {
    world(
        Kind::Planet,
        SurfaceClass::Earthlike,
        6371.0,
        5.97e24,
        "#5b9ee0",
    )
}
fn ocean() -> Look {
    world(Kind::Planet, SurfaceClass::Ocean, 7600.0, 8.5e24, "#3f7fd6")
}
fn lava() -> Look {
    world(Kind::Planet, SurfaceClass::Lava, 5600.0, 4.2e24, "#e0583a")
}
fn gas_giant() -> Look {
    world(
        Kind::Planet,
        SurfaceClass::GasGiant,
        68_000.0,
        1.6e27,
        "#d9b88a",
    )
}
fn ice_giant() -> Look {
    world(
        Kind::Planet,
        SurfaceClass::IceGiant,
        25_000.0,
        9.5e25,
        "#79c7d9",
    )
}
fn dwarf() -> Look {
    world(Kind::Planet, SurfaceClass::Dwarf, 1100.0, 1.2e22, "#a79c93")
}
fn rocky_moon() -> Look {
    world(Kind::Moon, SurfaceClass::Rocky, 1700.0, 7.0e22, "#b4b2ae")
}
fn icy_moon() -> Look {
    world(Kind::Moon, SurfaceClass::Ice, 1500.0, 4.5e22, "#d3e6ee")
}
fn lava_moon() -> Look {
    world(Kind::Moon, SurfaceClass::Lava, 1800.0, 8.9e22, "#e3c65a")
}
fn small(kind: Kind, radius_km: f64, mass_kg: f64, color: &'static str) -> Look {
    Look {
        kind,
        radius_km,
        mass_kg,
        color,
        class: None,
        star: None,
    }
}

/// An orbit from its size, roundness, tilt and phase.
fn orbit(average_km: f64, roundness: f64, tilt_deg: f64, phase_deg: f64) -> Orbit {
    let mut orbit = Orbit::circle(average_km, phase_deg);
    (orbit.roundness, orbit.tilt_deg) = (roundness, tilt_deg);
    orbit
}

fn halcyon() -> System {
    let mut m = Maker::new("Halcyon", 1);
    let sun = m.add("Halcyon", &yellow_star(), None, orbit(0.0, 0.0, 0.0, 0.0));
    let at = |au: f64, e: f64, tilt: f64, phase: f64| orbit(au * AU_KM, e, tilt, phase);
    m.add("Cinder", &lava(), Some(&sun), at(0.32, 0.08, 0.0, 40.0));
    m.add("Tarsis", &desert(), Some(&sun), at(0.68, 0.03, 2.0, 200.0));
    let veyra = m.add(
        "Veyra",
        &earthlike(),
        Some(&sun),
        at(1.05, 0.02, 0.0, 320.0),
    );
    m.add(
        "Veyra I",
        &rocky_moon(),
        Some(&veyra),
        orbit(270_000.0, 0.0, 4.0, 60.0),
    );
    m.add(
        "Veyra II",
        &icy_moon(),
        Some(&veyra),
        orbit(640_000.0, 0.0, 0.0, 210.0),
    );
    m.field(
        "The Shoals",
        &sun,
        FieldShape::Belt,
        [2.04 * AU_KM, 2.76 * AU_KM],
    );
    let osmund = m.add(
        "Osmund",
        &gas_giant(),
        Some(&sun),
        at(5.1, 0.04, 1.0, 115.0),
    );
    m.field(
        "Osmund Ring",
        &osmund,
        FieldShape::Ring,
        [124_000.0, 196_000.0],
    );
    m.add(
        "Osmund I",
        &lava_moon(),
        Some(&osmund),
        orbit(420_000.0, 0.0, 0.0, 20.0),
    );
    m.add(
        "Osmund II",
        &icy_moon(),
        Some(&osmund),
        orbit(670_000.0, 0.0, 0.0, 140.0),
    );
    m.add(
        "Osmund III",
        &rocky_moon(),
        Some(&osmund),
        orbit(1_070_000.0, 0.0, 0.0, 260.0),
    );
    let captured = small(Kind::Moon, 30.0, 3.0e17, "#93877c");
    let mut backwards = orbit(9.0e6, 0.25, 150.0, 80.0);
    backwards.tilt_direction_deg = 60.0;
    m.add("Osmund IV", &captured, Some(&osmund), backwards);
    let kelda = m.add(
        "Kelda",
        &ice_giant(),
        Some(&sun),
        at(12.4, 0.06, 3.0, 260.0),
    );
    m.add(
        "Kelda I",
        &icy_moon(),
        Some(&kelda),
        orbit(340_000.0, 0.0, 0.0, 10.0),
    );
    m.add(
        "Kelda II",
        &icy_moon(),
        Some(&kelda),
        orbit(610_000.0, 0.0, 0.0, 190.0),
    );
    let mut lantern = at(7.0, 0.88, 24.0, 12.0);
    (lantern.orbit_direction_deg, lantern.tilt_direction_deg) = (140.0, 30.0);
    m.add(
        "Lantern",
        &small(Kind::Comet, 6.0, 5e14, "#cfe9f5"),
        Some(&sun),
        lantern,
    );
    m.system
}

fn real_sun() -> System {
    let mut m = Maker::new("Sol", 2);
    let sun = m.add("Sun", &yellow_star(), None, orbit(0.0, 0.0, 0.0, 0.0));
    use SurfaceClass::{Desert, Earthlike, GasGiant, IceGiant, Rocky};
    let planets = [
        (
            "Mercury", Rocky, 0.387, 0.2056, 7.0, 2440.0, 3.301e23, "#b08d74",
        ),
        (
            "Venus", Desert, 0.723, 0.0068, 3.4, 6052.0, 4.867e24, "#d9b26a",
        ),
        (
            "Earth",
            Earthlike,
            1.0,
            0.0167,
            0.0,
            EARTH_RADIUS_KM,
            EARTH_MASS_KG,
            "#5b9ee0",
        ),
        (
            "Mars", Desert, 1.524, 0.0934, 1.85, 3390.0, 6.417e23, "#d0683f",
        ),
        (
            "Jupiter",
            GasGiant,
            5.203,
            0.0484,
            1.3,
            JUPITER_RADIUS_KM,
            JUPITER_MASS_KG,
            "#d9b88a",
        ),
        (
            "Saturn", GasGiant, 9.537, 0.0539, 2.49, 58_232.0, 5.683e26, "#e3cf9f",
        ),
        (
            "Uranus", IceGiant, 19.19, 0.0473, 0.77, 25_362.0, 8.681e25, "#9fdce0",
        ),
        (
            "Neptune", IceGiant, 30.07, 0.0086, 1.77, 24_622.0, 1.024e26, "#5f86e0",
        ),
    ];
    let mut earth = sun.clone();
    for (k, (name, class, au, e, tilt, radius, mass, color)) in planets.into_iter().enumerate() {
        let look = world(Kind::Planet, class, radius, mass, color);
        // The phases are only spread out, not the planets' real places.
        let path = orbit(au * AU_KM, e, tilt, (k as f64 * 137.0) % 360.0);
        let id = m.add(name, &look, Some(&sun), path);
        if name == "Earth" {
            earth = id;
        }
    }
    let moon = world(Kind::Moon, Rocky, MOON_RADIUS_KM, MOON_MASS_KG, "#b4b2ae");
    m.add(
        "Moon",
        &moon,
        Some(&earth),
        orbit(384_400.0, 0.0549, 5.1, 0.0),
    );
    m.system
}

fn twin_suns() -> System {
    let mut m = Maker::new("Twin suns", 3);
    let nowhere = || orbit(0.0, 0.0, 0.0, 0.0);
    let balance = small(Kind::Barycentre, 1.0, 1.0, "#94a3b8");
    let middle = m.add("Ember pair", &balance, None, nowhere());
    if let Some(body) = m.system.bodies.get_mut(&middle) {
        (body.radius_km, body.mass_kg) = (None, None);
    }
    let (heavy, light) = (0.7, 0.25);
    let gap = 0.25 * AU_KM;
    let big = star(0.75, heavy, "#ffab5e", (4800.0, 0.2));
    let little = star(0.3, light, "#ff7a52", (3300.0, 0.01));
    // Each goes round the balance point as far out as the other is heavy.
    let one = m.add(
        "Ember",
        &big,
        Some(&middle),
        orbit(gap * light / (heavy + light), 0.1, 0.0, 0.0),
    );
    let mut across = orbit(gap * heavy / (heavy + light), 0.1, 0.0, 0.0);
    across.orbit_direction_deg = 180.0;
    let two = m.add("Companion", &little, Some(&middle), across);
    for (id, mate) in [(&one, &two), (&two, &one)] {
        if let Some(body) = m.system.bodies.get_mut(id) {
            body.pair_with = Some(mate.clone());
        }
    }
    m.add(
        "Sable",
        &desert(),
        Some(&middle),
        orbit(1.2 * AU_KM, 0.0, 0.0, 80.0),
    );
    m.add(
        "Ilyra",
        &ocean(),
        Some(&middle),
        orbit(2.0 * AU_KM, 0.0, 0.0, 220.0),
    );
    m.add(
        "Morrow",
        &gas_giant(),
        Some(&middle),
        orbit(5.5 * AU_KM, 0.0, 0.0, 300.0),
    );
    m.system
}

/// One of each mistake the checks look for.
fn broken() -> System {
    let mut m = Maker::new("Broken on purpose", 4);
    let sun = m.add("Star", &yellow_star(), None, orbit(0.0, 0.0, 0.0, 0.0));
    let at = |au: f64, e: f64, phase: f64| orbit(au * AU_KM, e, 0.0, phase);
    m.add("Diver", &rocky(), Some(&sun), at(0.02, 0.9, 0.0));
    let loose = m.add("Loose", &earthlike(), Some(&sun), at(1.0, 0.0, 0.0));
    m.add(
        "Runaway",
        &rocky_moon(),
        Some(&loose),
        orbit(1.3e6, 0.0, 0.0, 70.0),
    );
    m.add(
        "Crumbler",
        &icy_moon(),
        Some(&loose),
        orbit(13_000.0, 0.0, 0.0, 200.0),
    );
    m.add("Weaver", &rocky(), Some(&sun), at(2.0, 0.4, 90.0));
    m.add("Weft", &desert(), Some(&sun), at(2.4, 0.0, 180.0));
    m.add("Shove", &gas_giant(), Some(&sun), at(6.0, 0.0, 20.0));
    m.add("Push", &gas_giant(), Some(&sun), at(7.0, 0.0, 250.0));
    let tiny = m.add("Tiny", &dwarf(), Some(&sun), at(14.0, 0.0, 300.0));
    m.add(
        "Bully",
        &icy_moon(),
        Some(&tiny),
        orbit(40_000.0, 0.0, 0.0, 0.0),
    );
    // Two giants round each other, with a moon too far out from one of them and a
    // planet too near to both.
    let pair = m.add("Couple", &gas_giant(), Some(&sun), at(40.0, 0.0, 60.0));
    let [one, _] = m.halves(&pair, &gas_giant(), 4.0e6);
    // A model that is not in the project.
    m.change(&one, |body| {
        body.look = Some(OwnLook {
            mesh_asset: Some("assets/not_there.mesh".to_owned()),
            ..OwnLook::default()
        });
    });
    m.add("Torn", &icy_moon(), Some(&one), orbit(1.6e6, 0.0, 0.0, 0.0));
    m.add(
        "Tossed",
        &rocky(),
        Some(&pair),
        orbit(6.0e6, 0.0, 0.0, 90.0),
    );
    // Fairly close, which is only a note, with two moons that scrape along each
    // other.
    let cosy = m.add("Cosy", &gas_giant(), Some(&sun), at(75.0, 0.0, 140.0));
    m.add("Rub", &icy_moon(), Some(&cosy), orbit(1.0e6, 0.0, 0.0, 0.0));
    m.add(
        "Scrape",
        &icy_moon(),
        Some(&cosy),
        orbit(1.002e6, 0.0, 0.0, 90.0),
    );
    // Values that make no sense, two of one name, and links to nothing.
    let speck = m.add("Speck", &rocky(), Some(&sun), at(120.0, 0.0, 10.0));
    m.change(&speck, |body| body.radius_km = Some(0.0));
    m.add("Twin", &rocky(), Some(&sun), at(160.0, 0.0, 30.0));
    m.add("Twin", &rocky(), Some(&sun), at(200.0, 0.0, 50.0));
    let base = m.add("Base", &rocky(), Some(&sun), at(250.0, 0.0, 70.0));
    m.change(&base, |body| {
        body.content = Some("scene/not_there.level".to_owned());
    });
    let orphan = m.add("Orphan", &rocky(), Some(&sun), at(300.0, 0.0, 0.0));
    m.change(&orphan, |body| body.parent = Some(BodyId::new("gone0000")));
    let widow = m.add("Widow", &rocky(), Some(&sun), at(350.0, 0.0, 0.0));
    m.change(&widow, |body| {
        body.pair_with = Some(BodyId::new("gone0000"))
    });
    let head = m.add("Head", &rocky(), Some(&sun), at(400.0, 0.0, 0.0));
    let tail = m.add("Tail", &rocky(), Some(&head), at(0.01, 0.0, 0.0));
    m.change(&head, |body| body.parent = Some(tail));
    // Man-made things, round a planet of their own.
    let harbour = m.add("Harbour", &rocky(), Some(&sun), at(450.0, 0.0, 0.0));
    m.build("Cellar", "base", &harbour, 5100.0, 0.0);
    m.build("Original", "station", &harbour, 5800.0, 40.0);
    m.build("Double", "station", &harbour, 5800.0, 40.0);
    for (name, phase) in [("First hall", 90.0), ("Second hall", 180.0)] {
        let hall = m.build(name, "station", &harbour, 5900.0, phase);
        m.change(&hall, |body| {
            body.content = Some("scene/hall.level".to_owned());
        });
    }
    let adrift = m.build("Adrift", "derelict", &harbour, 8e8, 270.0);
    m.change(&adrift, |body| {
        if let Some(path) = &mut body.orbit {
            path.mode = OrbitMode::Moving;
        }
    });
    // Jump points: one to a system that is not there, one whose far end does not
    // lead back, and one inside its planet.
    let nowhere = m.build("Nowhere", "gate", &harbour, 7000.0, 30.0);
    m.change(&nowhere, |body| body.jump = Some(leads_to("gone0000")));
    let no_return = m.build("No return", "gate", &harbour, 7500.0, 150.0);
    m.change(&no_return, |body| body.jump = Some(leads_to("there000")));
    let sunken = m.build("Sunken", "gate", &harbour, 1000.0, 250.0);
    m.change(&sunken, |body| {
        body.kind = Kind::Marker;
        body.look = None;
        body.marker = Some(Marker {
            icon: "jump_point".to_owned(),
            capture_radius_km: 1000.0,
            other: Default::default(),
        });
        body.jump = Some(leads_to("there000"));
    });
    m.system
}

/// A jump into a system file that is not part of the samples.
fn leads_to(body: &str) -> Jump {
    Jump {
        to_system_id: String::new(),
        to_system_asset: "assets/not_there.starsystem".to_owned(),
        to_body: BodyId::new(body),
        two_way: true,
        ..Default::default()
    }
}

/// One planet and its moon with every kind of structure.
fn outpost() -> System {
    let mut m = Maker::new("Outpost", 6);
    let sun = m.add("Star", &yellow_star(), None, orbit(0.0, 0.0, 0.0, 0.0));
    let home = m.add(
        "Tessaly",
        &earthlike(),
        Some(&sun),
        orbit(AU_KM, 0.0, 0.0, 0.0),
    );
    let moon = m.add(
        "Brask",
        &rocky_moon(),
        Some(&home),
        orbit(384_400.0, 0.02, 4.0, 130.0),
    );
    let giant = m.add(
        "Orrun",
        &gas_giant(),
        Some(&sun),
        orbit(5.2 * AU_KM, 0.03, 1.0, 100.0),
    );
    let all = [
        (
            "Orbital station",
            "station",
            &home,
            1.06,
            0.0,
            Facing::Parent,
        ),
        ("Ring station", "ring", &home, 1.15, 25.0, Facing::Itself),
        ("Satellite", "satellite", &home, 1.1, 60.0, Facing::Parent),
        ("Relay", "relay", &home, 1.8, 120.0, Facing::Parent),
        ("Telescope", "telescope", &home, 1.5, 180.0, Facing::Star),
        ("Shipyard", "shipyard", &home, 1.12, 215.0, Facing::Forward),
        ("Jump gate", "gate", &home, 4.0, 300.0, Facing::Forward),
        (
            "Mining platform",
            "platform",
            &moon,
            1.3,
            40.0,
            Facing::Parent,
        ),
        ("Ground base", "base", &moon, 1.02, 200.0, Facing::Parent),
        (
            "Derelict ship",
            "derelict",
            &giant,
            1.9,
            80.0,
            Facing::Itself,
        ),
    ];
    for (type_name, shape, parent, radii, phase, facing) in all {
        let parent_body = &m.system.bodies[parent];
        let km = radii * parent_body.radius_km.unwrap_or(0.0);
        let name = format!("{} {type_name}", parent_body.name);
        let id = m.build(&name, shape, parent, km, phase);
        m.change(&id, |body| {
            body.type_name = Some(type_name.to_owned());
            body.structure = Some(Structure {
                facing: Some(facing),
                ..Default::default()
            });
        });
    }
    // One goes round, to see the difference.
    let relays = m.system.bodies.values_mut();
    for relay in relays.filter(|body| body.name.ends_with("Relay")) {
        if let Some(path) = &mut relay.orbit {
            path.mode = OrbitMode::Moving;
        }
    }
    m.system
}

/// 200 bodies and 5 fields, for measuring speed.
fn crowded() -> System {
    let mut m = Maker::new("Crowded", 5);
    let sun = m.add("Star", &yellow_star(), None, orbit(0.0, 0.0, 0.0, 0.0));
    let mut distance = 0.3 * AU_KM;
    for planet in 0..19 {
        let look = if planet % 3 == 2 {
            gas_giant()
        } else {
            rocky()
        };
        let path = orbit(
            distance,
            0.03,
            f64::from(planet % 5),
            f64::from(planet) * 137.0 % 360.0,
        );
        let id = m.add(&format!("Planet {}", planet + 1), &look, Some(&sun), path);
        let moons = if planet < 9 { 10 } else { 9 };
        for moon in 0..moons {
            let away = look.radius_km * 8.0 * 1.25f64.powi(moon);
            let path = orbit(
                away,
                0.01,
                f64::from(moon % 4),
                f64::from(moon) * 101.0 % 360.0,
            );
            m.add(
                &format!("Moon {}-{}", planet + 1, moon + 1),
                &icy_moon(),
                Some(&id),
                path,
            );
        }
        if planet % 4 == 1 {
            let edges = [distance * 1.12, distance * 1.2];
            m.field(
                &format!("Belt {}", planet / 4 + 1),
                &sun,
                FieldShape::Belt,
                edges,
            );
        }
        distance *= 1.35;
    }
    m.system
}

/// The three stars of Alpha Centauri, with the two planets known to go round
/// Proxima. Sizes and orbits are the published ones, rounded; where each body is
/// along its orbit is not.
fn alpha_centauri() -> System {
    let mut m = Maker::new("Alpha Centauri", 7);
    let balance = small(Kind::Barycentre, 1.0, 1.0, "#94a3b8");
    let middle = m.add(
        "Alpha Centauri AB",
        &balance,
        None,
        orbit(0.0, 0.0, 0.0, 0.0),
    );
    m.change(&middle, |body| {
        (body.radius_km, body.mass_kg) = (None, None);
    });
    let (heavy, light) = (1.079, 0.909);
    let gap = 23.3 * AU_KM;
    let a = star(1.218, heavy, "#ffd99a", (5790.0, 1.52));
    let b = star(0.859, light, "#ffc37a", (5260.0, 0.50));
    // Each goes round the balance point as far out as the other is heavy.
    let one = m.add(
        "Alpha Centauri A",
        &a,
        Some(&middle),
        orbit(gap * light / (heavy + light), 0.519, 0.0, 0.0),
    );
    let mut across = orbit(gap * heavy / (heavy + light), 0.519, 0.0, 0.0);
    across.orbit_direction_deg = 180.0;
    let two = m.add("Alpha Centauri B", &b, Some(&middle), across);
    for (id, mate) in [(&one, &two), (&two, &one)] {
        m.change(id, |body| body.pair_with = Some(mate.clone()));
    }
    let red = star(0.154, 0.122, "#ff6a45", (2990.0, 0.0016));
    let proxima = m.add(
        "Proxima Centauri",
        &red,
        Some(&middle),
        orbit(8_700.0 * AU_KM, 0.5, 0.0, 140.0),
    );
    let inner = world(
        Kind::Planet,
        SurfaceClass::Rocky,
        0.69 * EARTH_RADIUS_KM,
        0.26 * EARTH_MASS_KG,
        "#a9927c",
    );
    m.add(
        "Proxima d",
        &inner,
        Some(&proxima),
        orbit(0.0289 * AU_KM, 0.0, 0.0, 40.0),
    );
    let outer = world(
        Kind::Planet,
        SurfaceClass::Rocky,
        1.03 * EARTH_RADIUS_KM,
        1.07 * EARTH_MASS_KG,
        "#c08a6a",
    );
    m.add(
        "Proxima b",
        &outer,
        Some(&proxima),
        orbit(0.0486 * AU_KM, 0.0, 0.0, 250.0),
    );
    m.system
}

/// Our solar system and Alpha Centauri with a two-way jump between them. Put
/// both files in `assets/systems`: that is where each looks for the other.
fn linked() -> [System; 2] {
    let point = |system: &mut System, seed: u64, parent: &str, out_au: f64| {
        let parent = system
            .bodies
            .values()
            .find(|body| body.name == parent)
            .map(|body| body.id.clone())
            .expect("the body the point goes round");
        let mut m = Maker {
            order: system.bodies.len() as f64,
            random: Random::new(seed),
            system: system.clone(),
        };
        let id = m.build("Jump point", "gate", &parent, out_au * AU_KM, 20.0);
        m.change(&id, |body| {
            body.kind = Kind::Marker;
            body.look = None;
            body.marker = Some(Marker {
                icon: "jump_point".to_owned(),
                capture_radius_km: 1000.0,
                other: Default::default(),
            });
        });
        *system = m.system;
        id
    };
    let mut sol = real_sun();
    let mut centauri = alpha_centauri();
    let from_sol = point(&mut sol, 8, "Sun", 45.0);
    let from_centauri = point(&mut centauri, 9, "Alpha Centauri AB", 80.0);
    let link = |system: &mut System, id: &BodyId, name: &str, file: &str, far: &BodyId| {
        if let Some(body) = system.bodies.get_mut(id) {
            body.name = format!("{name} point");
            body.jump = Some(Jump {
                to_system_asset: format!("assets/systems/{file}.starsystem"),
                to_body: far.clone(),
                ..Default::default()
            });
        }
    };
    link(
        &mut sol,
        &from_sol,
        "Alpha Centauri",
        "alpha_centauri",
        &from_centauri,
    );
    link(&mut centauri, &from_centauri, "Sol", "sol", &from_sol);
    [sol, centauri]
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let name = std::env::args().nth(1).unwrap_or_default();
    let system = match name.as_str() {
        "halcyon" => halcyon(),
        "real_sun" => real_sun(),
        "twin_suns" => twin_suns(),
        "broken" => broken(),
        "crowded" => crowded(),
        "outpost" => outpost(),
        "sol" => linked()[0].clone(),
        "alpha_centauri" => linked()[1].clone(),
        _ => {
            return Err(
                "name one: halcyon, real_sun, twin_suns, broken, crowded, outpost, sol or alpha_centauri"
                    .into(),
            )
        }
    };
    print!("{}", to_text(&system)?);
    Ok(())
}
