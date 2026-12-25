//! New planets and moons from a seed. The same seed and settings always give the
//! same bodies, on every computer: all random numbers come from [`Random`], all
//! other maths from `libm`, and every number is rounded before it is kept.
//!
//! What the designer locked stays:
//!
//! - A locked body stays as it is, with everything it goes round and everything
//!   that goes round it, up to the body that is filled.
//! - A body with locked values keeps those, its name and its notes. The rest of it
//!   is made again.
//!
//! - `recipes`: what suits a place.
//! - `keep`: what stays.

mod keep;
mod recipes;
#[cfg(test)]
mod tests;

pub use recipes::Style;

use crate::checks::{is_well_placed, place_near};
use crate::edits::fill::brightness;
use crate::edits::{add, names, parent::can_hold, room};
use crate::fields::round_to;
use crate::presets;
use keep::{clear, renew, Aside};
use orrery_core::constants::AU_KM;
use orrery_core::{Body, BodyId, Kind, Random, System};

/// The most planets, or moons of one planet, at once.
pub const MOST: usize = 12;
/// The star of a system that has none.
const USUAL_STAR: &str = "Yellow star";
/// A moon has at most this share of the mass of its planet.
const MOON_SHARE: f64 = 1.0 / 60.0;
/// The digits that are kept of a size, mass or distance.
const DIGITS: usize = 4;

/// What "Generate" is asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Generate {
    /// Only what goes round this body. `None` is the whole system.
    pub parent: Option<BodyId>,
    /// The preset for the star in the middle. `None` keeps the one that is there.
    pub star: Option<String>,
    /// How many planets there are in the end, or moons round a planet.
    pub count: usize,
    pub style: Style,
    pub seed: u64,
}

/// What came out of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Made {
    /// The body that the new ones go round.
    pub middle: BodyId,
    /// How many planets there are now, or moons round a planet.
    pub count: usize,
    /// Planets there was no room for.
    pub left_out: usize,
}

impl Generate {
    /// Settings to start from.
    pub fn new(system: &System, parent: Option<BodyId>, seed: u64) -> Self {
        let mut new = Self {
            parent,
            star: None,
            count: 8,
            style: Style::LikeOurs,
            seed,
        };
        if new.makes_moons(system) {
            new.count = 4;
        }
        new
    }

    /// The body that is filled. `None` in an empty system.
    pub fn middle<'a>(&self, system: &'a System) -> Option<&'a Body> {
        match &self.parent {
            Some(parent) => system.body(parent),
            None => system
                .children(None)
                .into_iter()
                .max_by(|a, b| system.mass_kg(a).total_cmp(&system.mass_kg(b))),
        }
    }

    /// Whether moons are made, and not planets.
    pub fn makes_moons(&self, system: &System) -> bool {
        let middle = self.middle(system);
        middle.is_some_and(|middle| is_ground(&middle.kind))
    }

    /// Whether another star can be chosen: not for one body, a pair or a locked
    /// star.
    pub fn can_change_star(&self, system: &System) -> bool {
        self.parent.is_none()
            && self
                .middle(system)
                .is_none_or(|middle| middle.kind == Kind::Star && !middle.locked)
    }

    /// How many bodies will be replaced, and how many stay as they are, without the
    /// one in the middle.
    pub fn replaces(&self, system: &System) -> (usize, usize) {
        let Some(middle) = self.middle(system).map(|middle| middle.id.clone()) else {
            return (0, 0);
        };
        let below = room::with_everything_below(system, &middle).len();
        let mut left = system.clone();
        clear(&mut left, &middle, &mut Aside::new());
        let stay = room::with_everything_below(&left, &middle).len();
        (below - stay, stay - 1)
    }

    /// The structures that go when bodies are made. Somebody put them there by hand.
    pub fn replaced_structures(&self, system: &System) -> Vec<BodyId> {
        let Some(middle) = self.middle(system).map(|middle| middle.id.clone()) else {
            return Vec::new();
        };
        let mut left = system.clone();
        clear(&mut left, &middle, &mut Aside::new());
        let bodies = system.bodies.values();
        let gone =
            bodies.filter(|body| body.kind == Kind::Structure && left.body(&body.id).is_none());
        gone.map(|body| body.id.clone()).collect()
    }

    /// Makes the bodies. `None`, with nothing changed, when nothing can go round
    /// the body that was asked for.
    pub fn apply(&self, system: &mut System) -> Option<Made> {
        let middle = match self.middle(system) {
            Some(middle) => can_hold(middle, &Kind::Planet).then(|| middle.id.clone())?,
            None => self.first_star(system)?,
        };
        if self.can_change_star(system) {
            let star = self.star.as_deref().and_then(presets::named);
            let old = system.body(&middle).cloned();
            if let (Some(star), Some(old)) = (star, old) {
                let new = renew(system, &old, star.body.clone());
                system.insert(new);
            }
        }
        let mut maker = Maker {
            system,
            style: self.style,
            aside: Aside::new(),
        };
        let count = self.count.min(MOST);
        let mut random = Random::new(self.seed);
        let made = if is_ground(&maker.system.body(&middle)?.kind) {
            maker.moons(&middle, count, &mut random)
        } else {
            maker.planets(&middle, count, &mut random)
        };
        // All of them had their turn, unless a preset is missing.
        for body in std::mem::take(&mut maker.aside).into_values() {
            maker.system.insert(body);
        }
        Some(Made {
            middle,
            count: made,
            left_out: count.saturating_sub(made),
        })
    }

    /// Puts a star in the middle of an empty system.
    fn first_star(&self, system: &mut System) -> Option<BodyId> {
        let preset = presets::named(self.star.as_deref().unwrap_or(USUAL_STAR))?;
        let mut star = preset.body.clone();
        // Numbers of its own, so the planets do not depend on whether it was there.
        star.id = system.free_id(&mut Random::new(!self.seed));
        star.name = names::free_name(system, &preset.name, &star.kind, None);
        star.parent = None;
        star.orbit = None;
        star.order = room::next_order(system);
        let id = star.id.clone();
        system.insert(star);
        Some(id)
    }
}

/// What moons go round.
fn is_ground(kind: &Kind) -> bool {
    kind.has_ground()
}

struct Maker<'a> {
    system: &'a mut System,
    style: Style,
    /// What is still to be made again.
    aside: Aside,
}

impl Maker<'_> {
    /// Planets round a star or a pair, each with its moons. Returns how many go
    /// round it now.
    fn planets(&mut self, middle: &BodyId, count: usize, random: &mut Random) -> usize {
        let kept = clear(self.system, middle, &mut self.aside);
        // How far out it is as warm as 1 AU from the Sun.
        let warm_km = AU_KM * brightness(self.system).sqrt();
        let [from, to] = self.style.reach().map(|part| part * warm_km);
        let rungs = self.rungs(from, to, count.max(kept.count()), random);
        let bodies = self.around(middle, &kept, rungs, random, |maker, km, random| {
            let preset = maker.style.planet(km / warm_km, random);
            presets::named(preset).map(|preset| vary(preset.body.clone(), 1.0, random))
        });
        for (planet, mut random) in bodies.made {
            let km = self.average_km(&planet);
            self.moons_of_planet(&planet, km / warm_km, &mut random);
        }
        if random.unit() < self.style.belts() {
            self.belt(middle, random);
        }
        bodies.count
    }

    /// As many moons as suit a planet, and sometimes a ring.
    fn moons_of_planet(&mut self, planet: &BodyId, warmth: f64, random: &mut Random) {
        let Some(body) = self.system.body(planet) else {
            return;
        };
        let (mass, radius) = (self.system.mass_kg(body), body.radius_km.unwrap_or(0.0));
        let count = self.style.moons(mass, warmth, random);
        self.moons(planet, count, random);
        if mass > recipes::GIANT_KG && random.unit() < 0.35 {
            self.extra("Planet ring", planet, 1.7 * radius, random);
        }
    }

    /// Moons round a planet. Returns how many go round it now.
    fn moons(&mut self, planet: &BodyId, count: usize, random: &mut Random) -> usize {
        let kept = clear(self.system, planet, &mut self.aside);
        let Some(body) = self.system.body(planet) else {
            return 0;
        };
        let most_kg = MOON_SHARE * self.system.mass_kg(body);
        let from = 5.0 * body.radius_km.unwrap_or(0.0);
        let safe = room::safe_distance_km(self.system, body, false);
        let to = safe.map_or(20.0 * from, |safe| 0.7 * safe);
        // What stays gets a place too, however little room there is.
        let rungs = if to > from || kept.count() > 0 {
            self.rungs(from, to.max(from), count.max(kept.count()), random)
        } else {
            Vec::new()
        };
        let cold = self.is_cold(planet);
        let bodies = self.around(planet, &kept, rungs, random, |_, _, random| {
            let body = presets::named(recipes::moon(cold, random))?.body.clone();
            let mass = body.mass_kg.filter(|mass| *mass > 0.0)?;
            // Small planets have small moons.
            let size = libm::cbrt(most_kg / mass).min(1.0);
            Some(vary(body, size, random))
        });
        // Moons get no moons of their own, but some may have to stay.
        for (moon, mut random) in bodies.made {
            self.moons(&moon, 0, &mut random);
        }
        bodies.count
    }

    /// Whether ice lasts there.
    fn is_cold(&self, planet: &BodyId) -> bool {
        // A moon of a moon is as far from the star as its planet.
        let mut way: Vec<&Body> = self.system.ancestors(planet);
        way.extend(self.system.body(planet));
        let planet = way.into_iter().find(|body| {
            let above = body.parent.as_ref().and_then(|id| self.system.body(id));
            is_ground(&body.kind) && above.is_none_or(|above| !is_ground(&above.kind))
        });
        let km = planet.map_or(0.0, |planet| self.average_km(&planet.id));
        km > recipes::FROST * AU_KM * brightness(self.system).sqrt()
    }

    fn average_km(&self, id: &BodyId) -> f64 {
        let body = self.system.body(id);
        body.map_or(0.0, |body| crate::chart::Reach::of(body).average_km)
    }

    /// Distances for `count` bodies, each farther than the last by about the same
    /// ratio, as in real systems.
    fn rungs(&self, from: f64, to: f64, count: usize, random: &mut Random) -> Vec<f64> {
        let gaps = count.max(2) as f64 - 1.0;
        let ratio = libm::pow(to / from, 1.0 / gaps).min(self.style.widest_ratio());
        let rung = |k: usize| from * libm::pow(ratio, k as f64 + random.between(-0.15, 0.15));
        (0..count).map(rung).collect()
    }

    /// Puts bodies round `parent`, near `rungs`. Bodies that stay where they are
    /// take the rung next to them.
    fn around(
        &mut self,
        parent: &BodyId,
        kept: &keep::Kept,
        mut rungs: Vec<f64>,
        random: &mut Random,
        fresh: impl Fn(&Self, f64, &mut Random) -> Option<Body>,
    ) -> Round {
        let is_pinned = |id: &BodyId| self.aside.get(id).is_some_and(keep::is_pinned);
        let (pinned, loose): (Vec<BodyId>, Vec<BodyId>) =
            kept.renewed.iter().cloned().partition(is_pinned);
        for id in kept.whole.iter().chain(&pinned) {
            let km = self.kept_km(id);
            let off = |rung: &f64| (rung / km.max(1.0) - 1.0).abs();
            let nearest =
                (0..rungs.len()).min_by(|a, b| off(&rungs[*a]).total_cmp(&off(&rungs[*b])));
            if let Some(nearest) = nearest {
                rungs.remove(nearest);
            }
        }
        let mut round = Round {
            made: Vec::new(),
            count: kept.whole.len(),
        };
        for id in pinned {
            // Numbers of its own for each body, so that one more moon somewhere does
            // not change everything after it.
            let mut own = Random::new(random.next());
            let km = self.kept_km(&id);
            if let Some(new) = fresh(self, km, &mut own) {
                self.renew_at(&id, new, km, &mut own);
            }
            round.push(id, own);
        }
        let mut loose = loose.into_iter();
        for km in rungs {
            let mut own = Random::new(random.next());
            let Some(new) = fresh(self, km, &mut own) else {
                continue;
            };
            if let Some(id) = loose.next() {
                self.renew_at(&id, new, km, &mut own);
                self.settle(&id, km);
                round.push(id, own);
                continue;
            }
            let mut new = new;
            new.parent = Some(parent.clone());
            self.style.shape(&mut new, &mut own);
            room::set_average_km(&mut new, round_to(km, DIGITS));
            let id = add(self.system, new, &mut own);
            if self.settle(&id, km) {
                round.push(id, own);
            } else {
                self.system.bodies.remove(&id);
            }
        }
        // More of them than were asked for: they still stay.
        round.count += loose.len();
        round
    }

    /// How far out something is that stays there.
    fn kept_km(&self, id: &BodyId) -> f64 {
        let aside = self.aside.get(id);
        aside.map_or_else(
            || self.average_km(id),
            |body| crate::chart::Reach::of(body).average_km,
        )
    }

    /// Makes a body again, near `km`, without what is locked.
    fn renew_at(&mut self, id: &BodyId, mut new: Body, km: f64, random: &mut Random) {
        let Some(old) = self.aside.remove(id) else {
            return;
        };
        self.style.shape(&mut new, random);
        room::set_average_km(&mut new, round_to(km, DIGITS));
        let new = renew(self.system, &old, new);
        self.system.insert(new);
    }

    /// Finds a good place near `km`, with a rounder orbit if it must be. `false`
    /// when there is none; what is locked never changes.
    fn settle(&mut self, id: &BodyId, km: f64) -> bool {
        if place_near(self.system, id, km) {
            return true;
        }
        let body = self.system.bodies.get_mut(id);
        let body = body.filter(|body| !keep::holds(body, "roundness"));
        let Some(orbit) = body.and_then(|body| body.orbit.as_mut()) else {
            return false;
        };
        let was = std::mem::take(&mut orbit.roundness);
        if place_near(self.system, id, km) {
            return true;
        }
        let body = self.system.bodies.get_mut(id);
        if let Some(orbit) = body.and_then(|body| body.orbit.as_mut()) {
            orbit.roundness = was;
        }
        false
    }

    /// A belt in the widest gap between two planets.
    fn belt(&mut self, middle: &BodyId, random: &mut Random) {
        let children = self.system.children(Some(middle)).into_iter();
        let planets = children.filter(|child| child.kind == Kind::Planet);
        let mut reaches: Vec<_> = planets.map(crate::chart::Reach::of).collect();
        reaches.sort_by(|a, b| a.average_km.total_cmp(&b.average_km));
        let gaps = reaches
            .windows(2)
            .map(|two| (two[0].outer_km, two[1].inner_km));
        let gap = gaps.max_by(|a, b| (a.1 / a.0).total_cmp(&(b.1 / b.0)));
        // A belt is a third wider than it is far in; both sides stay free.
        if let Some((inner, outer)) = gap.filter(|(inner, outer)| outer / inner > 1.8) {
            self.extra("Asteroid belt", middle, (inner * outer).sqrt(), random);
        }
    }

    /// Adds a belt or ring, unless it does not fit.
    fn extra(&mut self, preset: &str, parent: &BodyId, km: f64, random: &mut Random) {
        let Some(preset) = presets::named(preset) else {
            return;
        };
        let mut body = preset.body.clone();
        body.parent = Some(parent.clone());
        room::set_average_km(&mut body, km);
        if let Some(field) = &mut body.field {
            for edge in [
                &mut field.inner_km,
                &mut field.outer_km,
                &mut field.thickness_km,
            ] {
                *edge = round_to(*edge, DIGITS);
            }
        }
        let id = add(self.system, body, random);
        if !is_well_placed(self.system, &id) {
            self.system.bodies.remove(&id);
        }
    }
}

/// The bodies round one parent.
struct Round {
    /// The new ones and those made again, each with random numbers of its own.
    made: Vec<(BodyId, Random)>,
    /// How many there are, with those that stayed.
    count: usize,
}

impl Round {
    fn push(&mut self, id: BodyId, random: Random) {
        self.made.push((id, random));
        self.count += 1;
    }
}

/// Makes a body from a preset a little different from all others. `size` is how
/// large it is, compared with the preset.
fn vary(mut body: Body, size: f64, random: &mut Random) -> Body {
    let size = size * random.between(0.75, 1.3);
    let heavier = random.between(0.9, 1.15) * size * size * size;
    body.radius_km = body.radius_km.map(|km| round_to(km * size, DIGITS));
    body.mass_kg = body.mass_kg.map(|kg| round_to(kg * heavier, DIGITS));
    let (longer, tilted) = (random.between(0.6, 1.6), random.between(0.5, 1.8));
    if let Some(spin) = body.spin.as_mut().filter(|spin| !spin.tidally_locked) {
        spin.day_hours = round_to(spin.day_hours * longer, 3);
        spin.axial_tilt_deg = round_to(spin.axial_tilt_deg * tilted, 3);
    }
    body
}
