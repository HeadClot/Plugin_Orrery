//! Jump points: the two ends of a way between systems. Each end is edited in the
//! system it is in; the caller writes the other file.

use super::{add, names};
use orrery_core::model::{Jump, Marker};
use orrery_core::{Body, BodyId, Kind, Orbit, OrbitMode, Random, System};

/// Where a new point goes when nothing else goes round the middle: 10 AU.
const FAR_KM: f64 = 1.5e9;
/// How near a ship must come to a new point to wake it.
const WAKE_KM: f64 = 1000.0;

/// Whether a body can lead somewhere: a marker shown as a jump point, or
/// anything man-made.
pub fn can_link(body: &Body) -> bool {
    let gate = body.marker.as_ref();
    let gate = gate.is_some_and(|marker| marker.icon == "jump_point");
    body.parent.is_some() && (body.kind == Kind::Structure || (body.kind == Kind::Marker && gate))
}

/// Leads `id` to another point, or nowhere with `None`.
pub fn set(system: &mut System, id: &BodyId, jump: Option<Jump>) {
    if let Some(body) = system.bodies.get_mut(id) {
        body.jump = jump;
    }
}

/// A new jump point for a system that leads to `to_name`: held beyond everything
/// that goes round the middle, so that ships can reach it.
pub fn make_point(system: &mut System, to_name: &str, random: &mut Random) -> Option<BodyId> {
    let middle = system.bodies.values().find(|body| body.parent.is_none())?;
    let middle = middle.id.clone();
    let outermost = system
        .bodies
        .values()
        .filter(|body| body.parent.as_ref() == Some(&middle))
        .filter_map(|body| body.orbit.as_ref())
        .map(|orbit| orbit.average_distance_km)
        .fold(0.0, f64::max);
    let distance = if outermost > 0.0 {
        outermost * 1.3
    } else {
        FAR_KM
    };
    let name = format!("{to_name} point");
    let name = names::free_name(system, &name, &Kind::Marker, system.body(&middle));
    let mut body = Body::new(BodyId::new("new00000"), name, Kind::Marker);
    body.parent = Some(middle);
    let mut orbit = Orbit::circle(distance, (random.next() % 360) as f64);
    orbit.mode = OrbitMode::Held;
    body.orbit = Some(orbit);
    body.marker = Some(Marker {
        icon: "jump_point".to_owned(),
        capture_radius_km: WAKE_KM,
        other: Default::default(),
    });
    Some(add(system, body, random))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::{check, Check};
    use std::collections::BTreeSet;

    fn system(name: &str, id: &str) -> System {
        let mut system = System::with_one_star(name, BodyId::new("star0000"));
        system.id = id.to_owned();
        system
    }

    fn to(system: &str, body: &BodyId) -> Jump {
        Jump {
            to_system_id: system.to_owned(),
            to_system_asset: format!("assets/systems/{system}.starsystem"),
            to_body: body.clone(),
            two_way: true,
            other: Default::default(),
        }
    }

    #[test]
    fn a_new_point_can_be_linked_and_is_held() {
        let mut here = system("Here", "here");
        let id = make_point(&mut here, "There", &mut Random::new(1)).unwrap();
        let point = here.body(&id).unwrap();
        assert_eq!(point.name, "There point");
        assert_eq!(point.orbit.as_ref().unwrap().mode, OrbitMode::Held);
        assert!(can_link(point));
    }

    #[test]
    fn a_shortcut_with_one_end_missing_its_way_back_is_found() {
        let mut here = system("Here", "here");
        let mut random = Random::new(2);
        let one = make_point(&mut here, "A", &mut random).unwrap();
        let two = make_point(&mut here, "B", &mut random).unwrap();
        let found = |system: &System| {
            let found = check(system, &BTreeSet::new());
            found.iter().map(|f| f.check).collect::<Vec<_>>()
        };
        set(&mut here, &one, Some(to("here", &two)));
        assert!(found(&here).contains(&Check::JumpOneWay));
        set(&mut here, &two, Some(to("here", &one)));
        assert!(!found(&here).contains(&Check::JumpOneWay));
        set(&mut here, &two, Some(to("here", &BodyId::new("gone0000"))));
        assert!(found(&here).contains(&Check::JumpGone));
    }

    #[test]
    fn a_link_is_kept_in_the_file() {
        let mut here = system("Here", "here");
        let id = make_point(&mut here, "There", &mut Random::new(3)).unwrap();
        set(&mut here, &id, Some(to("there", &id)));
        let text = orrery_core::to_text(&here).unwrap();
        assert!(text.contains("to_system_asset"));
        let back = orrery_core::from_text(&text).unwrap().system;
        assert_eq!(back.body(&id).unwrap().jump, here.body(&id).unwrap().jump);
    }
}
