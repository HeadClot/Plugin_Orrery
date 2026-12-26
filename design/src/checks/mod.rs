//! What is wrong with a system, in the order it matters. Nothing here stops a
//! designer: every finding can be ignored, and most can be put right at once.
//!
//! - `sense`: values and links that make no sense.
//! - `parent`: a body and what it goes round.
//! - `neighbours`: bodies round the same parent.
//! - `structures`: what is man-made.
//! - `ground`: what stands on a planet file, and other land than it is made for.
//! - `intended`: warnings the designer wants to keep.
//! - `fix`: putting a finding right.
//!
//! The rules about orbits are rules of thumb, taken from papers that are named
//! beside them. That is why they only ever warn.

mod fix;
mod ground;
mod intended;
mod jumps;
mod neighbours;
mod parent;
mod sense;
mod structures;
#[cfg(test)]
mod tests;

pub use fix::{fix, Fix, Stuck};
pub use ground::{follow, on_planets, set_heights, Grounds};
pub use intended::{accept, accepted, take_back};
pub use jumps::{far_end_key, FarEnd, NO_WAY_IN};

pub(crate) use fix::place_near;
pub(crate) use parent::{break_up_km, pair_limits_km};

use orrery_core::model::SurfaceClass;
use orrery_core::{Body, BodyId, Kind, OrbitMode, System};
use std::collections::{BTreeMap, BTreeSet};

/// Smaller bodies are held together by their own strength, and too light to
/// disturb others.
const LARGE_KM: f64 = 200.0;

/// How much a finding matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Something will be missing or wrong in the game.
    Error,
    /// It would not stay like this in a real system.
    Warning,
    /// Good to know.
    Info,
}

/// What is looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Check {
    /// A value that makes no sense, such as a radius of 0.
    Value,
    /// Goes round a body that is not there.
    Lost,
    /// Goes round itself, through its own children.
    Loop,
    /// Half of a pair whose other half is gone.
    Widow,
    /// Its level or class is not in the project.
    Content,
    /// The model or material of its own look is missing.
    Look,
    /// Passes through its parent, or its other half.
    Hit,
    /// Touches a neighbour.
    Touch,
    /// Too far out for its parent to hold it.
    Far,
    /// So near that its parent pulls it apart.
    Near,
    /// Round one half of a pair, and too far out.
    OneOfPair,
    /// Round both halves of a pair, and too near.
    BothOfPair,
    /// Its orbit crosses a neighbour's.
    Cross,
    /// Too near a neighbour to stay where it is.
    Crowded,
    /// Heavier than what it goes round.
    Heavy,
    /// Fairly near a neighbour.
    Close,
    /// Has the name of a neighbour.
    Name,
    /// A structure inside what it goes round.
    Inside,
    /// Two structures in one place.
    SamePlace,
    /// A level that another body has too.
    SharedLevel,
    /// A structure too far out for its parent to hold it.
    Loose,
    /// The other end of a jump point is not there.
    JumpGone,
    /// A two-way jump point whose other end does not lead back.
    JumpOneWay,
    /// A jump point inside what it goes round.
    JumpInside,
    /// A linked point that moves along its orbit, too fast for a ship.
    JumpMoving,
    /// No link leads into this system or out of it, though the project has some.
    JumpAlone,
    /// Something was placed by hand under a body of a system that has jump
    /// points: after a jump it would be in the next system.
    PlacedByHand,
    /// Stands in the air over a planet with ground of its own, or inside it.
    OffGround,
    /// A planet that somebody painted on, with other land than it was painted for.
    Painted,
}

impl Check {
    /// Its name in the file and among the texts. It never changes.
    pub fn key(self) -> &'static str {
        match self {
            Self::Value => "value",
            Self::Lost => "lost",
            Self::Loop => "loop",
            Self::Widow => "widow",
            Self::Content => "content",
            Self::Look => "look",
            Self::Hit => "hit",
            Self::Touch => "touch",
            Self::Far => "far",
            Self::Near => "near",
            Self::OneOfPair => "one_of_pair",
            Self::BothOfPair => "both_of_pair",
            Self::Cross => "cross",
            Self::Crowded => "crowded",
            Self::Heavy => "heavy",
            Self::Close => "close",
            Self::Name => "name",
            Self::Inside => "inside",
            Self::SamePlace => "same_place",
            Self::SharedLevel => "shared_level",
            Self::Loose => "loose",
            Self::JumpGone => "jump_gone",
            Self::JumpOneWay => "jump_one_way",
            Self::JumpInside => "jump_inside",
            Self::JumpMoving => "jump_moving",
            Self::JumpAlone => "jump_alone",
            Self::PlacedByHand => "placed_by_hand",
            Self::OffGround => "off_ground",
            Self::Painted => "painted",
        }
    }

    pub fn level(self) -> Level {
        match self {
            Self::Value
            | Self::Lost
            | Self::Loop
            | Self::Widow
            | Self::Content
            | Self::Look
            | Self::Hit
            | Self::Touch
            | Self::Inside
            | Self::JumpGone
            | Self::JumpInside => Level::Error,
            Self::Far
            | Self::Near
            | Self::OneOfPair
            | Self::BothOfPair
            | Self::Cross
            | Self::Crowded
            | Self::Heavy
            | Self::SamePlace
            | Self::SharedLevel
            | Self::JumpOneWay
            | Self::JumpMoving
            | Self::PlacedByHand
            | Self::OffGround
            | Self::Painted => Level::Warning,
            Self::Close | Self::Name | Self::Loose | Self::JumpAlone => Level::Info,
        }
    }

    /// Is about where a body is. Moving it can put it right, or cause it.
    fn is_about_place(self) -> bool {
        matches!(
            self,
            Self::Hit
                | Self::Touch
                | Self::Far
                | Self::Near
                | Self::OneOfPair
                | Self::BothOfPair
                | Self::Cross
                | Self::Crowded
                | Self::Inside
                | Self::SamePlace
                | Self::Loose
                | Self::JumpInside
        )
    }
}

/// One thing that a check found.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub check: Check,
    pub body: BodyId,
    /// The parent or neighbour it is about.
    pub other: Option<BodyId>,
    /// The distance that is too near or too far now.
    pub now_km: f64,
    /// The distance that would be right: at least this for one that is too near,
    /// at most this for one that is too far.
    pub km: f64,
    /// The key of the field, or the link, that is wrong.
    pub what: String,
    /// The rule was never tried on a pair like this one.
    pub rough: bool,
    pub fix: Option<Fix>,
    /// Why the designer keeps it like this. `None` when nobody said so.
    pub intended: Option<String>,
}

impl Finding {
    fn new(check: Check, body: &Body) -> Self {
        Self {
            check,
            body: body.id.clone(),
            other: None,
            now_km: 0.0,
            km: 0.0,
            what: String::new(),
            rough: false,
            fix: None,
            intended: None,
        }
    }

    fn with(mut self, other: &Body) -> Self {
        self.other = Some(other.id.clone());
        self
    }

    fn at(mut self, now_km: f64, km: f64) -> Self {
        self.now_km = now_km;
        self.km = km;
        self
    }

    fn what(mut self, what: impl Into<String>) -> Self {
        self.what = what.into();
        self
    }

    fn fixed_by(mut self, fix: Fix) -> Self {
        self.fix = Some(fix);
        self
    }

    pub fn level(&self) -> Level {
        self.check.level()
    }

    /// Whether it is about `id`, alone or with another body.
    pub fn is_about(&self, id: &BodyId) -> bool {
        self.body == *id || self.other.as_ref() == Some(id)
    }
}

/// A system with the children of every body at hand.
struct Family<'a> {
    system: &'a System,
    children: BTreeMap<&'a BodyId, Vec<&'a Body>>,
}

impl<'a> Family<'a> {
    fn new(system: &'a System) -> Self {
        let mut children: BTreeMap<&BodyId, Vec<&Body>> = BTreeMap::new();
        for body in system.bodies.values() {
            if let Some(parent) = &body.parent {
                children.entry(parent).or_default().push(body);
            }
        }
        Self { system, children }
    }

    fn children(&self, id: &BodyId) -> &[&'a Body] {
        self.children.get(id).map_or(&[], Vec::as_slice)
    }

    /// The bodies that go round `point` as a pair, when it is a balance point.
    fn halves(&self, point: &Body) -> impl Iterator<Item = &'a Body> + '_ {
        let is_point = point.kind == Kind::Barycentre;
        let children = self.children(&point.id).iter().copied();
        children.filter(move |child| is_point && child.pair_with.is_some())
    }
}

/// Everything that is wrong, worst first. `missing` holds the links to levels and
/// classes that lead nowhere: only the caller can look on the disk.
pub fn check(system: &System, missing: &BTreeSet<String>) -> Vec<Finding> {
    let family = Family::new(system);
    let mut found = Vec::new();
    sense::check(&family, missing, &mut found);
    jumps::check(system, missing, &mut found);
    for body in system.bodies.values() {
        found.extend(if body.kind == Kind::Structure {
            structures::check(&family, body)
        } else {
            parent::check(&family, body)
        });
        neighbours::check(&family, body, &mut found);
        structures::same_place(system, family.children(&body.id), &mut found);
    }
    structures::shared_levels(system, &mut found);
    for finding in &mut found {
        finding.intended = intended::reason(system, finding);
    }
    let order = |finding: &Finding| {
        let body = system.body(&finding.body);
        body.map_or(f64::INFINITY, |body| body.order)
    };
    found.sort_by(|a, b| {
        let level = a.level().cmp(&b.level());
        level.then(order(a).total_cmp(&order(b)))
    });
    found
}

/// What only an open level can tell: `carried` holds the bodies with something
/// of the designer's own under them.
pub fn placed_by_hand(system: &System, carried: &BTreeSet<BodyId>) -> Vec<Finding> {
    if !system.bodies.values().any(|body| body.jump.is_some()) {
        return Vec::new();
    }
    let bodies = carried.iter().filter_map(|id| system.body(id));
    bodies
        .map(|body| {
            let mut finding = Finding::new(Check::PlacedByHand, body);
            finding.intended = intended::reason(system, &finding);
            finding
        })
        .collect()
}

/// What is wrong with where bodies are, without notes.
fn misplaced(system: &System) -> Vec<Finding> {
    let mut found = check(system, &BTreeSet::new());
    found.retain(|finding| finding.check.is_about_place());
    found
}

/// Whether a body is well where it is, as far as its parent and its neighbours go.
pub(crate) fn is_well_placed(system: &System, id: &BodyId) -> bool {
    !misplaced(system).iter().any(|finding| finding.is_about(id))
}

/// Has a size and a mass of its own.
fn is_solid(body: &Body) -> bool {
    body.kind.has_substance()
}

/// Goes round as time passes, or is a belt or ring, whose rocks do.
fn moves(body: &Body) -> bool {
    match &body.orbit {
        Some(orbit) => orbit.mode == OrbitMode::Moving,
        None => body.field.is_some(),
    }
}

fn goes_backwards(body: &Body) -> bool {
    let orbit = body.orbit.as_ref();
    orbit.is_some_and(|orbit| orbit.tilt_deg > 90.0)
}

/// The density to use for a body that has none, in g/cm3.
fn usual_density(body: &Body) -> f64 {
    match body.surface.as_ref().map(|surface| &surface.class) {
        _ if body.kind == Kind::Star => 1.4,
        Some(SurfaceClass::GasGiant) => 1.3,
        Some(SurfaceClass::IceGiant) => 1.5,
        _ => 3.5,
    }
}
