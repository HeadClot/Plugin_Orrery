//! Where the map looks, and smooth flights from one view to another.

use crate::chart::{Chart, Reach};
use crate::picture::GATHERED_PX;
use crate::View;
use glam::{DVec2, DVec3};
use orrery_core::constants::AU_KM;
use orrery_core::{Body, BodyId, Kind, System};

/// Pixels for a kilometre: the whole of the largest system, and a small rock.
const SCALES: [f64; 2] = [1e-11, 20.0];
/// Almost from the side. Fully from the side, flat orbits would vanish.
const MOST_TILT: f64 = 1.45;
/// The tilt of the "Tilted" button.
const SIDE_TILT: f64 = 1.05;
const FLIGHT_SECONDS: f64 = 0.42;
/// How big a body without a size counts as, when flying to it.
const POINT_KM: f64 = 100.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    /// The body the camera follows.
    pub focus: BodyId,
    /// The middle of the screen, seen from that body, in map kilometres.
    pub offset_km: DVec3,
    /// Pixels for one map kilometre.
    pub scale: f64,
    /// 0 looks straight down. In radians.
    pub tilt: f64,
    /// Turned about the up axis, in radians.
    pub yaw: f64,
    /// 0 is true scale, 1 is spread out.
    pub spread: f64,
}

/// A flight from one camera to another. Both follow the same body.
#[derive(Clone, Debug)]
struct Flight {
    from: Camera,
    to: Camera,
    seconds: f64,
}

impl Flight {
    fn camera(&self) -> Camera {
        let (from, to) = (&self.from, &self.to);
        let part = ease(self.seconds / FLIGHT_SECONDS);
        let mix = |a: f64, b: f64| a + (b - a) * part;
        let scale = mix(from.scale.ln(), to.scale.ln()).exp();
        // The way across follows the zoom. Then the target glides to the middle
        // of the screen, and never flies off it first.
        let (wide, end) = (1.0 / from.scale, 1.0 / to.scale);
        let left = if (wide / end).ln().abs() > 0.01 {
            (1.0 / scale - end) / (wide - end)
        } else {
            1.0 - part
        };
        Camera {
            focus: to.focus.clone(),
            offset_km: to.offset_km + (from.offset_km - to.offset_km) * left,
            scale,
            tilt: mix(from.tilt, to.tilt),
            yaw: mix(from.yaw, to.yaw),
            spread: mix(from.spread, to.spread),
        }
    }
}

/// Slow, fast, slow.
fn ease(part: f64) -> f64 {
    let part = part.clamp(0.0, 1.0);
    if part < 0.5 {
        4.0 * part.powi(3)
    } else {
        1.0 - (2.0 - 2.0 * part).powi(3) / 2.0
    }
}

/// The camera and where it is going. Every move by hand stops a flight.
#[derive(Clone, Debug)]
pub struct Motion {
    camera: Camera,
    flight: Option<Flight>,
    /// Off: every flight arrives at once.
    pub smooth: bool,
}

/// How far out the map reaches round a star like the Sun that has nothing yet.
const LONE_STAR_AU: f64 = 2.0;

impl Motion {
    /// The whole system, spread out, from above. `None` for an empty system.
    pub fn new(system: &System, chart: &Chart, size: DVec2) -> Option<Self> {
        let camera = Camera {
            focus: chart.root()?.clone(),
            offset_km: DVec3::ZERO,
            scale: 1e-6,
            tilt: 0.0,
            yaw: 0.0,
            spread: 1.0,
        };
        let mut motion = Self {
            camera,
            flight: None,
            smooth: false,
        };
        motion.show_all(system, chart, size);
        motion.smooth = true;
        Some(motion)
    }

    pub fn camera(&self) -> &Camera {
        &self.camera
    }

    /// Where a flight ends; the camera itself when it stands still.
    pub fn goal(&self) -> &Camera {
        self.flight
            .as_ref()
            .map_or(&self.camera, |flight| &flight.to)
    }

    /// Moves a flight on. `true` while there is more to come.
    pub fn advance(&mut self, seconds: f64) -> bool {
        let Some(flight) = &mut self.flight else {
            return false;
        };
        flight.seconds += seconds;
        self.camera = flight.camera();
        if flight.seconds >= FLIGHT_SECONDS {
            self.camera = flight.to.clone();
            self.flight = None;
        }
        self.flight.is_some()
    }

    fn fly(&mut self, to: Camera) {
        if self.smooth {
            self.flight = Some(Flight {
                from: self.camera.clone(),
                to,
                seconds: 0.0,
            });
        } else {
            self.camera = to;
            self.flight = None;
        }
    }

    /// Flies to a body and shows it with everything that goes round it. A field
    /// is shown round its parent.
    pub fn fly_to(&mut self, system: &System, chart: &Chart, id: &BodyId, size: DVec2) {
        let Some(mut body) = system.body(id) else {
            return;
        };
        if body.kind == Kind::Field {
            let parent = body.parent.as_ref().and_then(|parent| system.body(parent));
            body = parent.unwrap_or(body);
        }
        // Follow the new body without a jump.
        let spread = self.camera.spread;
        let moved = chart.seen_from(system, &self.camera.focus, &body.id, spread);
        let goal = self.goal().clone();
        self.camera.focus = body.id.clone();
        self.camera.offset_km += moved;
        let mut far = extent_km(system, chart, body, goal.spread, 1.12);
        // Already there: go on to what is close to it, which the moons keep small.
        let is_there = goal.focus == body.id && goal.offset_km.length() * goal.scale < 1.0;
        let scale = |far: f64| limit_scale(0.46 * size.min_element().max(1.0) / far);
        if is_there && (scale(far) / goal.scale - 1.0).abs() < 1e-3 {
            far = low_km(system, chart, body, &goal).map_or(far, |low| low.min(far));
        }
        self.fly(Camera {
            focus: body.id.clone(),
            offset_km: DVec3::ZERO,
            scale: scale(far),
            ..goal
        });
    }

    /// Follows another body from now on, without moving the picture.
    pub fn follow(&mut self, system: &System, chart: &Chart, id: &BodyId) {
        self.stop();
        let moved = chart.seen_from(system, &self.camera.focus, id, self.camera.spread);
        self.camera.offset_km += moved;
        self.camera.focus = id.clone();
    }

    /// Keeps the picture as it is when distances on the map change. `by` tells how
    /// much longer they become at a spread.
    pub fn stretch(&mut self, by: impl Fn(f64) -> f64) {
        let flight = self.flight.as_mut();
        let ends = flight.map(|flight| [&mut flight.from, &mut flight.to]);
        for camera in std::iter::once(&mut self.camera).chain(ends.into_iter().flatten()) {
            let longer = by(camera.spread);
            camera.scale = limit_scale(camera.scale / longer);
            camera.offset_km *= longer;
        }
    }

    /// Flies to a body and shows everything up to `km` from it.
    pub fn show_out_to(
        &mut self,
        system: &System,
        chart: &Chart,
        id: &BodyId,
        km: f64,
        size: DVec2,
    ) {
        let goal = self.goal().clone();
        self.follow(system, chart, id);
        let far = chart.shown_km(Some(id), km, goal.spread).max(1.0);
        self.fly(Camera {
            focus: id.clone(),
            offset_km: DVec3::ZERO,
            scale: limit_scale(0.44 * size.min_element().max(1.0) / far),
            ..goal
        });
    }

    /// Flies back until the whole system is in view.
    pub fn show_all(&mut self, system: &System, chart: &Chart, size: DVec2) {
        let Some(root) = chart.root() else {
            return;
        };
        let star = system.body(root).and_then(|body| body.star.as_ref());
        match star.filter(|_| system.children(Some(root)).is_empty()) {
            // Room for planets, or the first one would land right beside the star.
            Some(star) => {
                let warmth = star.brightness_suns.sqrt().clamp(0.1, 30.0);
                self.show_out_to(system, chart, root, LONE_STAR_AU * AU_KM * warmth, size);
            }
            None => self.fly_to(system, chart, root, size),
        }
    }

    /// Between true scale and spread out. What the camera follows stays framed
    /// the same way while the distances change.
    pub fn set_spread(&mut self, system: &System, chart: &Chart, spread_out: bool) {
        let mut to = self.goal().clone();
        let spread = f64::from(u8::from(spread_out));
        if let Some(body) = system.body(&to.focus) {
            let before = extent_km(system, chart, body, to.spread, 1.0);
            let after = extent_km(system, chart, body, spread, 1.0);
            to.scale = limit_scale(to.scale * before / after);
            to.offset_km *= after / before;
        }
        to.spread = spread;
        self.fly(to);
    }

    /// Between straight down and from the side.
    pub fn set_tilted(&mut self, tilted: bool) {
        let mut to = self.goal().clone();
        to.tilt = if tilted { SIDE_TILT } else { 0.0 };
        if !tilted {
            to.yaw = 0.0;
        }
        self.fly(to);
    }

    /// Stops a flight where it is.
    pub fn stop(&mut self) {
        self.flight = None;
    }

    /// Zooms by `factor`. What is under the pixel `at` stays under it.
    pub fn zoom(&mut self, system: &System, chart: &Chart, size: DVec2, at: DVec2, factor: f64) {
        self.stop();
        let before = View::new(system, chart, &self.camera, size).on_ground(at);
        let was = self.camera.scale;
        self.camera.scale = limit_scale(was * factor);
        if let Some(under) = before {
            self.camera.offset_km += under * (1.0 - was / self.camera.scale);
        }
    }

    /// Drags the map: what was under the pixel `from` is now under `to`.
    pub fn pan(&mut self, system: &System, chart: &Chart, size: DVec2, from: DVec2, to: DVec2) {
        self.stop();
        let view = View::new(system, chart, &self.camera, size);
        if let (Some(from), Some(to)) = (view.on_ground(from), view.on_ground(to)) {
            self.camera.offset_km += from - to;
        }
    }

    /// Turns and tilts the map by hand, in radians.
    pub fn look(&mut self, yaw: f64, tilt: f64) {
        self.stop();
        self.camera.yaw += yaw;
        self.camera.tilt = (self.camera.tilt + tilt).clamp(0.0, MOST_TILT);
    }

    /// Keeps the same part of the system in view when the map changes size.
    pub fn resize(&mut self, from: DVec2, to: DVec2) {
        let ratio = to.min_element().max(1.0) / from.min_element().max(1.0);
        self.camera.scale = limit_scale(self.camera.scale * ratio);
        if let Some(flight) = &mut self.flight {
            for camera in [&mut flight.from, &mut flight.to] {
                camera.scale = limit_scale(camera.scale * ratio);
            }
        }
    }
}

fn limit_scale(scale: f64) -> f64 {
    scale.clamp(SCALES[0], SCALES[1])
}

/// How far from `body` the map must reach to show the structures round it that are
/// only a number `now`.
fn low_km(system: &System, chart: &Chart, body: &Body, now: &Camera) -> Option<f64> {
    let children = chart.children(&body.id).iter();
    let structures = children
        .filter_map(|id| system.body(id))
        .filter(|child| child.kind == Kind::Structure);
    structures
        .map(|child| chart.shown_km(Some(&body.id), Reach::of(child).outer_km, now.spread))
        .filter(|shown| shown * now.scale < GATHERED_PX)
        .map(|shown| shown * 1.4)
        .reduce(f64::max)
}

/// How far from `body` the map must reach to show it and its children.
fn extent_km(system: &System, chart: &Chart, body: &Body, spread: f64, room: f64) -> f64 {
    let mut size = body.radius_km.filter(|km| *km > 0.0).unwrap_or(POINT_KM);
    if body.kind == Kind::Structure {
        // A point says nothing without what it goes round.
        let parent = body.parent.as_ref();
        let away = chart.shown_km(parent, Reach::of(body).average_km, spread);
        size = (0.3 * away).max(0.2);
    }
    chart
        .children(&body.id)
        .iter()
        .filter_map(|id| system.body(id))
        .map(|child| chart.shown_km(Some(&body.id), Reach::of(child).outer_km, spread) * room)
        .fold(size * 5.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: DVec2 = DVec2::new(1200.0, 800.0);

    fn halcyon() -> (System, Chart) {
        let text = include_str!("../../samples/halcyon.starsystem");
        let system = orrery_core::from_text(text).unwrap().system;
        let chart = Chart::new(&system, 0.0);
        (system, chart)
    }

    fn named(system: &System, name: &str) -> BodyId {
        let mut bodies = system.bodies.values();
        bodies.find(|body| body.name == name).unwrap().id.clone()
    }

    #[test]
    fn a_lone_star_has_room_for_planets() {
        let (mut system, _) = halcyon();
        let star = named(&system, "Halcyon");
        system.bodies.retain(|id, _| *id == star);
        let chart = Chart::new(&system, 0.0);
        let motion = Motion::new(&system, &chart, SIZE).unwrap();
        let shown_au = 0.5 * SIZE.y / motion.camera().scale / AU_KM;
        assert!((0.5..10.0).contains(&shown_au), "{shown_au}");
    }

    #[test]
    fn the_first_view_holds_every_body() {
        let (system, chart) = halcyon();
        let motion = Motion::new(&system, &chart, SIZE).unwrap();
        let view = View::new(&system, &chart, motion.camera(), SIZE);
        for id in system.bodies.keys() {
            assert!(
                view.is_on_map(view.screen(view.place(Some(id))), 0.0),
                "{id}"
            );
        }
    }

    #[test]
    fn zooming_and_dragging_keep_the_point_under_the_pointer() {
        let (system, chart) = halcyon();
        let mut motion = Motion::new(&system, &chart, SIZE).unwrap();
        motion.look(0.7, 0.9);
        let planet = named(&system, "Osmund");
        let at = |motion: &Motion| {
            let view = View::new(&system, &chart, motion.camera(), SIZE);
            view.screen(view.place(Some(&planet)))
        };
        let before = at(&motion);
        // The planet's orbit is tilted a little: it is not quite in the plane.
        motion.zoom(&system, &chart, SIZE, before, 3.0);
        assert!(at(&motion).distance(before) < 25.0);
        let start = at(&motion);
        motion.pan(
            &system,
            &chart,
            SIZE,
            start,
            start + DVec2::new(40.0, -25.0),
        );
        assert!(at(&motion).distance(start + DVec2::new(40.0, -25.0)) < 1e-6);
    }

    #[test]
    fn a_flight_starts_where_it_was_and_ends_on_the_body() {
        let (system, chart) = halcyon();
        let mut motion = Motion::new(&system, &chart, SIZE).unwrap();
        let moon = named(&system, "Osmund III");
        let at = |motion: &Motion| {
            let view = View::new(&system, &chart, motion.camera(), SIZE);
            view.screen(view.place(Some(&moon)))
        };
        let before = at(&motion);
        motion.fly_to(&system, &chart, &moon, SIZE);
        assert!(at(&motion).distance(before) < 1e-6, "jumped at the start");
        let mut last = before.distance(SIZE / 2.0);
        while motion.advance(0.01) {
            let left = at(&motion).distance(SIZE / 2.0);
            assert!(left <= last + 1e-6, "flew away from its goal");
            last = left;
        }
        assert!(at(&motion).distance(SIZE / 2.0) < 1e-9);
    }
}
