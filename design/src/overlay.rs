//! What is drawn on top of the system while it is edited: the handles, bodies
//! that are not there yet, and the zone of the body that would hold them.

use crate::chart::{field_directions, hold_distance_km, map_axes, Reach};
use crate::grab::handles::{beside, handles, Handle};
use crate::picture::{body_color, marker_px, solid, Color, Highlight, Picture, Shape, SELECTED};
use crate::shape::{Dashes, Stroke};
use crate::View;
use glam::{DVec2, DVec3};
use orrery_core::{Body, BodyId, Kind, Orbit};
use std::f64::consts::TAU;

const INSIDE: Color = [0.043, 0.071, 0.125, 1.0];
const LIT: Color = [1.0; 4];
/// For what is not allowed. It is also said in words.
const REFUSED: Color = [0.973, 0.443, 0.443, 1.0];

/// For the line between two measured bodies.
const MEASURED: Color = [0.984, 0.749, 0.141, 1.0];

/// The part of a straight line that is on a map of this size.
fn on_map(from: DVec2, to: DVec2, size: DVec2) -> Option<(DVec2, DVec2)> {
    let along = to - from;
    let (mut start, mut end) = (0.0_f64, 1.0_f64);
    for (from, along, size) in [(from.x, along.x, size.x), (from.y, along.y, size.y)] {
        if along == 0.0 {
            if !(0.0..=size).contains(&from) {
                return None;
            }
            continue;
        }
        let (one, other) = (-from / along, (size - from) / along);
        start = start.max(one.min(other));
        end = end.min(one.max(other));
    }
    (start < end).then(|| (from + along * start, from + along * end))
}

fn faint([r, g, b, _]: Color, alpha: f32) -> Color {
    [r, g, b, alpha]
}

impl Picture {
    /// Everything `id` can hold on to.
    pub(crate) fn add_zone(&mut self, view: &View, id: &BodyId, allowed: bool) {
        let Some(body) = view.system.body(id) else {
            return;
        };
        let color = if allowed { SELECTED } else { REFUSED };
        let middle = view.screen(view.place(Some(id)));
        // The middle of the system holds everything, so it has no edge to draw.
        let Some(hold) = hold_distance_km(view.system, body) else {
            self.shapes.push(Shape::Ring {
                at: middle,
                radius: marker_px(body).max(8.0) + 8.0,
                width: 2.0,
                color,
            });
            return;
        };
        self.shapes.push(Shape::Oval {
            at: middle,
            radius: view.pixels(Some(id), hold),
            inner: 0.0,
            squash: view.camera.tilt.cos(),
            color: faint(color, 0.13),
        });
        let edge = Stroke::solid(2.0, color);
        self.add_circle(view, Some(id), hold, (DVec3::X, DVec3::Y), edge);
    }

    /// A body on its way in: its orbit in dashes, and where it would be.
    pub(crate) fn add_ghost(&mut self, view: &View, ghost: &Body) {
        let Some(parent) = &ghost.parent else {
            return;
        };
        let line = Stroke::dashed(1.5, SELECTED);
        if let (None, Some(field)) = (&ghost.orbit, &ghost.field) {
            let reach = Reach::of(ghost);
            for km in [reach.inner_km, reach.outer_km] {
                self.add_circle(view, Some(parent), km, field_directions(field), line);
            }
            return;
        }
        let Some(orbit) = &ghost.orbit else {
            return;
        };
        self.add_orbit_line(view, parent, orbit, line);
        let place = view.system.state_beside_parent(ghost, view.chart.days());
        let place = map_axes(place.position_km);
        let at = view.screen(beside(view, Some(parent), place));
        if ghost.kind == Kind::Structure {
            self.add_sign(ghost, at, marker_px(ghost) + 1.0);
            return;
        }
        self.shapes.push(Shape::Ball {
            at,
            radius: marker_px(ghost) + 1.0,
            color: solid(body_color(ghost), 1.0),
            light: DVec2::ZERO,
        });
    }

    /// The line between two bodies that are measured. A body too near its parent to
    /// be drawn is measured from where its parent is.
    pub(crate) fn add_measure(&mut self, view: &View, one: &BodyId, other: &BodyId) {
        let ends = [one, other].map(|id| view.screen(view.place(Some(id))));
        let shapes = &mut self.shapes;
        let mut dashes = Dashes::default();
        // Only what is on the map: a far end may be millions of pixels away.
        let Some((from, to)) = on_map(ends[0], ends[1], view.size) else {
            return;
        };
        dashes.add(from, to, &mut |from, to| {
            shapes.push(Shape::Line {
                from,
                to,
                width: 1.5,
                color: MEASURED,
            });
        });
    }

    /// Where a tilted orbit crosses the flat plane.
    pub(crate) fn add_crossing(&mut self, view: &View, parent: &BodyId, orbit: &Orbit) {
        let (sin, cos) = orbit.tilt_direction_deg.to_radians().sin_cos();
        let across = DVec3::new(cos, sin, 0.0) * orbit.average_distance_km;
        let ends = [across, -across].map(|end| view.screen(beside(view, Some(parent), end)));
        self.shapes.push(Shape::Line {
            from: ends[0],
            to: ends[1],
            width: 1.0,
            color: faint(SELECTED, 0.4),
        });
    }

    /// The handles of the selected body. Several bodies have none.
    pub(crate) fn add_handles(&mut self, view: &View, highlight: Highlight) {
        let mut selected = highlight.selected.iter();
        let (Some(id), None) = (selected.next(), selected.next()) else {
            return;
        };
        let Some(body) = view.system.body(id) else {
            return;
        };
        self.handles = handles(view, body);
        for spot in self.handles.clone() {
            let lit = highlight.handle == Some(spot.handle);
            let (fill, ink) = if lit {
                (LIT, INSIDE)
            } else {
                (INSIDE, SELECTED)
            };
            if let (Handle::Tilt, Some(foot)) = (spot.handle, spot.foot) {
                self.add_piece(foot, spot.at, 1.0, SELECTED);
            }
            if matches!(spot.handle, Handle::Direction | Handle::Tilt) {
                for (radius, color) in [(8.0, SELECTED), (6.0, fill)] {
                    self.shapes.push(Shape::Ball {
                        at: spot.at,
                        radius,
                        color,
                        light: DVec2::ZERO,
                    });
                }
            } else {
                for (radius, color) in [(6.5, SELECTED), (4.5, fill)] {
                    self.shapes.push(Shape::Square {
                        at: spot.at,
                        radius,
                        color,
                    });
                }
            }
            match spot.handle {
                Handle::Tilt => self.add_up_and_down(spot.at, ink),
                Handle::Direction => self.add_turn(spot.at, ink),
                _ => {}
            }
        }
    }

    pub(crate) fn add_piece(&mut self, from: DVec2, to: DVec2, width: f64, color: Color) {
        self.shapes.push(Shape::Line {
            from,
            to,
            width,
            color,
        });
    }

    /// An arrow that points both up and down.
    fn add_up_and_down(&mut self, at: DVec2, color: Color) {
        let end = DVec2::new(0.0, 4.0);
        self.add_piece(at - end, at + end, 1.3, color);
        for side in [-2.0, 2.0] {
            for way in [-1.0, 1.0] {
                let tip = at + end * way;
                self.add_piece(tip, tip + DVec2::new(side, -2.0 * way), 1.3, color);
            }
        }
    }

    /// An arrow that goes most of the way round.
    fn add_turn(&mut self, at: DVec2, color: Color) {
        const STEPS: i32 = 10;
        let place = |k: i32| {
            let angle = f64::from(k) / f64::from(STEPS) * 0.78 * TAU;
            at + DVec2::from_angle(angle) * 3.4
        };
        for k in 0..STEPS {
            self.add_piece(place(k), place(k + 1), 1.3, color);
        }
        let tip = place(STEPS);
        for side in [DVec2::new(-2.6, -1.2), DVec2::new(-0.6, 2.8)] {
            self.add_piece(tip, tip + side, 1.3, color);
        }
    }
}
