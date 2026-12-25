//! The file: what goes in comes out again, exactly.

use orrery_core::io::{from_text, to_text, FileError, FileNote};
use orrery_core::model::{Marker, OrbitMode, Rock, Spin};
use orrery_core::{Body, BodyId, Kind, Orbit, Random, System};

const SAMPLES: [(&str, &str, usize); 8] = [
    (
        "halcyon",
        include_str!("../../samples/halcyon.starsystem"),
        17,
    ),
    (
        "real_sun",
        include_str!("../../samples/real_sun.starsystem"),
        10,
    ),
    (
        "twin_suns",
        include_str!("../../samples/twin_suns.starsystem"),
        6,
    ),
    (
        "broken",
        include_str!("../../samples/broken.starsystem"),
        37,
    ),
    (
        "crowded",
        include_str!("../../samples/crowded.starsystem"),
        205,
    ),
    (
        "outpost",
        include_str!("../../samples/outpost.starsystem"),
        14,
    ),
    ("sol", include_str!("../../samples/sol.starsystem"), 11),
    (
        "alpha_centauri",
        include_str!("../../samples/alpha_centauri.starsystem"),
        7,
    ),
];

/// Success measure SC-007.
#[test]
fn samples_open_and_save_without_changing_a_byte() {
    for (name, text, bodies) in SAMPLES {
        // Git may give the text Windows line ends.
        let text = text.replace("\r\n", "\n");
        let loaded = from_text(&text).unwrap();
        assert_eq!(loaded.system.bodies.len(), bodies, "{name}");
        // One sample has these mistakes on purpose.
        let is_loop = |note: &&FileNote| matches!(note, FileNote::Loop { .. });
        let is_lost = |note: &&FileNote| matches!(note, FileNote::MissingParent { .. });
        let planted = if name == "broken" {
            (2, 1, 3)
        } else {
            (0, 0, 0)
        };
        let notes = &loaded.notes;
        let found = (
            notes.iter().filter(is_loop).count(),
            notes.iter().filter(is_lost).count(),
            notes.len(),
        );
        assert_eq!(found, planted, "{name}");
        assert!(to_text(&loaded.system).unwrap() == text, "{name} changed");
    }
}

/// Any number a file can hold, most of them ugly.
fn any_number(random: &mut Random) -> f64 {
    loop {
        let value = match random.next() % 4 {
            0 => random.between(-1000.0, 1000.0),
            1 => (random.next() % 1000) as f64,
            2 => random.unit() * 10f64.powi((random.next() % 40) as i32),
            _ => f64::from_bits(random.next()),
        };
        if value.is_finite() {
            return value;
        }
    }
}

fn any_text(random: &mut Random) -> String {
    let letters: Vec<char> = "aZ 0\"\\\n\u{e9}\u{65e5}\u{1f319}".chars().collect();
    (0..random.next() % 8)
        .map(|_| letters[(random.next() % letters.len() as u64) as usize])
        .collect()
}

fn any_system(random: &mut Random) -> System {
    let mut system = System::empty(any_text(random));
    system.size_scale = any_number(random);
    for _ in 0..random.next() % 12 {
        let id = system.free_id(random);
        let kind = Kind::ALL[(random.next() % Kind::ALL.len() as u64) as usize].clone();
        let mut body = Body::new(id, any_text(random), kind);
        body.order = any_number(random);
        body.parent = system.bodies.keys().next().cloned();
        body.radius_km = (random.next() % 2 == 0).then(|| any_number(random));
        body.mass_kg = Some(any_number(random));
        body.notes = any_text(random);
        body.locked = random.next() % 2 == 0;
        let mut orbit = Orbit::circle(any_number(random), any_number(random));
        orbit.mode = OrbitMode::ALL[(random.next() % 3) as usize].clone();
        orbit.fixed_position_km = Some([0; 3].map(|_| any_number(random)));
        orbit.orbit_time_days = (random.next() % 2 == 0).then(|| any_number(random));
        body.orbit = Some(orbit);
        body.spin = Some(Spin {
            day_hours: any_number(random),
            axial_tilt_deg: any_number(random),
            start_deg: 0.0,
            tidally_locked: random.next() % 2 == 0,
            other: Default::default(),
        });
        system.insert(body);
    }
    system
}

#[test]
fn thousands_of_random_systems_come_back_exactly() {
    let mut random = Random::new(2026);
    for round in 0..5000 {
        let system = any_system(&mut random);
        let text = to_text(&system).unwrap();
        let again = from_text(&text).unwrap().system;
        assert!(again == system, "round {round} came back different");
        assert!(
            to_text(&again).unwrap() == text,
            "round {round} saved differently"
        );
    }
}

#[test]
fn a_newer_file_opens_says_so_and_loses_nothing() {
    let text = r##"{
        "format": 7, "name": "Later", "weather": { "storms": [1, 2.5] },
        "bodies": [{
            "id": "a", "name": "Gate", "kind": "wormhole", "mood": "calm",
            "orbit": { "mode": "chaotic", "average_distance_km": 5.0, "drift": 0.1 }
        }]
    }"##;
    let loaded = from_text(text).unwrap();
    assert_eq!(loaded.notes, [FileNote::Newer { format: 7 }]);
    let body = &loaded.system.bodies[&BodyId::new("a")];
    assert_eq!(body.kind, Kind::Other("wormhole".into()));
    let saved: serde_json::Value = serde_json::from_str(&to_text(&loaded.system).unwrap()).unwrap();
    assert_eq!(saved["format"], 7);
    assert_eq!(saved["weather"]["storms"][1], 2.5);
    assert_eq!(saved["bodies"][0]["kind"], "wormhole");
    assert_eq!(saved["bodies"][0]["mood"], "calm");
    assert_eq!(saved["bodies"][0]["orbit"]["mode"], "chaotic");
    assert_eq!(saved["bodies"][0]["orbit"]["drift"], 0.1);
}

#[test]
fn bodies_are_saved_in_id_order_whatever_the_order_they_came_in() {
    let make = |ids: [&str; 3]| {
        let mut system = System::empty("Order");
        for id in ids {
            system.insert(Body::new(BodyId::new(id), id, Kind::Asteroid));
        }
        to_text(&system).unwrap()
    };
    assert_eq!(make(["c", "a", "b"]), make(["a", "b", "c"]));
}

#[test]
fn a_damaged_file_opens_with_notes_and_never_hangs() {
    let text = r#"{ "format": 1, "name": "Knot", "bodies": [
        { "id": "a", "name": "A", "kind": "moon", "parent": "b" },
        { "id": "b", "name": "B", "kind": "moon", "parent": "a" },
        { "id": "c", "name": "C", "kind": "moon", "parent": "a" },
        { "id": "d", "name": "D", "kind": "moon", "parent": "gone" },
        { "id": "e", "name": "E", "kind": "moon", "parent": "e" }
    ] }"#;
    let loaded = from_text(text).unwrap();
    let id = BodyId::new;
    let expected = [
        FileNote::Loop { body: id("a") },
        FileNote::Loop { body: id("b") },
        FileNote::MissingParent {
            body: id("d"),
            parent: id("gone"),
        },
        FileNote::Loop { body: id("e") },
    ];
    assert_eq!(loaded.notes, expected);
    for body in ["a", "b", "c", "d", "e"] {
        assert!(loaded.system.state(&id(body), 1.0).is_some());
    }
}

#[test]
fn what_is_not_a_system_is_refused_with_a_reason() {
    for text in ["", "{", "[]", r#"{ "emitters": [] }"#] {
        assert!(
            matches!(from_text(text), Err(FileError::Unreadable(_))),
            "{text}"
        );
    }
    let twice = r#"{ "format": 1, "name": "", "bodies": [
        { "id": "a", "name": "", "kind": "moon" }, { "id": "a", "name": "", "kind": "moon" }
    ] }"#;
    assert!(from_text(twice)
        .unwrap_err()
        .to_string()
        .contains("two bodies"));
}

#[test]
fn a_number_text_cannot_hold_is_refused_not_lost() {
    let mut system = System::empty("Bad");
    let mut body = Body::new(BodyId::new("a"), "Odd one", Kind::Asteroid);
    body.rock = Some(Rock {
        stretch: f64::NAN,
        wobble_deg: 0.0,
        tail: false,
        other: Default::default(),
    });
    body.marker = Some(Marker {
        icon: "beacon".into(),
        capture_radius_km: 1.0,
        other: Default::default(),
    });
    system.insert(body);
    let error = to_text(&system).unwrap_err();
    assert!(error.to_string().contains("Odd one"), "{error}");
}

#[test]
fn a_new_system_holds_one_star() {
    let system = System::with_one_star("New", BodyId::new("star0000"));
    assert_eq!(system.children(None).len(), 1);
    assert!(from_text(&to_text(&system).unwrap())
        .unwrap()
        .notes
        .is_empty());
}

#[test]
fn an_id_is_given_once_and_kept_in_the_file() {
    let mut system = System::empty("One");
    // A file without an id stays as it is.
    assert!(!to_text(&system).unwrap().contains("\"id\""));
    system.ensure_id(&mut Random::new(1));
    let id = system.id.clone();
    assert_eq!(id.len(), 32);
    system.ensure_id(&mut Random::new(2));
    assert_eq!(system.id, id);
    let text = to_text(&system).unwrap();
    assert_eq!(from_text(&text).unwrap().system.id, id);
}
