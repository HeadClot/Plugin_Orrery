//! What a finding says: what is wrong, why it matters, and what would be right.

use crate::speak;
use orrery_core::{BodyId, System};
use orrery_design::checks::{Check, Finding, Fix};
use orrery_design::{fields, words};
use rust_i18n::t;

fn name(system: &System, id: Option<&BodyId>) -> String {
    let body = id.and_then(|id| system.body(id));
    body.map_or_else(String::new, |body| body.name.clone())
}

/// One line for a list.
pub(super) fn short(system: &System, finding: &Finding) -> String {
    let key = format!("Orrery.Short.{}", finding.check.key());
    let (body, other) = (
        name(system, Some(&finding.body)),
        name(system, finding.other.as_ref()),
    );
    t!(&key, name = body, other = other).to_string()
}

/// Everything about it.
pub(super) fn text(system: &System, finding: &Finding) -> String {
    let body = name(system, Some(&finding.body));
    let other = name(system, finding.other.as_ref());
    if finding.check == Check::Value {
        return bad_value(system, finding, &body);
    }
    // The heaviest it may be.
    let mass = finding.other.as_ref().and_then(|id| system.body(id));
    let mass = mass.map_or(0.0, |other| system.mass_kg(other));
    let key = format!("Orrery.Problem.{}", finding.check.key());
    let text = t!(
        &key,
        name = body,
        other = other,
        now = words::distance(finding.now_km),
        km = words::distance(finding.km),
        mass = words::number(mass),
        what = finding.what
    )
    .to_string();
    if finding.rough {
        format!("{text} {}", t!("Orrery.Problem.Rough"))
    } else {
        text
    }
}

fn bad_value(system: &System, finding: &Finding, body: &str) -> String {
    let field = fields::named(&finding.what);
    let of_system = field.is_some_and(|field| !field.is_of_body());
    let allowed = match finding.what.as_str() {
        "roundness" => t!("Orrery.Problem.AllowedRoundness"),
        "outer_edge" => t!("Orrery.Problem.AllowedEdge"),
        _ => t!("Orrery.Problem.AllowedPositive"),
    };
    let name = if of_system { &system.name } else { body };
    let what = speak::field(&finding.what);
    t!(
        "Orrery.Problem.value",
        name = name,
        what = what,
        allowed = allowed
    )
    .to_string()
}

/// What the button that puts it right is called, and what it does.
pub(super) fn fix(fix: Fix) -> (String, String) {
    let key = match fix {
        Fix::Value => "Value",
        Fix::Parent => "Parent",
        Fix::EndPair => "EndPair",
        Fix::Unlink => "Unlink",
        Fix::Unjump => "Unjump",
        Fix::Hold => "Hold",
        Fix::MoveOut => "MoveOut",
        Fix::Undress => "Undress",
        Fix::In => "In",
        Fix::Out => "Out",
        Fix::Up => "Up",
        Fix::Aside => "Aside",
        Fix::Apart => "Apart",
        Fix::Pair => "Pair",
        Fix::Rename => "Rename",
        Fix::Land => "Land",
        Fix::OwnLand => "OwnLand",
    };
    let (label, tip) = (format!("Orrery.Fix.{key}"), format!("Orrery.FixTip.{key}"));
    (t!(&label).to_string(), t!(&tip).to_string())
}
