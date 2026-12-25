//! Everything the map shows, as plain shapes and names in pixels. The editor
//! turns them into one draw on the graphics card.

use crate::chart::{field_directions, map_axes, orbit_directions, Reach};
use crate::cut::cut;
use crate::grab::{Handle, HandleSpot};
pub use crate::shape::{Color, Name, Shape, Spot};
use crate::shape::{Dashes, Stroke};
use crate::sign::{sign, Mark};
use crate::zones::Overlays;
use crate::{words, View};
use glam::{DVec2, DVec3};
pub use orrery_core::color::body_color;
use orrery_core::constants::AU_KM;
use orrery_core::{Body, BodyId, Facing, Kind, Orbit, OrbitMode};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

pub(crate) const SELECTED: Color = [0.376, 0.647, 0.98, 1.0];
const HOVERED: Color = [1.0, 1.0, 1.0, 0.67];
const RING: Color = [1.0, 1.0, 1.0, 0.06];
const RING_NAME: Color = [0.486, 0.522, 0.58, 1.0];
const NAME: Color = [0.788, 0.808, 0.847, 1.0];
const SELECTED_NAME: Color = [1.0, 1.0, 1.0, 1.0];
/// Where the front of a structure points.
const FRONT: Color = [0.98, 0.75, 0.14, 1.0];
/// The number of structures round a body.
const COUNT: Color = [0.78, 0.81, 0.86, 1.0];

/// An orbit smaller than this is not drawn: it would be a blot.
pub(crate) const SMALLEST_ORBIT_PX: f64 = 7.0;
/// Below this its parent's marker stands for a body.
const SMALLEST_SHOWN_PX: f64 = 9.0;
/// The nearest two distance rings may be.
const RING_GAP_PX: f64 = 70.0;
/// A structure nearer to its parent than this is counted in one mark beside it.
pub(crate) const GATHERED_PX: f64 = 22.0;
/// The least a body can be clicked at, from its middle.
const CLICK_PX: f64 = 12.0;
/// A disc bigger than this has the camera inside the body, or far too near it.
const BIGGEST_DISC_PX: f64 = 1e6;
/// The height names are placed by.
pub const NAME_HEIGHT: f64 = 14.0;

/// One frame of the map, back to front.
#[derive(Clone, Debug, Default)]
pub struct Picture {
    pub shapes: Vec<Shape>,
    pub names: Vec<Name>,
    pub spots: Vec<Spot>,
    pub handles: Vec<HandleSpot>,
}

/// What is drawn brighter or on top, besides the system itself.
#[derive(Clone, Copy, Debug)]
pub struct Highlight<'a> {
    pub selected: &'a BTreeSet<BodyId>,
    pub hovered: Option<&'a BodyId>,
    /// The handle the pointer is on, or holds.
    pub handle: Option<Handle>,
    /// Bodies that are not there yet, such as a preset on its way in.
    pub ghosts: &'a [Body],
    /// The body that would become the parent, and whether it may.
    pub zone: Option<(&'a BodyId, bool)>,
    /// What is laid over the map.
    pub overlays: Overlays,
    /// Two bodies with a line between them.
    pub measured: Option<(&'a BodyId, &'a BodyId)>,
}

impl Highlight<'_> {
    fn is_selected(&self, body: &Body) -> bool {
        self.selected.contains(&body.id)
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
    if highlight.overlays.rings {
        picture.add_distance_rings(view);
    }
    picture.add_overlays(view, highlight);
    let shown = || view.system.bodies.values().filter(|b| !b.hidden_in_editor);
    for body in shown() {
        if body.field.is_some() {
            picture.add_field(view, body, highlight);
        } else {
            picture.add_orbit(view, body, highlight);
        }
    }
    if let Some((id, allowed)) = highlight.zone {
        picture.add_zone(view, id, allowed);
    }
    for ghost in highlight.ghosts {
        picture.add_ghost(view, ghost);
    }
    // Big ones first, so that small ones stay visible.
    let mut gathered: BTreeMap<&BodyId, usize> = BTreeMap::new();
    let mut bodies: Vec<&Body> = Vec::new();
    for body in shown().filter(|body| body.field.is_none()) {
        match body.parent.as_ref().filter(|_| is_gathered(view, body)) {
            Some(parent) if !highlight.is_selected(body) => {
                *gathered.entry(parent).or_default() += 1;
            }
            _ => bodies.push(body),
        }
    }
    bodies.sort_by_key(|body| rank(&body.kind));
    let mut named = Vec::new();
    let mut counts = Vec::new();
    for body in bodies {
        let selected = highlight.is_selected(body);
        if let Some((at, radius)) = picture.add_body(view, body, selected) {
            if let Some(count) = gathered.get(&body.id) {
                counts.push((body, at, radius, *count));
            }
            let rank = if selected { 0 } else { 1 + rank(&body.kind) };
            named.push((rank, body, at, radius));
        }
    }
    if let Some((one, other)) = highlight.measured {
        picture.add_measure(view, one, other);
    }
    picture.add_handles(view, highlight);
    named.sort_by_key(|(rank, ..)| *rank);
    let mut taken = Vec::new();
    for (body, at, radius, count) in counts {
        taken.push(picture.add_count(body, at, radius, count, text_width));
    }
    for (rank, body, at, radius) in named {
        // What is selected or pointed at always says what it is.
        if !highlight.overlays.names && rank > 0 && !highlight.is_hovered(body) {
            continue;
        }
        // Past the ring round the selected body.
        let gap = if rank == 0 { 11.0 } else { 6.0 };
        let at = at + DVec2::new(radius + gap, 0.0);
        let half = DVec2::new(2.0, 0.5 * NAME_HEIGHT);
        // A linked jump point says where it goes while it is selected or pointed at.
        let text = match &body.jump {
            Some(jump) if rank == 0 || highlight.is_hovered(body) => {
                let file = std::path::Path::new(&jump.to_system_asset).file_stem();
                let file = file.map_or_else(Default::default, |file| file.to_string_lossy());
                format!("{} \u{2192} {file}", body.name)
            }
            _ => body.name.clone(),
        };
        let end = at + DVec2::new(text_width(&text), 0.0);
        let place = (at - half, end + half);
        let touches =
            |other: &(DVec2, DVec2)| place.0.cmplt(other.1).all() && place.1.cmpgt(other.0).all();
        if taken.iter().any(touches) {
            continue;
        }
        taken.push(place);
        picture.names.push(Name {
            at,
            text,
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
        Kind::Structure => 6,
        _ => 4,
    }
}

/// Whether a structure is so near its parent on the map that a number stands for it.
/// Thirty satellites would cover a planet seen from far away.
pub(crate) fn is_gathered(view: &View, body: &Body) -> bool {
    if body.kind != Kind::Structure {
        return false;
    }
    let Some(parent) = &body.parent else {
        return false;
    };
    let away = view.pixels(Some(parent), Reach::of(body).average_km);
    // Something built round its parent is as large as that.
    let radius = view.system.body(parent).and_then(|parent| parent.radius_km);
    let radius = radius.unwrap_or(0.0) * view.camera.scale;
    away.max(radius) < GATHERED_PX
}

/// How big a body is drawn when its true size would be smaller.
pub(crate) fn marker_px(body: &Body) -> f64 {
    match body.kind {
        Kind::Star => 11.0,
        Kind::Moon | Kind::Barycentre => 4.0,
        Kind::Planet => {
            let radius = body.radius_km.unwrap_or(3000.0).max(1.0);
            5.0 + ((radius / 3000.0).log10() * 2.4).clamp(-1.0, 4.0)
        }
        Kind::Marker => 6.0,
        Kind::Structure => 9.0,
        _ => 3.0,
    }
}

pub(crate) fn solid([r, g, b]: [f32; 3], alpha: f32) -> Color {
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
    fn add_line(&mut self, view: &View, stops: &[f64], at: impl Fn(f64) -> DVec3, stroke: Stroke) {
        let Stroke { width, color, .. } = stroke;
        let shapes = &mut self.shapes;
        let mut emit = |from, to| {
            shapes.push(Shape::Line {
                from,
                to,
                width,
                color,
            });
        };
        let mut dashes = Dashes::default();
        cut(
            stops,
            view.size,
            &|t| view.screen(at(t)),
            &mut |from, to| {
                if stroke.dashed {
                    dashes.add(from, to, &mut emit);
                } else {
                    emit(from, to);
                }
            },
        );
    }

    pub(crate) fn add_circle(
        &mut self,
        view: &View,
        around: Option<&BodyId>,
        km: f64,
        (across, along): (DVec3, DVec3),
        stroke: Stroke,
    ) {
        let middle = view.place(around);
        let shown = view.chart.shown_km(around, km, view.camera.spread);
        let at = |angle: f64| {
            let (sin, cos) = angle.sin_cos();
            middle + (across * cos + along * sin) * shown
        };
        self.add_line(view, &orbit_stops(0.0), at, stroke);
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
                let ring = Stroke::solid(1.0, RING);
                self.add_circle(view, Some(root), km, (DVec3::X, DVec3::Y), ring);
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
        if body.ground().is_some() {
            return;
        }
        let (Some(orbit), Some(parent)) = (&body.orbit, body.parent.as_ref()) else {
            return;
        };
        let pixels = view.pixels(Some(parent), orbit.average_distance_km);
        let fixed = orbit.mode == OrbitMode::Fixed;
        let gathered = is_gathered(view, body) && !highlight.is_selected(body);
        if gathered || fixed || pixels < SMALLEST_ORBIT_PX || !(0.0..1.0).contains(&orbit.roundness)
        {
            return;
        }
        let selected = highlight.is_selected(body);
        let color = if selected {
            SELECTED
        } else if highlight.is_hovered(body) {
            HOVERED
        } else {
            // Many of them can share one low orbit.
            let faint = body.kind == Kind::Structure;
            solid(body_color(body), if faint { 0.22 } else { 0.44 })
        };
        let thick = if selected { 2.0 } else { 1.1 };
        self.add_orbit_line(view, parent, orbit, Stroke::solid(thick, color));
        if selected && orbit.tilt_deg > 0.05 {
            self.add_crossing(view, parent, orbit);
        }
    }

    /// The path of a body round `parent`.
    pub(crate) fn add_orbit_line(
        &mut self,
        view: &View,
        parent: &BodyId,
        orbit: &Orbit,
        stroke: Stroke,
    ) {
        let middle = view.place(Some(parent));
        let (towards, along) = orbit_directions(orbit);
        let (length, roundness) = (orbit.average_distance_km, orbit.roundness);
        let width = length * (1.0 - roundness * roundness).sqrt();
        let at = |turn: f64| {
            let (sin, cos) = turn.sin_cos();
            let place = towards * (length * (cos - roundness)) + along * (width * sin);
            middle + view.chart.squeezed(Some(parent), place, view.camera.spread)
        };
        self.add_line(view, &orbit_stops(roundness), at, stroke);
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
            Stroke::solid(1.5, SELECTED)
        } else if highlight.is_hovered(body) {
            Stroke::solid(1.5, solid([1.0; 3], 0.33))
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
        // A ring round a point that leads somewhere.
        if body.jump.is_some() {
            self.shapes.push(Shape::Ring {
                at,
                radius: radius + 3.0,
                width: 1.5,
                color,
            });
        }
        match body.kind {
            Kind::Star => self.shapes.push(Shape::Star { at, radius, color }),
            Kind::Cloud => self.shapes.push(Shape::Glow {
                at,
                radius,
                color: solid(body_color(body), 0.3),
            }),
            Kind::Marker => self.shapes.push(Shape::Diamond { at, radius, color }),
            Kind::Barycentre => self.add_balance_point(at, radius, color),
            Kind::Structure => {
                self.add_sign(body, at, radius);
                self.add_facing(view, body, at, radius);
            }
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

    /// Something man-made, drawn from its own parts.
    pub(crate) fn add_sign(&mut self, body: &Body, at: DVec2, radius: f64) {
        for (mark, color) in sign(body) {
            let color = solid(color, 1.0);
            self.shapes.push(match mark {
                Mark::Bar { from, to, width } => Shape::Line {
                    from: at + from * radius,
                    to: at + to * radius,
                    width: (width * radius).max(1.0),
                    color,
                },
                Mark::Disc { at: off, radius: r } => Shape::Ball {
                    at: at + off * radius,
                    radius: (r * radius).max(0.8),
                    color,
                    light: DVec2::ZERO,
                },
                Mark::Hoop {
                    at: off,
                    radius: r,
                    width,
                } => Shape::Ring {
                    at: at + off * radius,
                    radius: r * radius,
                    width: (width * radius).max(1.0),
                    color,
                },
            });
        }
    }

    /// A tick towards where its front points. One that turns by itself gets a curved
    /// arrow: the time of the map counts days, and it turns by seconds.
    fn add_facing(&mut self, view: &View, body: &Body, at: DVec2, radius: f64) {
        if body.facing() == Facing::Itself {
            self.add_turning(at, radius + 5.0);
            return;
        }
        let turn = view.system.facing(body, view.chart.days(), 0.0);
        let front = view.direction(map_axes(turn * DVec3::NEG_Z));
        // Seen from its front or back there is no way to point.
        if front.length() < 0.15 {
            return;
        }
        let front = front.normalize();
        let tip = at + front * (radius + 8.0);
        self.add_piece(at + front * (radius + 2.0), tip, 1.4, FRONT);
        for side in [front.perp(), -front.perp()] {
            self.add_piece(tip, tip - front * 2.6 + side * 2.2, 1.2, FRONT);
        }
    }

    /// A curved arrow round the lower right.
    fn add_turning(&mut self, at: DVec2, radius: f64) {
        const STEPS: i32 = 9;
        let place = |k: i32| {
            let angle = -0.35 + f64::from(k) / f64::from(STEPS) * 1.9;
            at + DVec2::from_angle(angle) * radius
        };
        for k in 0..STEPS {
            self.add_piece(place(k), place(k + 1), 1.3, FRONT);
        }
        let tip = place(STEPS);
        let back = (place(STEPS - 2) - tip).normalize_or_zero();
        for side in [back.perp(), -back.perp()] {
            self.add_piece(tip, tip + back * 3.4 + side * 2.6, 1.3, FRONT);
        }
    }

    /// How many structures are round a body that is seen from too far away to show
    /// them. Returns the room it takes.
    fn add_count(
        &mut self,
        body: &Body,
        at: DVec2,
        radius: f64,
        count: usize,
        text_width: &mut dyn FnMut(&str) -> f64,
    ) -> (DVec2, DVec2) {
        let mark = at + DVec2::new(0.0, -radius - 12.0);
        self.shapes.push(Shape::Square {
            at: mark,
            radius: 4.0,
            color: COUNT,
        });
        self.shapes.push(Shape::Square {
            at: mark,
            radius: 2.0,
            color: [0.043, 0.071, 0.125, 1.0],
        });
        let text = count.to_string();
        let start = mark + DVec2::new(8.0, 0.0);
        let end = start + DVec2::new(text_width(&text), 0.5 * NAME_HEIGHT);
        self.names.push(Name {
            at: start,
            text,
            color: COUNT,
        });
        self.spots.push(Spot {
            id: body.id.clone(),
            at: mark,
            radius: 7.0,
        });
        (mark - DVec2::new(4.0, 0.5 * NAME_HEIGHT), end)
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
        let highlight = Highlight {
            selected: &BTreeSet::new(),
            hovered: None,
            handle: None,
            ghosts: &[],
            zone: None,
            overlays: Overlays::default(),
            measured: None,
        };
        picture(&view, highlight, &mut width)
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
    fn many_satellites_are_one_mark_from_far_and_all_there_from_near() {
        let (mut system, _) = open(include_str!("../../samples/halcyon.starsystem"));
        let planet = system.bodies.values().find(|b| b.name == "Veyra").unwrap();
        let (planet, radius) = (planet.id.clone(), planet.radius_km.unwrap());
        for k in 0..12 {
            let id = BodyId::new(format!("sat{k:05}"));
            let mut body = Body::new(id, format!("Sat {k}"), Kind::Structure);
            body.parent = Some(planet.clone());
            body.orbit = Some(Orbit::circle(1.1 * radius, 30.0 * f64::from(k)));
            system.insert(body);
        }
        let chart = Chart::new(&system, 0.0);
        let mut motion = Motion::new(&system, &chart, SIZE).unwrap();
        motion.smooth = false;
        let count = |motion: &Motion| {
            let picture = draw(&system, &chart, motion);
            let is_sat = |spot: &&Spot| spot.id.as_str().starts_with("sat");
            let mark = picture.names.iter().any(|name| name.text == "12");
            (picture.spots.iter().filter(is_sat).count(), mark)
        };
        assert_eq!(count(&motion), (0, true));
        // The first flight shows the moons too, the second one goes near.
        motion.fly_to(&system, &chart, &planet, SIZE);
        motion.fly_to(&system, &chart, &planet, SIZE);
        assert_eq!(count(&motion), (12, false));
        motion.fly_to(&system, &chart, &BodyId::new("sat00003"), SIZE);
        let picture = draw(&system, &chart, &motion);
        assert!(picture.spots.iter().any(|spot| spot.id == planet));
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
