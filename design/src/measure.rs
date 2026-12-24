//! How far apart two bodies are over a span of time.

use orrery_core::{BodyId, OrbitMode, System};

/// Looks this often in the shortest orbit time. A distance then has no more than
/// one dip between two looks, except for very long, narrow orbits.
const LOOKS: f64 = 40.0;
/// And at least, and at most, this often in all.
const FEWEST: f64 = 400.0;
const MOST: f64 = 400_000.0;
/// Steps to find the lowest or highest point between looks.
const STEPS: usize = 40;

/// The closest and the farthest, and when they are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Apart {
    pub closest_km: f64,
    pub closest_day: f64,
    pub farthest_km: f64,
    pub farthest_day: f64,
    /// The span has too many orbits to look at each: something nearer or farther
    /// may have been missed.
    pub rough: bool,
}

/// The closest and farthest that two bodies get, from day `from` on for `span`
/// days. This takes a while for long spans, so it belongs in a task.
pub fn apart(system: &System, one: &BodyId, other: &BodyId, from: f64, span: f64) -> Option<Apart> {
    let km = |days: f64| system.distance_km(one, other, days);
    let wanted = match shortest_days(system, one, other) {
        Some(shortest) => (span / shortest * LOOKS).max(FEWEST),
        // Nothing moves.
        None => 1.0,
    };
    let looks = wanted.min(MOST).ceil() as usize;
    let step = span / looks as f64;
    let day = |look: usize| from + step * look as f64;
    let first = km(from)?;
    let (mut low, mut high) = ((first, 0), (first, 0));
    for look in 1..=looks {
        let far = km(day(look))?;
        if far < low.0 {
            low = (far, look);
        }
        if far > high.0 {
            high = (far, look);
        }
    }
    // The exact place is somewhere beside the best look.
    let refine = |look: usize, sign: f64| {
        let (mut a, mut b) = (day(look.saturating_sub(1)), day((look + 1).min(looks)));
        let worth = |days: f64| km(days).map_or(f64::INFINITY, |km| km * sign);
        for _ in 0..STEPS {
            let third = (b - a) / 3.0;
            if worth(a + third) <= worth(b - third) {
                b -= third;
            } else {
                a += third;
            }
        }
        let best = 0.5 * (a + b);
        // At the ends of the span, the look itself may be the best.
        if worth(best) <= worth(day(look)) {
            best
        } else {
            day(look)
        }
    };
    let (closest_day, farthest_day) = (refine(low.1, 1.0), refine(high.1, -1.0));
    Some(Apart {
        closest_km: km(closest_day)?,
        closest_day,
        farthest_km: km(farthest_day)?,
        farthest_day,
        rough: wanted > MOST,
    })
}

/// The shortest orbit time of the bodies that make the distance change.
fn shortest_days(system: &System, one: &BodyId, other: &BodyId) -> Option<f64> {
    let chain = |id: &BodyId| {
        let above = system.ancestors(id).into_iter();
        let chain: Vec<_> = system.body(id).into_iter().chain(above).collect();
        chain
    };
    let (one, other) = (chain(one), chain(other));
    let shared = |id: &BodyId| one.iter().any(|b| b.id == *id) && other.iter().any(|b| b.id == *id);
    let moving = one.iter().chain(&other).filter(|body| {
        let orbit = body.orbit.as_ref();
        !shared(&body.id) && orbit.is_some_and(|orbit| orbit.mode == OrbitMode::Moving)
    });
    let times = moving.map(|body| system.orbit_time_days(body).abs());
    times
        .filter(|days| days.is_finite() && *days > 0.0)
        .reduce(f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_core::constants::AU_KM;
    use orrery_core::{Body, Kind, Orbit};

    fn planets() -> (System, BodyId, BodyId) {
        let sun = BodyId::new("sun");
        let mut system = System::with_one_star("Test", sun.clone());
        for (id, au) in [("near", 1.0), ("far", 1.5)] {
            let mut body = Body::new(BodyId::new(id), id, Kind::Planet);
            body.parent = Some(sun.clone());
            body.orbit = Some(Orbit::circle(au * AU_KM, 90.0));
            system.insert(body);
        }
        (system, BodyId::new("near"), BodyId::new("far"))
    }

    #[test]
    fn two_round_orbits_get_as_near_and_far_as_their_sizes_allow() {
        let (system, near, far) = planets();
        let apart = apart(&system, &near, &far, 0.0, 3652.5).expect("both are there");
        assert!((apart.closest_km / AU_KM - 0.5).abs() < 1e-6);
        assert!((apart.farthest_km / AU_KM - 2.5).abs() < 1e-6);
        assert!(!apart.rough);
        let there = system.distance_km(&near, &far, apart.farthest_day);
        assert_eq!(there, Some(apart.farthest_km));
    }

    #[test]
    fn a_missing_body_has_no_distance() {
        let (system, near, _) = planets();
        assert_eq!(apart(&system, &near, &BodyId::new("no"), 0.0, 10.0), None);
    }
}
