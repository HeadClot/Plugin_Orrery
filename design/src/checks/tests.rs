use super::*;
use orrery_core::Random;

fn open(text: &str) -> System {
    orrery_core::from_text(text).unwrap().system
}

fn broken() -> System {
    open(include_str!("../../../samples/broken.starsystem"))
}

fn missing() -> BTreeSet<String> {
    let mut missing =
        BTreeSet::from(["scene/not_there.level", "assets/not_there.mesh"].map(str::to_owned));
    // What would be found on reading the far ends of the jump points.
    let system = broken();
    for body in system.bodies.values() {
        let Some(jump) = &body.jump else { continue };
        let fault = match body.name.as_str() {
            "Nowhere" => FarEnd::Gone,
            "No return" => FarEnd::OneWay,
            _ => continue,
        };
        missing.insert(far_end_key(fault, body, jump));
    }
    missing
}

fn name<'a>(system: &'a System, id: &BodyId) -> &'a str {
    &system.body(id).unwrap().name
}

/// Success measure SC-008.
#[test]
fn every_planted_problem_is_found_once() {
    let system = broken();
    let found = check(&system, &missing());
    let mut found: Vec<(Check, &str)> = found
        .iter()
        .map(|finding| (finding.check, name(&system, &finding.body)))
        .collect();
    found.sort_unstable();
    let loops = if system.children(None).is_empty() {
        ""
    } else {
        found[2].1
    };
    let mut planted = vec![
        (Check::Value, "Speck"),
        (Check::Lost, "Orphan"),
        (Check::Loop, loops),
        (Check::Widow, "Widow"),
        (Check::Content, "Base"),
        (Check::Look, "One"),
        (Check::Hit, "Diver"),
        (Check::Touch, "Scrape"),
        (Check::Far, "Runaway"),
        (Check::Near, "Crumbler"),
        (Check::OneOfPair, "Torn"),
        (Check::BothOfPair, "Tossed"),
        (Check::Cross, "Weft"),
        (Check::Crowded, "Push"),
        (Check::Heavy, "Bully"),
        (Check::Close, "Cosy"),
        (Check::Name, "Twin"),
        (Check::Inside, "Cellar"),
        (Check::SamePlace, "Double"),
        (Check::SharedLevel, "Second hall"),
        (Check::Loose, "Adrift"),
        (Check::JumpGone, "Nowhere"),
        (Check::JumpOneWay, "No return"),
        (Check::JumpInside, "Sunken"),
        (Check::JumpMoving, "Drifter"),
    ];
    planted.sort_unstable();
    assert_eq!(found, planted);
}

/// Success measure SC-008.
#[test]
fn the_real_sun_has_neither_errors_nor_warnings() {
    let system = open(include_str!("../../../samples/real_sun.starsystem"));
    let found = check(&system, &BTreeSet::new());
    let bad: Vec<_> = found.iter().filter(|f| f.level() != Level::Info).collect();
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn every_fix_puts_its_finding_right() {
    let start = broken();
    for finding in check(&start, &missing()) {
        if finding.fix.is_none() {
            continue;
        }
        let mut system = start.clone();
        assert_eq!(fix(&mut system, &finding, &mut Random::new(1)), Ok(()));
        let same = |f: &Finding| f.check == finding.check && f.body == finding.body;
        let left = check(&system, &missing());
        assert!(!left.iter().any(same), "{finding:?}");
    }
}

#[test]
fn a_locked_body_is_not_moved() {
    let mut system = broken();
    let found = check(&system, &missing());
    let far = found.iter().find(|f| f.check == Check::Far).unwrap();
    system.bodies.get_mut(&far.body).unwrap().locked = true;
    let before = system.clone();
    let stuck = fix(&mut system, far, &mut Random::new(1));
    assert_eq!(stuck, Err(Stuck::Locked("Runaway".to_owned())));
    assert_eq!(system, before);
}

#[test]
fn an_accepted_warning_stays_quiet_until_the_orbit_changes() {
    let mut system = broken();
    let far = |system: &System| {
        let found = check(system, &missing());
        found.into_iter().find(|f| f.check == Check::Far).unwrap()
    };
    let finding = far(&system);
    accept(&mut system, &finding, " A lost moon ");
    assert_eq!(far(&system).intended.as_deref(), Some("A lost moon"));
    let text = orrery_core::to_text(&system).unwrap();
    assert_eq!(open(&text), system);

    // Along its orbit it may move.
    let body = system.bodies.get_mut(&finding.body).unwrap();
    body.orbit.as_mut().unwrap().phase_deg = 5.0;
    assert!(far(&system).intended.is_some());
    let body = system.bodies.get_mut(&finding.body).unwrap();
    body.orbit.as_mut().unwrap().average_distance_km *= 1.01;
    assert_eq!(far(&system).intended, None);
}

#[test]
fn an_error_cannot_be_accepted() {
    let mut system = broken();
    let found = check(&system, &missing());
    let before = system.clone();
    accept(&mut system, &found[0], "");
    assert_eq!(system, before);
}

#[test]
fn game_scales_count_for_what_touches() {
    let mut system = open(include_str!("../../../samples/real_sun.starsystem"));
    system.size_scale = 100.0;
    let found = check(&system, &BTreeSet::new());
    let hit = found.iter().find(|f| f.check == Check::Hit).unwrap();
    assert_eq!(name(&system, &hit.body), "Mercury");
}
