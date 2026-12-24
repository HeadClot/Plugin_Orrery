//! Sizes and masses that things are compared with. Kilometres and kilograms.

/// The average distance from the Earth to the Sun.
pub const AU_KM: f64 = 149_597_870.7;

pub const EARTH_RADIUS_KM: f64 = 6_371.0;
pub const EARTH_MASS_KG: f64 = 5.972e24;
pub const MOON_RADIUS_KM: f64 = 1_737.4;
pub const MOON_MASS_KG: f64 = 7.342e22;
pub const JUPITER_RADIUS_KM: f64 = 69_911.0;
pub const JUPITER_MASS_KG: f64 = 1.898e27;
pub const SUN_RADIUS_KM: f64 = 695_700.0;
pub const SUN_MASS_KG: f64 = 1.989e30;

/// How strongly mass attracts, in km^3 / (kg s^2).
pub const GRAVITY: f64 = 6.6743e-20;
/// One g: the Earth's pull at its surface, in m/s^2.
pub const STANDARD_GRAVITY: f64 = 9.80665;

pub const SECONDS_PER_DAY: f64 = 86_400.0;
pub const DAYS_PER_YEAR: f64 = 365.25;

/// The farthest a body may be placed. Past this, positions stop being accurate
/// to a couple of metres.
pub const MAX_DISTANCE_KM: f64 = 100_000.0 * AU_KM;
