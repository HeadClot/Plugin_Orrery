//! What stays when bodies are made again.

use crate::edits::room;
use crate::fields;
use orrery_core::{Body, BodyId, Kind, OrbitMode, System};
use std::collections::{BTreeMap, BTreeSet};

/// The bodies round one parent that do not go.
#[derive(Default)]
pub(super) struct Kept {
    /// Stay as they are, with everything round them.
    pub whole: Vec<BodyId>,
    /// Keep their name and what is locked.
    pub renewed: Vec<BodyId>,
}

impl Kept {
    /// How many places they need.
    pub fn count(&self) -> usize {
        self.whole.len() + self.renewed.len()
    }
}

/// Bodies as they were before they are made again.
pub(super) type Aside = BTreeMap<BodyId, Body>;

/// Takes away everything round `parent` that is not locked. Bodies that are made
/// again go to `aside`. Until it is their turn something without a size or a place
/// stands in for them, so that nothing depends on where they were.
pub(super) fn clear(system: &mut System, parent: &BodyId, aside: &mut Aside) -> Kept {
    let mut kept = Kept::default();
    let is_point = |id| system.body(id).is_some_and(|b| b.kind == Kind::Barycentre);
    let is_point = is_point(parent);
    let children = system.children(Some(parent)).into_iter();
    let mut children: Vec<(f64, BodyId)> = children.map(|b| (b.order, b.id.clone())).collect();
    children.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, child) in children {
        if aside.contains_key(&child) {
            kept.renewed.push(child);
            continue;
        }
        let branch = room::with_everything_below(system, &child);
        let any = |test: fn(&Body) -> bool| {
            let mut bodies = branch.iter().filter_map(|id| system.body(id));
            bodies.any(test)
        };
        let Some(body) = system.body(&child) else {
            continue;
        };
        let has_locked_values = any(|body| !body.locked_values.is_empty());
        let can_renew = matches!(body.kind, Kind::Planet | Kind::Moon) && body.pair_with.is_none();
        // The two halves of a pair are the middle itself.
        let is_half = is_point && body.pair_with.is_some();
        // Another system leads to a linked point, so it is never made again.
        let linked = any(|body| body.jump.is_some());
        if any(|body| body.locked) || linked || is_half || (has_locked_values && !can_renew) {
            // The halves are not planets, so they do not count as such.
            if !is_half {
                kept.whole.push(child);
            }
        } else if has_locked_values {
            clear(system, &child, aside);
            if let Some(body) = system.bodies.remove(&child) {
                system.insert(stand_in(&body));
                aside.insert(child.clone(), body);
            }
            kept.renewed.push(child);
        } else {
            for id in branch {
                system.bodies.remove(&id);
            }
        }
    }
    kept
}

/// Keeps the id, the name and the place in the outliner taken. No check says
/// anything about where a balance point without an orbit is.
fn stand_in(body: &Body) -> Body {
    let mut empty = Body::new(body.id.clone(), body.name.clone(), Kind::Barycentre);
    empty.parent.clone_from(&body.parent);
    empty.order = body.order;
    empty
}

/// The keys of the fields that have to stay for the locked ones to stay: some
/// values are worked out from others.
fn held(body: &Body) -> BTreeSet<&str> {
    let mut held = BTreeSet::new();
    for key in &body.locked_values {
        match key.as_str() {
            "closest" | "farthest" => held.extend(["average_distance", "roundness"]),
            "gravity" | "density" => held.extend(["radius", "mass"]),
            "orbit_time" => {
                let orbit = body.orbit.as_ref();
                let own = orbit.is_some_and(|orbit| orbit.orbit_time_days.is_some());
                held.insert(if own {
                    "orbit_time"
                } else {
                    "average_distance"
                });
            }
            "place_x" | "place_y" | "place_z" => {
                held.insert("movement");
            }
            key => {
                held.insert(key);
            }
        }
    }
    let stands = body.orbit.as_ref();
    let stands = stands.is_some_and(|orbit| orbit.mode != OrbitMode::Moving);
    if stands && held.contains("movement") {
        held.insert("average_distance");
    }
    held
}

/// Whether a value of a body has to stay.
pub(super) fn holds(body: &Body, key: &str) -> bool {
    held(body).contains(key)
}

/// Whether a body has to stay where it is.
pub(super) fn is_pinned(body: &Body) -> bool {
    holds(body, "average_distance")
}

/// `new` in the place of `old`, with everything of it that is locked or that the
/// designer wrote.
pub(super) fn renew(system: &System, old: &Body, new: Body) -> Body {
    let mut new = Body {
        id: old.id.clone(),
        name: old.name.clone(),
        kind: old.kind.clone(),
        parent: old.parent.clone(),
        pair_with: old.pair_with.clone(),
        order: old.order,
        content: old.content.clone(),
        look: old.look.clone(),
        jump: old.jump.clone(),
        tags: old.tags.clone(),
        notes: old.notes.clone(),
        locked: old.locked,
        hidden_in_editor: old.hidden_in_editor,
        locked_values: old.locked_values.clone(),
        intended: old.intended.clone(),
        other: old.other.clone(),
        orbit: old.parent.as_ref().and(new.orbit),
        ..new
    };
    let held = held(old);
    if held.contains("movement") {
        if let (Some(orbit), Some(old)) = (&mut new.orbit, &old.orbit) {
            orbit.mode.clone_from(&old.mode);
            orbit.fixed_position_km = old.fixed_position_km;
        }
    }
    // In the order of the table, so that a radius comes before the mass, which
    // follows from it unless it is locked too.
    for field in fields::all().filter(|field| held.contains(field.key)) {
        if field.key != "movement" {
            field.copy(system, old, &mut new);
        }
    }
    new
}
