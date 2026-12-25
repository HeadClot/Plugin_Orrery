//! Giving a body values of the designer's own, and taking them away.

use crate::fields;
use orrery_core::values::{self, OwnValue};
use orrery_core::Body;

/// Names that already mean something: a game asks Orrery for these numbers.
const NUMBERS: [&str; 11] = [
    "radius_km",
    "game_radius_m",
    "mass_kg",
    "gravity_g",
    "orbit_days",
    "distance_km",
    "day_seconds",
    "axial_tilt_deg",
    "longest_side_m",
    "pressure_bar",
    "temperature_k",
];

/// Why a value cannot be set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameProblem {
    /// Not lower case letters, digits and underscores, or too long.
    Letters,
    /// Orrery uses the name itself.
    Taken,
    /// The body already has as many as it can have.
    TooMany,
}

/// Sets `name`, in place of `old` when a value is renamed.
pub fn set(
    body: &mut Body,
    old: Option<&str>,
    name: &str,
    value: OwnValue,
) -> Result<(), NameProblem> {
    if !values::is_good_name(name) {
        return Err(NameProblem::Letters);
    }
    let used = NUMBERS.contains(&name)
        || name == "brightness_suns"
        || fields::all().any(|field| field.key == name);
    if used {
        return Err(NameProblem::Taken);
    }
    let old = old.filter(|old| *old != name);
    let adds = old.is_none() && !body.values.contains_key(name);
    if adds && body.values.len() >= values::MOST {
        return Err(NameProblem::TooMany);
    }
    if let Some(old) = old {
        body.values.remove(old);
    }
    body.values.insert(name.to_owned(), value);
    Ok(())
}
