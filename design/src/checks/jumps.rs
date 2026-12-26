//! Jump points. The far end is in another file, which is read elsewhere: what is
//! wrong with it comes in with the other missing links, under a key made here.

use super::{Check, Finding, Fix};
use orrery_core::model::Jump;
use orrery_core::{Body, Kind, OrbitMode, System};
use std::collections::BTreeSet;

/// What is wrong with the far end of a jump point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FarEnd {
    /// The system or the point is not there.
    Gone,
    /// It is meant to lead back, and does not.
    OneWay,
}

/// The name under which a fault of the far end is reported in `missing`.
pub fn far_end_key(fault: FarEnd, body: &Body, jump: &Jump) -> String {
    format!(
        "jump {fault:?} {} {} {}",
        body.id, jump.to_body, jump.to_system_asset
    )
}

impl FarEnd {
    /// What is wrong with the far end `there`, seen from `body` of the system
    /// `from`.
    pub fn of(from: &System, body: &Body, jump: &Jump, there: Option<&System>) -> Option<Self> {
        let Some(far) = there.and_then(|there| there.body(&jump.to_body)) else {
            return Some(Self::Gone);
        };
        let back = far.jump.as_ref().is_some_and(|back| {
            back.to_body == body.id
                && (from.id.is_empty()
                    || back.to_system_id.is_empty()
                    || back.to_system_id == from.id)
        });
        (jump.two_way && !back).then_some(Self::OneWay)
    }
}

/// The name under which `missing` says that no other system has a link to this
/// one, while there are links elsewhere in the project.
pub const NO_WAY_IN: &str = "jump no way in";

pub(super) fn check(system: &System, missing: &BTreeSet<String>, found: &mut Vec<Finding>) {
    let has_way_out = system.bodies.values().any(|body| body.jump.is_some());
    let middle = system.bodies.values().find(|body| body.parent.is_none());
    if let Some(middle) = middle.filter(|_| !has_way_out && missing.contains(NO_WAY_IN)) {
        found.push(Finding::new(Check::JumpAlone, middle));
    }
    for body in system.bodies.values() {
        let Some(jump) = &body.jump else { continue };
        // Both ends in this system: what is on screen counts, not the file.
        let here = !system.id.is_empty() && jump.to_system_id == system.id;
        let fault = if here {
            FarEnd::of(system, body, jump, Some(system))
        } else {
            [FarEnd::Gone, FarEnd::OneWay]
                .into_iter()
                .find(|fault| missing.contains(&far_end_key(*fault, body, jump)))
        };
        match fault {
            Some(FarEnd::Gone) => {
                let finding = Finding::new(Check::JumpGone, body).what(&jump.to_system_asset);
                found.push(finding.fixed_by(Fix::Unjump));
            }
            Some(FarEnd::OneWay) => {
                let finding = Finding::new(Check::JumpOneWay, body).what(&jump.to_system_asset);
                found.push(finding.fixed_by(Fix::Unjump));
            }
            None => {}
        }
        let moving = body.orbit.as_ref();
        if moving.is_some_and(|orbit| orbit.mode == OrbitMode::Moving) {
            found.push(Finding::new(Check::JumpMoving, body).fixed_by(Fix::Hold));
        }
        let parent = body.parent.as_ref().and_then(|id| system.body(id));
        // A structure inside its parent is already reported as one.
        let parent = parent.filter(|_| body.kind != Kind::Structure);
        let inside = parent.and_then(|parent| {
            let distance = body.orbit.as_ref()?.average_distance_km;
            let radius = parent.radius_km?;
            (distance < radius).then_some((parent, distance, radius))
        });
        if let Some((parent, distance, radius)) = inside {
            let finding = Finding::new(Check::JumpInside, body);
            let finding = finding.with(parent).at(distance, radius);
            found.push(finding.fixed_by(Fix::MoveOut));
        }
    }
}
