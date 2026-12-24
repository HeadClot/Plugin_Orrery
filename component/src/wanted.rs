//! What every body of a system should be in the level. Only numbers here: the
//! objects are made in [`crate::sync`].

use glam::DVec3;
use orrery_core::color;
use orrery_core::constants::AU_KM;
use orrery_core::{Body, BodyId, Kind, System};

/// Bodies are held where they are at time zero.
pub const TIME_ZERO: f64 = 0.0;

/// How far a star's light reaches at least, in metres.
const LEAST_REACH_M: f64 = 1.0e9;

/// The choices of the component that change what is made.
#[derive(Clone, Debug, PartialEq)]
pub struct Choices {
    pub origin: String,
    pub star_light: bool,
    pub light_strength: f32,
}

/// One body in the level.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub id: BodyId,
    pub name: String,
    /// Metres from the body in the middle.
    pub place: [f64; 3],
    pub look: Look,
}

/// What is at a body. When it changes, the body is made anew.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub ball: Option<Ball>,
    pub light: Option<Light>,
    pub content: Option<Content>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ball {
    pub radius_m: f32,
    pub color: [f32; 3],
    /// Stars shine by themselves.
    pub glows: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    pub candelas: f32,
    pub reach_m: f32,
    pub color: [f32; 3],
}

/// The level or class a designer linked to a body.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Level(String),
    Class(String),
}

impl Content {
    fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() {
            None
        } else if text.to_ascii_lowercase().ends_with(".level") {
            Some(Self::Level(text.to_owned()))
        } else {
            Some(Self::Class(text.to_owned()))
        }
    }
}

/// The body called `name`: by id first, then by name, whatever the capitals.
pub fn find<'a>(system: &'a System, name: &str) -> Option<&'a Body> {
    let name = name.trim();
    let same = |body: &&Body| body.name.trim().eq_ignore_ascii_case(name);
    system
        .bodies
        .values()
        .find(|body| body.id.as_str() == name)
        .or_else(|| system.bodies.values().find(same))
}

/// The body in the middle of the world: the chosen one, or else the middle of
/// the system.
pub fn origin<'a>(system: &'a System, chosen: &str) -> Option<&'a Body> {
    let middle = || system.children(None).into_iter().next();
    if chosen.trim().is_empty() {
        middle()
    } else {
        find(system, chosen).or_else(middle)
    }
}

/// Every body, parents before their children.
pub fn bodies(system: &System, choices: &Choices) -> Vec<Wanted> {
    let Some(origin) = origin(system, &choices.origin) else {
        return Vec::new();
    };
    let place = |body: &Body| system.game_position_m(&body.id, &origin.id, TIME_ZERO);
    let ordered = in_tree_order(system);
    let farthest = ordered
        .iter()
        .filter_map(|body| Some(place(body)?.length()))
        .fold(0.0, f64::max);
    let lights = Lights::new(system, origin, choices);
    ordered
        .into_iter()
        .filter_map(|body| {
            let content = body.content.as_deref().and_then(Content::read);
            let ball = if content.is_none() {
                ball(system, body)
            } else {
                None
            };
            Some(Wanted {
                id: body.id.clone(),
                name: body.name.clone(),
                place: place(body)?.to_array(),
                look: Look {
                    ball,
                    light: lights.of(body, farthest),
                    content,
                },
            })
        })
        .collect()
}

/// A body whose parents go round in a circle is never reached, so it is left out.
fn in_tree_order(system: &System) -> Vec<&Body> {
    let mut ordered = Vec::with_capacity(system.bodies.len());
    let mut waiting = system.children(None);
    waiting.reverse();
    while let Some(body) = waiting.pop() {
        ordered.push(body);
        let mut children = system.children(Some(&body.id));
        children.reverse();
        waiting.extend(children);
    }
    ordered
}

fn ball(system: &System, body: &Body) -> Option<Ball> {
    let solid = matches!(
        body.kind,
        Kind::Star | Kind::Planet | Kind::Moon | Kind::Asteroid | Kind::Comet
    );
    let radius_m = system.game_radius_km(body).filter(|_| solid)? * 1000.0;
    (radius_m > 0.0).then(|| Ball {
        radius_m: radius_m as f32,
        color: match &body.star {
            Some(star) => color::starlight(star),
            None => color::body_color(body),
        },
        glows: body.star.is_some(),
    })
}

/// How the stars share the light.
struct Lights<'a> {
    system: &'a System,
    /// Candelas for a star as bright as the Sun.
    per_sun: Option<f64>,
}

impl<'a> Lights<'a> {
    /// Sets the light so that all stars together give the chosen strength at
    /// the body in the middle. If that is a star or an empty place, at the
    /// Earth's distance from it.
    fn new(system: &'a System, origin: &Body, choices: &Choices) -> Self {
        let usual = system.game_distance_km(AU_KM) * 1000.0;
        let lit = origin.star.is_none() && origin.radius_km.is_some();
        let distance = |star: &Body| {
            let real = system.game_position_m(&star.id, &origin.id, TIME_ZERO);
            real.map(DVec3::length)
                .filter(|metres| lit && *metres > 0.0)
                .unwrap_or(usual)
        };
        let total: f64 = system
            .bodies
            .values()
            .filter_map(|body| {
                let suns = body.star.as_ref()?.brightness_suns.max(0.0);
                Some(suns / (distance(body) * distance(body)))
            })
            .sum();
        let on = choices.star_light && choices.light_strength > 0.0 && total > 0.0;
        Self {
            system,
            per_sun: on.then(|| f64::from(choices.light_strength) / total),
        }
    }

    fn of(&self, body: &Body, farthest_m: f64) -> Option<Light> {
        let star = body.star.as_ref()?;
        let candelas = self.per_sun? * star.brightness_suns;
        let usual = self.system.game_distance_km(AU_KM) * 1000.0;
        // Twice the farthest body from the middle reaches every other one.
        let reach = (2.0 * farthest_m).max(2.0 * usual).max(LEAST_REACH_M);
        (candelas > 0.0).then(|| Light {
            candelas: candelas as f32,
            reach_m: reach as f32,
            color: color::starlight(star),
        })
    }
}
