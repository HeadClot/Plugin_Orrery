//! Orbits against an independent 50-digit calculation, and against the sky.

use glam::DVec3;
use orrery_core::constants::*;
use orrery_core::{from_text, Body, BodyId, Kind, Orbit, System};

const REFERENCE: &str = include_str!("reference_orbits.csv");

/// Success measure SC-005: within 1 metre at 1 AU, for roundness up to 0.99.
#[test]
fn places_match_the_50_digit_table() {
    let mut worst_m = 0.0f64;
    let mut rows = 0;
    for line in REFERENCE.lines().skip(1) {
        let v: Vec<f64> = line.split(',').map(|part| part.parse().unwrap()).collect();
        let mut orbit = Orbit::circle(v[0], v[5]);
        (orbit.roundness, orbit.tilt_deg) = (v[1], v[2]);
        (orbit.tilt_direction_deg, orbit.orbit_direction_deg) = (v[3], v[4]);
        let found = orbit.state_at(v[6], v[7]).position_km;
        let off_m = found.distance(DVec3::new(v[8], v[9], v[10])) * 1000.0;
        // A million days is 2,700 rounds, and 64-bit time itself is coarser there.
        assert!(off_m < 1.0, "{off_m} m off in: {line}");
        worst_m = worst_m.max(off_m);
        rows += 1;
    }
    assert_eq!(rows, 72);
    println!("worst error: {worst_m} m");
}

/// Success measure SC-006 needs the same digits everywhere. These bits are what
/// this code gives; another platform that differs fails here.
#[test]
fn every_platform_gives_the_same_digits() {
    let mut orbit = Orbit::circle(7.0 * AU_KM, 12.0);
    (orbit.roundness, orbit.tilt_deg) = (0.88, 24.0);
    (orbit.tilt_direction_deg, orbit.orbit_direction_deg) = (30.0, 140.0);
    let state = orbit.state_at(6764.25, 1234.5);
    let bits = |v: DVec3| v.to_array().map(f64::to_bits);
    assert_eq!(
        bits(state.position_km),
        POSITION_BITS,
        "{:#x?}",
        bits(state.position_km)
    );
    assert_eq!(
        bits(state.velocity_km_s),
        VELOCITY_BITS,
        "{:#x?}",
        bits(state.velocity_km_s)
    );
}
const POSITION_BITS: [u64; 3] = [
    0x41D3_819F_E973_FFC6,
    0xC1BE_AC90_BC6D_DBC7,
    0x41C1_40AC_2D7E_DEAF,
];
const VELOCITY_BITS: [u64; 3] = [
    0x401B_036F_804F_2521,
    0xBFF2_5EDC_2A96_EA24,
    0xBFED_7B4B_7CC7_60D3,
];

fn sample(text: &str) -> System {
    from_text(text).unwrap().system
}

fn named<'a>(system: &'a System, name: &str) -> &'a Body {
    system
        .bodies
        .values()
        .find(|body| body.name == name)
        .unwrap()
}

#[test]
fn the_real_planets_take_their_real_time() {
    let system = sample(include_str!("../../samples/real_sun.starsystem"));
    for (name, days) in [
        ("Mercury", 87.97),
        ("Earth", 365.26),
        ("Moon", 27.32),
        ("Jupiter", 4332.6),
    ] {
        let found = system.orbit_time_days(named(&system, name));
        assert!((found / days - 1.0).abs() < 0.01, "{name}: {found}");
    }
}

#[test]
fn a_moon_seen_from_its_planet_keeps_every_digit() {
    let system = sample(include_str!("../../samples/halcyon.starsystem"));
    let (planet, moon) = (named(&system, "Kelda"), named(&system, "Kelda I"));
    let beside = system.state_beside_parent(moon, 77.0);
    assert_eq!(
        system.state_seen_from(&moon.id, &planet.id, 77.0),
        Some(beside)
    );
    // The other way round it is the same, turned about.
    let back = system.state_seen_from(&planet.id, &moon.id, 77.0).unwrap();
    assert_eq!(back.position_km, -beside.position_km);
    // Two moons need nothing from their planet's own orbit.
    let other = named(&system, "Kelda II");
    let gap = system.state_seen_from(&other.id, &moon.id, 77.0).unwrap();
    let expected = system.state_beside_parent(other, 77.0).position_km - beside.position_km;
    assert_eq!(gap.position_km, expected);
}

#[test]
fn from_the_middle_the_parents_add_up() {
    let system = sample(include_str!("../../samples/halcyon.starsystem"));
    let (planet, moon) = (named(&system, "Veyra"), named(&system, "Veyra I"));
    let sum = system.state_beside_parent(planet, 9.0).position_km
        + system.state_beside_parent(moon, 9.0).position_km;
    assert!(system.position_km(&moon.id, 9.0).unwrap().distance(sum) < 1e-6);
    assert_eq!(system.position_km(&BodyId::new("nobody"), 0.0), None);
}

#[test]
fn a_pair_balances_and_stays_opposite() {
    let system = sample(include_str!("../../samples/twin_suns.starsystem"));
    let (one, two) = (named(&system, "Ember"), named(&system, "Companion"));
    let times = [one, two].map(|body| system.orbit_time_days(body));
    assert!((times[0] / times[1] - 1.0).abs() < 1e-12, "{times:?}");
    for days in [0.0, 13.0, 1000.0] {
        let weigh = |body: &Body| {
            system.state_beside_parent(body, days).position_km * body.mass_kg.unwrap()
        };
        let off = (weigh(one) + weigh(two)).length() / weigh(one).length();
        assert!(off < 1e-9, "day {days}: {off}");
    }
    let middle = named(&system, "Ember pair");
    let both = one.mass_kg.unwrap() + two.mass_kg.unwrap();
    assert!((system.mass_kg(middle) / both - 1.0).abs() < 1e-12);
}

#[test]
fn a_chosen_orbit_time_wins_and_nothing_to_go_round_means_forever() {
    let mut system = sample(include_str!("../../samples/real_sun.starsystem"));
    let mut earth = named(&system, "Earth").clone();
    earth.orbit.as_mut().unwrap().orbit_time_days = Some(100.0);
    assert_eq!(system.orbit_time_days(&earth), 100.0);
    assert!((system.natural_orbit_time_days(&earth) - 365.2).abs() < 0.2);

    // A rock beside a marker that weighs nothing stays put.
    let marker = Body::new(BodyId::new("marker"), "Marker", Kind::Marker);
    let mut rock = Body::new(BodyId::new("rock"), "Rock", Kind::Asteroid);
    (rock.parent, rock.orbit) = (Some(marker.id.clone()), Some(Orbit::circle(10.0, 0.0)));
    let id = rock.id.clone();
    system.insert(marker);
    system.insert(rock);
    assert_eq!(
        system.orbit_time_days(system.body(&id).unwrap()),
        f64::INFINITY
    );
    assert_eq!(system.state(&id, 0.0), system.state(&id, 500.0));
}

#[test]
fn scales_change_the_game_not_the_facts() {
    let mut system = sample(include_str!("../../samples/real_sun.starsystem"));
    (system.size_scale, system.distance_scale) = (0.5, 0.1);
    let (sun, earth) = (named(&system, "Sun"), named(&system, "Earth"));
    assert_eq!(system.game_radius_km(earth), Some(0.5 * EARTH_RADIUS_KM));
    let real = system
        .state_seen_from(&earth.id, &sun.id, 5.0)
        .unwrap()
        .position_km;
    let game = system.game_position_m(&earth.id, &sun.id, 5.0).unwrap();
    assert!((game.length() / real.length() / 100.0 - 1.0).abs() < 1e-12);
    // 1 AU at a tenth, at 50,000 km/s.
    let seconds = system.travel_seconds(AU_KM).unwrap();
    assert!((seconds - AU_KM * 0.1 / 50_000.0).abs() < 1e-9);
    system.cruise_speed_km_s = 0.0;
    assert_eq!(system.travel_seconds(AU_KM), None);
}
