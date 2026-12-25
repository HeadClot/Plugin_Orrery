//! The marks on a selected orbit that can be dragged.

use crate::chart::{field_directions, orbit_directions, Reach};
use crate::View;
use glam::{DVec2, DVec3};
use orrery_core::{Body, BodyId, Orbit, OrbitMode};

/// A smaller orbit has no handles: they would cover each other.
const SMALLEST_PX: f64 = 34.0;
/// Rounder orbits point nowhere, so they cannot be turned.
const LEAST_ROUNDNESS: f64 = 0.015;
/// Seen from nearly straight above, tilting shows no difference.
const LEAST_CAMERA_TILT: f64 = 0.25;
/// How far outside the farthest point the direction handle is.
const DIRECTION_PX: f64 = 30.0;
/// How far above the orbit the tilt handle is.
const TILT_PX: f64 = 26.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    Closest,
    Farthest,
    /// Turns the long end of the orbit.
    Direction,
    Tilt,
    /// The edges of a belt or ring.
    Inner,
    Outer,
}

/// A handle where it is drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct HandleSpot {
    pub id: BodyId,
    pub handle: Handle,
    pub at: DVec2,
    /// The place on the orbit it stands on, when it is beside it.
    pub foot: Option<DVec2>,
}

/// The handles of `body`. None for one that cannot be changed on the map.
pub fn handles(view: &View, body: &Body) -> Vec<HandleSpot> {
    let average = Reach::of(body).average_km;
    let parent = body.parent.as_ref();
    let small = view.pixels(parent, average) < SMALLEST_PX;
    if parent.is_none() || body.ground().is_some() || body.locked || body.hidden_in_editor || small
    {
        return Vec::new();
    }
    let spot = |handle, at, foot| HandleSpot {
        id: body.id.clone(),
        handle,
        at,
        foot,
    };
    match (&body.orbit, &body.field) {
        (Some(orbit), _) if orbit.mode != OrbitMode::Fixed => orbit_handles(view, parent, orbit)
            .into_iter()
            .map(|(handle, at, foot)| spot(handle, at, foot))
            .collect(),
        (None, Some(field)) => {
            let across = field_directions(field).0;
            let at = |km| view.screen(beside(view, parent, across * km));
            vec![
                spot(Handle::Inner, at(field.inner_km), None),
                spot(Handle::Outer, at(field.outer_km), None),
            ]
        }
        _ => Vec::new(),
    }
}

/// A place beside `parent` as the map shows it.
pub(crate) fn beside(view: &View, parent: Option<&BodyId>, place: DVec3) -> DVec3 {
    view.place(parent) + view.chart.squeezed(parent, place, view.camera.spread)
}

fn orbit_handles(
    view: &View,
    parent: Option<&BodyId>,
    orbit: &Orbit,
) -> Vec<(Handle, DVec2, Option<DVec2>)> {
    let (towards, along) = orbit_directions(orbit);
    let at = |place: DVec3| view.screen(beside(view, parent, place));
    let closest = at(towards * orbit.closest_km());
    let farthest = at(towards * -orbit.farthest_km());
    let mut found = vec![
        (Handle::Closest, closest, None),
        (Handle::Farthest, farthest, None),
    ];
    if orbit.roundness > LEAST_ROUNDNESS {
        let out = (farthest - view.screen(view.place(parent))).normalize_or(DVec2::X);
        found.push((
            Handle::Direction,
            farthest + out * DIRECTION_PX,
            Some(farthest),
        ));
    }
    if view.camera.tilt > LEAST_CAMERA_TILT {
        // A quarter turn after the orbit climbs through the flat plane.
        let (sin, cos) = (90.0 - orbit.orbit_direction_deg).to_radians().sin_cos();
        let round = orbit.roundness;
        let km = orbit.average_distance_km * (1.0 - round * round) / (1.0 + round * cos);
        let foot = at((towards * cos + along * sin) * km);
        found.push((Handle::Tilt, foot - DVec2::new(0.0, TILT_PX), Some(foot)));
    }
    found
}
