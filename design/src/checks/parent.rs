//! A body and what it goes round.

use super::sense::{is_in_loop, makes_sense};
use super::{goes_backwards, is_solid, moves, Check, Family, Finding, Fix, LARGE_KM};
use crate::chart::Reach;
use crate::edits::{pair, room};
use orrery_core::model::FieldShape;
use orrery_core::{Body, Kind, System};

/// How far a fluid body must stay away, for equal densities, in radii of its
/// parent (the Roche limit).
const BREAK_UP: f64 = 2.44;
/// The density of a rocky moon.
const ROCK_G_CM3: f64 = 3.0;
/// Rounding must not put a body that just touches inside.
const TOUCH: f64 = 1.0 - 1e-9;

/// The findings about a body and its parent. About their distance only the worst.
pub(super) fn check(family: &Family, body: &Body) -> Vec<Finding> {
    let system = family.system;
    let parent = body.parent.as_ref().and_then(|id| system.body(id));
    let Some(parent) = parent.filter(|parent| makes_sense(parent) && makes_sense(body)) else {
        return Vec::new();
    };
    // Distances mean nothing there, and moving it would not help.
    if is_in_loop(system, body) {
        return Vec::new();
    }
    if let Some(mate) = room::mate_of(system, &body.id) {
        // Said once for the two.
        let mate = system.body(&mate).filter(|mate| body.id < mate.id);
        let hit = mate.and_then(|mate| halves_hit(system, body, mate));
        return hit.into_iter().collect();
    }
    let distance = hit(family, parent, body)
        .or_else(|| in_a_pair(family, parent, body))
        .or_else(|| far(system, parent, body))
        .or_else(|| near(parent, body));
    distance
        .into_iter()
        .chain(heavy(system, parent, body))
        .collect()
}

/// How far out something of this body's size is clear of its parent, in real
/// kilometres. Sizes and distances are compared as they are in the game.
pub(crate) fn clear_km(family: &Family, parent: &Body, body: &Body) -> f64 {
    let system = family.system;
    let size = system.size_scale / system.distance_scale;
    let radius = |body: &Body| body.radius_km.unwrap_or(0.0) * size;
    let halves = family.halves(parent);
    let far = halves.map(|half| Reach::of(half).outer_km + radius(half));
    far.fold(radius(parent), f64::max) + radius(body)
}

fn hit(family: &Family, parent: &Body, body: &Body) -> Option<Finding> {
    let cluster = body.field.as_ref();
    let cluster = cluster.is_some_and(|field| field.shape == FieldShape::Cluster);
    // These may lie round their parent, or on it.
    let loose = matches!(body.kind, Kind::Cloud | Kind::Barycentre) || cluster;
    let on_ground = body.kind == Kind::Marker && !moves(body);
    if loose || on_ground {
        return None;
    }
    let clear = clear_km(family, parent, body);
    let nearest = Reach::of(body).inner_km;
    (nearest < clear * TOUCH).then(|| {
        let finding = Finding::new(Check::Hit, body).with(parent);
        let finding = finding.at(nearest, clear);
        finding.fixed_by(Fix::Out)
    })
}

/// The two halves of a pair where they are nearest to each other.
fn halves_hit(system: &System, one: &Body, other: &Body) -> Option<Finding> {
    let size = system.size_scale / system.distance_scale;
    let clear = (one.radius_km? + other.radius_km?) * size;
    let nearest = Reach::of(one).inner_km + Reach::of(other).inner_km;
    (makes_sense(other) && nearest < clear * TOUCH).then(|| {
        let finding = Finding::new(Check::Hit, one).with(other).at(nearest, clear);
        finding.fixed_by(Fix::Out)
    })
}

/// Round one or both halves of a pair, where only some places last. The two
/// formulas are fits by Holman and Wiegert (1999).
fn in_a_pair(family: &Family, parent: &Body, body: &Body) -> Option<Finding> {
    if !moves(body) || matches!(body.kind, Kind::Marker | Kind::Cloud) {
        return None;
    }
    let system = family.system;
    let reach = Reach::of(body);
    if let Some(mate) = room::mate_of(system, &parent.id) {
        let pair = Pair::of(system, parent, system.body(&mate)?)?;
        let limit = pair.round_one_km();
        return (reach.outer_km > limit).then(|| {
            let finding = Finding::new(Check::OneOfPair, body).with(parent);
            let mut finding = finding.at(reach.outer_km, limit);
            finding.rough = !(0.1..=0.9).contains(&pair.share) || pair.roundness > 0.8;
            finding.fixed_by(Fix::In)
        });
    }
    let mut halves = family.halves(parent);
    let pair = Pair::of(system, halves.next()?, halves.next()?)?;
    let limit = pair.round_both_km();
    (reach.inner_km < limit).then(|| {
        let finding = Finding::new(Check::BothOfPair, body).with(parent);
        let mut finding = finding.at(reach.inner_km, limit);
        finding.rough = pair.smaller_share() < 0.1 || pair.roundness > 0.7;
        finding.fixed_by(Fix::Out)
    })
}

/// Two bodies round each other.
struct Pair {
    /// Their average distance.
    gap_km: f64,
    roundness: f64,
    /// The share of all mass that the second one has.
    share: f64,
}

impl Pair {
    fn of(system: &System, one: &Body, other: &Body) -> Option<Self> {
        let (own, others) = (system.mass_kg(one), system.mass_kg(other));
        (own > 0.0 && others > 0.0).then(|| Self {
            gap_km: Reach::of(one).average_km + Reach::of(other).average_km,
            roundness: one.orbit.as_ref().map_or(0.0, |orbit| orbit.roundness),
            share: others / (own + others),
        })
    }

    fn smaller_share(&self) -> f64 {
        self.share.min(1.0 - self.share)
    }

    /// How far out something round the first one stays with it.
    fn round_one_km(&self) -> f64 {
        let (m, e) = (self.share, self.roundness);
        let part =
            0.464 - 0.380 * m - 0.631 * e + 0.586 * m * e + 0.150 * e * e - 0.198 * m * e * e;
        self.gap_km * part.max(0.0)
    }

    /// From how far out something round both stays.
    fn round_both_km(&self) -> f64 {
        let (m, e) = (self.smaller_share(), self.roundness);
        let part = 1.60 + 5.10 * e - 2.22 * e * e + 4.12 * m - 4.27 * e * m - 5.09 * m * m
            + 4.61 * e * e * m * m;
        self.gap_km * part
    }
}

/// Farther out than its parent can hold it: beyond half the Hill radius, or 0.7 of
/// it for one that goes round backwards.
fn far(system: &System, parent: &Body, body: &Body) -> Option<Finding> {
    let is_place = matches!(body.kind, Kind::Marker | Kind::Cloud);
    if is_place || !moves(body) || !room::is_too_far_out(system, body) {
        return None;
    }
    let safe = room::safe_distance_km(system, parent, goes_backwards(body))?;
    let finding = Finding::new(Check::Far, body).with(parent);
    let finding = finding.at(Reach::of(body).outer_km, safe);
    Some(finding.fixed_by(Fix::In))
}

/// How near something of this density may come before `parent` pulls it apart.
fn break_up_of_km(parent: &Body, density: f64) -> Option<f64> {
    let ratio = parent.density_g_cm3()? / density;
    Some(BREAK_UP * parent.radius_km? * libm::cbrt(ratio))
}

/// How near a large body may come to `parent`, for the map: the farthest limit of
/// those that go round it, or that of rock when there are none.
pub(crate) fn break_up_km(system: &System, parent: &Body) -> Option<f64> {
    if !is_solid(parent) || !makes_sense(parent) {
        return None;
    }
    let children = system.children(Some(&parent.id)).into_iter();
    let large = children.filter(|body| {
        let size = body.radius_km.is_some_and(|radius| radius >= LARGE_KM);
        size && is_solid(body) && moves(body) && makes_sense(body)
    });
    let limits = large.filter_map(|body| break_up_of_km(parent, body.density_g_cm3()?));
    limits
        .reduce(f64::max)
        .or_else(|| break_up_of_km(parent, ROCK_G_CM3))
}

/// How far out something round the first of two bodies stays with it, and from how
/// far out something round both stays. `gap_km` is their average distance.
pub(crate) fn pair_limits_km(
    system: &System,
    (one, other): (&Body, &Body),
    gap_km: f64,
    roundness: f64,
) -> Option<(f64, f64)> {
    let (own, others) = (system.mass_kg(one), system.mass_kg(other));
    let pair = (own > 0.0 && others > 0.0).then(|| Pair {
        gap_km,
        roundness,
        share: others / (own + others),
    })?;
    Some((pair.round_one_km(), pair.round_both_km()))
}

/// Nearer than its own weight can hold it together.
fn near(parent: &Body, body: &Body) -> Option<Finding> {
    if !is_solid(body) || !moves(body) || body.radius_km? < LARGE_KM {
        return None;
    }
    let limit = break_up_of_km(parent, body.density_g_cm3()?)?;
    let nearest = Reach::of(body).inner_km;
    (nearest < limit).then(|| {
        let finding = Finding::new(Check::Near, body).with(parent);
        let finding = finding.at(nearest, limit);
        finding.fixed_by(Fix::Out)
    })
}

fn heavy(system: &System, parent: &Body, body: &Body) -> Option<Finding> {
    let heavier = is_solid(body) && system.mass_kg(body) > system.mass_kg(parent);
    heavier.then(|| {
        let finding = Finding::new(Check::Heavy, body).with(parent);
        let can_pair = |body: &Body| pair::can_pair(system, &body.id);
        if can_pair(body) && can_pair(parent) {
            finding.fixed_by(Fix::Pair)
        } else {
            finding
        }
    })
}
