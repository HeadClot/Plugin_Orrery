//! What is under the pointer.

use crate::chart::{field_directions, orbit_directions, Reach};
use crate::picture::Spot;
use crate::View;
use glam::DVec2;
use orrery_core::{Body, BodyId, OrbitMode};

/// How near the pointer must be to an orbit line, in pixels.
const LINE_PX: f64 = 7.0;
/// Smaller orbits cannot be picked by their line: it is too close to the body.
const SMALLEST_LINE_PX: f64 = 14.0;

/// What the pointer is on.
#[derive(Clone, Debug, PartialEq)]
pub enum Hit {
    Body(BodyId),
    Orbit(BodyId),
    Field(BodyId),
}

impl Hit {
    pub fn id(&self) -> &BodyId {
        match self {
            Self::Body(id) | Self::Orbit(id) | Self::Field(id) => id,
        }
    }
}

/// What is under a pixel: a body first, then the nearest orbit line, then a
/// field. `spots` are those of the picture on the screen.
pub fn pick(view: &View, spots: &[Spot], at: DVec2) -> Option<Hit> {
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
        if body.hidden_in_editor || small {
            continue;
        }
        if body.field.is_some() {
            if hit.is_none() && is_on_field(view, body, reach, at) {
                hit = Some(Hit::Field(body.id.clone()));
            }
        } else if let Some(off) = off_orbit(view, body, at) {
            if off < nearest {
                nearest = off;
                hit = Some(Hit::Orbit(body.id.clone()));
            }
        }
    }
    hit
}

/// How many pixels `at` is from the orbit line of `body`.
fn off_orbit(view: &View, body: &Body, at: DVec2) -> Option<f64> {
    let orbit = body.orbit.as_ref()?;
    if orbit.mode == OrbitMode::Fixed {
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
