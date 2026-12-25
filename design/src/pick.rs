//! What is under the pointer.

use crate::chart::{field_directions, orbit_directions, Reach};
use crate::grab::{Handle, HandleSpot};
use crate::picture::{is_gathered, Spot};
use crate::View;
use glam::DVec2;
use orrery_core::{Body, BodyId, OrbitMode};
use std::collections::BTreeSet;

/// How near the pointer must be to an orbit line, in pixels.
const LINE_PX: f64 = 7.0;
/// Smaller orbits cannot be picked by their line: it is too close to the body.
const SMALLEST_LINE_PX: f64 = 14.0;

/// How near the pointer must be to a handle: a square of more than 24 pixels.
const HANDLE_PX: f64 = 13.0;
/// This near to a selected body's middle, it wins from everything over it.
const SELECTED_PX: f64 = 8.0;

/// What the pointer is on.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Body(BodyId),
    Orbit(BodyId),
    Field(BodyId),
    /// A handle of this body.
    Handle(BodyId, Handle),
}

impl Hit {
    pub fn id(&self) -> &BodyId {
        match self {
            Self::Body(id) | Self::Orbit(id) | Self::Field(id) | Self::Handle(id, _) => id,
        }
    }
}

/// What is under a pixel: a handle first, then a body, then the nearest orbit
/// line, then a field. Where a selected one overlaps others, it wins. `spots` and
/// `handles` are those of the picture on the screen.
pub fn pick(
    view: &View,
    (spots, handles): (&[Spot], &[HandleSpot]),
    selected: &BTreeSet<BodyId>,
    at: DVec2,
) -> Option<Hit> {
    let held = |spot: &&Spot| selected.contains(&spot.id) && spot.at.distance(at) <= SELECTED_PX;
    if let Some(spot) = spots.iter().find(held) {
        return Some(Hit::Body(spot.id.clone()));
    }
    let near = handles.iter().map(|spot| (spot.at.distance(at), spot));
    let near = near.filter(|(off, _)| *off <= HANDLE_PX);
    if let Some((_, spot)) = near.min_by(|a, b| a.0.total_cmp(&b.0)) {
        return Some(Hit::Handle(spot.id.clone(), spot.handle));
    }
    let under = |spot: &&Spot| spot.at.distance(at) <= spot.radius;
    // What was drawn last is on top.
    if let Some(spot) = spots.iter().rev().find(under) {
        return Some(Hit::Body(spot.id.clone()));
    }
    let mut nearest = LINE_PX;
    let mut hit = None;
    for body in view.system.bodies.values() {
        let Some(parent) = &body.parent else { continue };
        let reach = Reach::of(body);
        let small = view.pixels(Some(parent), reach.average_km) < SMALLEST_LINE_PX;
        let gathered = is_gathered(view, body) && !selected.contains(&body.id);
        if body.hidden_in_editor || small || gathered {
            continue;
        }
        if body.field.is_some() {
            if hit.is_none() && is_on_field(view, body, reach, at) {
                hit = Some(Hit::Field(body.id.clone()));
            }
        } else if let Some(off) = off_orbit(view, body, at) {
            if off < nearest {
                // The line of a selected body wins from any other.
                nearest = if selected.contains(&body.id) {
                    0.0
                } else {
                    off
                };
                hit = Some(Hit::Orbit(body.id.clone()));
            }
        }
    }
    hit
}

/// How many pixels `at` is from the orbit line of `body`.
fn off_orbit(view: &View, body: &Body, at: DVec2) -> Option<f64> {
    let orbit = body.orbit.as_ref()?;
    if body.ground().is_some() || orbit.mode == OrbitMode::Fixed {
        return None;
    }
    let parent = body.parent.as_ref();
    let on = view.on_plane(at, view.place(parent), orbit_directions(orbit))?;
    let round = orbit.roundness;
    let line =
        orbit.average_distance_km * (1.0 - round * round) / (1.0 + round * on.y.atan2(on.x).cos());
    let shown = view.chart.shown_km(parent, line, view.camera.spread);
    Some((shown - on.length()).abs() * view.camera.scale)
}

fn is_on_field(view: &View, body: &Body, reach: Reach, at: DVec2) -> bool {
    let Some(field) = &body.field else {
        return false;
    };
    let parent = body.parent.as_ref();
    let shown = |km| view.chart.shown_km(parent, km, view.camera.spread);
    view.on_plane(at, view.place(parent), field_directions(field))
        .map(DVec2::length)
        .is_some_and(|far| far >= shown(reach.inner_km) && far <= shown(reach.outer_km))
}
