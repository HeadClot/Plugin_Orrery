//! One frame of the map: places turned into pixels, and pixels back into places.

use crate::chart::Chart;
use crate::Camera;
use glam::{DVec2, DVec3};
use orrery_core::{BodyId, System};
use std::collections::BTreeMap;

/// A system seen through a camera, on a map of a certain size. All map places
/// here are kilometres from the point in the middle of the screen, so that what
/// the camera looks at keeps every digit.
pub struct View<'a> {
    pub system: &'a System,
    pub chart: &'a Chart,
    pub camera: &'a Camera,
    /// Width and height of the map, in pixels.
    pub size: DVec2,
    places: BTreeMap<&'a BodyId, DVec3>,
    /// Map X, Y and Z as directions on the screen, whose Y goes down.
    axes: [DVec2; 3],
}

impl<'a> View<'a> {
    pub fn new(system: &'a System, chart: &'a Chart, camera: &'a Camera, size: DVec2) -> Self {
        let place =
            |id| chart.seen_from(system, id, &camera.focus, camera.spread) - camera.offset_km;
        let (sin_yaw, cos_yaw) = camera.yaw.sin_cos();
        let (sin_tilt, cos_tilt) = camera.tilt.sin_cos();
        Self {
            places: system.bodies.keys().map(|id| (id, place(id))).collect(),
            axes: [
                DVec2::new(cos_yaw, -sin_yaw * cos_tilt),
                DVec2::new(-sin_yaw, -cos_yaw * cos_tilt),
                DVec2::new(0.0, -sin_tilt),
            ],
            system,
            chart,
            camera,
            size,
        }
    }

    /// Where a body is drawn. The middle of the system for a body that is not
    /// there, so that lost children are still shown.
    pub fn place(&self, id: Option<&BodyId>) -> DVec3 {
        id.and_then(|id| self.places.get(id))
            .or_else(|| self.places.get(self.chart.root()?))
            .copied()
            .unwrap_or_default()
    }

    /// A direction in the map as one on the screen.
    pub fn direction(&self, place: DVec3) -> DVec2 {
        self.axes[0] * place.x + self.axes[1] * place.y + self.axes[2] * place.z
    }

    /// The pixel a place is drawn at.
    pub fn screen(&self, place: DVec3) -> DVec2 {
        self.size * 0.5 + self.direction(place) * self.camera.scale
    }

    /// The place under a pixel, in the plane through `origin` that `across` and
    /// `along` span: how far along each. `None` when the plane is seen from its
    /// edge.
    pub fn on_plane(
        &self,
        pixel: DVec2,
        origin: DVec3,
        (across, along): (DVec3, DVec3),
    ) -> Option<DVec2> {
        let (a, b) = (self.direction(across), self.direction(along));
        let area = a.perp_dot(b);
        let at = (pixel - self.screen(origin)) / self.camera.scale;
        (area.abs() >= 0.04).then(|| DVec2::new(at.perp_dot(b), a.perp_dot(at)) / area)
    }

    /// The place under a pixel in the flat plane through the middle of the screen.
    pub fn on_ground(&self, pixel: DVec2) -> Option<DVec3> {
        self.on_plane(pixel, DVec3::ZERO, (DVec3::X, DVec3::Y))
            .map(|at| at.extend(0.0))
    }

    /// How many pixels long `km` from `parent` is, when seen from straight above.
    pub fn pixels(&self, parent: Option<&BodyId>, km: f64) -> f64 {
        self.chart.shown_km(parent, km, self.camera.spread) * self.camera.scale
    }

    /// Whether anything within `margin` pixels of `at` is on the map.
    pub fn is_on_map(&self, at: DVec2, margin: f64) -> bool {
        at.x >= -margin
            && at.y >= -margin
            && at.x <= self.size.x + margin
            && at.y <= self.size.y + margin
    }
}
