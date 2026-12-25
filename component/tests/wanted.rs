//! What a solar system becomes in a level.

use orrery_component::wanted::{bodies, find, Choices, Content, Wanted};
use orrery_core::constants::AU_KM;
use orrery_core::{Body, BodyId, Kind, Orbit, System};

fn id(text: &str) -> BodyId {
    BodyId::new(text)
}

fn choices(origin: &str) -> Choices {
    Choices {
        origin: origin.to_owned(),
        star_light: true,
        light_strength: 2.0,
        easy: false,
        days: 0.0,
    }
}

/// A star with a planet, and a moon round the planet.
fn system() -> System {
    let mut system = System::with_one_star("Test", id("sun"));
    for (name, kind, parent, distance_km, radius_km) in [
        ("home", Kind::Planet, "sun", AU_KM, 6_371.0),
        ("luna", Kind::Moon, "home", 384_400.0, 1_737.4),
    ] {
        let mut body = Body::new(id(name), name.to_uppercase(), kind);
        body.parent = Some(id(parent));
        body.orbit = Some(Orbit::circle(distance_km, 0.0));
        body.radius_km = Some(radius_km);
        system.insert(body);
    }
    system
}

fn named<'a>(all: &'a [Wanted], name: &str) -> &'a Wanted {
    all.iter()
        .find(|body| body.id.as_str() == name)
        .expect("the body is wanted")
}

fn far(body: &Wanted) -> f64 {
    body.place
        .iter()
        .map(|part| part * part)
        .sum::<f64>()
        .sqrt()
}

#[test]
fn the_chosen_body_is_in_the_middle_and_the_rest_around_it() {
    let system = system();
    let from_star = bodies(&system, &choices(""));
    assert_eq!(far(named(&from_star, "sun")), 0.0);
    assert!((far(named(&from_star, "home")) - AU_KM * 1000.0).abs() < 1.0);

    let from_home = bodies(&system, &choices("Home"));
    assert_eq!(far(named(&from_home, "home")), 0.0);
    assert!((far(named(&from_home, "luna")) - 384_400_000.0).abs() < 1e-3);
}

#[test]
fn parents_come_before_their_children() {
    let order: Vec<_> = bodies(&system(), &choices(""))
        .iter()
        .map(|body| body.id.as_str().to_owned())
        .collect();
    assert_eq!(order, ["sun", "home", "luna"]);
}

#[test]
fn an_origin_that_is_gone_falls_back_to_the_middle() {
    let all = bodies(&system(), &choices("nowhere"));
    assert_eq!(far(named(&all, "sun")), 0.0);
}

#[test]
fn the_light_has_the_chosen_strength_at_the_middle() {
    let all = bodies(&system(), &choices("home"));
    let sun = named(&all, "sun");
    let light = sun.look.light.as_ref().expect("a star gives light");
    let strength = f64::from(light.candelas) / (far(sun) * far(sun));
    assert!((strength - 2.0).abs() < 1e-3, "{strength}");
    assert!(named(&all, "home").look.light.is_none());
}

#[test]
fn linked_content_replaces_the_sphere() {
    let mut system = system();
    let link = |system: &mut System, name: &str, content: &str| {
        let body = system.bodies.get_mut(&id(name)).expect("it is there");
        body.content = Some(content.to_owned());
    };
    link(&mut system, "home", "scene/home.level");
    link(&mut system, "luna", "Base.class");
    let all = bodies(&system, &choices(""));
    let home = &named(&all, "home").look;
    assert_eq!(
        home.content,
        Some(Content::Level("scene/home.level".into()))
    );
    assert!(home.ball.is_none());
    let luna = &named(&all, "luna").look;
    assert_eq!(luna.content, Some(Content::Class("Base.class".into())));
}

#[test]
fn an_id_is_found_before_a_name() {
    let mut system = system();
    let star = system.bodies.get_mut(&id("sun")).expect("it is there");
    star.name = "luna".into();
    assert_eq!(
        find(&system, "luna").map(|body| &body.id),
        Some(&id("luna"))
    );
}

#[test]
fn easy_to_see_keeps_everything_apart() {
    for sample in [
        include_str!("../../samples/halcyon.starsystem"),
        include_str!("../../samples/real_sun.starsystem"),
        include_str!("../../samples/twin_suns.starsystem"),
    ] {
        let system = orrery_core::from_text(sample).unwrap().system;
        let mut choices = choices("");
        choices.easy = true;
        let shown = bodies(&system, &choices);
        let balls: Vec<_> = shown
            .iter()
            .filter_map(|body| Some((body, f64::from(body.look.ball.as_ref()?.radius_m))))
            .collect();
        for (index, (one, radius)) in balls.iter().enumerate() {
            for (other, others) in &balls[index + 1..] {
                let apart: f64 = one
                    .place
                    .iter()
                    .zip(other.place)
                    .map(|(a, b)| (a - b) * (a - b))
                    .sum();
                assert!(
                    apart.sqrt() > radius + others,
                    "{} touches {}",
                    one.name,
                    other.name
                );
            }
        }
    }
}

#[test]
fn time_moves_bodies_and_changes_nothing_else() {
    let system = system();
    let start = bodies(&system, &choices(""));
    let mut later = choices("");
    later.days = 91.0;
    let later = bodies(&system, &later);
    assert_ne!(named(&start, "home").place, named(&later, "home").place);
    for (before, after) in start.iter().zip(&later) {
        assert_eq!(
            before.look, after.look,
            "{} would be made anew",
            before.name
        );
    }
}
