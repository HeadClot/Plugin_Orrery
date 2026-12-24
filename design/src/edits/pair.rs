//! Two bodies round a shared balance point.

use super::{names::free_name, room};
use crate::chart::Reach;
use orrery_core::constants::AU_KM;
use orrery_core::{Body, BodyId, Kind, Orbit, Random, System};

/// How round the two orbits of a new pair are.
const ROUNDNESS: f64 = 0.1;
/// The colour of a balance point.
const COLOR: &str = "#94a3b8";

/// The second body of a new pair.
#[derive(Clone, Debug)]
pub enum Partner {
    /// One that is in the system already.
    Existing(BodyId),
    /// A new one, such as a preset's body.
    New(Box<Body>),
}

/// Whether a body can become half of a pair.
pub fn can_pair(system: &System, id: &BodyId) -> bool {
    system.body(id).is_some_and(|body| {
        matches!(body.kind, Kind::Star | Kind::Planet | Kind::Moon)
            && body.pair_with.is_none()
            && body.mass_kg.is_some_and(|mass| mass > 0.0)
    })
}

/// A gap that suits the body: wide for stars, near for planets.
pub fn usual_gap_km(body: &Body) -> f64 {
    if body.kind == Kind::Star {
        0.25 * AU_KM
    } else {
        body.radius_km.unwrap_or(1000.0) * 8.0
    }
}

/// Makes `id` and `partner` go round each other, `gap_km` apart. The balance
/// point takes over the place of `id`, and whatever goes round far enough out
/// goes round both. Returns the balance point, or nothing when it cannot be.
pub fn make_pair(
    system: &mut System,
    id: &BodyId,
    partner: Partner,
    gap_km: f64,
    random: &mut Random,
) -> Option<BodyId> {
    let usable = gap_km.is_finite() && gap_km > 0.0;
    if !usable || !can_pair(system, id) {
        return None;
    }
    let (first, second) = match partner {
        Partner::Existing(other) => {
            if other == *id || !can_pair(system, &other) {
                return None;
            }
            // The one the other goes round keeps its place.
            let above = |id: &BodyId, other: &BodyId| {
                let above = system.ancestors(id);
                above.iter().any(|body| body.id == *other)
            };
            let middle = system.body(&other)?.parent.is_none();
            if above(id, &other) || (middle && !above(&other, id)) {
                (other, id.clone())
            } else {
                (id.clone(), other)
            }
        }
        Partner::New(body) => {
            let mut body = *body;
            body.mass_kg.filter(|mass| *mass > 0.0)?;
            body.id = system.free_id(random);
            body.order = room::next_order(system);
            let parent = system
                .body(id)?
                .parent
                .as_ref()
                .and_then(|p| system.body(p));
            // Stars are named as companions, not as the middle of the system.
            let parent = parent.or_else(|| system.body(id));
            body.name = free_name(system, &body.name, &body.kind, parent);
            let new = body.id.clone();
            system.insert(body);
            (id.clone(), new)
        }
    };
    let place = system.body(&first)?;
    let mut point = Body::new(
        system.free_id(random),
        format!("{} pair", place.name),
        Kind::Barycentre,
    );
    point.parent.clone_from(&place.parent);
    point.orbit.clone_from(&place.orbit);
    point.order = place.order;
    point.color = Some(COLOR.to_owned());
    let (own, others) = (system.mass_kg(place), system.mass_kg(system.body(&second)?));
    let point_id = point.id.clone();
    system.insert(point);
    for child in system.bodies.values_mut() {
        let of_either =
            child.parent.as_ref() == Some(&first) || child.parent.as_ref() == Some(&second);
        if of_either && child.id != second && Reach::of(child).inner_km > 2.0 * gap_km {
            child.parent = Some(point_id.clone());
        }
    }
    let mut orbit = Orbit::circle(gap_km * others / (own + others), 0.0);
    orbit.roundness = ROUNDNESS;
    for (id, mate) in [(&first, &second), (&second, &first)] {
        let half = system.bodies.get_mut(id)?;
        half.parent = Some(point_id.clone());
        half.pair_with = Some(mate.clone());
        half.orbit = Some(orbit.clone());
    }
    room::balance(system, &first);
    Some(point_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halcyon() -> System {
        let text = include_str!("../../../samples/halcyon.starsystem");
        orrery_core::from_text(text).unwrap().system
    }

    fn id(system: &System, name: &str) -> BodyId {
        let mut all = system.bodies.values();
        all.find(|body| body.name == name).unwrap().id.clone()
    }

    #[test]
    fn a_new_partner_shares_the_place_and_the_planets() {
        let mut system = halcyon();
        let star = id(&system, "Halcyon");
        let partner = Box::new(system.body(&star).unwrap().clone());
        let random = &mut Random::new(1);
        let gap = 0.1 * AU_KM;
        let point = make_pair(&mut system, &star, Partner::New(partner), gap, random).unwrap();
        assert_eq!(system.body(&point).unwrap().parent, None);
        assert_eq!(
            system.body(&id(&system, "Osmund")).unwrap().parent,
            Some(point)
        );
        let mate = room::mate_of(&system, &star).unwrap();
        let distance = |id| {
            system
                .body(id)
                .unwrap()
                .orbit
                .as_ref()
                .unwrap()
                .average_distance_km
        };
        assert!((distance(&star) + distance(&mate) - gap).abs() < 1.0);
    }

    #[test]
    fn a_planet_and_its_moon_can_pair_in_either_order() {
        for (one, other) in [("Osmund", "Osmund I"), ("Osmund I", "Osmund")] {
            let mut system = halcyon();
            let was = system.body(&id(&system, "Osmund")).unwrap().orbit.clone();
            let (one, other) = (id(&system, one), id(&system, other));
            let partner = Partner::Existing(other);
            let point = make_pair(&mut system, &one, partner, 5e5, &mut Random::new(1)).unwrap();
            let point = system.body(&point).unwrap();
            assert_eq!(point.orbit, was);
            assert_eq!(point.parent, Some(id(&system, "Halcyon")));
            assert!(system.ancestors(&one).len() == 2);
        }
    }
}
