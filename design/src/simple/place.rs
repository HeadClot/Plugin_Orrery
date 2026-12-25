//! Where a planet is, in words: hot, mild or frozen, and how long the trip takes.

use super::DIGITS;
use crate::chart::Reach;
use crate::checks::place_near;
use crate::edits::fill::brightness;
use crate::edits::room;
use crate::fields::round_to;
use orrery_core::constants::AU_KM;
use orrery_core::{Body, BodyId, Kind, System};

/// Nearer than this it is hot and farther than that frozen, in AU for a star like
/// the Sun.
const MILD: [f64; 2] = [0.85, 1.7];
/// How many places in a climate are compared.
const STEPS: usize = 40;
/// Neighbours stay at least this much apart: the farther one at this many times
/// the distance of the nearer one.
const APART: f64 = 1.18;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Climate {
    Hot,
    Mild,
    Frozen,
}

impl Climate {
    pub const ALL: [Self; 3] = [Self::Hot, Self::Mild, Self::Frozen];

    /// How warm it is at a planet. `None` for a moon: it is as warm as its planet.
    pub fn of(system: &System, body: &Body) -> Option<Self> {
        let km = is_planet(system, body).then(|| Reach::of(body).average_km)?;
        Some(match km / AU_KM / brightness(system).sqrt() {
            au if au < MILD[0] => Self::Hot,
            au if au <= MILD[1] => Self::Mild,
            _ => Self::Frozen,
        })
    }

    /// Where to look for an orbit, in AU for a star like the Sun.
    fn reach(self) -> [f64; 2] {
        match self {
            Self::Hot => [0.25, 0.75],
            Self::Mild => [0.95, 1.5],
            Self::Frozen => [2.0, 16.0],
        }
    }
}

/// Whether it goes round the middle of the system, and so has a climate and a trip
/// of its own.
pub fn is_planet(system: &System, body: &Body) -> bool {
    let parent = body.parent.as_ref().and_then(|id| system.body(id));
    body.kind == Kind::Planet
        && body.orbit.is_some()
        && parent.is_some_and(|parent| parent.parent.is_none())
}

/// The other planets, nearest first.
fn others<'a>(system: &'a System, body: &Body) -> Vec<(&'a Body, f64)> {
    let children = system.children(body.parent.as_ref());
    let mut others: Vec<(&Body, f64)> = children
        .into_iter()
        .filter(|other| other.id != body.id && other.kind.takes_up_room())
        .map(|other| (other, Reach::of(other).average_km))
        .collect();
    others.sort_by(|a, b| a.1.total_cmp(&b.1));
    others
}

/// Moves a planet to the emptiest orbit in a climate. No other body moves.
pub fn set_climate(system: &mut System, id: &BodyId, climate: Climate) {
    let Some(body) = system.body(id) else {
        return;
    };
    if Climate::of(system, body).is_none_or(|now| now == climate) {
        return;
    }
    let sun = brightness(system).sqrt() * AU_KM;
    let [from, to] = climate.reach().map(|au| (au * sun).ln());
    let taken: Vec<f64> = others(system, body)
        .iter()
        .map(|(_, km)| km.max(1.0).ln())
        .collect();
    let room = |step: usize| {
        let at = from + (to - from) * step as f64 / STEPS as f64;
        let gap = taken.iter().map(|other| (other - at).abs());
        // A little pull to the middle: a lone planet does not go to the very edge.
        let off = step.abs_diff(STEPS / 2) as f64 * 1e-3;
        (gap.fold(0.7, f64::min) - off, at.exp())
    };
    let best = (0..=STEPS)
        .map(room)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(from.exp(), |(_, km)| round_to(km, DIGITS));
    let was = system.clone();
    let suits = |system: &System| {
        let body = system.body(id);
        body.and_then(|body| Climate::of(system, body)) == Some(climate)
    };
    // The checks may know a better place near it.
    if place_near(system, id, best) && suits(system) {
        return;
    }
    *system = was;
    if let Some(body) = system.bodies.get_mut(id) {
        room::set_average_km(body, best);
    }
    room::balance(system, id);
}

/// The way to a planet from the one before it, and how far that may be changed
/// without passing a neighbour.
#[derive(Clone, Debug, PartialEq)]
pub struct Trip {
    /// Where the trip starts. `None` is the middle of the system.
    pub from: Option<String>,
    pub seconds: Option<f64>,
    /// Where the planet is between its nearest and farthest place, 0 to 1.
    pub share: f64,
    reach_km: [f64; 2],
}

impl Trip {
    pub fn to(system: &System, body: &Body) -> Option<Self> {
        let km = is_planet(system, body).then(|| Reach::of(body).average_km)?;
        let others = others(system, body);
        let before = others.iter().rev().find(|(_, other)| *other <= km);
        let after = others.iter().find(|(_, other)| *other > km);
        let start = before.map_or(0.0, |(_, km)| *km);
        let nearest = if start > 0.0 {
            start * APART
        } else {
            0.12 * brightness(system).sqrt() * AU_KM
        };
        let farthest = after.map_or((start * 3.0).max(3.0 * nearest), |(_, km)| km / APART);
        // It may be outside of that already.
        let reach_km = [nearest.min(km), farthest.max(km)];
        let wide = reach_km[1] - reach_km[0];
        Some(Self {
            from: before.map(|(body, _)| body.name.clone()),
            seconds: system.travel_seconds(km - start),
            share: if wide > 0.0 {
                (km - reach_km[0]) / wide
            } else {
                0.5
            },
            reach_km,
        })
    }

    /// The distance at a share of the way from the nearest to the farthest place.
    pub fn km_at(&self, share: f64) -> f64 {
        let [from, to] = self.reach_km;
        round_to(from + (to - from) * share.clamp(0.0, 1.0), DIGITS)
    }
}

pub fn set_distance(system: &mut System, id: &BodyId, km: f64) {
    if let Some(body) = system.bodies.get_mut(id) {
        room::set_average_km(body, km);
    }
    room::balance(system, id);
}

/// How long trips take in the whole system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Travel {
    Long,
    Normal,
    Short,
}

impl Travel {
    pub const ALL: [Self; 3] = [Self::Long, Self::Normal, Self::Short];

    /// About 10, 5 and 2.5 minutes for one AU.
    fn speed_km_s(self) -> f64 {
        match self {
            Self::Long => 250_000.0,
            Self::Normal => 500_000.0,
            Self::Short => 1_000_000.0,
        }
    }

    /// `None` when somebody typed a speed of their own.
    pub fn of(system: &System) -> Option<Self> {
        let speed = system.cruise_speed_km_s;
        let is_this = |travel: &Self| (travel.speed_km_s() - speed).abs() < 1.0;
        Self::ALL.into_iter().find(is_this)
    }

    pub fn set(self, system: &mut System) {
        system.cruise_speed_km_s = self.speed_km_s();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halcyon() -> (System, BodyId) {
        let text = include_str!("../../../samples/halcyon.starsystem");
        let system = orrery_core::from_text(text).unwrap().system;
        let mut all = system.bodies.values();
        let veyra = all.find(|body| body.name == "Veyra").unwrap().id.clone();
        (system, veyra)
    }

    #[test]
    fn a_climate_moves_one_planet_only() {
        for climate in Climate::ALL {
            let (mut system, veyra) = halcyon();
            let before = system.clone();
            set_climate(&mut system, &veyra, climate);
            let body = system.body(&veyra).unwrap();
            assert_eq!(Climate::of(&system, body), Some(climate));
            for (id, other) in &before.bodies {
                assert!(*id == veyra || system.body(id) == Some(other));
            }
        }
    }

    #[test]
    fn a_trip_never_passes_a_neighbour() {
        let (mut system, veyra) = halcyon();
        let start = Trip::to(&system, system.body(&veyra).unwrap()).unwrap();
        for share in [0.0, 1.0, 0.3] {
            set_distance(&mut system, &veyra, start.km_at(share));
            let trip = Trip::to(&system, system.body(&veyra).unwrap()).unwrap();
            assert_eq!(trip.from, start.from);
            assert!((trip.share - share).abs() < 0.01);
        }
    }

    #[test]
    fn every_travel_time_is_known_again() {
        let (mut system, _) = halcyon();
        assert_eq!(Travel::of(&system), None);
        for travel in Travel::ALL {
            travel.set(&mut system);
            assert_eq!(Travel::of(&system), Some(travel));
        }
    }
}
