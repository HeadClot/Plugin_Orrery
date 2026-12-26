//! What every body of a system should be in the level. Only numbers here: the
//! objects are made in [`crate::sync`].

use std::collections::BTreeSet;
use std::sync::Arc;

use glam::{DQuat, DVec3, EulerRot};
use orrery_core::color;
use orrery_core::constants::AU_KM;
use orrery_core::craft::{self, Craft};
use orrery_core::model::{Field, FieldShape, OwnLook};
use orrery_core::{Body, BodyId, Kind, System};

use crate::belts;
use crate::easy::{self, Easy};
use crate::models::{Model, Part};

/// Where bodies are while a level is edited, and when a game starts.
pub const TIME_ZERO: f64 = 0.0;

/// How far a star's light reaches at least, in metres.
const LEAST_REACH_M: f64 = 1.0e9;

/// The choices of the component that change what is made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Choices {
    pub origin: String,
    pub star_light: bool,
    pub light_strength: f32,
    /// How much plain bodies shine by themselves, so night sides can be seen.
    pub night_light: f32,
    /// Large and near, for looking at in the editor. See [`crate::easy`].
    pub easy: bool,
    /// How many days after time zero.
    pub days: f64,
    /// How many seconds the game has run. See [`orrery_core::facing`].
    pub seconds: f64,
    /// How many hours of their own days have gone by for planets that turn.
    /// `None`: they do not turn.
    pub turn_hours: Option<f64>,
    /// Planets that have objects of the designer's under them: they do not turn.
    pub still: BTreeSet<BodyId>,
    /// Where the camera of a running game is, in metres from the solar system's
    /// object. `None` when nothing is left out for being far.
    pub eye: Option<[f64; 3]>,
    /// Which of the bodies that may be left out are shown now.
    pub near: BTreeSet<BodyId>,
}

/// One body in the level.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub id: BodyId,
    pub name: String,
    /// Metres from the body in the middle.
    pub place: [f64; 3],
    /// How a structure and linked content are turned. Not in the look, so that
    /// turning a running level does not start it anew.
    pub turn_deg: [f32; 3],
    pub look: Look,
}

/// What is at a body. When it changes, the body is made anew.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub ball: Option<Ball>,
    pub belt: Option<Belt>,
    pub light: Option<Light>,
    pub content: Option<Content>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ball {
    /// Half the longest side of a model or a shape.
    pub radius_m: f32,
    pub color: [f32; 3],
    /// Stars shine by themselves.
    pub glows: bool,
    /// The soft glow of a body that is not a star.
    pub night: f32,
    /// How the model or the material on the sphere is turned.
    pub turn_deg: [f32; 3],
    pub worn: Worn,
}

/// What a body looks like instead of a plain sphere.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Worn {
    #[default]
    Plain,
    /// One of the shapes that come with the tool.
    Shape(&'static str),
    /// The sphere with this material.
    Material(String),
    /// The ground of a planet file. A plain sphere without the plugin that draws
    /// it.
    Planet {
        asset: String,
        seed: u32,
        /// Not shortened to 32 bits: the ground must be where the core says it is.
        radius_m: f64,
    },
    Model {
        asset: String,
        model: Arc<Model>,
        /// Metres of the model itself.
        move_m: [f64; 3],
        /// The parts that do not keep the material they came with.
        materials: Vec<(Part, String)>,
    },
}

/// Finds what is known of the model of a look. `None` when it is missing.
pub type FindModel<'a> = &'a dyn Fn(&OwnLook) -> Option<Arc<Model>>;

/// A belt, ring or cluster.
#[derive(Clone, Debug, PartialEq)]
pub struct Belt {
    pub field: Field,
    /// Its inner and outer edge as they are shown, in metres.
    pub edges_m: [f64; 2],
    pub color: [f32; 3],
    /// Whether rocks and edges are as large as in the game.
    pub is_real: bool,
}

impl Belt {
    /// Whether the same mesh does for both, larger or smaller.
    pub fn has_shape_of(&self, other: &Self) -> bool {
        let inner = |belt: &Self| belt.edges_m[0] / belt.edges_m[1];
        self.is_real == other.is_real
            && (inner(self) - inner(other)).abs() < 1.0e-9
            && self.field == other.field
    }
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

/// Every body, parents before their children. One whose model is missing stays a
/// plain sphere.
pub fn bodies(system: &System, choices: &Choices, model: FindModel<'_>) -> Vec<Wanted> {
    let Some(origin) = origin(system, &choices.origin) else {
        return Vec::new();
    };
    let easy = choices.easy.then(|| Easy::new(system));
    let place = |body: &Body, days: f64| match &easy {
        Some(easy) => Some(easy.place(&body.id)? - easy.place(&origin.id)?),
        None => system.game_position_m(&body.id, &origin.id, days),
    };
    let ordered = in_tree_order(system);
    let farthest = ordered
        .iter()
        .filter_map(|body| Some(place(body, TIME_ZERO)?.length()))
        .fold(0.0, f64::max);
    let lights = Lights::new(system, origin, choices, easy.as_ref());
    // Turning its planet moves what stands on the ground.
    let carried = |body: &Body| carried_m(system, choices, easy.as_ref(), body);
    let moved_origin = carried(origin);
    ordered
        .into_iter()
        .filter_map(|body| {
            let content = body.content.as_deref().and_then(Content::read);
            let ball = if content.is_none() {
                ball(system, body, choices.easy, model).map(|ball| Ball {
                    night: choices.night_light.max(0.0),
                    ..ball
                })
            } else {
                None
            };
            let facing = match system.stands_on(body) {
                Some(planet) => {
                    planet_turn(system, choices, planet)
                        * system.facing(body, choices.days, choices.seconds)
                }
                None if body.kind == Kind::Structure => {
                    system.facing(body, choices.days, choices.seconds)
                }
                None => planet_turn(system, choices, body),
            };
            let turn_deg = match &body.look {
                Some(look) if content.is_some() => turned_deg(facing, look.turn_deg),
                _ => turned_deg(facing, [0.0; 3]),
            };
            let at = place(body, choices.days)? + carried(body) - moved_origin;
            let too_far = match (choices.eye, system.seen_within_m(&body.id)) {
                (Some(eye), Some(within)) => {
                    // A little farther before it goes again, so that it does not flicker.
                    let slack = if choices.near.contains(&body.id) {
                        1.1
                    } else {
                        1.0
                    };
                    at.distance(DVec3::from_array(eye)) > slack * within
                }
                _ => false,
            };
            Some(Wanted {
                id: body.id.clone(),
                name: body.name.clone(),
                place: at.to_array(),
                turn_deg,
                look: Look {
                    ball: ball.filter(|_| !too_far),
                    belt: belt(system, body, easy.as_ref()),
                    light: lights.of(body, farthest),
                    content: content.filter(|_| !too_far),
                },
            })
        })
        .collect()
}

/// How a planet, moon or rock has turned.
pub fn planet_turn(system: &System, choices: &Choices, body: &Body) -> DQuat {
    match choices.turn_hours {
        Some(hours) if !choices.still.contains(&body.id) => {
            system.spin_turn(body, choices.days, hours)
        }
        _ => DQuat::IDENTITY,
    }
}

/// How far the turn of its planet has moved something that stands on the ground,
/// in metres. Nothing for everything else.
pub fn carried_m(system: &System, choices: &Choices, easy: Option<&Easy>, body: &Body) -> DVec3 {
    let Some(planet) = system.stands_on(body) else {
        return DVec3::ZERO;
    };
    let from_middle = match easy {
        Some(easy) => easy
            .place(&body.id)
            .zip(easy.place(&planet.id))
            .map(|(at, middle)| at - middle),
        None => system.game_position_m(&body.id, &planet.id, choices.days),
    };
    let from_middle = from_middle.unwrap_or_default();
    planet_turn(system, choices, planet) * from_middle - from_middle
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

/// `inner` and then `facing`, as degrees about X, Y and Z.
fn turned_deg(facing: DQuat, inner: [f64; 3]) -> [f32; 3] {
    // As it was typed: working it out again could give other numbers for the same turn.
    if facing == DQuat::IDENTITY {
        return inner.map(|part| part as f32);
    }
    let [x, y, z] = inner.map(f64::to_radians);
    let turn = facing * DQuat::from_euler(EulerRot::YXZ, y, x, z);
    let (y, x, z) = turn.to_euler(EulerRot::YXZ);
    [x, y, z].map(|part| part.to_degrees() as f32)
}

/// The look of something man-made: its model, or else a shape that comes with the
/// tool. The size scale of the system does not count: doors must fit the player.
fn structure(body: &Body, easy: bool, model: FindModel<'_>) -> Ball {
    let look = body.look.as_ref();
    let shape = look.and_then(|look| look.shape.as_deref());
    // A lost model leaves the plain box, so that it is noticed.
    let lost = look.is_some_and(|look| look.mesh_asset.is_some());
    let craft: &Craft = craft::named(if lost { "" } else { shape.unwrap_or_default() });
    let (worn, made_m) = match look.map(|look| worn(look, model)) {
        Some(Worn::Model {
            asset,
            model,
            move_m,
            materials,
        }) => {
            let made_m = 2.0 * f64::from(model.half_m);
            let worn = Worn::Model {
                asset,
                model,
                move_m,
                materials,
            };
            (worn, made_m)
        }
        _ => (Worn::Shape(craft.key), craft.made_m),
    };
    let chosen = body.structure.as_ref().and_then(|own| own.longest_side_m);
    let long_m = chosen.filter(|long| *long > 0.0).unwrap_or(made_m);
    let half_m = if easy {
        easy::STRUCTURE_M
    } else {
        0.5 * long_m
    };
    Ball {
        radius_m: half_m as f32,
        color: color::body_color(body),
        glows: false,
        night: 0.0,
        turn_deg: match look {
            Some(look) if !lost || matches!(worn, Worn::Model { .. }) => {
                look.turn_deg.map(|part| part as f32)
            }
            _ => [0.0; 3],
        },
        worn,
    }
}

fn ball(system: &System, body: &Body, easy: bool, model: FindModel<'_>) -> Option<Ball> {
    if body.kind == Kind::Structure {
        return Some(structure(body, easy, model));
    }
    let solid = body.kind.has_substance();
    let real_m = system.game_radius_km(body).filter(|_| solid)? * 1000.0;
    let radius_m = if easy { easy::radius_m(body) } else { real_m };
    let look = body.look.as_ref();
    let worn = match look {
        // The large and near view shows balls of a few metres, on which mountains
        // of their real height would be spikes.
        Some(look) if !easy => planet(body, look, real_m).unwrap_or_else(|| worn(look, model)),
        Some(look) => worn(look, model),
        None => Worn::Plain,
    };
    let turn_deg = match look {
        Some(look) if worn != Worn::Plain => look.turn_deg.map(|part| part as f32),
        _ => [0.0; 3],
    };
    (real_m > 0.0).then(|| Ball {
        radius_m: radius_m as f32,
        color: match &body.star {
            Some(star) => color::starlight(star),
            None => color::body_color(body),
        },
        glows: body.star.is_some(),
        night: 0.0,
        turn_deg,
        worn,
    })
}

/// The ground of its planet file, if it has one.
fn planet(body: &Body, look: &OwnLook, radius_m: f64) -> Option<Worn> {
    let asset = look.planet_asset.as_deref()?.trim();
    let has_ground = body.kind.can_have_ground() && !asset.is_empty();
    has_ground.then(|| Worn::Planet {
        asset: asset.to_owned(),
        seed: look.planet_seed,
        radius_m,
    })
}

fn worn(look: &OwnLook, model: FindModel<'_>) -> Worn {
    let materials: Vec<&str> = look.material_assets.iter().map(|one| one.trim()).collect();
    let asset = look.mesh_asset.as_deref().unwrap_or_default().trim();
    if asset.is_empty() {
        let first = materials.iter().find(|one| !one.is_empty());
        return first.map_or(Worn::Plain, |one| Worn::Material((*one).to_owned()));
    }
    let Some(model) = model(look) else {
        return Worn::Plain;
    };
    // One material is for the whole model, several are for one part each.
    let of_part = |index: usize| match materials.as_slice() {
        [one] => Some(*one),
        several => several.get(index).copied(),
    };
    let parts = model.parts.iter().enumerate();
    let materials = parts
        .filter_map(|(index, part)| {
            let material = of_part(index).filter(|one| !one.is_empty())?;
            Some((part.clone(), material.to_owned()))
        })
        .collect();
    Worn::Model {
        asset: asset.to_owned(),
        move_m: look.move_m,
        materials,
        model,
    }
}

/// What to show of a belt, ring or cluster. `None` for a belt as large as in the
/// game: its rocks are so far apart that nobody could see one.
fn belt(system: &System, body: &Body, easy: Option<&Easy>) -> Option<Belt> {
    let field = body.field.as_ref().filter(|field| field.outer_km > 0.0)?;
    let real = |km: f64| system.game_distance_km(km.max(0.0)) * 1000.0;
    let edges_m = match easy {
        Some(easy) => easy
            .edges
            .get(&body.id)
            .copied()
            .unwrap_or([0.0, easy::CLUSTER_M]),
        None => [field.inner_km, field.outer_km].map(real),
    };
    let is_ring = field.shape == FieldShape::Ring;
    let can_be_seen = easy.is_some() || is_ring || edges_m[1] <= belts::LARGEST_M;
    can_be_seen.then(|| Belt {
        field: field.clone(),
        edges_m,
        color: color::body_color(body),
        is_real: easy.is_none(),
    })
}

/// How the stars share the light.
struct Lights {
    /// Metres to something as far from a star as the Earth is.
    usual: f64,
    /// Candelas for a star as bright as the Sun.
    per_sun: Option<f64>,
}

impl Lights {
    /// Sets the light so that all stars together give the chosen strength at
    /// the body in the middle, also when that is a station. If it is a star or an
    /// empty place, at the Earth's distance from it.
    ///
    /// All of it as things are at time zero, so that no light changes while they
    /// move.
    fn new(system: &System, origin: &Body, choices: &Choices, easy: Option<&Easy>) -> Self {
        let usual = match easy {
            Some(_) => easy::AU_M,
            None => system.game_distance_km(AU_KM) * 1000.0,
        };
        let is_there = origin.radius_km.is_some() || origin.kind == Kind::Structure;
        let lit = origin.star.is_none() && is_there;
        let distance = |star: &Body| {
            let seen = match easy {
                Some(easy) => easy
                    .place(&star.id)
                    .zip(easy.place(&origin.id))
                    .map(|(star, origin)| star - origin),
                None => system.game_position_m(&star.id, &origin.id, TIME_ZERO),
            };
            seen.map(DVec3::length)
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
            usual,
            per_sun: on.then(|| f64::from(choices.light_strength) / total),
        }
    }

    fn of(&self, body: &Body, farthest_m: f64) -> Option<Light> {
        let star = body.star.as_ref()?;
        let candelas = self.per_sun? * star.brightness_suns;
        // Twice the farthest body from the middle reaches every other one.
        let reach = (2.0 * farthest_m).max(2.0 * self.usual).max(LEAST_REACH_M);
        (candelas > 0.0).then(|| Light {
            candelas: candelas as f32,
            reach_m: reach as f32,
            color: color::starlight(star),
        })
    }
}
