use super::*;
use crate::checks::{check, Level};
use std::collections::BTreeSet;

fn text(system: &System) -> String {
    orrery_core::to_text(system).unwrap()
}

fn errors(system: &System) -> usize {
    let found = check(system, &BTreeSet::new());
    found.iter().filter(|f| f.level() == Level::Error).count()
}

fn generate(star: Option<&str>, style: Style, seed: u64) -> Generate {
    Generate {
        parent: None,
        star: star.map(str::to_owned),
        count: 8,
        style,
        seed,
    }
}

fn made(settings: &Generate) -> System {
    let mut system = System::empty("Test");
    settings.apply(&mut system).unwrap();
    system
}

/// The first planet, and how many bodies go round the star.
fn first_planet(system: &System) -> BodyId {
    let mut planets: Vec<&Body> = system.bodies.values().collect();
    planets.retain(|body| body.kind == Kind::Planet);
    planets.sort_by(|a, b| a.order.total_cmp(&b.order));
    planets[0].id.clone()
}

#[test]
fn a_seed_gives_the_same_file() {
    let settings = generate(Some("Yellow star"), Style::LikeOurs, 42);
    let first = made(&settings);
    assert_eq!(text(&made(&settings)), text(&first));
    // Also over what is there already.
    let mut again = first.clone();
    settings.apply(&mut again).unwrap();
    assert_eq!(text(&again), text(&first));
    let other = Generate {
        seed: 43,
        ..settings
    };
    assert_ne!(text(&made(&other)), text(&first));
}

#[test]
fn no_system_has_errors() {
    let stars = presets::built_in().iter();
    let stars = stars.filter(|preset| preset.group == presets::Group::Star);
    for star in stars {
        for style in Style::ALL {
            for seed in 0..5 {
                let settings = generate(Some(&star.name), style, seed);
                let system = made(&settings);
                assert_eq!(errors(&system), 0, "{settings:?}");
                assert!(system.bodies.len() > 4, "{settings:?}");
            }
        }
    }
}

#[test]
fn a_locked_body_stays_the_same() {
    let mut system = made(&generate(None, Style::LikeOurs, 1));
    let id = first_planet(&system);
    system.bodies.get_mut(&id).unwrap().locked = true;
    let before = system.body(&id).cloned();
    let settings = generate(Some("White star"), Style::Wild, 2);
    settings.apply(&mut system).unwrap();
    assert_eq!(system.body(&id).cloned(), before);
}

#[test]
fn locked_values_stay_the_same() {
    let mut system = made(&generate(None, Style::LikeOurs, 1));
    let id = first_planet(&system);
    let planet = system.bodies.get_mut(&id).unwrap();
    planet.notes = "Home of the first colony".to_owned();
    let keys = ["farthest", "gravity"].map(str::to_owned);
    planet.locked_values.extend(keys);
    let before = system.body(&id).cloned().unwrap();
    generate(None, Style::Wild, 2).apply(&mut system).unwrap();
    let after = system.body(&id).unwrap();
    assert_eq!((&after.name, &after.notes), (&before.name, &before.notes));
    let far = |body: &Body| body.orbit.as_ref().unwrap().farthest_km();
    assert_eq!(far(after), far(&before));
    assert_eq!(after.surface_gravity_g(), before.surface_gravity_g());
    let phase = |body: &Body| body.orbit.as_ref().unwrap().phase_deg;
    assert_ne!(phase(after), phase(&before));
}

/// Its planet may become a giant, or one that has no other moons.
#[test]
fn a_moon_with_a_locked_value_gets_a_place() {
    for style in Style::ALL {
        for seed in 0..20 {
            let mut system = made(&generate(None, Style::LikeOurs, 1));
            let moon = system.bodies.values().find(|b| b.kind == Kind::Moon);
            let moon = moon.unwrap().id.clone();
            let body = system.bodies.get_mut(&moon).unwrap();
            body.locked_values.insert("radius".to_owned());
            let radius = body.radius_km;
            generate(None, style, seed).apply(&mut system).unwrap();
            assert_eq!(system.body(&moon).unwrap().radius_km, radius);
            assert_eq!(errors(&system), 0, "{style:?} {seed}");
            // The same again after another try: only what is locked counts.
            let first = text(&system);
            generate(None, Style::Wild, 99).apply(&mut system).unwrap();
            generate(None, style, seed).apply(&mut system).unwrap();
            assert_eq!(text(&system), first, "{style:?} {seed}");
        }
    }
}

#[test]
fn only_the_moons_of_one_planet() {
    let mut system = made(&generate(None, Style::LikeOurs, 1));
    let before = system.clone();
    let giant = system
        .bodies
        .values()
        .find(|body| body.kind == Kind::Planet && system.mass_kg(body) > recipes::GIANT_KG);
    let giant = giant.unwrap().id.clone();
    let settings = Generate {
        parent: Some(giant.clone()),
        count: 3,
        ..generate(None, Style::LikeOurs, 9)
    };
    let made = settings.apply(&mut system).unwrap();
    assert_eq!((made.count, system.children(Some(&giant)).len()), (3, 3));
    let below = room::with_everything_below(&before, &giant);
    for body in before
        .bodies
        .values()
        .filter(|body| !below.contains(&body.id))
    {
        assert_eq!(system.body(&body.id), Some(body));
    }
}
