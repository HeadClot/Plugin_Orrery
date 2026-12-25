//! Several bodies round one parent at once.

use super::{add, parent::can_hold, room};
use crate::chart::{hold_distance_km, Reach};
use crate::presets::{self, Group, Preset};
use orrery_core::constants::{AU_KM, MAX_DISTANCE_KM};
use orrery_core::{Body, BodyId, Kind, Random, System};

/// The most bodies at once.
pub const MOST: usize = 12;
/// How far round from the last one each starts, in radians: the golden angle.
const TURNED: f64 = 2.399_96;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spacing {
    /// Each gap is bigger than the last by the same ratio, as in real systems.
    Growing,
    Even,
    /// Each goes round once while the one before it goes round twice.
    OrbitTimes,
}

impl Spacing {
    pub const ALL: [Self; 3] = [Self::Growing, Self::Even, Self::OrbitTimes];
}

/// What "Fill" is asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Fill {
    pub parent: BodyId,
    pub count: usize,
    pub from_km: f64,
    /// Not used with [`Spacing::OrbitTimes`].
    pub to_km: f64,
    pub spacing: Spacing,
    /// The name of the preset for all of them. `None` picks what suits each place.
    pub preset: Option<String>,
}

impl Fill {
    /// Values to start from: outside what is there already.
    pub fn around(system: &System, parent: &BodyId) -> Option<Self> {
        let body = system
            .body(parent)
            .filter(|body| can_hold(body, &Kind::Moon))?;
        let children = system.children(Some(parent));
        let solid = children.iter().filter(|child| child.kind.takes_up_room());
        let last = solid
            .map(|child| Reach::of(child).average_km)
            .fold(0.0, f64::max)
            * 1.5;
        let (count, from_km, to_km) = match hold_distance_km(system, body) {
            None => {
                let from = if last > 0.0 { last } else { 0.4 * AU_KM };
                (5, from, from * if last > 0.0 { 5.0 } else { 20.0 })
            }
            Some(hold) => {
                let nearest = (body.radius_km.unwrap_or(0.0) * 5.0).max(100.0);
                let from = last.max(nearest);
                let safe = room::safe_distance_km(system, body, false).unwrap_or(hold);
                let beyond = (from, (hold * 0.3).max(from * 2.0));
                let (from, to) = if beyond.1 > safe {
                    widest_gap_km(&children, nearest, safe * 0.95).unwrap_or(beyond)
                } else {
                    beyond
                };
                (4, from, to)
            }
        };
        Some(Self {
            parent: parent.clone(),
            count,
            from_km,
            to_km: to_km.min(MAX_DISTANCE_KM),
            spacing: Spacing::Growing,
            preset: None,
        })
    }

    /// Whether planets are asked for, or moons.
    pub fn group(&self, system: &System) -> Group {
        let parent = system.body(&self.parent);
        match parent.map(|parent| &parent.kind) {
            Some(Kind::Planet | Kind::Moon) => Group::Moon,
            _ => Group::Planet,
        }
    }

    /// The distance of each body, nearest first.
    pub fn distances_km(&self) -> Vec<f64> {
        let (from, to) = (self.from_km.max(1.0), self.to_km.max(1.0));
        (0..self.count.min(MOST))
            .map(|k| {
                let part = k as f64 / (self.count.max(2) - 1) as f64;
                let km = match self.spacing {
                    Spacing::Even => from + (to - from) * part,
                    Spacing::Growing => from * (to / from).powf(part),
                    Spacing::OrbitTimes => from * 2f64.powf(2.0 / 3.0 * k as f64),
                };
                km.min(MAX_DISTANCE_KM)
            })
            .collect()
    }

    /// The bodies as they would be, for the preview.
    pub fn preview(&self, system: &System, days: f64) -> Vec<Body> {
        let suits = |k: usize, km: f64| match &self.preset {
            Some(name) => presets::named(name),
            None => presets::named(match self.group(system) {
                Group::Moon => ["Volcanic moon", "Rocky moon", "Icy moon"][k % 3],
                _ => planet_for(km / AU_KM / brightness(system).sqrt()),
            }),
        };
        let place = |(k, km): (usize, f64)| {
            let preset: &Preset = suits(k, km)?;
            Some(preset.body_at(system, &self.parent, km, k as f64 * TURNED, days))
        };
        let distances = self.distances_km();
        distances
            .into_iter()
            .enumerate()
            .filter_map(place)
            .collect()
    }

    /// Adds them. Returns the new bodies.
    pub fn apply(&self, system: &mut System, days: f64, random: &mut Random) -> Vec<BodyId> {
        let bodies = self.preview(system, days).into_iter();
        bodies.map(|body| add(system, body, random)).collect()
    }

    /// Whether the outermost is too far out for its parent to keep.
    pub fn is_too_far_out(&self, system: &System) -> bool {
        let parent = system.body(&self.parent);
        parent
            .and_then(|parent| room::safe_distance_km(system, parent, false))
            .is_some_and(|safe| self.distances_km().last().is_some_and(|km| *km > safe))
    }
}

/// The light of all stars, compared with the Sun.
pub(crate) fn brightness(system: &System) -> f64 {
    let stars = system.bodies.values().filter_map(|body| body.star.as_ref());
    let all: f64 = stars.map(|star| star.brightness_suns).sum();
    if all > 0.0 {
        all
    } else {
        1.0
    }
}

/// The kind of planet that suits a distance, in AU for a star like the Sun.
fn planet_for(au: f64) -> &'static str {
    match au {
        au if au < 0.4 => "Lava",
        au if au < 0.95 => "Desert",
        au if au < 1.7 => "Earthlike",
        au if au < 2.7 => "Rocky",
        au if au < 9.0 => "Gas giant",
        _ => "Ice giant",
    }
}

/// The biggest gap between `children`, by ratio, with some space left at both
/// ends. `None` when it is too narrow to put something in.
fn widest_gap_km(children: &[&Body], nearest: f64, farthest: f64) -> Option<(f64, f64)> {
    let reaches = children.iter().map(|child| Reach::of(child));
    let mut taken: Vec<(f64, f64)> = reaches.map(|r| (r.inner_km, r.outer_km)).collect();
    taken.push((farthest, farthest));
    taken.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut start, mut widest) = (nearest, (nearest, nearest));
    for (inner, outer) in taken {
        let end = inner.min(farthest);
        if end / start > widest.1 / widest.0 {
            widest = (start, end);
        }
        start = start.max(outer);
    }
    let (from, to) = (widest.0 * 1.1, widest.1 / 1.1);
    (to > from * 1.1).then_some((from, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_planet_is_filled_in_its_widest_gap() {
        let text = include_str!("../../../samples/halcyon.starsystem");
        let system = orrery_core::from_text(text).unwrap().system;
        let mut bodies = system.bodies.values();
        let osmund = bodies.find(|body| body.name == "Osmund").unwrap();
        let fill = Fill::around(&system, &osmund.id).unwrap();
        assert!(fill.from_km < fill.to_km);
        assert!(!fill.is_too_far_out(&system));
    }

    #[test]
    fn spacings_are_what_they_say() {
        let mut fill = Fill {
            parent: BodyId::new("star0000"),
            count: 5,
            from_km: 1e6,
            to_km: 16e6,
            spacing: Spacing::Growing,
            preset: None,
        };
        let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 1e-9, "{a} {b}");
        fill.distances_km()
            .windows(2)
            .for_each(|w| near(w[1] / w[0], 2.0));
        fill.spacing = Spacing::Even;
        fill.distances_km()
            .windows(2)
            .for_each(|w| near(w[1] - w[0], 3.75e6));
        fill.spacing = Spacing::OrbitTimes;
        let time = |km: f64| km.powf(1.5);
        fill.distances_km()
            .windows(2)
            .for_each(|w| near(time(w[1]) / time(w[0]), 2.0));
    }

    #[test]
    fn what_is_added_is_what_was_shown() {
        let star = BodyId::new("star0000");
        let mut system = System::with_one_star("One", star.clone());
        let fill = Fill::around(&system, &star).unwrap();
        let shown = fill.preview(&system, 0.0);
        let made = fill.apply(&mut system, 0.0, &mut Random::new(1));
        assert_eq!((shown.len(), made.len()), (5, 5));
        for (shown, made) in shown.iter().zip(&made) {
            assert_eq!(shown.orbit, system.body(made).unwrap().orbit);
        }
        let names: std::collections::BTreeSet<_> =
            system.bodies.values().map(|b| &b.name).collect();
        assert_eq!(names.len(), 6);
    }
}
