//! What dragging a body, its orbit line or a handle does.
//!
//! Every step starts from the body as it was when the drag began, so that nothing
//! adds up and going back to the start gives the start.

use super::handles::{beside, handles, Handle};
use super::snap::{self, Snapped};
use crate::chart::{field_directions, orbit_directions, Reach};
use crate::edits::{room, What};
use crate::pick::Hit;
use crate::View;
use glam::{DVec2, DVec3};
use orrery_core::constants::MAX_DISTANCE_KM;
use orrery_core::orbit::wrap_degrees;
use orrery_core::{Body, BodyId, OrbitMode};

/// The longest and thinnest an orbit can be dragged.
pub(crate) const MOST_ROUNDNESS: f64 = 0.99;
/// Nothing is dragged nearer than this.
pub(crate) const NEAREST_KM: f64 = 50.0;
/// Degrees of tilt for one pixel.
const TILT: f64 = 0.4;

/// What the mouse took hold of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grab {
    Body,
    /// The orbit line, or the whole of a field.
    Size,
    Handle(Handle),
}

/// A value to show beside the pointer.
#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Closest(f64),
    Farthest(f64),
    Average(f64),
    Roundness(f64),
    /// In days. Never ends when nothing holds the body.
    OrbitTime(f64),
    /// How long a ship takes, in seconds.
    Travel {
        from: String,
        seconds: f64,
    },
    Phase(f64),
    /// In degrees. Above 90 the body goes round backwards.
    Tilt(f64),
    Direction(f64),
    Inner(f64),
    Outer(f64),
    Between(f64, f64),
}

/// One step of a drag: the body as it is now, and what to say about it.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub body: Body,
    pub lines: Vec<Line>,
    pub snapped: Option<Snapped>,
}

/// A drag that changes a body.
#[derive(Clone, Debug)]
pub struct Drag {
    /// The body when the drag began.
    body: Body,
    parent: BodyId,
    grab: Grab,
    start: DVec2,
    /// From the pointer to what it took hold of. Kept, so that nothing jumps.
    off: DVec2,
    /// The same for a line, along the way out, in map kilometres.
    slack: f64,
    /// Where the body was along its orbit.
    angle_deg: f64,
}

impl Drag {
    /// Takes hold of what is under the pointer. `None` for something that cannot
    /// be dragged: the middle of the system, or a locked body.
    pub fn new(view: &View, hit: &Hit, at: DVec2) -> Option<Self> {
        let body = view.system.body(hit.id())?.clone();
        let parent = body.parent.clone()?;
        // A base is moved by its latitude and longitude.
        if body.locked || body.ground().is_some() {
            return None;
        }
        let (grab, off) = match hit {
            Hit::Body(id) => (Grab::Body, view.screen(view.place(Some(id))) - at),
            Hit::Orbit(_) | Hit::Field(_) => (Grab::Size, DVec2::ZERO),
            Hit::Handle(_, handle) => {
                let all = handles(view, &body);
                let spot = all.into_iter().find(|spot| spot.handle == *handle)?;
                (Grab::Handle(*handle), spot.at - at)
            }
        };
        let mut drag = Self {
            angle_deg: room::angle_deg(view.system, &body, view.chart.days()),
            body,
            parent,
            grab,
            start: at,
            off,
            slack: 0.0,
        };
        if grab == Grab::Size {
            let was = Reach::of(&drag.body).average_km;
            let shown = |km| {
                view.chart
                    .shown_km(Some(&drag.parent), km, view.camera.spread)
            };
            drag.slack = drag
                .size_at(view, at)
                .map_or(0.0, |km| shown(km) - shown(was));
        }
        Some(drag)
    }

    pub fn id(&self) -> &BodyId {
        &self.body.id
    }

    pub fn name(&self) -> &str {
        &self.body.name
    }

    /// The handle that is held, to show it as such.
    pub fn handle(&self) -> Option<Handle> {
        match self.grab {
            Grab::Handle(handle) => Some(handle),
            _ => None,
        }
    }

    /// What the step to undo is called.
    pub fn what(&self) -> What {
        match self.grab {
            Grab::Body => What::Move,
            Grab::Handle(Handle::Tilt) => What::Tilt,
            Grab::Handle(Handle::Direction) => What::Turn,
            _ => What::Reshape,
        }
    }

    /// The body with the pointer at `at`. `None` when its orbit is seen from the
    /// edge, where the pointer says nothing.
    pub fn to(&self, view: &View, at: DVec2, snap: bool) -> Option<Moved> {
        let mut moved = Moved {
            body: self.body.clone(),
            lines: Vec::new(),
            snapped: None,
        };
        match self.grab {
            Grab::Body => self.slide(view, at + self.off, &mut moved)?,
            Grab::Size => self.resize(view, at, snap, &mut moved)?,
            Grab::Handle(Handle::Tilt) => self.tilt(at, snap, &mut moved)?,
            Grab::Handle(Handle::Direction) => self.turn(view, at + self.off, snap, &mut moved)?,
            Grab::Handle(Handle::Closest) => {
                self.move_end(view, at + self.off, snap, true, &mut moved)?;
            }
            Grab::Handle(Handle::Farthest) => {
                self.move_end(view, at + self.off, snap, false, &mut moved)?;
            }
            Grab::Handle(Handle::Inner) => {
                self.move_edge(view, at + self.off, snap, true, &mut moved)?;
            }
            Grab::Handle(Handle::Outer) => {
                self.move_edge(view, at + self.off, snap, false, &mut moved)?;
            }
        }
        Some(moved)
    }

    /// The pointer in the plane of the orbit, map kilometres from the parent.
    fn on(&self, view: &View, at: DVec2, plane: (DVec3, DVec3)) -> Option<DVec2> {
        view.on_plane(at, view.place(Some(&self.parent)), plane)
    }

    fn real_km(&self, view: &View, map_km: f64) -> f64 {
        let parent = Some(&self.parent);
        let km = view
            .chart
            .real_km(parent, map_km.max(0.0), view.camera.spread);
        self.limit(view, km)
    }

    /// Outside the parent, and no farther than what stays accurate.
    fn limit(&self, view: &View, km: f64) -> f64 {
        let parent = view.system.body(&self.parent);
        let surface = parent.and_then(|parent| parent.radius_km).unwrap_or(0.0);
        km.clamp((surface * 1.05).max(NEAREST_KM), MAX_DISTANCE_KM)
    }

    /// Where a time turns the body to after its orbit time changed: it stays
    /// where it is on the screen.
    fn keep_place(&self, view: &View, body: &mut Body) {
        let phase = room::phase_deg(view.system, body, self.angle_deg, view.chart.days());
        if let Some(orbit) = &mut body.orbit {
            orbit.phase_deg = phase;
        }
    }

    fn times(&self, view: &View, body: &Body, km: f64) -> [Option<Line>; 2] {
        let time = body.orbit.as_ref();
        let time = time.map(|_| Line::OrbitTime(view.system.orbit_time_days(body)));
        let from = view.system.body(&self.parent);
        let travel = from
            .zip(view.system.travel_seconds(km))
            .map(|(from, seconds)| Line::Travel {
                from: from.name.clone(),
                seconds,
            });
        [time, travel]
    }

    /// Slides the body along its orbit, or anywhere when it has none.
    fn slide(&self, view: &View, at: DVec2, moved: &mut Moved) -> Option<()> {
        let orbit = moved.body.orbit.as_mut()?;
        if orbit.mode == OrbitMode::Fixed {
            // Over the flat plane, at the height it has.
            let was = view.chart.beside(&self.body.id);
            let height = beside(view, Some(&self.parent), was) - view.place(Some(&self.parent));
            let level = view.place(Some(&self.parent)) + DVec3::Z * height.z;
            let on = view.on_plane(at, level, (DVec3::X, DVec3::Y))?;
            let shown = on.extend(height.z);
            let km = self.real_km(view, shown.length());
            let place = shown.normalize_or(DVec3::X) * km;
            // Back to the axes of the file, where Y is up.
            orbit.fixed_position_km = Some([place.x, was.z, -place.y]);
            moved.lines.push(Line::Average(km));
            return Some(());
        }
        let on = self.on(view, at, orbit_directions(orbit))?;
        let angle = room::angle_from_direction(on.y.atan2(on.x), orbit.roundness);
        let phase = room::phase_deg(view.system, &moved.body, angle, view.chart.days());
        moved.body.orbit.as_mut()?.phase_deg = phase;
        moved.lines.push(Line::Phase(phase));
        Some(())
    }

    /// The average distance of an orbit, of the same shape, through the pointer.
    fn size_at(&self, view: &View, at: DVec2) -> Option<f64> {
        let parent = Some(&self.parent);
        let real = |on: DVec2| view.chart.real_km(parent, on.length(), view.camera.spread);
        if let Some(orbit) = &self.body.orbit {
            let on = self.on(view, at, orbit_directions(orbit))?;
            let round = orbit.roundness;
            let share = (1.0 - round * round) / (1.0 + round * on.y.atan2(on.x).cos());
            return Some(real(on) / share);
        }
        let field = self.body.field.as_ref()?;
        self.on(view, at, field_directions(field)).map(real)
    }

    fn resize(&self, view: &View, at: DVec2, snap: bool, moved: &mut Moved) -> Option<()> {
        let parent = Some(&self.parent);
        let shown = view
            .chart
            .shown_km(parent, self.size_at(view, at)?, view.camera.spread);
        let mut km = self.real_km(view, shown - self.slack);
        if snap {
            let ratios = self.body.orbit.is_some();
            (km, moved.snapped) = snap::distance(view, &self.parent, &self.body, km, ratios, &[]);
        }
        room::set_average_km(&mut moved.body, km);
        if moved.body.orbit.is_some() {
            self.keep_place(view, &mut moved.body);
            moved.lines.push(Line::Average(km));
            let times = self.times(view, &moved.body, km);
            moved.lines.extend(times.into_iter().flatten());
        } else {
            let reach = Reach::of(&moved.body);
            moved
                .lines
                .push(Line::Between(reach.inner_km, reach.outer_km));
        }
        Some(())
    }

    /// Moves the closest or the farthest point. The other one stays.
    fn move_end(
        &self,
        view: &View,
        at: DVec2,
        snap: bool,
        closest: bool,
        moved: &mut Moved,
    ) -> Option<()> {
        let orbit = moved.body.orbit.as_mut()?;
        let (near, far) = (orbit.closest_km(), orbit.farthest_km());
        let on = self.on(view, at, orbit_directions(orbit))?;
        let mut km = self.real_km(view, if closest { on.x } else { -on.x });
        let other = if closest { far } else { near };
        if snap {
            let circle = [(other, Snapped::Circle)];
            (km, moved.snapped) =
                snap::distance(view, &self.parent, &self.body, km, false, &circle);
        }
        // How far apart the ends may be. A file may already have a longer orbit.
        let most = MOST_ROUNDNESS.max(orbit.roundness);
        let share = (1.0 - most) / (1.0 + most);
        km = if closest {
            km.clamp(far * share, far)
        } else {
            km.clamp(near, near / share)
        };
        orbit.set_ends(km, other);
        let round = orbit.roundness;
        self.keep_place(view, &mut moved.body);
        moved.lines.push(if closest {
            Line::Closest(km)
        } else {
            Line::Farthest(km)
        });
        moved.lines.push(Line::Roundness(round));
        let times = self.times(view, &moved.body, km);
        moved.lines.extend(times.into_iter().flatten());
        Some(())
    }

    /// Moves one edge of a field. The other one stays.
    fn move_edge(
        &self,
        view: &View,
        at: DVec2,
        snap: bool,
        inner: bool,
        moved: &mut Moved,
    ) -> Option<()> {
        let field = moved.body.field.as_mut()?;
        let on = self.on(view, at, field_directions(field))?;
        let mut km = self.real_km(view, on.length());
        if snap {
            (km, moved.snapped) = snap::distance(view, &self.parent, &self.body, km, false, &[]);
        }
        if inner {
            field.inner_km = km.min(field.outer_km * 0.98);
            moved.lines.push(Line::Inner(field.inner_km));
        } else {
            field.outer_km = km.max(field.inner_km * 1.02);
            moved.lines.push(Line::Outer(field.outer_km));
        }
        Some(())
    }

    fn tilt(&self, at: DVec2, snap: bool, moved: &mut Moved) -> Option<()> {
        let orbit = moved.body.orbit.as_mut()?;
        let up = self.start.y - at.y;
        let mut tilt = (orbit.tilt_deg + up * TILT).clamp(0.0, 180.0);
        if snap {
            (tilt, moved.snapped) = snap::angle(tilt, 5.0, 1.2);
        }
        orbit.tilt_deg = (tilt * 100.0).round() / 100.0;
        moved.lines.push(Line::Tilt(orbit.tilt_deg));
        Some(())
    }

    /// Points the long end of the orbit at the pointer.
    fn turn(&self, view: &View, at: DVec2, snap: bool, moved: &mut Moved) -> Option<()> {
        let orbit = moved.body.orbit.as_mut()?;
        let mut unturned = orbit.clone();
        unturned.orbit_direction_deg = 0.0;
        let on = self.on(view, at, orbit_directions(&unturned))?;
        // The pointer is at the far end; the direction is that of the near one.
        let mut turn = on.y.atan2(on.x).to_degrees() + 180.0;
        if snap {
            (turn, moved.snapped) = snap::angle(turn, 15.0, 3.0);
        }
        orbit.orbit_direction_deg = wrap_degrees(turn);
        moved.lines.push(Line::Direction(orbit.orbit_direction_deg));
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Chart, Motion};
    use orrery_core::{Orbit, System};

    const SIZE: DVec2 = DVec2::new(1400.0, 900.0);

    /// Drags a body of Halcyon and hands over what it was and what became of it.
    fn drag(name: &str, handle: Option<Handle>, by: DVec2) -> (Body, Moved) {
        let text = include_str!("../../../samples/halcyon.starsystem");
        let system: System = orrery_core::from_text(text).unwrap().system;
        let chart = Chart::new(&system, 0.0);
        let mut motion = Motion::new(&system, &chart, SIZE).unwrap();
        motion.look(0.0, 0.6);
        let view = View::new(&system, &chart, motion.camera(), SIZE);
        let body = system.bodies.values().find(|b| b.name == name).unwrap();
        let (hit, at) = match handle {
            Some(handle) => {
                let all = handles(&view, body);
                let spot = all.iter().find(|spot| spot.handle == handle).unwrap();
                (Hit::Handle(body.id.clone(), handle), spot.at)
            }
            None => {
                let at = view.screen(view.place(Some(&body.id)));
                (Hit::Body(body.id.clone()), at)
            }
        };
        // Taken hold of a little beside its middle.
        let start = at + DVec2::new(4.0, -3.0);
        let drag = Drag::new(&view, &hit, start).unwrap();
        let moved = drag.to(&view, start + by, false).unwrap();
        (body.clone(), moved)
    }

    fn orbit(body: &Body) -> &Orbit {
        body.orbit.as_ref().unwrap()
    }

    fn same(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-9 * a.abs().max(1.0), "{a} and {b}");
    }

    #[test]
    fn one_end_moves_and_the_other_stays() {
        let (was, moved) = drag("Osmund", Some(Handle::Closest), DVec2::new(-30.0, 0.0));
        same(orbit(&was).farthest_km(), orbit(&moved.body).farthest_km());
        assert!(orbit(&was).closest_km() != orbit(&moved.body).closest_km());
        let (was, moved) = drag("Osmund", Some(Handle::Farthest), DVec2::new(-30.0, 0.0));
        same(orbit(&was).closest_km(), orbit(&moved.body).closest_km());
        assert!(orbit(&was).farthest_km() < orbit(&moved.body).farthest_km());
    }

    #[test]
    fn nothing_jumps_when_a_drag_begins() {
        for handle in [None, Some(Handle::Closest), Some(Handle::Farthest)] {
            let (was, moved) = drag("Osmund", handle, DVec2::ZERO);
            let (was, now) = (orbit(&was), orbit(&moved.body));
            assert!((was.average_distance_km / now.average_distance_km - 1.0).abs() < 1e-6);
            assert!((was.roundness - now.roundness).abs() < 1e-6);
            assert!((was.phase_deg - now.phase_deg).abs() < 1e-3);
        }
    }

    #[test]
    fn dragging_the_body_changes_only_its_phase() {
        let (was, mut moved) = drag("Osmund", None, DVec2::new(60.0, 40.0));
        assert!(orbit(&was).phase_deg != orbit(&moved.body).phase_deg);
        moved.body.orbit.as_mut().unwrap().phase_deg = orbit(&was).phase_deg;
        assert_eq!(moved.body, was);
    }

    #[test]
    fn tilting_changes_only_the_tilt() {
        let (was, moved) = drag("Kelda", Some(Handle::Tilt), DVec2::new(0.0, -50.0));
        same(orbit(&moved.body).tilt_deg, orbit(&was).tilt_deg + 20.0);
    }

    #[test]
    fn the_edges_of_a_belt_never_cross() {
        let (was, moved) = drag("The Shoals", Some(Handle::Inner), DVec2::new(900.0, 0.0));
        let (was, now) = (was.field.unwrap(), moved.body.field.unwrap());
        assert_eq!(was.outer_km, now.outer_km);
        assert!(now.inner_km < now.outer_km);
    }
}
