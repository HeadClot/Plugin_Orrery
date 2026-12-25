//! Snapping: a dragged value jumps to one with a meaning when it is very near.

use crate::chart::Reach;
use crate::View;
use orrery_core::constants::AU_KM;
use orrery_core::{Body, BodyId, Kind};

/// How near a distance must be, in pixels.
const NEAR_PX: f64 = 7.0;
/// Orbit time ratios that keep orbits in step.
const RATIOS: [(u32, u32); 8] = [
    (2, 1),
    (3, 1),
    (3, 2),
    (4, 3),
    (1, 2),
    (1, 3),
    (2, 3),
    (3, 4),
];

/// What a value snapped to.
#[derive(Clone, Debug, PartialEq)]
pub enum Snapped {
    RoundNumber,
    /// The other end of the orbit: it is a circle now.
    Circle,
    /// As far out as this neighbour.
    Distance(String),
    /// `ours` rounds of this neighbour's take as long as `theirs` of the body's:
    /// `2:1` takes twice as long.
    Ratio {
        ours: u32,
        theirs: u32,
        name: String,
    },
    /// Every so many degrees.
    Every(f64),
}

/// Snaps a distance to a round number only: something new should not land on the
/// orbit of a neighbour by itself.
pub fn to_round(view: &View, parent: &BodyId, km: f64) -> (f64, Option<Snapped>) {
    let round = round_number(km);
    let off = view.pixels(Some(parent), round) - view.pixels(Some(parent), km);
    if off.abs() < NEAR_PX {
        (round, Some(Snapped::RoundNumber))
    } else {
        (km, None)
    }
}

/// Snaps a distance from `parent` for the drag of `body`. The nearest of `first`
/// wins, then neighbours, then round numbers. `ratios` also offers orbit times
/// in step with a neighbour's.
pub fn distance(
    view: &View,
    parent: &BodyId,
    body: &Body,
    km: f64,
    ratios: bool,
    first: &[(f64, Snapped)],
) -> (f64, Option<Snapped>) {
    let shown = |km| view.pixels(Some(parent), km);
    let here = shown(km);
    let nearest = |offers: Vec<(f64, Snapped)>| {
        let near = offers
            .into_iter()
            .map(|(km, why)| ((shown(km) - here).abs(), km, why))
            .filter(|(off, ..)| *off < NEAR_PX);
        near.min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, km, why)| (km, Some(why)))
    };
    nearest(first.to_vec())
        .or_else(|| nearest(neighbours(view, parent, body, ratios)))
        .or_else(|| nearest(vec![(round_number(km), Snapped::RoundNumber)]))
        .unwrap_or((km, None))
}

fn neighbours(view: &View, parent: &BodyId, body: &Body, ratios: bool) -> Vec<(f64, Snapped)> {
    let system = view.system;
    let middle = system.body(parent).map_or(0.0, |p| system.mass_kg(p));
    let own = if body.kind == Kind::Field {
        0.0
    } else {
        system.mass_kg(body)
    };
    let mut offers = Vec::new();
    for other in system.children(Some(parent)) {
        let skipped = other.id == body.id
            || matches!(other.kind, Kind::Field | Kind::Structure)
            || other.pair_with.is_some();
        if skipped || other.hidden_in_editor {
            continue;
        }
        let km = Reach::of(other).average_km;
        offers.push((km, Snapped::Distance(other.name.clone())));
        let own_time = other
            .orbit
            .as_ref()
            .is_some_and(|o| o.orbit_time_days.is_some());
        let both = middle + system.mass_kg(other);
        if !ratios || own_time || both <= 0.0 {
            continue;
        }
        // Heavy bodies go round a little faster, so the masses count too.
        let heavier = ((middle + own) / both).cbrt();
        offers.extend(RATIOS.iter().map(|&(ours, theirs)| {
            let ratio = f64::from(ours) / f64::from(theirs);
            let why = Snapped::Ratio {
                ours,
                theirs,
                name: other.name.clone(),
            };
            (km * ratio.powf(2.0 / 3.0) * heavier, why)
        }));
    }
    offers
}

/// The nearest distance with two digits, in the unit it is shown in.
fn round_number(km: f64) -> f64 {
    let unit = if km > 0.02 * AU_KM { AU_KM } else { 1.0 };
    let value = km / unit;
    if value <= 0.0 {
        return km;
    }
    let step = 10f64.powf(value.log10().floor() - 1.0);
    // From a whole number of steps, so that 0.7 is 0.7 and not 0.7000000000000001.
    let steps = (value / step).round();
    let rounded = if step < 1.0 {
        steps / (1.0 / step).round()
    } else {
        steps * step.round()
    };
    rounded * unit
}

/// Snaps an angle to every `step` degrees when it is within `near` of one.
pub fn angle(degrees: f64, step: f64, near: f64) -> (f64, Option<Snapped>) {
    let round = (degrees / step).round() * step;
    if (degrees - round).abs() < near {
        (round, Some(Snapped::Every(step)))
    } else {
        (degrees, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_numbers_have_two_digits() {
        assert_eq!(round_number(1.234 * AU_KM), 1.2 * AU_KM);
        assert_eq!(round_number(0.7004 * AU_KM), 0.7 * AU_KM);
        assert_eq!(round_number(384_400.0), 380_000.0);
    }

    #[test]
    fn angles_snap_only_when_near() {
        assert_eq!(angle(44.2, 5.0, 1.2), (45.0, Some(Snapped::Every(5.0))));
        assert_eq!(angle(42.0, 5.0, 1.2), (42.0, None));
    }
}
