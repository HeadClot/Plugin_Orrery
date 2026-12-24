//! Everything the map shows, as plain shapes and names in pixels. The editor
//! turns them into one draw on the graphics card.

use crate::chart::{field_directions, orbit_directions, Reach};
use crate::cut::cut;
use crate::{words, View};
use glam::{DVec2, DVec3};
use orrery_core::constants::AU_KM;
use orrery_core::{Body, BodyId, Kind, OrbitMode};
use std::f64::consts::TAU;

/// Red, green, blue and how solid, from 0 to 1, as screens show them.
pub type Color = [f32; 4];

const SELECTED: Color = [0.376, 0.647, 0.98, 1.0];
const HOVERED: Color = [1.0, 1.0, 1.0, 0.67];
const RING: Color = [1.0, 1.0, 1.0, 0.06];
const RING_NAME: Color = [0.486, 0.522, 0.58, 1.0];
const NAME: Color = [0.788, 0.808, 0.847, 1.0];
const SELECTED_NAME: Color = [1.0, 1.0, 1.0, 1.0];

/// An orbit smaller than this is not drawn: it would be a blot.
const SMALLEST_ORBIT_PX: f64 = 7.0;
/// Below this its parent's marker stands for a body.
const SMALLEST_SHOWN_PX: f64 = 9.0;
/// The nearest two distance rings may be.
const RING_GAP_PX: f64 = 70.0;
/// The least a body can be clicked at, from its middle.
const CLICK_PX: f64 = 12.0;
/// A disc bigger than this has the camera inside the body, or far too near it.
const BIGGEST_DISC_PX: f64 = 1e6;
/// The height names are placed by.
pub const NAME_HEIGHT: f64 = 14.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Line {
        from: DVec2,
        to: DVec2,
        width: f64,
        color: Color,
    },
    /// A ball lit from the direction `light` points to. Zero lights all of it.
    Ball {
        at: DVec2,
        radius: f64,
        color: Color,
        light: DVec2,
    },
    /// A star: white in the middle, with a glow round it.
    Star {
        at: DVec2,
        radius: f64,
        color: Color,
    },
    /// Soft light without an edge.
    Glow {
        at: DVec2,
        radius: f64,
        color: Color,
    },
    /// The line of a circle that lies flat on the screen.
    Ring {
        at: DVec2,
        radius: f64,
        width: f64,
        color: Color,
    },
    Diamond {
        at: DVec2,
        radius: f64,
        color: Color,
    },
}

/// Text with its left edge and middle height at `at`.
#[derive(Clone, Debug, PartialEq)]
pub struct Name {
    pub at: DVec2,
    pub text: String,
    pub color: Color,
}

/// A place that can be clicked.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub id: BodyId,
    pub at: DVec2,
    pub radius: f64,
}

/// One frame of the map, back to front.
#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub shapes: Vec<Shape>,
    pub names: Vec<Name>,
    pub spots: Vec<Spot>,
}

/// The bodies drawn brighter.
#[derive(Clone, Copy, Debug, Default)]
pub struct Highlight<'a> {
    pub selected: Option<&'a BodyId>,
    pub hovered: Option<&'a BodyId>,
}

impl Highlight<'_> {
    fn is_selected(&self, body: &Body) -> bool {
        self.selected == Some(&body.id)
    }

    fn is_hovered(&self, body: &Body) -> bool {
        self.hovered == Some(&body.id)
    }
}

/// Draws the map. `text_width` measures a name, in pixels.
pub fn picture(
    view: &View,
    highlight: Highlight,
    text_width: &mut dyn FnMut(&str) -> f64,
) -> Picture {
    let mut picture = Picture::default();
    picture.add_distance_rings(view);
    let shown = || view.system.bodies.values().filter(|b| !b.hidden_in_editor);
    for body in shown() {
        if body.field.is_some() {
            picture.add_field(view, body, highlight);
        } else {
            picture.add_orbit(view, body, highlight);
        }
    }
    // Big ones first, so that small ones stay visible.
    let mut bodies: Vec<&Body> = shown().filter(|body| body.field.is_none()).collect();
    bodies.sort_by_key(|body| rank(&body.kind));
    let mut named = Vec::new();
    for body in bodies {
        let selected = highlight.is_selected(body);
        if let Some((at, radius)) = picture.add_body(view, body, selected) {
            let rank = if selected { 0 } else { 1 + rank(&body.kind) };
            named.push((rank, body, at, radius));
        }
    }
    named.sort_by_key(|(rank, ..)| *rank);
    let mut taken = Vec::new();
    for (rank, body, at, radius) in named {
        // Past the ring round the selected body.
        let gap = if rank == 0 { 11.0 } else { 6.0 };
        let at = at + DVec2::new(radius + gap, 0.0);
        let half = DVec2::new(2.0, 0.5 * NAME_HEIGHT);
        let end = at + DVec2::new(text_width(&body.name), 0.0);
        let place = (at - half, end + half);
        let touches =
            |other: &(DVec2, DVec2)| place.0.cmplt(other.1).all() && place.1.cmpgt(other.0).all();
        if taken.iter().any(touches) {
            continue;
        }
        taken.push(place);
        picture.names.push(Name {
            at,
            text: body.name.clone(),
            color: if rank == 0 { SELECTED_NAME } else { NAME },
        });
    }
    picture
}

/// Which bodies are drawn first, and named first.
fn rank(kind: &Kind) -> u8 {
    match kind {
        Kind::Cloud => 0,
        Kind::Star => 1,
        Kind::Barycentre => 2,
        Kind::Planet => 3,
        Kind::Moon => 5,
        _ => 4,
    }
}

/// How big a body is drawn when its true size would be smaller.
fn marker_px(body: &Body) -> f64 {
    match body.kind {
        Kind::Star => 11.0,
        Kind::Moon | Kind::Barycentre => 4.0,
        Kind::Planet => {
            let radius = body.radius_km.unwrap_or(3000.0).max(1.0);
            5.0 + ((radius / 3000.0).log10() * 2.4).clamp(-1.0, 4.0)
        }
        Kind::Marker => 6.0,
        _ => 3.0,
    }
}

/// The colour in the file, `#rrggbb`, or one that suits the kind.
pub fn body_color(body: &Body) -> [f32; 3] {
    let read = |text: &str| {
        let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6)?;
        let value = u32::from_str_radix(digits, 16).ok()?;
        Some([16, 8, 0].map(|shift| (value >> shift & 0xFF) as f32 / 255.0))
    };
    body.color
        .as_deref()
        .and_then(read)
        .unwrap_or(match body.kind {
            Kind::Star => [1.0, 0.82, 0.48],
            Kind::Planet => [0.36, 0.62, 0.88],
            _ => [0.66, 0.65, 0.63],
        })
}

fn solid([r, g, b]: [f32; 3], alpha: f32) -> Color {
    [r, g, b, alpha]
}

/// The stops of a closed line: often enough all round, and often enough in the
/// sharp bend near the closest point of a long, narrow orbit.
fn orbit_stops(roundness: f64) -> Vec<f64> {
    const STEPS: i32 = 48;
    let half = |angle: f64| {
        let narrow = ((1.0 - roundness) / (1.0 + roundness)).max(0.0).sqrt();
        2.0 * (narrow * (0.5 * angle).tan()).atan()
    };
    let turn = |k: i32| f64::from(k) / f64::from(STEPS) * TAU - 0.5 * TAU;
    let mut stops: Vec<f64> = (0..=STEPS).map(turn).collect();
    if roundness > 0.3 {
        stops.extend((1..STEPS).map(|k| half(turn(k))));
        stops.sort_by(f64::total_cmp);
    }
    stops
}

impl Picture {
    /// A smooth closed line of map places.
    fn add_line(
        &mut self,
        view: &View,
        stops: &[f64],
        at: impl Fn(f64) -> DVec3,
        width: f64,
        color: Color,
    ) {
        let shapes = &mut self.shapes;
        cut(
            stops,
            view.size,
            &|t| view.screen(at(t)),
            &mut |from, to| {
                shapes.push(Shape::Line {
                    from,
                    to,
                    width,
                    color,
                });
            },
        );
    }

    fn add_circle(
        &mut self,
        view: &View,
        around: Option<&BodyId>,
        km: f64,
        (across, along): (DVec3, DVec3),
        (width, color): (f64, Color),
    ) {
        let middle = view.place(around);
        let shown = view.chart.shown_km(around, km, view.camera.spread);
        let at = |angle: f64| {
            let (sin, cos) = angle.sin_cos();
            middle + (across * cos + along * sin) * shown
        };
        self.add_line(view, &orbit_stops(0.0), at, width, color);
    }

    /// Circles at round distances from the middle, chosen for the zoom.
    fn add_distance_rings(&mut self, view: &View) {
        let Some(root) = view.chart.root() else {
            return;
        };
        let farthest = if view.camera.spread > 0.5 {
            let children = view.chart.children(root).iter();
            let bodies = children.filter_map(|id| view.system.body(id));
            1.5 * bodies.map(|b| Reach::of(b).outer_km).fold(AU_KM, f64::max)
        } else {
            view.size.length() / view.camera.scale
        };
        let turned = DVec3::new(view.camera.yaw.cos(), -view.camera.yaw.sin(), 0.0);
        let mut last = 0.0;
        for power in -2..6 {
            for step in [1.0, 2.0, 5.0] {
                let km = step * 10f64.powi(power) * AU_KM;
                let pixels = view.pixels(Some(root), km);
                if km > farthest || pixels - last <= RING_GAP_PX {
                    continue;
                }
                last = pixels;
                self.add_circle(view, Some(root), km, (DVec3::X, DVec3::Y), (1.0, RING));
                let shown = view.chart.shown_km(Some(root), km, view.camera.spread);
                let at = view.screen(view.place(Some(root)) + turned * shown);
                if view.is_on_map(at, 0.0) {
                    self.names.push(Name {
                        at: at + DVec2::new(4.0, -8.0),
                        text: words::distance(km),
                        color: RING_NAME,
                    });
                }
            }
        }
    }

    fn add_orbit(&mut self, view: &View, body: &Body, highlight: Highlight) {
        let (Some(orbit), Some(parent)) = (&body.orbit, body.parent.as_ref()) else {
            return;
        };
        let pixels = view.pixels(Some(parent), orbit.average_distance_km);
        let fixed = orbit.mode == OrbitMode::Fixed;
        if fixed || pixels < SMALLEST_ORBIT_PX || !(0.0..1.0).contains(&orbit.roundness) {
            return;
        }
        let selected = highlight.is_selected(body);
        let color = if selected {
            SELECTED
        } else if highlight.is_hovered(body) {
            HOVERED
        } else {
            solid(body_color(body), 0.44)
        };
        let middle = view.place(Some(parent));
        let (towards, along) = orbit_directions(orbit);
        let (length, roundness) = (orbit.average_distance_km, orbit.roundness);
        let width = length * (1.0 - roundness * roundness).sqrt();
        let at = |turn: f64| {
            let (sin, cos) = turn.sin_cos();
            let place = towards * (length * (cos - roundness)) + along * (width * sin);
            middle + view.chart.squeezed(Some(parent), place, view.camera.spread)
        };
        let thick = if selected { 2.0 } else { 1.1 };
        self.add_line(view, &orbit_stops(roundness), at, thick, color);
    }

    fn add_field(&mut self, view: &View, body: &Body, highlight: Highlight) {
        let Some(field) = &body.field else {
            return;
        };
        let parent = body.parent.as_ref();
        let reach = Reach::of(body);
        if view.pixels(parent, reach.outer_km) < SMALLEST_ORBIT_PX {
            return;
        }
        let color = body_color(body);
        let middle = view.place(parent);
        let own = view.chart.beside(&body.id);
        for (count, rock) in view.chart.rocks(&body.id).iter().enumerate() {
            let place = view.chart.squeezed(parent, own + *rock, view.camera.spread);
            let at = view.screen(middle + place);
            if !view.is_on_map(at, 2.0) {
                continue;
            }
            // Always the same mix of faint, bright and big dots.
            let bright = (count as f64 * 0.618_034).fract();
            self.shapes.push(Shape::Ball {
                at,
                radius: if bright > 0.9 { 1.1 } else { 0.7 },
                color: solid(color, 0.35 + 0.5 * bright as f32),
                light: DVec2::ZERO,
            });
        }
        let line = if highlight.is_selected(body) {
            (1.5, SELECTED)
        } else if highlight.is_hovered(body) {
            (1.5, solid([1.0; 3], 0.33))
        } else {
            return;
        };
        for km in [reach.inner_km, reach.outer_km] {
            self.add_circle(view, parent, km, field_directions(field), line);
        }
    }

    /// Draws a body and returns where, and how big. `None` when it is not shown.
    fn add_body(&mut self, view: &View, body: &Body, selected: bool) -> Option<(DVec2, f64)> {
        let at = view.screen(view.place(Some(&body.id)));
        let real_px = body.radius_km.unwrap_or(0.0) * view.camera.scale;
        let radius = marker_px(body).max(real_px);
        if !view.is_on_map(at, radius * 4.0) || radius > BIGGEST_DISC_PX {
            return None;
        }
        if let Some(parent) = &body.parent {
            let from_parent = view.pixels(Some(parent), Reach::of(body).average_km);
            if from_parent < SMALLEST_SHOWN_PX && !selected {
                return None;
            }
        }
        let color = solid(body_color(body), 1.0);
        match body.kind {
            Kind::Star => self.shapes.push(Shape::Star { at, radius, color }),
            Kind::Cloud => self.shapes.push(Shape::Glow {
                at,
                radius,
                color: solid(body_color(body), 0.3),
            }),
            Kind::Marker => self.shapes.push(Shape::Diamond { at, radius, color }),
            Kind::Barycentre => self.add_balance_point(at, radius, color),
            _ => {
                let sun = view.screen(view.place(view.chart.root()));
                self.shapes.push(Shape::Ball {
                    at,
                    radius,
                    color,
                    light: (sun - at).normalize_or_zero(),
                });
            }
        }
        if selected {
            self.shapes.push(Shape::Ring {
                at,
                radius: radius + 4.0,
                width: 2.0,
                color: SELECTED,
            });
        }
        self.spots.push(Spot {
            id: body.id.clone(),
            at,
            radius: radius.max(CLICK_PX),
        });
        Some((at, radius))
    }

    /// A small circle with a cross through it.
    fn add_balance_point(&mut self, at: DVec2, radius: f64, color: Color) {
        self.shapes.push(Shape::Ring {
            at,
            radius,
            width: 1.5,
            color,
        });
        for arm in [DVec2::X, DVec2::Y] {
            self.shapes.push(Shape::Line {
                from: at - arm * radius * 2.0,
                to: at + arm * radius * 2.0,
                width: 1.5,
                color,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Chart, Motion};
    use orrery_core::System;

    const SIZE: DVec2 = DVec2::new(1400.0, 900.0);

    fn open(text: &str) -> (System, Chart) {
        let system = orrery_core::from_text(text).unwrap().system;
        let chart = Chart::new(&system, 0.0);
        (system, chart)
    }

    fn draw(system: &System, chart: &Chart, motion: &Motion) -> Picture {
        let view = View::new(system, chart, motion.camera(), SIZE);
        let mut width = |text: &str| text.len() as f64 * 7.0;
        picture(&view, Highlight::default(), &mut width)
    }

    #[test]
    fn names_never_overlap() {
        let (system, chart) = open(include_str!("../../samples/crowded.starsystem"));
        let motion = Motion::new(&system, &chart, SIZE).unwrap();
        let picture = draw(&system, &chart, &motion);
        let names: Vec<&Name> = picture
            .names
            .iter()
            .filter(|n| n.color != RING_NAME)
            .collect();
        assert!(names.len() > 10);
        for (k, one) in names.iter().enumerate() {
            for other in &names[..k] {
                let apart = one.at - other.at;
                let first = if apart.x < 0.0 { one } else { other };
                let wide = first.text.len() as f64 * 7.0;
                assert!(apart.y.abs() >= NAME_HEIGHT || apart.x.abs() >= wide);
            }
        }
    }

    #[test]
    fn every_planet_can_be_clicked_at_the_first_view() {
        let (system, chart) = open(include_str!("../../samples/halcyon.starsystem"));
        let motion = Motion::new(&system, &chart, SIZE).unwrap();
        let picture = draw(&system, &chart, &motion);
        for body in system.bodies.values().filter(|b| b.kind == Kind::Planet) {
            assert!(
                picture.spots.iter().any(|spot| spot.id == body.id),
                "{}",
                body.name
            );
        }
    }

    #[test]
    fn an_orbit_passes_through_its_body_at_any_zoom() {
        let (system, chart) = open(include_str!("../../samples/halcyon.starsystem"));
        let mut motion = Motion::new(&system, &chart, SIZE).unwrap();
        motion.smooth = false;
        let comet = system
            .bodies
            .values()
            .find(|b| b.kind == Kind::Comet)
            .unwrap();
        for spread_out in [true, false] {
            motion.set_spread(&system, &chart, spread_out);
            motion.fly_to(&system, &chart, &comet.id, SIZE);
            let picture = draw(&system, &chart, &motion);
            let off = |shape: &Shape| match shape {
                Shape::Line { from, to, .. } => {
                    let along = (*to - *from).normalize_or_zero();
                    (SIZE * 0.5 - *from).perp_dot(along).abs()
                }
                _ => f64::INFINITY,
            };
            let nearest = picture.shapes.iter().map(off).fold(f64::INFINITY, f64::min);
            assert!(nearest < 0.5, "{nearest} px off");
        }
    }
}
