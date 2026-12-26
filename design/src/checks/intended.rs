//! Warnings a designer wants to keep. They are saved with the body, and come back
//! when the orbit or size they were accepted for changes.

use super::{Check, Finding, Level};
use crate::chart::Reach;
use orrery_core::model::Intended;
use orrery_core::{Body, System};

/// Why a finding is kept as it is. `None` when nobody accepted it as it is now.
pub(super) fn reason(system: &System, finding: &Finding) -> Option<String> {
    let body = system.body(&finding.body)?;
    let intended = body.intended.get(finding.check.key())?;
    let same = intended.mark == mark(system, finding);
    (same && finding.level() != Level::Error).then(|| intended.reason.clone())
}

/// Keeps a warning as it is. An error cannot be accepted.
pub fn accept(system: &mut System, finding: &Finding, reason: &str) {
    if finding.level() == Level::Error {
        return;
    }
    let mark = mark(system, finding);
    if let Some(body) = system.bodies.get_mut(&finding.body) {
        let key = finding.check.key().to_owned();
        let intended = body.intended.entry(key).or_insert_with(Intended::default);
        intended.mark = mark;
        reason.trim().clone_into(&mut intended.reason);
    }
}

/// Shows an accepted warning again.
pub fn take_back(system: &mut System, finding: &Finding) {
    if let Some(body) = system.bodies.get_mut(&finding.body) {
        body.intended.remove(finding.check.key());
    }
}

/// How many of these are accepted.
pub fn accepted(findings: &[Finding]) -> usize {
    findings.iter().filter(|f| f.intended.is_some()).count()
}

/// Stands for everything that led to a finding. Turning an orbit, or moving a body
/// along it, changes nothing that the checks look at.
fn mark(system: &System, finding: &Finding) -> String {
    let mut mark = Mark::new();
    let body = system.body(&finding.body);
    let other = finding.other.as_ref();
    if let Some(other) = other {
        mark.add(other.as_str().as_bytes());
    }
    let between = matches!(finding.check, Check::Cross | Check::Crowded | Check::Close);
    let other = other.and_then(|id| system.body(id));
    let worn = match finding.check {
        Check::OffGround => other,
        Check::Painted => body,
        _ => None,
    };
    if let Some(look) = worn.and_then(|body| body.look.as_ref()) {
        mark.add(look.planet_asset.as_deref().unwrap_or_default().as_bytes());
        mark.add(&look.planet_seed.to_le_bytes());
    }
    let other = other.filter(|_| between);
    for body in body.into_iter().chain(other) {
        if finding.check == Check::Name {
            mark.add(body.name.as_bytes());
        } else {
            mark.add_body(body);
        }
        if finding.check == Check::OffGround {
            mark.add_ground(body);
            // Where the ground is, to ten metres.
            mark.add(&((finding.km * 100.0).round() as i64).to_le_bytes());
        }
    }
    format!("{:016x}", mark.0)
}

/// A number from bytes that is the same on every computer (FNV-1a). The standard
/// library may change its own from one version to the next.
struct Mark(u64);

impl Mark {
    fn new() -> Self {
        Self(0xCBF2_9CE4_8422_2325)
    }

    fn add(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01B3);
        }
    }

    fn add_ground(&mut self, body: &Body) {
        let Some(ground) = body.ground() else {
            return;
        };
        for number in [ground.latitude_deg, ground.longitude_deg, ground.height_m] {
            self.add(&number.to_le_bytes());
        }
    }

    fn add_body(&mut self, body: &Body) {
        let (reach, orbit) = (Reach::of(body), body.orbit.as_ref());
        let numbers = [
            reach.inner_km,
            reach.average_km,
            reach.outer_km,
            orbit.map_or(0.0, |orbit| orbit.tilt_deg),
            body.radius_km.unwrap_or(0.0),
            body.mass_kg.unwrap_or(0.0),
        ];
        for number in numbers {
            self.add(&number.to_le_bytes());
        }
    }
}
