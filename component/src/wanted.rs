//! What every body of a system should be in the level. Only numbers here: the
//! objects are made in [`crate::sync`].

use std::sync::Arc;

use glam::DVec3;
use orrery_core::color;
use orrery_core::constants::AU_KM;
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
#[derive(Clone, Debug, PartialEq)]
pub struct Choices {
    pub origin: String,
    pub star_light: bool,
    pub light_strength: f32,
    /// Large and near, for looking at in the editor. See [`crate::easy`].
    pub easy: bool,
    /// How many days after time zero.
    pub days: f64,
}

/// One body in the level.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub id: BodyId,
    pub name: String,
    /// Metres from the body in the middle.
    pub place: [f64; 3],
    /// How linked content is turned. Not in the look, so that turning a running
    /// level does not start it anew.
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
    pub radius_m: f32,
    pub color: [f32; 3],
    /// Stars shine by themselves.
    pub glows: bool,
    /// How the model or the material on the sphere is turned.
    pub turn_deg: [f32; 3],
    pub worn: Worn,
}

/// What a body looks like instead of a plain sphere.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Worn {
    #[default]
    Plain,
    /// The sphere with this material.
    Material(String),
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
    ordered
        .into_iter()
        .filter_map(|body| {
            let content = body.content.as_deref().and_then(Content::read);
            let ball = if content.is_none() {
                ball(system, body, choices.easy, model)
            } else {
                None
            };
            let turn_deg = match &body.look {
                Some(look) if content.is_some() => look.turn_deg.map(|part| part as f32),
                _ => [0.0; 3],
            };
            Some(Wanted {
                id: body.id.clone(),
                name: body.name.clone(),
                place: place(body, choices.days)?.to_array(),
                turn_deg,
                look: Look {
                    ball,
                    belt: belt(system, body, easy.as_ref()),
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

fn ball(system: &System, body: &Body, easy: bool, model: FindModel<'_>) -> Option<Ball> {
    let solid = matches!(
        body.kind,
        Kind::Star | Kind::Planet | Kind::Moon | Kind::Asteroid | Kind::Comet
    );
    let real_m = system.game_radius_km(body).filter(|_| solid)? * 1000.0;
    let radius_m = if easy { easy::radius_m(body) } else { real_m };
    let look = body.look.as_ref();
    let worn = look.map_or(Worn::Plain, |look| worn(look, model));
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
        turn_deg,
        worn,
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
    /// the body in the middle. If that is a star or an empty place, at the
    /// Earth's distance from it.
    ///
    /// All of it as things are at time zero, so that no light changes while they
    /// move.
    fn new(system: &System, origin: &Body, choices: &Choices, easy: Option<&Easy>) -> Self {
        let usual = match easy {
            Some(_) => easy::AU_M,
            None => system.game_distance_km(AU_KM) * 1000.0,
        };
        let lit = origin.star.is_none() && origin.radius_km.is_some();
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
