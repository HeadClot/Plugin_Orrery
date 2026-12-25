//! Where a preset that is dragged onto the map would go.

use super::snap::{self, Snapped};
use crate::chart::{hold_distance_km, Reach};
use crate::edits::{parent::can_hold, room};
use crate::presets::Preset;
use crate::View;
use glam::{DVec2, DVec3};
use orrery_core::constants::{AU_KM, MAX_DISTANCE_KM};
use orrery_core::{Body, BodyId, Kind, System};

const FLAT: (DVec3, DVec3) = (DVec3::X, DVec3::Y);
/// A planet catches what is dropped this near to it, however small its zone.
const TOUCH_PX: f64 = 16.0;
/// Zones drawn smaller than this catch nothing.
const SMALLEST_ZONE_PX: f64 = 6.0;
/// The same for moons of moons, which would steal drops meant for their planet.
const SMALLEST_MOON_ZONE_PX: f64 = 28.0;
/// A structure goes where the pointer is once its usual orbit is drawn this large.
/// Before that nobody can aim at a height, and the preset's own one is used.
const AIM_PX: f64 = 40.0;

/// Which body would hold something of `kind` dropped at a pixel: the smallest zone, as
/// drawn, that the pixel is in, or else the middle of the system.
///
/// A body too small to see on its own never catches a drop, so a planet's hidden
/// moons cannot steal it.
pub fn parent_at<'a>(view: &View<'a>, at: DVec2, kind: &Kind) -> Option<&'a BodyId> {
    let root = view.chart.root()?;
    let mut best = (f64::INFINITY, root);
    for body in view.system.bodies.values() {
        if body.id == *root || body.hidden_in_editor || !can_hold(body, kind) {
            continue;
        }
        let Some(hold) = hold_distance_km(view.system, body) else {
            continue;
        };
        let place = view.place(Some(&body.id));
        let Some(off) = view.on_plane(at, place, FLAT) else {
            continue;
        };
        let off = off.length() * view.camera.scale;
        let zone = view.pixels(Some(&body.id), hold);
        let main = body.parent.as_ref() == Some(root) || body.pair_with.is_some();
        let smallest = if main {
            SMALLEST_ZONE_PX
        } else {
            SMALLEST_MOON_ZONE_PX
        };
        let caught = (off <= zone && zone > smallest) || (main && off < TOUCH_PX);
        if caught && zone < best.0 {
            best = (zone, &body.id);
        }
    }
    Some(best.1)
}

/// A body on its way in.
#[derive(Clone, Debug, PartialEq)]
pub struct Landing {
    /// As it would be. It has no id and no free name yet.
    pub body: Body,
    pub snapped: Option<Snapped>,
}

/// What dropping `preset` at a pixel would add. `force_middle` ignores the planets
/// on the way. `None` when the flat plane is seen from its edge.
pub fn land(
    view: &View,
    preset: &Preset,
    at: DVec2,
    force_middle: bool,
    snap: bool,
) -> Option<Landing> {
    let parent = if force_middle {
        view.chart.root()?
    } else {
        parent_at(view, at, &preset.body.kind)?
    };
    let holder = view.system.body(parent)?;
    let on = view.on_plane(at, view.place(Some(parent)), FLAT)?;
    let mut km = view
        .chart
        .real_km(Some(parent), on.length(), view.camera.spread);
    // The farthest point must stay where the parent can hold it.
    let round = preset
        .body
        .orbit
        .as_ref()
        .map_or(0.0, |orbit| orbit.roundness);
    let most = hold_distance_km(view.system, holder).map(|hold| 0.5 * hold / (1.0 + round));
    let least = room::lowest_km(holder, &preset.body.kind);
    let start = usual_km(holder, preset, most);
    // Round the middle of the system there is no usual height.
    let aimed = most.is_none() || view.pixels(Some(parent), start) >= AIM_PX;
    let usual = (preset.body.kind == Kind::Structure).then_some(start);
    if let Some(most) = most {
        if km > most {
            km = usual.unwrap_or(0.5 * most);
        }
    }
    km = km.clamp(least, MAX_DISTANCE_KM);
    let mut snapped = None;
    match usual.filter(|_| !aimed) {
        Some(usual) => km = usual,
        None if snap => {
            (km, snapped) = snap::to_round(view, parent, km);
            km = km.max(least);
        }
        None => {}
    }
    let angle = on.y.atan2(on.x);
    let body = preset.body_at(view.system, parent, km, angle, view.chart.days());
    Some(Landing { body, snapped })
}

/// How far out a structure starts: at the height of its preset, but never where
/// its parent would lose it.
fn usual_km(holder: &Body, preset: &Preset, most: Option<f64>) -> f64 {
    let start = room::start_km(holder, &preset.body);
    let least = room::lowest_km(holder, &preset.body.kind);
    start.min(most.unwrap_or(start)).max(least)
}

/// `preset` round `parent` without pointing at a place: on the next free orbit
/// outside everything that is there. A structure starts at its usual height.
pub fn around(system: &System, preset: &Preset, parent: &BodyId, days: f64) -> Option<Body> {
    let holder = system
        .body(parent)
        .filter(|body| can_hold(body, &preset.body.kind))?;
    let children = system.children(Some(parent));
    let solid = children.iter().filter(|child| child.kind.takes_up_room());
    let last = solid
        .map(|child| Reach::of(child).average_km)
        .fold(0.0, f64::max);
    let round = preset
        .body
        .orbit
        .as_ref()
        .map_or(0.0, |orbit| orbit.roundness);
    let hold = hold_distance_km(system, holder);
    let mut km = if last > 0.0 {
        room::next_free_km(system, parent, last)
    } else if let Some(hold) = hold {
        (holder.radius_km.unwrap_or(0.0) * 5.0).max(hold * 0.08)
    } else {
        0.4 * AU_KM
    };
    if let Some(hold) = hold {
        km = km.min(0.45 * hold / (1.0 + round));
    }
    if let Some(hold) = hold.filter(|_| preset.body.kind == Kind::Structure) {
        km = usual_km(holder, preset, Some(0.5 * hold / (1.0 + round)));
    }
    let angle = children.len() as f64 * 2.4;
    Some(preset.body_at(system, parent, km, angle, days))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{presets, Chart, Motion};

    const SIZE: DVec2 = DVec2::new(1400.0, 900.0);

    fn halcyon() -> System {
        let text = include_str!("../../../samples/halcyon.starsystem");
        orrery_core::from_text(text).unwrap().system
    }

    #[test]
    fn a_drop_on_a_planet_becomes_its_moon_unless_the_star_is_forced() {
        let system = halcyon();
        let chart = Chart::new(&system, 0.0);
        let motion = Motion::new(&system, &chart, SIZE).unwrap();
        let view = View::new(&system, &chart, motion.camera(), SIZE);
        let moon = presets::named("Icy moon").unwrap();
        for name in ["Veyra", "Osmund", "Kelda", "Tarsis"] {
            let planet = system.bodies.values().find(|b| b.name == name).unwrap();
            let at = view.screen(view.place(Some(&planet.id))) + DVec2::new(5.0, 3.0);
            let landing = land(&view, moon, at, false, true).unwrap();
            assert_eq!(landing.body.parent.as_ref(), Some(&planet.id), "{name}");
            let forced = land(&view, moon, at, true, true).unwrap();
            assert_eq!(forced.body.parent.as_ref(), chart.root(), "{name}");
        }
    }

    #[test]
    fn a_structure_starts_low_and_goes_where_it_is_aimed_from_near() {
        let system = halcyon();
        let chart = Chart::new(&system, 0.0);
        let mut motion = Motion::new(&system, &chart, SIZE).unwrap();
        motion.smooth = false;
        let mut preset = presets::named("Station marker").unwrap().clone();
        preset.body.kind = Kind::Structure;
        let veyra = system.bodies.values().find(|b| b.name == "Veyra").unwrap();
        let radius = veyra.radius_km.unwrap();
        let drop = |motion: &Motion, off: DVec2| {
            let view = View::new(&system, &chart, motion.camera(), SIZE);
            let at = view.screen(view.place(Some(&veyra.id))) + off;
            let body = land(&view, &preset, at, false, false).unwrap().body;
            assert_eq!(body.parent.as_ref(), Some(&veyra.id));
            Reach::of(&body).average_km / radius
        };
        assert!((drop(&motion, DVec2::new(9.0, 0.0)) - 1.06).abs() < 1e-3);
        motion.set_spread(&system, &chart, false);
        motion.show_out_to(&system, &chart, &veyra.id, 3.0 * radius, SIZE);
        let near = drop(&motion, DVec2::new(0.44 * SIZE.y * 2.0 / 3.0, 0.0));
        assert!((near - 2.0).abs() < 1e-6, "{near}");
        assert!((drop(&motion, DVec2::ZERO) - 1.02).abs() < 1e-9);
        let around = around(&system, &preset, &veyra.id, 0.0).unwrap();
        assert!((Reach::of(&around).average_km / radius - 1.06).abs() < 1e-3);
    }

    #[test]
    fn without_snapping_a_drop_is_exactly_under_the_pointer() {
        let system = halcyon();
        let chart = Chart::new(&system, 0.0);
        let mut motion = Motion::new(&system, &chart, SIZE).unwrap();
        motion.look(0.4, 0.8);
        let view = View::new(&system, &chart, motion.camera(), SIZE);
        let at = DVec2::new(1010.0, 310.0);
        let landing = land(&view, presets::named("Comet").unwrap(), at, true, false).unwrap();
        let place = system.state_beside_parent(&landing.body, 0.0).position_km;
        let place = crate::chart::map_axes(place);
        let shown = super::super::handles::beside(&view, chart.root(), place);
        assert!(view.screen(shown).distance(at) < 0.01);
    }
}
