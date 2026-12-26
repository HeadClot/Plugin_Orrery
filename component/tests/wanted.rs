//! What a solar system becomes in a level.

use std::sync::Arc;

use orrery_component::models::{Model, Part};
use orrery_component::wanted::{bodies, find, Choices, Content, FindModel, Wanted, Worn};
use orrery_core::constants::AU_KM;
use orrery_core::model::{Facing, OwnLook, Structure};
use orrery_core::{Body, BodyId, Kind, Orbit, OrbitMode, System};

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
        seconds: 0.0,
        ..Choices::default()
    }
}

fn no_model(_: &OwnLook) -> Option<Arc<Model>> {
    None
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
    let from_star = bodies(&system, &choices(""), &no_model);
    assert_eq!(far(named(&from_star, "sun")), 0.0);
    assert!((far(named(&from_star, "home")) - AU_KM * 1000.0).abs() < 1.0);

    let from_home = bodies(&system, &choices("Home"), &no_model);
    assert_eq!(far(named(&from_home, "home")), 0.0);
    assert!((far(named(&from_home, "luna")) - 384_400_000.0).abs() < 1e-3);
}

#[test]
fn parents_come_before_their_children() {
    let order: Vec<_> = bodies(&system(), &choices(""), &no_model)
        .iter()
        .map(|body| body.id.as_str().to_owned())
        .collect();
    assert_eq!(order, ["sun", "home", "luna"]);
}

#[test]
fn an_origin_that_is_gone_falls_back_to_the_middle() {
    let all = bodies(&system(), &choices("nowhere"), &no_model);
    assert_eq!(far(named(&all, "sun")), 0.0);
}

#[test]
fn the_light_has_the_chosen_strength_at_the_middle() {
    let all = bodies(&system(), &choices("home"), &no_model);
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
    let all = bodies(&system, &choices(""), &no_model);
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
        let shown = bodies(&system, &choices, &no_model);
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
    let start = bodies(&system, &choices(""), &no_model);
    let mut later = choices("");
    later.days = 91.0;
    let later = bodies(&system, &later, &no_model);
    assert_ne!(named(&start, "home").place, named(&later, "home").place);
    for (before, after) in start.iter().zip(&later) {
        assert_eq!(
            before.look, after.look,
            "{} would be made anew",
            before.name
        );
    }
}

fn with_look(look: OwnLook) -> System {
    let mut system = system();
    let home = system.bodies.get_mut(&id("home")).expect("it is there");
    home.look = Some(look);
    system
}

/// A model of 40 m with two parts.
fn two_parts(_: &OwnLook) -> Option<Arc<Model>> {
    let part = |name: &str| Part {
        source: None,
        name: name.to_owned(),
    };
    Some(Arc::new(Model {
        half_m: 20.0,
        parts: vec![part("rock"), part("ice")],
        ..Model::default()
    }))
}

#[test]
fn a_look_replaces_the_plain_sphere() {
    let material = with_look(OwnLook {
        material_assets: vec!["Lava.material".into()],
        turn_deg: [0.0, 90.0, 0.0],
        ..OwnLook::default()
    });
    let all = bodies(&material, &choices(""), &no_model);
    let ball = named(&all, "home").look.ball.clone().expect("a ball");
    assert_eq!(ball.worn, Worn::Material("Lava.material".into()));
    assert_eq!(ball.turn_deg, [0.0, 90.0, 0.0]);

    let model = |materials: &[&str]| {
        with_look(OwnLook {
            mesh_asset: Some("Rock.mesh".into()),
            material_assets: materials.iter().map(|one| (*one).to_owned()).collect(),
            ..OwnLook::default()
        })
    };
    let worn = |system: &System| {
        let all = bodies(system, &choices(""), &two_parts);
        let ball = named(&all, "home").look.ball.clone().expect("a ball");
        let Worn::Model { materials, .. } = ball.worn else {
            panic!("it is a model");
        };
        let names = materials.into_iter();
        names
            .map(|(part, name)| (part.name, name))
            .collect::<Vec<_>>()
    };
    let pair = |part: &str, name: &str| (part.to_owned(), name.to_owned());
    assert_eq!(worn(&model(&[])), []);
    assert_eq!(worn(&model(&["A"])), [pair("rock", "A"), pair("ice", "A")]);
    assert_eq!(worn(&model(&["", "B"])), [pair("ice", "B")]);
}

#[test]
fn a_planet_file_gives_a_body_its_ground_at_its_real_size() {
    let mut system = with_look(OwnLook {
        planet_asset: Some("Home.planet".into()),
        planet_seed: 7,
        mesh_asset: Some("Rock.mesh".into()),
        ..OwnLook::default()
    });
    let worn = |system: &System, choices: &Choices| {
        let all = bodies(system, choices, &no_model);
        named(&all, "home").look.ball.clone().expect("a ball").worn
    };
    let radius_m = system.game_radius_km(&system.bodies[&id("home")]);
    let ground = Worn::Planet {
        asset: "Home.planet".into(),
        seed: 7,
        radius_m: radius_m.expect("it is solid") * 1000.0,
    };
    assert_eq!(worn(&system, &choices("")), ground);

    // Balls in the large and near view are too small for real mountains.
    let mut easy = choices("");
    easy.easy = true;
    assert_eq!(worn(&system, &easy), Worn::Plain);

    // A star has no ground, whatever the file says.
    system.bodies.get_mut(&id("home")).expect("there").kind = Kind::Star;
    assert_eq!(worn(&system, &choices("")), Worn::Plain);
}

#[test]
fn a_missing_model_leaves_a_plain_sphere() {
    let system = with_look(OwnLook {
        mesh_asset: Some("Gone.mesh".into()),
        material_assets: vec!["Lava.material".into()],
        turn_deg: [10.0, 0.0, 0.0],
        ..OwnLook::default()
    });
    let all = bodies(&system, &choices(""), &no_model);
    let ball = named(&all, "home").look.ball.clone().expect("a ball");
    assert_eq!(ball.worn, Worn::Plain);
    assert_eq!(ball.turn_deg, [0.0; 3]);
}

/// A station 400 km above HOME, in a system whose sizes are a tenth of the real ones.
fn with_station() -> System {
    let mut system = system();
    system.size_scale = 0.1;
    let mut body = Body::new(id("dock"), "Dock", Kind::Structure);
    body.parent = Some(id("home"));
    let mut orbit = Orbit::circle(6_771.0, 40.0);
    orbit.mode = OrbitMode::Held;
    body.orbit = Some(orbit);
    body.look = Some(OwnLook {
        shape: Some("ring".into()),
        ..OwnLook::default()
    });
    system.insert(body);
    system
}

#[test]
fn a_structure_keeps_its_size_and_a_chosen_length_wins() {
    let mut system = with_station();
    let half = |system: &System, model: FindModel<'_>| {
        let all = bodies(system, &choices("home"), model);
        let ball = named(&all, "dock").look.ball.clone().expect("a look");
        (ball.radius_m, ball.worn)
    };
    assert_eq!(half(&system, &no_model), (400.0, Worn::Shape("ring")));
    let dock = system.bodies.get_mut(&id("dock")).expect("it is there");
    dock.look.as_mut().expect("a look").mesh_asset = Some("Dock.mesh".into());
    assert_eq!(half(&system, &two_parts).0, 20.0);
    // The model is gone: a plain box shows that.
    assert_eq!(half(&system, &no_model).1, Worn::Shape("box"));
    let dock = system.bodies.get_mut(&id("dock")).expect("it is there");
    dock.structure = Some(Structure {
        longest_side_m: Some(90.0),
        ..Structure::default()
    });
    assert_eq!(half(&system, &two_parts).0, 45.0);
}

#[test]
fn a_turning_structure_is_never_made_anew() {
    let mut system = with_station();
    let dock = system.bodies.get_mut(&id("dock")).expect("it is there");
    dock.structure = Some(Structure {
        facing: Some(Facing::Itself),
        turn_seconds: Some(60.0),
        ..Structure::default()
    });
    let at = |seconds: f64| {
        let mut choices = choices("home");
        choices.seconds = seconds;
        named(&bodies(&system, &choices, &no_model), "dock").clone()
    };
    let (start, later) = (at(0.0), at(5.0));
    assert_eq!(start.look, later.look);
    assert_eq!(start.place, later.place);
    assert!((later.turn_deg[1] - 30.0).abs() < 1e-3, "{later:?}");
}

#[test]
fn the_light_is_right_with_a_station_in_the_middle() {
    let mut system = with_station();
    let home = system.bodies.get_mut(&id("home")).expect("it is there");
    home.orbit = Some(Orbit::circle(5.0 * AU_KM, 0.0));
    let all = bodies(&system, &choices("dock"), &no_model);
    let sun = named(&all, "sun");
    let light = sun.look.light.as_ref().expect("a star gives light");
    let strength = f64::from(light.candelas) / (far(sun) * far(sun));
    assert!((strength - 2.0).abs() < 1e-3, "{strength}");
}

#[test]
fn easy_to_see_moves_nothing_for_a_structure() {
    let mut easy = choices("");
    easy.easy = true;
    let with = bodies(&with_station(), &easy, &no_model);
    let mut system = with_station();
    system.bodies.remove(&id("dock"));
    let without = bodies(&system, &easy, &no_model);
    for body in &without {
        assert_eq!(body.place, named(&with, body.id.as_str()).place);
    }
    let radius = |name: &str| {
        let ball = named(&with, name).look.ball.as_ref().expect("a look");
        f64::from(ball.radius_m)
    };
    let apart = |one: &str, other: &str| {
        let (one, other) = (named(&with, one).place, named(&with, other).place);
        glam::DVec3::from(one).distance(other.into())
    };
    for other in ["home", "luna"] {
        assert!(apart("dock", other) > radius("dock") + radius(other));
    }
}
