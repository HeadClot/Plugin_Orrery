//! "Easy to see": sizes and distances for looking at a system while editing. Real
//! planets are specks in an empty level. Here they are large and near, everything
//! keeps its order and its direction, and nothing touches anything else.
//!
//! Only the editor shows this. The game always has the real sizes and places.

use std::collections::{BTreeMap, BTreeSet};

use glam::DVec3;
use orrery_core::constants::AU_KM;
use orrery_core::model::FieldShape;
use orrery_core::{Body, BodyId, Kind, System};

use crate::wanted::TIME_ZERO;

/// Metres from a star to something as far away as the Earth is from the Sun.
pub const AU_M: f64 = 600.0;
/// Metres for a planet as large as the Earth.
const EARTH_M: f64 = 50.0;
const EARTH_KM: f64 = 6371.0;
/// Metres from the middle of a cluster of rocks to its outermost one.
pub const CLUSTER_M: f64 = 40.0;
/// Metres from the middle of a structure to the end of its longest side: small, but
/// large enough to click.
pub const STRUCTURE_M: f64 = 4.0;
/// How much of the difference in size is left. 1 would be all of it.
const SIZE_LEFT: f64 = 0.36;
/// The smallest and largest sphere, in metres.
const RADIUS: [f64; 2] = [4.0, 110.0];
/// Free space between two neighbours, as a share of the sphere in the middle.
const GAP: f64 = 0.25;

/// Where everything is, and how large.
pub struct Easy {
    /// Metres from the middle of the system.
    places: BTreeMap<BodyId, DVec3>,
    /// The inner and outer edge of each belt and ring, in metres.
    pub edges: BTreeMap<BodyId, [f64; 2]>,
}

/// The radius of a body's sphere, in metres.
pub fn radius_m(body: &Body) -> f64 {
    let km = body.radius_km.unwrap_or(0.0).max(0.0);
    (EARTH_M * (km / EARTH_KM).powf(SIZE_LEFT)).clamp(RADIUS[0], RADIUS[1])
}

impl Easy {
    pub fn new(system: &System) -> Self {
        let mut easy = Self {
            places: BTreeMap::new(),
            edges: BTreeMap::new(),
        };
        let mut seen = BTreeSet::new();
        for root in system.children(None) {
            let mut around = Vec::new();
            easy.lay_out(system, root, &mut around, &mut seen);
            easy.places.insert(root.id.clone(), DVec3::ZERO);
            for (id, place) in around {
                easy.places.insert(id, place);
            }
        }
        easy.place_structures(system);
        easy
    }

    /// Puts structures close to what they go round, in the room that is left free
    /// before its nearest moon. They come after everything else, so that they push
    /// nothing outwards.
    fn place_structures(&mut self, system: &System) {
        let structures = system.bodies.values();
        for body in structures.filter(|body| body.kind == Kind::Structure) {
            let parent = body.parent.as_ref().and_then(|id| system.body(id));
            let Some((parent, middle)) =
                parent.and_then(|parent| Some((parent, self.place(&parent.id)?)))
            else {
                // A structure in the middle of everything.
                self.places.entry(body.id.clone()).or_insert(DVec3::ZERO);
                continue;
            };
            let own = parent.radius_km.map_or(0.0, |_| radius_m(parent));
            // On the ground: on the easy sphere, at the same place.
            if let Some((place, radius)) = system.ground_offset_km(body).zip(parent.radius_km) {
                let place = middle + place / radius * own;
                self.places.insert(body.id.clone(), place);
                continue;
            }
            let near = own + 0.5 * GAP * own.max(EARTH_M);
            let far = near.max(wished_m(parent, body));
            let place = middle + direction(system, parent, body) * far;
            self.places.insert(body.id.clone(), place);
        }
    }

    /// Metres from the middle of the system.
    pub fn place(&self, body: &BodyId) -> Option<DVec3> {
        self.places.get(body).copied()
    }

    /// Finds a place beside `middle` for everything below it, nearest first, and
    /// adds it to `placed`. Returns how far that reaches from `middle`.
    fn lay_out(
        &mut self,
        system: &System,
        middle: &Body,
        placed: &mut Vec<(BodyId, DVec3)>,
        seen: &mut BTreeSet<BodyId>,
    ) -> f64 {
        // A damaged file can have a loop.
        if !seen.insert(middle.id.clone()) {
            return 0.0;
        }
        let own = if middle.radius_km.is_some() {
            radius_m(middle)
        } else {
            0.0
        };
        let gap = GAP * own.max(EARTH_M);
        let mut children = system.children(Some(&middle.id));
        children.retain(|child| child.kind != Kind::Structure);
        children.sort_by(|a, b| distance_km(a).total_cmp(&distance_km(b)));
        // How far out there is something already.
        let mut taken = own;
        for child in children {
            let wished = wished_m(middle, child);
            if let Some(field) = child
                .field
                .as_ref()
                .filter(|f| f.shape != FieldShape::Cluster)
            {
                // As wide as in reality, compared with how far out it is.
                let share = (field.inner_km / field.outer_km.max(1.0)).clamp(0.2, 0.95);
                let inner = wished.max(taken + gap);
                let width = (inner / share - inner).min(4.0 * EARTH_M).max(gap);
                self.edges.insert(child.id.clone(), [inner, inner + width]);
                placed.push((child.id.clone(), DVec3::ZERO));
                taken = inner + width;
                continue;
            }
            let mut below = Vec::new();
            let reach = self.lay_out(system, child, &mut below, seen);
            let far = wished.max(taken + gap + reach);
            let place = direction(system, middle, child) * far;
            placed.push((child.id.clone(), place));
            placed.extend(below.into_iter().map(|(id, beside)| (id, place + beside)));
            taken = far + reach;
        }
        taken
    }
}

/// How far out a body really is.
fn distance_km(body: &Body) -> f64 {
    let field = body.field.as_ref().map(|field| field.inner_km);
    let orbit = body.orbit.as_ref().map(|orbit| orbit.average_distance_km);
    orbit.or(field).unwrap_or(0.0)
}

/// Where `child` would be if nothing were in the way. Moons are only kept clear of
/// each other: next to the distance of a planet, theirs is nothing.
fn wished_m(middle: &Body, child: &Body) -> f64 {
    if middle.star.is_some() || middle.parent.is_none() {
        AU_M * (distance_km(child) / AU_KM).max(0.0).sqrt()
    } else {
        0.0
    }
}

fn direction(system: &System, middle: &Body, child: &Body) -> DVec3 {
    let real = system.game_position_m(&child.id, &middle.id, TIME_ZERO);
    real.unwrap_or(DVec3::X).normalize_or(DVec3::X)
}
