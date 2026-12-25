//! Values that make no sense, and links that lead nowhere. They come from files
//! that were changed by hand or in another program.

use super::{is_solid, Check, Family, Finding, Fix};
use crate::edits::room;
use orrery_core::model::FieldShape;
use orrery_core::{Body, BodyId, OrbitMode, System};
use std::collections::BTreeSet;

pub(super) fn check(family: &Family, missing: &BTreeSet<String>, found: &mut Vec<Finding>) {
    let system = family.system;
    let bad_scale = bad_scale(system);
    let middle = system.bodies.values().find(|body| body.parent.is_none());
    if let (Some(key), Some(middle)) = (bad_scale, middle) {
        let finding = Finding::new(Check::Value, middle).what(key);
        found.push(finding.fixed_by(Fix::Value));
    }
    for body in system.bodies.values() {
        // One at a time: the button puts all of them right.
        let scale_said = bad_scale.is_some() && middle.is_some_and(|m| m.id == body.id);
        if let Some(key) = bad_value(body).filter(|_| !scale_said) {
            let finding = Finding::new(Check::Value, body).what(key);
            found.push(finding.fixed_by(Fix::Value));
        }
        if let Some(finding) = lost(system, body) {
            found.push(finding.fixed_by(Fix::Parent));
        }
        if body.pair_with.is_some() && room::mate_of(system, &body.id).is_none() {
            found.push(Finding::new(Check::Widow, body).fixed_by(Fix::EndPair));
        }
        let link = body.content.as_ref();
        if let Some(link) = link.filter(|link| missing.contains(link.trim())) {
            let finding = Finding::new(Check::Content, body).what(link.trim());
            found.push(finding.fixed_by(Fix::Unlink));
        }
        // Linked content stands in for a look, so that one is not used then.
        let look = body.look.as_ref().filter(|_| !body.has_content());
        if let Some(file) = look.and_then(|look| look.files().find(|file| missing.contains(*file)))
        {
            let finding = Finding::new(Check::Look, body).what(file);
            found.push(finding.fixed_by(Fix::Undress));
        }
    }
    for parent in system.bodies.keys() {
        same_names(family.children(parent), found);
    }
}

/// The first game scale that is not more than 0.
fn bad_scale(system: &System) -> Option<&'static str> {
    if !is_more_than_0(system.size_scale) {
        Some("size_scale")
    } else if !is_more_than_0(system.distance_scale) {
        Some("distance_scale")
    } else {
        None
    }
}

fn is_more_than_0(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

/// The key of the first field whose value makes no sense.
pub(super) fn bad_value(body: &Body) -> Option<&'static str> {
    let path = body.orbit.as_ref();
    let path = path.filter(|orbit| body.parent.is_some() && orbit.mode != OrbitMode::Fixed);
    if let Some(orbit) = path {
        if !is_more_than_0(orbit.average_distance_km) {
            return Some("average_distance");
        }
        if !(0.0..1.0).contains(&orbit.roundness) {
            return Some("roundness");
        }
    }
    if is_solid(body) {
        if !body.radius_km.is_some_and(is_more_than_0) {
            return Some("radius");
        }
        if !body.mass_kg.is_some_and(is_more_than_0) {
            return Some("mass");
        }
    }
    let field = body.field.as_ref()?;
    let has_hole = field.shape != FieldShape::Cluster;
    let upside_down = has_hole && field.outer_km <= field.inner_km;
    let bad = !is_more_than_0(field.outer_km) || field.inner_km < 0.0 || upside_down;
    bad.then_some("outer_edge")
}

/// Whether the other checks can use the numbers of a body.
pub(super) fn makes_sense(body: &Body) -> bool {
    bad_value(body).is_none()
}

/// Whether a body goes round itself, by way of others.
pub(super) fn is_in_loop(system: &System, body: &Body) -> bool {
    // The way up ends at a loop. When its last one goes round this body, this body
    // is in the loop too.
    let above = system.ancestors(&body.id);
    let last = above.last().copied().unwrap_or(body);
    last.parent.as_ref() == Some(&body.id)
}

fn lost(system: &System, body: &Body) -> Option<Finding> {
    let parent = body.parent.as_ref()?;
    if system.body(parent).is_none() {
        return Some(Finding::new(Check::Lost, body));
    }
    // The first one in a loop speaks for all.
    let above = system.ancestors(&body.id);
    let first = above.iter().all(|other| body.id <= other.id);
    (is_in_loop(system, body) && first).then(|| {
        let finding = Finding::new(Check::Loop, body);
        match above.first() {
            Some(parent) => finding.with(parent),
            None => finding,
        }
    })
}

/// Reports each body whose name one before it has.
fn same_names(children: &[&Body], found: &mut Vec<Finding>) {
    let mut children: Vec<&Body> = children.to_vec();
    children.sort_by(|a, b| a.order.total_cmp(&b.order));
    for (at, body) in children.iter().enumerate() {
        let first = children[..at].iter().find(|b| b.name == body.name);
        if let Some(first) = first {
            let finding = Finding::new(Check::Name, body).with(first);
            found.push(finding.fixed_by(Fix::Rename));
        }
    }
}

/// Whether `id` is `of`, or somewhere below it.
pub(super) fn is_below(system: &System, id: &BodyId, of: &BodyId) -> bool {
    id == of || system.ancestors(id).iter().any(|above| above.id == *of)
}
