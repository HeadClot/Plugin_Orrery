//! Where every body is at one moment, and the curves of the "Spread out" view.
//!
//! In that view each parent squeezes the distances of its children with a
//! logarithm. Everything a planet can hold on to is drawn inside a circle that
//! fits between its neighbours, so its moons are always readable.

use glam::DVec3;
use orrery_core::constants::AU_KM;
use orrery_core::model::{Field, FieldShape};
use orrery_core::{Body, BodyId, Kind, Orbit, OrbitMode, System};
use std::collections::BTreeMap;

/// The most rocks drawn for one belt.
const MOST_ROCKS: u64 = 2000;
/// Parents above parents. A damaged file can have a loop.
const DEEPEST: usize = 64;

/// The core's place as the map's: Z up.
pub fn map_axes(place: DVec3) -> DVec3 {
    DVec3::new(place.x, -place.z, place.y)
}

/// How one parent squeezes the distances of its children.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Curve {
    /// Distances well below this keep their proportions.
    start_km: f64,
    size_km: f64,
}

impl Curve {
    fn squeeze(&self, km: f64) -> f64 {
        self.size_km * (km / self.start_km).ln_1p()
    }

    fn undo(&self, map_km: f64) -> f64 {
        self.start_km * (map_km / self.size_km).exp_m1()
    }
}

/// How near to its parent and how far from it a body gets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub inner_km: f64,
    pub average_km: f64,
    pub outer_km: f64,
}

impl Reach {
    pub fn of(body: &Body) -> Self {
        let orbit = body.orbit.as_ref();
        let mut reach = match orbit {
            None => Self::at(0.0),
            Some(orbit) if orbit.mode == OrbitMode::Fixed => {
                Self::at(DVec3::from_array(orbit.fixed_position_km.unwrap_or_default()).length())
            }
            Some(orbit) => Self {
                inner_km: orbit.closest_km().max(0.0),
                average_km: orbit.average_distance_km.max(0.0),
                outer_km: orbit.farthest_km().max(0.0),
            },
        };
        if let Some(field) = &body.field {
            if orbit.is_none() && field.shape != FieldShape::Cluster {
                reach = Self {
                    inner_km: field.inner_km,
                    average_km: 0.5 * (field.inner_km + field.outer_km),
                    outer_km: field.outer_km,
                };
            } else {
                reach.inner_km = (reach.inner_km - field.outer_km).max(0.0);
                reach.outer_km += field.outer_km;
            }
        }
        reach
    }

    fn at(km: f64) -> Self {
        Self {
            inner_km: km,
            average_km: km,
            outer_km: km,
        }
    }
}

/// How far a body can hold on to moons (its Hill radius). `None` for a body
/// that goes round nothing: it holds everything.
pub fn hold_distance_km(system: &System, body: &Body) -> Option<f64> {
    let parent = system.body(body.parent.as_ref()?)?;
    let own = system.mass_kg(body);
    let both = own + system.mass_kg(parent);
    if both <= 0.0 {
        return Some(0.0);
    }
    Some(Reach::of(body).inner_km * (own / (3.0 * both)).cbrt())
}

/// Every place at one moment, in map axes, and the curves that squeeze them.
/// Make a new one when the system or the time changes.
#[derive(Clone, Debug)]
pub struct Chart {
    /// The body everything goes round.
    root: Option<BodyId>,
    /// Where each body is beside its parent, unsqueezed.
    beside: BTreeMap<BodyId, DVec3>,
    children: BTreeMap<BodyId, Vec<BodyId>>,
    curves: BTreeMap<BodyId, Option<Curve>>,
    /// Some rocks of each field, beside the field's middle.
    rocks: BTreeMap<BodyId, Vec<DVec3>>,
}

impl Chart {
    /// The chart of `system`, `days` after time zero.
    pub fn new(system: &System, days: f64) -> Self {
        let mut children: BTreeMap<BodyId, Vec<BodyId>> = BTreeMap::new();
        for body in system.bodies.values() {
            if let Some(parent) = &body.parent {
                children
                    .entry(parent.clone())
                    .or_default()
                    .push(body.id.clone());
            }
        }
        let beside = system
            .bodies
            .values()
            .map(|body| {
                let place = system.state_beside_parent(body, days).position_km;
                (body.id.clone(), map_axes(place))
            })
            .collect();
        let mut chart = Self {
            root: root(system),
            beside,
            children,
            curves: BTreeMap::new(),
            rocks: BTreeMap::new(),
        };
        for body in system.bodies.values() {
            chart.add_curve(system, body, 0);
            if let Some(field) = &body.field {
                let rocks = rocks(system, body, field, days);
                chart.rocks.insert(body.id.clone(), rocks);
            }
        }
        chart
    }

    pub fn root(&self) -> Option<&BodyId> {
        self.root.as_ref()
    }

    pub fn children(&self, parent: &BodyId) -> &[BodyId] {
        self.children.get(parent).map_or(&[], Vec::as_slice)
    }

    /// Where a body is beside its parent, unsqueezed.
    pub fn beside(&self, id: &BodyId) -> DVec3 {
        self.beside.get(id).copied().unwrap_or_default()
    }

    pub fn rocks(&self, field: &BodyId) -> &[DVec3] {
        self.rocks.get(field).map_or(&[], Vec::as_slice)
    }

    /// How long `km` from `parent` is on the map. `spread` goes from 0, true
    /// scale, to 1, spread out.
    pub fn shown_km(&self, parent: Option<&BodyId>, km: f64, spread: f64) -> f64 {
        match self.curve(parent) {
            Some(curve) if spread > 0.0 => km + (curve.squeeze(km) - km) * spread,
            _ => km,
        }
    }

    /// The other way: the real distance that is drawn `map_km` from `parent`.
    /// Between the two views, the nearest one's answer.
    pub fn real_km(&self, parent: Option<&BodyId>, map_km: f64, spread: f64) -> f64 {
        match self.curve(parent) {
            Some(curve) if spread >= 0.5 => curve.undo(map_km),
            _ => map_km,
        }
    }

    /// A place beside `parent`, squeezed towards it.
    pub fn squeezed(&self, parent: Option<&BodyId>, place: DVec3, spread: f64) -> DVec3 {
        let km = place.length();
        if spread <= 0.0 || km <= 0.0 {
            return place;
        }
        place * (self.shown_km(parent, km, spread) / km)
    }

    /// Where `of` is drawn, seen from `from`. Only the orbits below the first
    /// parent they share are added up, so a moon beside its planet stays sharp
    /// however far out the planet is.
    pub fn seen_from(&self, system: &System, of: &BodyId, from: &BodyId, spread: f64) -> DVec3 {
        let chain = |id: &BodyId| -> Vec<BodyId> {
            let above = system.ancestors(id).into_iter().map(|body| body.id.clone());
            std::iter::once(id.clone()).chain(above).collect()
        };
        let (up, down) = (chain(of), chain(from));
        let shared = up.iter().find(|id| down.contains(id));
        let add = |chain: &[BodyId]| -> DVec3 {
            chain
                .iter()
                .take_while(|id| Some(*id) != shared)
                .filter_map(|id| {
                    let parent = system.body(id)?.parent.as_ref();
                    let place = self.beside.get(id).copied()?;
                    Some(self.squeezed(parent, place, spread))
                })
                .sum()
        };
        add(&up) - add(&down)
    }

    fn curve(&self, parent: Option<&BodyId>) -> Option<Curve> {
        *self.curves.get(parent?)?
    }

    /// Works out the curve of `body`, and first its parent's: it must fit there.
    fn add_curve(&mut self, system: &System, body: &Body, depth: usize) {
        if self.curves.contains_key(&body.id) || depth > DEEPEST {
            return;
        }
        let parent = body.parent.as_ref().and_then(|parent| system.body(parent));
        if let Some(parent) = parent {
            self.add_curve(system, parent, depth + 1);
        }
        let around: Vec<Reach> = self.reaches(system, &body.id);
        let near = around
            .iter()
            .map(|reach| reach.inner_km)
            .fold(f64::INFINITY, f64::min);
        let near = if near.is_finite() { near } else { 0.0 };
        let curve = match hold_distance_km(system, body) {
            None => {
                let far = around
                    .iter()
                    .map(|reach| reach.outer_km)
                    .fold(0.0, f64::max);
                let far = if far > 0.0 { far } else { AU_KM };
                let near = if near > 0.0 { near } else { far * 0.3 };
                let start_km = (near * 0.6).max(far * 1e-4);
                Curve {
                    start_km,
                    size_km: far / (far / start_km).ln_1p(),
                }
            }
            Some(hold) => {
                let near = if near > 0.0 { near * 0.5 } else { hold * 0.05 };
                let start_km = near.min(hold * 0.5).max(hold * 1e-4);
                Curve {
                    start_km,
                    size_km: 0.4 * self.room_km(system, body) / (hold / start_km).ln_1p(),
                }
            }
        };
        let usable = |km: f64| km.is_finite() && km > 0.0;
        let curve = Some(curve).filter(|c| usable(c.start_km) && usable(c.size_km));
        self.curves.insert(body.id.clone(), curve);
    }

    fn reaches(&self, system: &System, parent: &BodyId) -> Vec<Reach> {
        let children = self.children(parent).iter();
        children
            .filter_map(|id| system.body(id))
            .map(Reach::of)
            .collect()
    }

    /// The gap on the map between `body` and its nearest neighbour.
    fn room_km(&self, system: &System, body: &Body) -> f64 {
        let parent = body.parent.as_ref();
        let at = |body: &Body| self.shown_km(parent, Reach::of(body).average_km, 1.0);
        let here = at(body);
        parent
            .map_or(&[][..], |parent| self.children(parent))
            .iter()
            .filter(|id| **id != body.id)
            .filter_map(|id| system.body(id))
            .filter(|other| other.kind != Kind::Field && other.pair_with.is_none())
            .map(|other| (at(other) - here).abs())
            .filter(|gap| *gap > here * 0.02)
            .fold(here * 0.8, f64::min)
    }
}

/// The body in the middle: the heaviest one that goes round nothing.
fn root(system: &System) -> Option<BodyId> {
    let weight = |body: &&Body| (body.parent.is_none(), system.mass_kg(body));
    system
        .bodies
        .values()
        .max_by(|a, b| {
            let (a, b) = (weight(a), weight(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        })
        .map(|body| body.id.clone())
}

fn rocks(system: &System, body: &Body, field: &Field, days: f64) -> Vec<DVec3> {
    let parent = body.parent.as_ref().and_then(|parent| system.body(parent));
    let mass = parent.map_or(0.0, |parent| system.mass_kg(parent));
    let count = MOST_ROCKS.min(150 + field.amount / 12) as usize;
    field
        .sample(count)
        .iter()
        .map(|rock| map_axes(field.rock_position_km(rock, mass, days)))
        .collect()
}

/// Two directions of length one that span the plane of an orbit, in map axes:
/// towards the closest point, and a quarter turn further along.
pub fn orbit_directions(orbit: &Orbit) -> (DVec3, DVec3) {
    let (towards, along) = orbit.directions();
    (map_axes(towards), map_axes(along))
}

/// The same for the plane of a belt, ring or cluster.
pub fn field_directions(field: &Field) -> (DVec3, DVec3) {
    let mut plane = Orbit::circle(1.0, 0.0);
    plane.tilt_deg = field.tilt_deg;
    plane.tilt_direction_deg = field.tilt_direction_deg;
    orbit_directions(&plane)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halcyon() -> System {
        let text = include_str!("../../samples/halcyon.starsystem");
        orrery_core::from_text(text).unwrap().system
    }

    #[test]
    fn a_squeezed_distance_comes_back() {
        let system = halcyon();
        let chart = Chart::new(&system, 0.0);
        for body in system.bodies.values() {
            let reach = Reach::of(body);
            let parent = body.parent.as_ref();
            for km in [reach.inner_km, reach.average_km, reach.outer_km] {
                let back = chart.real_km(parent, chart.shown_km(parent, km, 1.0), 1.0);
                assert!((back - km).abs() <= 1e-9 * km, "{}: {km} {back}", body.name);
            }
        }
    }

    #[test]
    fn a_planet_with_its_moons_fits_between_its_neighbours() {
        let system = halcyon();
        let chart = Chart::new(&system, 0.0);
        for body in system.bodies.values().filter(|b| b.kind == Kind::Planet) {
            let hold = hold_distance_km(&system, body).unwrap();
            let circle = chart.shown_km(Some(&body.id), hold, 1.0);
            assert!(
                circle <= 0.41 * chart.room_km(&system, body),
                "{}",
                body.name
            );
        }
    }

    #[test]
    fn a_file_with_a_loop_still_gives_a_chart() {
        let text = r#"{ "format": 1, "name": "Knot", "bodies": [
            { "id": "a", "name": "A", "kind": "moon", "parent": "b" },
            { "id": "b", "name": "B", "kind": "moon", "parent": "a" }
        ] }"#;
        let system = orrery_core::from_text(text).unwrap().system;
        let chart = Chart::new(&system, 0.0);
        let (a, b) = (BodyId::new("a"), BodyId::new("b"));
        assert!(chart.seen_from(&system, &a, &b, 1.0).is_finite());
        assert!(chart.root().is_some());
    }
}
