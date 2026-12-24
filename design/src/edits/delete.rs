//! Deleting bodies.

use super::room;
use crate::chart::Reach;
use orrery_core::{BodyId, Kind, System};

/// Deletes `ids`. What goes round them goes too, or with `keep_children` moves up
/// to go round their parent. The middle of the system stays: everything goes
/// round it. Returns whether one of `ids` was left for that reason.
///
/// Deleting one half of a pair ends the pair: the other half takes its place.
pub fn delete(system: &mut System, ids: &[BodyId], keep_children: bool) -> bool {
    let mut left_one = false;
    for id in ids {
        let Some(body) = system.body(id).cloned() else {
            continue;
        };
        if let Some(mate) = room::mate_of(system, id) {
            end_pair(system, id, &mate, keep_children);
            continue;
        }
        let Some(parent) = body.parent.filter(|parent| system.body(parent).is_some()) else {
            // One that goes round nothing may go when it is not the only one.
            if system.children(None).len() > 1 && system.children(Some(id)).is_empty() {
                system.bodies.remove(id);
            } else {
                left_one = true;
            }
            continue;
        };
        if keep_children {
            let km = Reach::of(&system.bodies[id]).average_km;
            move_up(system, id, &parent, km);
            system.bodies.remove(id);
        } else {
            for gone in room::with_everything_below(system, id) {
                system.bodies.remove(&gone);
            }
        }
    }
    left_one
}

/// Moves the children of `from` round `to`, near `km` but not on top of each other.
fn move_up(system: &mut System, from: &BodyId, to: &BodyId, km: f64) {
    let ids: Vec<BodyId> = system
        .children(Some(from))
        .iter()
        .map(|b| b.id.clone())
        .collect();
    for (place, id) in ids.iter().enumerate() {
        if let Some(child) = system.bodies.get_mut(id) {
            child.parent = Some(to.clone());
            child.pair_with = None;
            room::set_average_km(child, km * (1.0 + 0.08 * (1 + place) as f64));
        }
    }
}

/// Deletes `gone`, and puts its mate where the balance point was.
fn end_pair(system: &mut System, gone: &BodyId, mate: &BodyId, keep_children: bool) {
    let point = system.body(gone).and_then(|body| body.parent.clone());
    if keep_children {
        // They go round the other half from now on, as far out as before.
        for child in system.bodies.values_mut() {
            if child.parent.as_ref() == Some(gone) {
                child.parent = Some(mate.clone());
            }
        }
        system.bodies.remove(gone);
    } else {
        for id in room::with_everything_below(system, gone) {
            system.bodies.remove(&id);
        }
    }
    if let Some(point) = point {
        take_place_of_point(system, &point, mate);
    }
}

/// Puts what is left of a pair where its balance point was, with everything that
/// went round both.
pub(crate) fn take_place_of_point(system: &mut System, point: &BodyId, mate: &BodyId) {
    let point = system
        .body(point)
        .cloned()
        .filter(|point| point.kind == Kind::Barycentre);
    if let Some(point) = &point {
        for child in system.bodies.values_mut() {
            if child.parent.as_ref() == Some(&point.id) && child.id != *mate {
                child.parent = Some(mate.clone());
            }
        }
        system.bodies.remove(&point.id);
    }
    if let Some(mate) = system.bodies.get_mut(mate) {
        mate.pair_with = None;
        if let Some(point) = point {
            mate.parent = point.parent;
            mate.orbit = point.orbit;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(text: &str) -> System {
        orrery_core::from_text(text).unwrap().system
    }

    fn id(system: &System, name: &str) -> BodyId {
        let mut all = system.bodies.values();
        all.find(|body| body.name == name).unwrap().id.clone()
    }

    #[test]
    fn children_go_too_or_move_up() {
        let start = open(include_str!("../../../samples/halcyon.starsystem"));
        let osmund = id(&start, "Osmund");
        let moons = start.children(Some(&osmund)).len();
        let mut system = start.clone();
        assert!(!delete(&mut system, std::slice::from_ref(&osmund), false));
        assert_eq!(system.bodies.len(), start.bodies.len() - 1 - moons);
        let mut system = start.clone();
        delete(&mut system, &[osmund], true);
        assert_eq!(system.bodies.len(), start.bodies.len() - 1);
        let star = id(&system, "Halcyon");
        assert_eq!(
            system.body(&id(&system, "Osmund I")).unwrap().parent,
            Some(star)
        );
    }

    #[test]
    fn the_middle_stays() {
        let start = open(include_str!("../../../samples/halcyon.starsystem"));
        let mut system = start.clone();
        assert!(delete(&mut system, &[id(&start, "Halcyon")], false));
        assert_eq!(system, start);
    }

    #[test]
    fn the_other_half_of_a_pair_takes_over() {
        let mut system = open(include_str!("../../../samples/twin_suns.starsystem"));
        let ember = id(&system, "Ember");
        let mate = room::mate_of(&system, &ember).unwrap();
        delete(&mut system, &[mate], false);
        let star = system.body(&ember).unwrap();
        assert_eq!((&star.parent, &star.pair_with), (&None, &None));
        assert!(system.children(Some(&ember)).len() > 1);
    }
}
