//! What can be laid over the map to help choosing a place: where water stays
//! liquid, where ice lasts, what a body can hold on to, and how near is too near.
//!
//! These are rules of thumb. The factors are for a star like the Sun, and grow
//! with the root of its brightness.

use crate::chart::{hold_distance_km, Reach};
use crate::checks::{break_up_km, pair_limits_km};
use crate::edits::room;
use crate::picture::{marker_px, Color, Highlight, Picture, Shape, SMALLEST_ORBIT_PX};
use crate::shape::Stroke;
use crate::View;
use glam::DVec3;
use orrery_core::constants::AU_KM;
use orrery_core::{Body, BodyId, Kind, System};

/// Where water can be liquid on a planet with air, in AU for the Sun.
const HABITABLE_AU: (f64, f64) = (0.99, 1.67);
/// From where on ice lasts, in AU for the Sun.
const FROST_AU: f64 = 2.7;

const HABITABLE: Color = [0.29, 0.871, 0.502, 0.09];
const FROST: Color = [0.49, 0.827, 0.988, 0.6];
const CAPTURE_FILL: Color = [0.769, 0.71, 0.992, 0.05];
const CAPTURE_LINE: Color = [0.769, 0.71, 0.992, 0.33];
const BREAK_UP: Color = [0.984, 0.573, 0.235, 0.6];

/// Which of them are shown, and what else can be left out of the map. This is how
/// the designer looks at the map: it is not part of the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overlays {
    pub rings: bool,
    pub names: bool,
    pub habitable: bool,
    pub frost: bool,
    pub capture: bool,
    pub break_up: bool,
}

impl Default for Overlays {
    fn default() -> Self {
        Self {
            rings: true,
            names: true,
            habitable: true,
            frost: false,
            capture: false,
            break_up: false,
        }
    }
}

/// What the light of a star, or of a pair of them, does round `around`.
#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    pub around: BodyId,
    /// From where to where water can be liquid.
    pub habitable_km: Option<(f64, f64)>,
    /// From where on ice lasts.
    pub frost_km: Option<f64>,
}

/// The zones of every star. Where a second star would pull planets away there is
/// no zone: beside a near companion, and close round a pair.
pub fn lights(system: &System) -> Vec<Light> {
    let suns = |body: &Body| {
        let suns = body.star.as_ref().map_or(0.0, |star| star.brightness_suns);
        if suns.is_finite() {
            suns.max(0.0)
        } else {
            0.0
        }
    };
    let mut lights = Vec::new();
    for star in system.bodies.values().filter(|body| suns(body) > 0.0) {
        let mate = room::mate_of(system, &star.id).and_then(|id| system.body(&id));
        let mut room_km = f64::INFINITY;
        if let Some(mate) = mate {
            let gap = Reach::of(star).average_km + Reach::of(mate).average_km;
            let roundness = star.orbit.as_ref().map_or(0.0, |orbit| orbit.roundness);
            if let Some((one, both)) = pair_limits_km(system, (star, mate), gap, roundness) {
                room_km = one;
                // Said once for the two.
                if let (true, true, Some(point)) =
                    (suns(mate) > 0.0, star.id < mate.id, &star.parent)
                {
                    lights.extend(light(point, suns(star) + suns(mate), |km| km >= both));
                }
            }
        }
        for (one, other, orbit) in companions(system, star, &suns) {
            let far = Reach::of(orbit).average_km;
            let roundness = orbit.orbit.as_ref().map_or(0.0, |orbit| orbit.roundness);
            if let Some((near, _)) = pair_limits_km(system, (one, other), far, roundness) {
                room_km = room_km.min(near);
            }
        }
        lights.extend(light(&star.id, suns(star), |km| km <= room_km));
    }
    lights
}

/// Stars that go round `star`, or that it goes round itself, without being a pair:
/// the star, the other one, and whichever of the two has the orbit.
fn companions<'a>(
    system: &'a System,
    star: &'a Body,
    suns: &dyn Fn(&Body) -> f64,
) -> Vec<(&'a Body, &'a Body, &'a Body)> {
    let above = star.parent.as_ref().and_then(|id| system.body(id));
    let above = above.filter(|above| suns(above) > 0.0);
    let below = system.children(Some(&star.id)).into_iter();
    below
        .filter(|child| suns(child) > 0.0)
        .map(|child| (star, child, child))
        .chain(above.map(|above| (star, above, star)))
        .collect()
}

/// The zones for this much light, those of them where a planet can stay.
fn light(around: &BodyId, suns: f64, stays: impl Fn(f64) -> bool) -> Option<Light> {
    let size = AU_KM * suns.sqrt();
    let (inner, outer) = (HABITABLE_AU.0 * size, HABITABLE_AU.1 * size);
    let light = Light {
        around: around.clone(),
        habitable_km: (stays(inner) && stays(outer)).then_some((inner, outer)),
        frost_km: Some(FROST_AU * size).filter(|km| stays(*km)),
    };
    (light.habitable_km.is_some() || light.frost_km.is_some()).then_some(light)
}

impl Picture {
    /// Everything that lies under the orbits.
    pub(crate) fn add_overlays(&mut self, view: &View, highlight: Highlight) {
        let on = highlight.overlays;
        if on.habitable || on.frost {
            for light in lights(view.system) {
                if let Some((inner, outer)) = light.habitable_km.filter(|_| on.habitable) {
                    self.add_band(view, &light.around, inner, outer, HABITABLE);
                }
                if let Some(km) = light.frost_km.filter(|_| on.frost) {
                    let line = Stroke::dashed(1.0, FROST);
                    self.add_circle(view, Some(&light.around), km, FLAT, line);
                }
            }
        }
        if !on.capture && !on.break_up {
            return;
        }
        for body in view.system.bodies.values() {
            // Every moon at once would be too much. The selected one is asked for.
            let asked = body.kind != Kind::Moon || highlight.selected.contains(&body.id);
            if body.hidden_in_editor || !asked {
                continue;
            }
            if on.capture {
                self.add_capture(view, body);
            }
            if let Some(km) = break_up_km(view.system, body).filter(|_| on.break_up) {
                if self.is_readable(view, body, km) {
                    let line = Stroke::dashed(1.0, BREAK_UP);
                    self.add_circle(view, Some(&body.id), km, FLAT, line);
                }
            }
        }
    }

    /// How far a body can hold on to moons.
    fn add_capture(&mut self, view: &View, body: &Body) {
        let has_weight = body.field.is_none() && !matches!(body.kind, Kind::Marker | Kind::Cloud);
        let hold = hold_distance_km(view.system, body).filter(|_| has_weight);
        let Some(km) = hold.filter(|km| self.is_readable(view, body, *km)) else {
            return;
        };
        self.add_band(view, &body.id, 0.0, km, CAPTURE_FILL);
        let edge = Stroke::solid(1.0, CAPTURE_LINE);
        self.add_circle(view, Some(&body.id), km, FLAT, edge);
    }

    /// Whether a circle is big enough to be told from the body in its middle.
    fn is_readable(&self, view: &View, body: &Body, km: f64) -> bool {
        view.pixels(Some(&body.id), km) > SMALLEST_ORBIT_PX.max(marker_px(body) + 2.0)
    }

    /// The flat area between two distances.
    fn add_band(&mut self, view: &View, around: &BodyId, inner: f64, outer: f64, color: Color) {
        let radius = view.pixels(Some(around), outer);
        if radius < SMALLEST_ORBIT_PX {
            return;
        }
        self.shapes.push(Shape::Oval {
            at: view.screen(view.place(Some(around))),
            radius,
            inner: view.pixels(Some(around), inner),
            squash: view.camera.tilt.cos(),
            color,
        });
    }
}

/// The directions of the flat plane.
const FLAT: (DVec3, DVec3) = (DVec3::X, DVec3::Y);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edits::pair::{make_pair, Partner};
    use orrery_core::{Orbit, Random};

    fn star(id: &str) -> Body {
        let system = System::with_one_star("Test", BodyId::new(id));
        system.body(&BodyId::new(id)).expect("the star").clone()
    }

    #[test]
    fn one_star_like_the_sun_has_the_usual_zones() {
        let mut system = System::empty("Test");
        let mut sun = star("sun");
        if let Some(star) = &mut sun.star {
            star.brightness_suns = 4.0;
        }
        system.insert(sun);
        let lights = lights(&system);
        assert_eq!(lights.len(), 1);
        // Four times the light: twice as far.
        let (inner, outer) = lights[0].habitable_km.expect("a zone");
        assert!((inner / AU_KM - 1.98).abs() < 1e-9);
        assert!((outer / AU_KM - 3.34).abs() < 1e-9);
        assert_eq!(lights[0].frost_km, Some(5.4 * AU_KM));
    }

    #[test]
    fn no_star_has_no_zones() {
        assert_eq!(lights(&System::empty("Test")), []);
    }

    #[test]
    fn a_near_second_star_takes_the_zone_away() {
        let zones = |au: f64| {
            let mut system = System::empty("Test");
            system.insert(star("sun"));
            let mut other = star("other");
            other.parent = Some(BodyId::new("sun"));
            other.orbit = Some(Orbit::circle(au * AU_KM, 0.0));
            system.insert(other);
            let lights = lights(&system);
            lights.iter().filter(|l| l.habitable_km.is_some()).count()
        };
        assert_eq!(zones(2.0), 0);
        assert_eq!(zones(100.0), 2);
    }

    #[test]
    fn a_close_pair_shares_one_zone() {
        let mut system = System::empty("Test");
        system.insert(star("sun"));
        let sun = BodyId::new("sun");
        let mate = Partner::New(Box::new(star("other")));
        let made = make_pair(&mut system, &sun, mate, 0.1 * AU_KM, &mut Random::new(1));
        assert!(made.is_some());
        let lights = lights(&system);
        let mut zones = lights.iter().filter(|l| l.habitable_km.is_some());
        let point = system.body(&sun).and_then(|sun| sun.parent.clone());
        assert_eq!(zones.next().map(|zone| zone.around.clone()), point);
        assert!(zones.next().is_none());
    }
}
