use super::*;
use orrery_core::constants::{EARTH_MASS_KG, EARTH_RADIUS_KM};
use orrery_core::{Kind, OrbitMode};

fn halcyon() -> System {
    let text = include_str!("../../../samples/halcyon.starsystem");
    orrery_core::from_text(text).unwrap().system
}

fn id(system: &System, name: &str) -> BodyId {
    let mut bodies = system.bodies.values();
    bodies.find(|body| body.name == name).unwrap().id.clone()
}

fn type_in(
    system: &mut System,
    ids: &[BodyId],
    key: &str,
    text: &str,
) -> Result<Vec<Note>, Problem> {
    write(system, ids, named(key).unwrap(), &Typed::Text(text))
}

#[test]
fn every_field_has_its_own_key() {
    let mut keys: Vec<_> = all().map(|field| field.key).collect();
    let count = keys.len();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), count);
}

#[test]
fn what_is_shown_can_be_typed_again() {
    let mut system = halcyon();
    let ids: Vec<BodyId> = system.bodies.keys().cloned().collect();
    for id in ids {
        for row in rows(&system.clone(), std::slice::from_ref(&id)) {
            let Shown::Is(value) = &row.shown else {
                continue;
            };
            if matches!(value, Value::Flag(_)) || row.text().is_empty() {
                continue;
            }
            let typed = write(
                &mut system,
                std::slice::from_ref(&id),
                row.field,
                &Typed::Text(&row.text()),
            );
            assert!(
                typed.is_ok(),
                "{} = {}: {typed:?}",
                row.field.key,
                row.text()
            );
        }
    }
}

#[test]
fn units_and_changes_to_the_old_value_are_understood() {
    let mut system = halcyon();
    let ids = [id(&system, "Osmund")];
    type_in(&mut system, &ids, "radius", "2 earth").unwrap();
    assert_eq!(
        system.body(&ids[0]).unwrap().radius_km,
        Some(2.0 * EARTH_RADIUS_KM)
    );
    type_in(&mut system, &ids, "mass", "1 earth").unwrap();
    assert_eq!(system.body(&ids[0]).unwrap().mass_kg, Some(EARTH_MASS_KG));
    type_in(&mut system, &ids, "average_distance", "1.5 AU").unwrap();
    type_in(&mut system, &ids, "average_distance", "*2").unwrap();
    let orbit = system.body(&ids[0]).unwrap().orbit.clone().unwrap();
    assert!((orbit.average_distance_km - 3.0 * AU_KM).abs() < 1e-3);
    type_in(&mut system, &ids, "day", "24").unwrap();
    assert_eq!(
        system
            .body(&ids[0])
            .unwrap()
            .spin
            .as_ref()
            .unwrap()
            .day_hours,
        24.0
    );
}

#[test]
fn nonsense_is_refused_and_changes_nothing() {
    let mut system = halcyon();
    let before = system.clone();
    let ids = [id(&system, "Osmund")];
    for (key, text) in [
        ("radius", "0"),
        ("mass", "-5"),
        ("roundness", "1"),
        ("tilt", "181"),
        ("orbit_time", "0"),
        ("closest", "100 AU"),
        ("day", "0"),
        ("reflectivity", "2"),
        ("name", "  "),
        ("average_distance", "banana"),
    ] {
        assert!(
            type_in(&mut system, &ids, key, text).is_err(),
            "{key} = {text}"
        );
    }
    assert!(type_in(&mut system, &[], "cruise_speed", "0").is_err());
    assert!(type_in(&mut system, &[], "epoch", "yesterday").is_err());
    assert_eq!(system, before);
}

#[test]
fn one_that_cannot_change_stops_all() {
    let mut system = halcyon();
    let ids = [id(&system, "Osmund"), id(&system, "Osmund I")];
    system.bodies.get_mut(&ids[1]).unwrap().locked = true;
    let before = system.clone();
    let name = "Osmund I".to_owned();
    assert_eq!(
        type_in(&mut system, &ids, "radius", "*2"),
        Err(Problem::Locked(name))
    );
    assert_eq!(system, before);
    // Notes can still be written.
    assert!(type_in(&mut system, &ids, "notes", "both").is_ok());
}

#[test]
fn several_bodies_show_mixed_values_and_share_an_edit() {
    let mut system = halcyon();
    let ids = [id(&system, "Osmund"), id(&system, "Osmund I")];
    let shown = |system: &System| {
        let rows = rows(system, &ids);
        let row = rows.into_iter().find(|row| row.field.key == "radius");
        row.unwrap().shown
    };
    assert_eq!(shown(&system), Shown::Mixed);
    type_in(&mut system, &ids, "radius", "5000").unwrap();
    assert_eq!(shown(&system), Shown::Is(Value::Number(5000.0)));
}

#[test]
fn a_heavier_star_tells_how_many_orbits_it_changed() {
    let mut system = halcyon();
    let star = [id(&system, "Halcyon")];
    let notes = type_in(&mut system, &star, "mass", "*2").unwrap();
    assert!(matches!(notes.as_slice(), [Note::OrbitTimes(count)] if *count > 1));
}

#[test]
fn very_far_is_limited_and_said() {
    let mut system = halcyon();
    let ids = [id(&system, "Osmund")];
    let notes = type_in(&mut system, &ids, "average_distance", "1e9 AU").unwrap();
    assert_eq!(notes, [Note::Limited]);
    let orbit = system.body(&ids[0]).unwrap().orbit.clone().unwrap();
    assert_eq!(orbit.average_distance_km, MAX_DISTANCE_KM);
}

#[test]
fn pulling_a_label_and_back_changes_nothing() {
    let system = halcyon();
    let ids = [id(&system, "Osmund")];
    for row in rows(&system, &ids) {
        let mut pulled = system.clone();
        write(&mut pulled, &ids, row.field, &Typed::Pull(0.0)).unwrap();
        let (was, now) = (system.body(&ids[0]).unwrap(), pulled.body(&ids[0]).unwrap());
        // Values that others follow from may differ in their last digit.
        assert_eq!(was.name, now.name);
        let radius = |body: &Body| body.radius_km.unwrap();
        assert!((radius(was) - radius(now)).abs() < 1e-9 * radius(was));
    }
}

#[test]
fn a_body_that_becomes_fixed_stays_where_it_is() {
    let mut system = halcyon();
    let ids = [id(&system, "Osmund")];
    let was = system.state_beside_parent(system.body(&ids[0]).unwrap(), 0.0);
    type_in(&mut system, &ids, "movement", "fixed").unwrap();
    let body = system.body(&ids[0]).unwrap();
    assert_eq!(body.orbit.as_ref().unwrap().mode, OrbitMode::Fixed);
    let now = system.state_beside_parent(body, 0.0);
    assert_eq!(was.position_km, now.position_km);
}

#[test]
fn lists_read_back() {
    let gaps = text::read_gaps("2.1 AU to 2.2 AU; 100 km to 200 km").unwrap();
    assert_eq!(gaps[1], [100.0, 200.0]);
    assert_eq!(text::read_gaps(&text::gaps(&gaps)).unwrap(), gaps);
    let materials = text::read_materials("rock 80%, ice 20%").unwrap();
    assert_eq!(materials["rock"], 0.8);
    assert_eq!(text::materials(&materials), "rock 80%, ice 20%");
    assert!(text::read_materials("rock").is_err());
}

/// The value a body shows, or `None` when it has no such row.
fn shown(system: &System, id: &BodyId, key: &str) -> Option<Value> {
    let rows = rows(system, std::slice::from_ref(id));
    let row = rows.into_iter().find(|row| row.field.key == key)?;
    match row.shown {
        Shown::Is(value) => Some(value),
        Shown::Mixed | Shown::Nothing => None,
    }
}

#[test]
fn turn_and_move_appear_with_what_they_change() {
    let mut system = halcyon();
    let ids = [system
        .bodies
        .values()
        .find(|body| body.kind == Kind::Moon)
        .unwrap()
        .id
        .clone()];
    assert!(shown(&system, &ids[0], "turn_x").is_none());
    assert!(shown(&system, &ids[0], "move_x").is_none());

    // Linked content can be turned, but has no model to move.
    type_in(&mut system, &ids, "content", "Station.class").unwrap();
    assert!(shown(&system, &ids[0], "turn_x").is_some());
    assert!(shown(&system, &ids[0], "move_x").is_none());

    type_in(&mut system, &ids, "content", "").unwrap();
    type_in(&mut system, &ids, "model", "assets/rock.mesh").unwrap();
    assert!(shown(&system, &ids[0], "move_x").is_some());
}

#[test]
fn another_model_starts_straight_and_none_leaves_nothing_behind() {
    let mut system = halcyon();
    let ids = [system
        .bodies
        .values()
        .find(|body| body.kind == Kind::Moon)
        .unwrap()
        .id
        .clone()];
    type_in(&mut system, &ids, "model", "assets/rock.mesh").unwrap();
    type_in(&mut system, &ids, "turn_y", "90").unwrap();
    type_in(&mut system, &ids, "move_x", "2 m").unwrap();
    let look = system.bodies[&ids[0]].look.clone().unwrap();
    assert_eq!(look.turn_deg, [0.0, 90.0, 0.0]);
    assert_eq!(look.move_m, [2.0, 0.0, 0.0]);

    type_in(&mut system, &ids, "model", "assets/ice.mesh").unwrap();
    let look = system.bodies[&ids[0]].look.clone().unwrap();
    assert_eq!((look.turn_deg, look.move_m), ([0.0; 3], [0.0; 3]));

    type_in(&mut system, &ids, "model", "").unwrap();
    assert!(system.bodies[&ids[0]].look.is_none());
}

#[test]
fn a_planet_file_covers_the_model_and_takes_its_seed_with_it() {
    let mut system = halcyon();
    let of = |system: &System, kind: Kind| {
        let found = system.bodies.values().find(|body| body.kind == kind);
        found.unwrap().id.clone()
    };
    let star = of(&system, Kind::Star);
    assert!(shown(&system, &star, "planet").is_none());

    let ids = [of(&system, Kind::Moon)];
    assert!(shown(&system, &ids[0], "planet_seed").is_none());
    type_in(&mut system, &ids, "planet", "assets/veyra.planet").unwrap();
    type_in(&mut system, &ids, "planet_seed", "12").unwrap();
    let look = system.bodies[&ids[0]].look.clone().unwrap();
    assert_eq!(look.planet_asset.as_deref(), Some("assets/veyra.planet"));
    assert_eq!(look.planet_seed, 12);
    assert_eq!(look.files().collect::<Vec<_>>(), ["assets/veyra.planet"]);

    type_in(&mut system, &ids, "planet", "").unwrap();
    assert!(system.bodies[&ids[0]].look.is_none());
}

#[test]
fn a_model_is_centred_unless_it_was_changed_meanwhile() {
    let mut system = halcyon();
    let ids = [system
        .bodies
        .values()
        .find(|body| body.kind == Kind::Moon)
        .unwrap()
        .id
        .clone()];
    type_in(&mut system, &ids, "model", "assets/rock.mesh").unwrap();
    centre(&mut system, &ids[0], "assets/other.mesh", [9.0; 3]);
    assert_eq!(
        system.bodies[&ids[0]].look.as_ref().unwrap().move_m,
        [0.0; 3]
    );
    centre(&mut system, &ids[0], "assets/rock.mesh", [0.0, 0.75, -1.0]);
    let moved = system.bodies[&ids[0]].look.as_ref().unwrap().move_m;
    assert_eq!(moved, [0.0, -0.75, 1.0]);
}
