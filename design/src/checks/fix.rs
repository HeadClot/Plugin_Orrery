//! Putting right what a check found. Each fix is one edit.

use super::ground::to_centimetre;
use super::sense::{bad_value, is_below};
use super::{is_solid, is_well_placed, misplaced, usual_density, Check, Finding};
use crate::chart::Reach;
use crate::edits::pair::{make_pair, Partner};
use crate::edits::{delete, names, room};
use crate::fields::{floor_m, length_m, round_to};
use orrery_core::constants::{MAX_DISTANCE_KM, MOON_RADIUS_KM, SUN_RADIUS_KM};
use orrery_core::orbit::wrap_degrees;
use orrery_core::{Body, BodyId, Kind, Orbit, OrbitMode, Random, System};
use std::f64::consts::PI;

/// How much farther each next try is.
const STEP: f64 = 1.05;
/// How many places are tried on each side.
const TRIES: i32 = 90;
/// The digits that are kept of a distance, so that it stays readable.
const DIGITS: usize = 4;
/// Nearly a circle: for when no place is good for a longer orbit.
const ROUND: f64 = 0.02;
/// How high above the ground a structure is put, in radii.
const UP: f64 = 0.06;
/// How far it is turned to make room for another one, and how often.
const ASIDE_DEG: f64 = 12.0;
const ASIDE_TRIES: i32 = 29;
/// The longest orbit that a value beyond all sense is turned into.
const LONG: f64 = 0.9;

/// What the button beside a finding does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    /// Replaces values that make no sense.
    Value,
    /// Makes it go round the middle of the system.
    Parent,
    /// Goes on without the other half.
    EndPair,
    /// Takes the link to the level or class away.
    Unlink,
    /// Takes a jump point's missing far end away.
    Unjump,
    /// Keeps a jump point where it is.
    Hold,
    /// Moves a jump point out of what it goes round.
    MoveOut,
    /// Do without the missing model or material.
    Undress,
    /// Moves it nearer to its parent.
    In,
    /// Moves it away from its parent.
    Out,
    /// Moves a structure up, just above the ground.
    Up,
    /// Moves a structure a little further along its orbit.
    Aside,
    /// Moves two neighbours apart.
    Apart,
    /// Makes the two go round each other.
    Pair,
    /// Gives it a name of its own.
    Rename,
    /// Puts it on the ground of its planet.
    Land,
    /// Gives a planet the land of its file.
    OwnLand,
}

/// Why nothing was changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stuck {
    /// This body is locked.
    Locked(String),
    /// No place is good.
    NoRoom,
}

/// Puts a finding right, or changes nothing.
pub fn fix(system: &mut System, finding: &Finding, random: &mut Random) -> Result<(), Stuck> {
    let Some(kind) = finding.fix else {
        return Ok(());
    };
    let id = &finding.body;
    // Of two neighbours, one that is not locked can move.
    let is_free = |id: &BodyId| system.body(id).is_some_and(|body| !body.locked);
    let other = finding.other.as_ref().filter(|_| kind == Fix::Apart);
    let mover = [Some(id), other]
        .into_iter()
        .flatten()
        .find(|id| is_free(id));
    let Some(mover) = mover.cloned() else {
        let name = system.body(id).map(|body| body.name.clone());
        return Err(Stuck::Locked(name.unwrap_or_default()));
    };
    let mut next = system.clone();
    let done = match kind {
        Fix::Value => repair_values(&mut next, id),
        Fix::Parent => give_parent(&mut next, id),
        Fix::EndPair => end_pair(&mut next, id),
        Fix::Unlink => change(&mut next, id, |body| body.content = None),
        Fix::Unjump => change(&mut next, id, |body| body.jump = None),
        Fix::Hold => change(&mut next, id, |body| {
            if let Some(orbit) = &mut body.orbit {
                orbit.mode = OrbitMode::Held;
            }
        }),
        Fix::MoveOut => move_out(&mut next, finding),
        Fix::Undress => change(&mut next, id, |body| {
            if let Some(look) = &mut body.look {
                look.forget(&finding.what);
            }
            body.look = body.look.take().filter(|look| !look.is_empty());
        }),
        Fix::Rename => rename(&mut next, id),
        Fix::Land => change(&mut next, id, |body| {
            let floor_m = floor_m(body);
            let structure = body.structure.as_mut();
            if let Some(ground) = structure.and_then(|structure| structure.ground.as_mut()) {
                ground.height_m = to_centimetre(finding.km * 1000.0);
                // From now on it stays there when the ground is another.
                ground.above_m.get_or_insert(floor_m);
            }
        }),
        Fix::OwnLand => change(&mut next, id, |body| {
            if let Some(look) = &mut body.look {
                look.planet_seed = 0;
            }
        }),
        Fix::Pair => pair(&mut next, finding, random),
        Fix::In => {
            let start = 0.6 * finding.km / longest(&next, id);
            settle(&mut next, id, start)
        }
        Fix::Out => out(&mut next, finding),
        Fix::Up => up(&mut next, finding),
        Fix::Aside => aside(&mut next, finding),
        Fix::Apart => apart(&mut next, finding, &mover),
    };
    if !done {
        return Err(Stuck::NoRoom);
    }
    *system = next;
    Ok(())
}

fn change(system: &mut System, id: &BodyId, change: impl FnOnce(&mut Body)) -> bool {
    system.bodies.get_mut(id).map(change).is_some()
}

/// The farthest point of a body, compared with its average distance.
fn longest(system: &System, id: &BodyId) -> f64 {
    let reach = system.body(id).map(Reach::of);
    reach.map_or(1.0, |reach| reach.outer_km / reach.average_km.max(1.0))
}

/// Puts a body near `start_km`, where it is a problem for nobody. Its shape stays,
/// unless only a rounder orbit has room.
fn settle(system: &mut System, id: &BodyId, start_km: f64) -> bool {
    if place_near(system, id, start_km) {
        return true;
    }
    let Some(was) = system.body(id).cloned() else {
        return false;
    };
    let long = was.orbit.as_ref().is_some_and(|o| o.roundness > ROUND);
    if !long {
        return false;
    }
    set_round(system, id, ROUND);
    if place_near(system, id, start_km) {
        return true;
    }
    system.insert(was);
    room::balance(system, id);
    false
}

fn set_round(system: &mut System, id: &BodyId, roundness: f64) {
    if let Some(orbit) = system.bodies.get_mut(id).and_then(|b| b.orbit.as_mut()) {
        orbit.roundness = roundness;
    }
}

/// Moves a jump point outward to the first good place that is well clear of
/// what it is inside: from 1.3 times that radius.
fn move_out(system: &mut System, finding: &Finding) -> bool {
    let id = &finding.body;
    let problems = misplaced(system).len();
    let mut km = 1.3 * finding.km;
    for _ in 0..=TRIES {
        if km > MAX_DISTANCE_KM {
            break;
        }
        if let Some(body) = system.bodies.get_mut(id) {
            room::set_average_km(body, round_to(km, DIGITS));
        }
        room::balance(system, id);
        if is_well_placed(system, id) && misplaced(system).len() < problems {
            return true;
        }
        km *= STEP;
    }
    false
}

/// Moves a body to the good place that is nearest to `km`. Nothing else about it
/// changes. `false`, and it stays where it was, when there is none.
pub(crate) fn place_near(system: &mut System, id: &BodyId, start_km: f64) -> bool {
    let Some(was) = system.body(id).cloned() else {
        return false;
    };
    let problems = misplaced(system).len();
    let (mut out, mut inward) = (start_km, start_km);
    for turn in 0..=2 * TRIES {
        // Outward and inward in turns, so the nearest good place wins.
        let km = if turn % 2 == 0 { out } else { inward };
        if turn % 2 == 0 {
            out *= STEP;
            inward /= STEP;
        }
        if !(1.0..=MAX_DISTANCE_KM).contains(&km) {
            continue;
        }
        if let Some(body) = system.bodies.get_mut(id) {
            room::set_average_km(body, round_to(km, DIGITS));
        }
        room::balance(system, id);
        // What goes round it moves too, and must not become a problem either.
        if is_well_placed(system, id) && misplaced(system).len() <= problems {
            return true;
        }
    }
    system.insert(was);
    room::balance(system, id);
    false
}

fn out(system: &mut System, finding: &Finding) -> bool {
    let id = &finding.body;
    let Some(reach) = system.body(id).map(Reach::of) else {
        return false;
    };
    let nearest = reach.inner_km / reach.average_km.max(1.0);
    let mut start = 1.3 * finding.km;
    if let Some(mate) = room::mate_of(system, id) {
        // The distance is that between the two, and each has its share of it.
        let (Some(own), Some(other)) = (system.body(id), system.body(&mate)) else {
            return false;
        };
        let (own, other) = (system.mass_kg(own), system.mass_kg(other));
        start *= other / (own + other);
    }
    if nearest > 0.05 {
        return settle(system, id, start / nearest);
    }
    // So long an orbit would end up far from where it was.
    set_round(system, id, ROUND);
    settle(system, id, start)
}

fn up(system: &mut System, finding: &Finding) -> bool {
    let id = &finding.body;
    let Some(reach) = system.body(id).map(Reach::of) else {
        return false;
    };
    let round = reach.inner_km / reach.average_km.max(1e-9);
    settle(system, id, (1.0 + UP) * finding.km / round.max(0.05))
}

/// Turns it along its orbit, or shifts it when it is fixed, until it is free.
fn aside(system: &mut System, finding: &Finding) -> bool {
    let id = &finding.body;
    let Some(was) = system.body(id).cloned() else {
        return false;
    };
    let size_km = length_m(&was).unwrap_or(1000.0) / 1000.0 / system.distance_scale;
    for step in 1..=ASIDE_TRIES {
        let mut body = was.clone();
        let Some(orbit) = &mut body.orbit else {
            return false;
        };
        if orbit.mode == OrbitMode::Fixed {
            let place = orbit.fixed_position_km.get_or_insert_default();
            place[0] += 2.0 * size_km * f64::from(step);
        } else {
            let turned = orbit.phase_deg + ASIDE_DEG * f64::from(step);
            orbit.phase_deg = wrap_degrees(turned);
        }
        system.insert(body);
        if is_well_placed(system, id) {
            return true;
        }
    }
    system.insert(was);
    false
}

fn apart(system: &mut System, finding: &Finding, mover: &BodyId) -> bool {
    let outer = *mover == finding.body;
    let stands = system.body(mover).and_then(|body| body.orbit.as_ref());
    let stands = stands.is_some_and(|orbit| orbit.mode != OrbitMode::Moving);
    let start = match system.body(&finding.body).map(Reach::of) {
        _ if outer || stands => 1.02 * finding.km,
        // The outer one is locked, so the inner one makes room.
        Some(reach) => {
            let own = finding.other.as_ref().and_then(|id| system.body(id));
            let own = own.map_or(1.0, |body| Reach::of(body).average_km);
            own * reach.average_km / finding.km.max(1.0)
        }
        None => return false,
    };
    settle(system, mover, start)
}

/// Gives a body that stands somewhere impossible a place outside everything that
/// is round its parent.
fn put_outside(system: &mut System, id: &BodyId) -> bool {
    let Some(parent) = system.body(id).and_then(|body| body.parent.clone()) else {
        return true;
    };
    let children = system.children(Some(&parent));
    let others = children.iter().filter(|child| child.id != *id);
    let last = others
        .map(|child| Reach::of(child).outer_km)
        .fold(0.0, f64::max);
    let radius = system.body(&parent).and_then(|body| body.radius_km);
    let start = (1.5 * last).max(5.0 * radius.unwrap_or(0.0)).max(100.0);
    // Without room it still goes there: anything is better than nowhere.
    if !settle(system, id, start) {
        change(system, id, |body| room::set_average_km(body, start));
    }
    true
}

fn repair_values(system: &mut System, id: &BodyId) -> bool {
    for scale in [&mut system.size_scale, &mut system.distance_scale] {
        if !(scale.is_finite() && *scale > 0.0) {
            *scale = 1.0;
        }
    }
    let Some(mut body) = system.body(id).cloned() else {
        return false;
    };
    let nowhere = bad_value(&body) == Some("average_distance");
    if let Some(orbit) = &mut body.orbit {
        orbit.roundness = orbit.roundness.clamp(0.0, LONG);
        if nowhere {
            orbit.average_distance_km = 1.0;
        }
    }
    if is_solid(&body) {
        repair_substance(&mut body);
    }
    if let Some(field) = &mut body.field {
        field.inner_km = field.inner_km.max(0.0);
        if field.outer_km <= field.inner_km {
            field.outer_km = (1.2 * field.inner_km).max(1.0);
        }
    }
    system.insert(body);
    room::balance(system, id);
    !nowhere || put_outside(system, id)
}

/// Works out a missing radius or mass from the other one.
fn repair_substance(body: &mut Body) {
    let good = |value: Option<f64>| value.filter(|value| value.is_finite() && *value > 0.0);
    let (radius, mass) = (good(body.radius_km), good(body.mass_kg));
    let density = usual_density(body);
    let radius = radius.unwrap_or_else(|| match mass {
        // Kilograms in a cubic kilometre of 1 g/cm3: 1e12.
        Some(mass) => round_to(libm::cbrt(mass / (4.0 / 3.0 * PI * density * 1e12)), DIGITS),
        None if body.kind == Kind::Star => SUN_RADIUS_KM,
        None => MOON_RADIUS_KM,
    });
    body.radius_km = Some(radius);
    body.mass_kg = mass;
    if mass.is_none() && body.set_density_g_cm3(density).is_ok() {
        body.mass_kg = body.mass_kg.map(|mass| round_to(mass, DIGITS));
    }
}

/// Makes a body go round the heaviest one that goes round nothing. Without one, it
/// becomes the middle itself.
fn give_parent(system: &mut System, id: &BodyId) -> bool {
    let middles = system.children(None);
    let heavier = |a: &&&Body, b: &&&Body| system.mass_kg(a).total_cmp(&system.mass_kg(b));
    let middle = middles.iter().max_by(heavier).map(|body| body.id.clone());
    let middle = middle.filter(|middle| !is_below(system, middle, id));
    let stands = change(system, id, |body| {
        if middle.is_none() {
            body.orbit = None;
        } else if body.orbit.is_none() && body.field.is_none() {
            body.orbit = Some(Orbit::circle(1.0, 0.0));
        }
        body.parent.clone_from(&middle);
    });
    if middle.is_none() || is_well_placed(system, id) {
        return stands;
    }
    stands && put_outside(system, id)
}

fn end_pair(system: &mut System, id: &BodyId) -> bool {
    let point = system.body(id).and_then(|body| body.parent.clone());
    let point = point.filter(|point| {
        let is_point = system
            .body(point)
            .is_some_and(|b| b.kind == Kind::Barycentre);
        let children = system.children(Some(point));
        let mut others = children.iter().filter(|child| child.id != *id);
        is_point && !others.any(|child| child.pair_with.is_some())
    });
    if let Some(point) = point {
        delete::take_place_of_point(system, &point, id);
    }
    change(system, id, |body| body.pair_with = None)
}

fn rename(system: &mut System, id: &BodyId) -> bool {
    let Some(body) = system.body(id) else {
        return false;
    };
    let parent = body.parent.as_ref().and_then(|id| system.body(id));
    let name = names::free_name(system, &body.name, &body.kind, parent);
    change(system, id, |body| body.name = name)
}

fn pair(system: &mut System, finding: &Finding, random: &mut Random) -> bool {
    debug_assert_eq!(finding.check, Check::Heavy);
    let (id, other) = (&finding.body, finding.other.clone());
    let gap = system.body(id).map(|body| Reach::of(body).average_km);
    let (Some(other), Some(gap)) = (other, gap) else {
        return false;
    };
    make_pair(system, &other, Partner::Existing(id.clone()), gap, random).is_some()
}
