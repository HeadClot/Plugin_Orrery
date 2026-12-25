//! Values that follow from others. Only radius and mass are saved; density and
//! gravity are worked out from them, and orbit time from masses and distance.

use crate::constants::{GRAVITY, MAX_DISTANCE_KM, SECONDS_PER_DAY, STANDARD_GRAVITY};
use crate::model::{Kind, OrbitMode, SurfaceClass};
use crate::{Body, BodyId, System};
use std::f64::consts::{PI, TAU};

/// A value that makes no sense. The old one is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ValueError {
    #[error("This must be more than zero.")]
    NotPositive,
    #[error("Set the radius first.")]
    NoRadius,
}

fn positive(value: f64) -> Result<f64, ValueError> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(ValueError::NotPositive)
    }
}

fn volume_km3(radius_km: f64) -> f64 {
    4.0 / 3.0 * PI * radius_km * radius_km * radius_km
}

/// Kilograms in a cubic kilometre of something of 1 g/cm3.
const KG_PER_KM3: f64 = 1e12;

/// How deep pairs of pairs of pairs may go.
const MAX_NESTED_PAIRS: usize = 8;

impl Body {
    /// Density in g/cm3. Water is 1, the Earth about 5.5.
    pub fn density_g_cm3(&self) -> Option<f64> {
        let (radius, mass) = (self.radius_km?, self.mass_kg?);
        (radius > 0.0).then(|| mass / volume_km3(radius) / KG_PER_KM3)
    }

    /// Pull at the surface, in g. The Earth's is about 1.
    pub fn surface_gravity_g(&self) -> Option<f64> {
        let (radius, mass) = (self.radius_km?, self.mass_kg?);
        // km/s2 to m/s2, then to g.
        (radius > 0.0).then(|| GRAVITY * mass / (radius * radius) * 1000.0 / STANDARD_GRAVITY)
    }

    /// Whether a new radius leaves the mass alone. Stars and giant planets are
    /// mostly gas: they swell and shrink. Rocky bodies keep their density.
    pub fn keeps_mass_when_resized(&self) -> bool {
        self.kind == Kind::Star
            || self.surface.as_ref().is_some_and(|surface| {
                matches!(
                    surface.class,
                    SurfaceClass::GasGiant | SurfaceClass::IceGiant
                )
            })
    }

    /// Sets the radius. The mass follows to keep the density, except for stars
    /// and giant planets.
    pub fn set_radius_km(&mut self, radius_km: f64) -> Result<(), ValueError> {
        let radius = positive(radius_km)?;
        if let (false, Some(old), Some(mass)) = (
            self.keeps_mass_when_resized(),
            self.radius_km.filter(|old| *old > 0.0),
            self.mass_kg,
        ) {
            let growth = radius / old;
            self.mass_kg = Some(positive(mass * growth * growth * growth)?);
        }
        self.radius_km = Some(radius);
        Ok(())
    }

    pub fn set_mass_kg(&mut self, mass_kg: f64) -> Result<(), ValueError> {
        self.mass_kg = Some(positive(mass_kg)?);
        Ok(())
    }

    /// Sets the density by changing the mass.
    pub fn set_density_g_cm3(&mut self, density: f64) -> Result<(), ValueError> {
        let radius = self.radius_km.ok_or(ValueError::NoRadius)?;
        self.set_mass_kg(positive(density)? * KG_PER_KM3 * volume_km3(radius))
    }

    /// Sets the pull at the surface by changing the mass.
    pub fn set_surface_gravity_g(&mut self, gravity: f64) -> Result<(), ValueError> {
        let radius = self.radius_km.ok_or(ValueError::NoRadius)?;
        self.set_mass_kg(positive(gravity)? * STANDARD_GRAVITY / 1000.0 * radius * radius / GRAVITY)
    }
}

impl System {
    /// The mass that holds children in their orbits. A balance point has that of
    /// the pair round it.
    pub fn mass_kg(&self, body: &Body) -> f64 {
        self.mass_within(body, MAX_NESTED_PAIRS)
    }

    /// `levels` limits pairs of pairs, so a damaged file cannot loop for ever.
    fn mass_within(&self, body: &Body, levels: usize) -> f64 {
        if !body.kind.attracts() {
            return 0.0;
        }
        if body.kind != Kind::Barycentre {
            return body.mass_kg.unwrap_or(0.0);
        }
        if levels == 0 {
            return 0.0;
        }
        self.bodies
            .values()
            .filter(|child| child.pair_with.is_some() && child.parent.as_ref() == Some(&body.id))
            .map(|child| self.mass_within(child, levels - 1))
            .sum()
    }

    /// How long one round takes: the designer's own value, or the worked-out one.
    /// Infinity when nothing holds the body.
    pub fn orbit_time_days(&self, body: &Body) -> f64 {
        body.orbit
            .as_ref()
            .and_then(|orbit| orbit.orbit_time_days)
            .unwrap_or_else(|| self.natural_orbit_time_days(body))
    }

    /// The orbit time that follows from the masses and the distance.
    pub fn natural_orbit_time_days(&self, body: &Body) -> f64 {
        let parent = body.parent.as_ref().and_then(|id| self.body(id));
        let (Some(orbit), Some(parent)) = (&body.orbit, parent) else {
            return f64::INFINITY;
        };
        if orbit.mode == OrbitMode::Fixed {
            return f64::INFINITY;
        }
        let own = self.mass_kg(body);
        let mate = self.mate_mass_kg(body);
        let (distance, mass) = match mate {
            // A pair goes round each other: the whole gap between them counts.
            Some(mate) => (orbit.average_distance_km * (own + mate) / mate, own + mate),
            None => (orbit.average_distance_km, self.mass_kg(parent) + own),
        };
        if mass <= 0.0 {
            return f64::INFINITY;
        }
        TAU * (distance * distance * distance / (GRAVITY * mass)).sqrt() / SECONDS_PER_DAY
    }

    fn mate_mass_kg(&self, body: &Body) -> Option<f64> {
        let mate: &BodyId = body.pair_with.as_ref()?;
        let mate = self.body(mate).filter(|mate| mate.parent == body.parent)?;
        Some(self.mass_kg(mate)).filter(|mass| *mass > 0.0)
    }
}

/// `distance_km` brought within what stays accurate, and whether it had to be.
pub fn limit_distance_km(distance_km: f64) -> (f64, bool) {
    if distance_km > MAX_DISTANCE_KM {
        (MAX_DISTANCE_KM, true)
    } else {
        (distance_km, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constants::{EARTH_MASS_KG, EARTH_RADIUS_KM};

    fn earth(kind: Kind) -> Body {
        let mut body = Body::new(BodyId::new("earth"), "Earth", kind);
        body.radius_km = Some(EARTH_RADIUS_KM);
        body.mass_kg = Some(EARTH_MASS_KG);
        body
    }

    #[test]
    fn the_earth_has_its_known_density_and_gravity() {
        let body = earth(Kind::Planet);
        assert!((body.density_g_cm3().unwrap() - 5.51).abs() < 0.01);
        assert!((body.surface_gravity_g().unwrap() - 1.0).abs() < 0.002);
    }

    #[test]
    fn a_rocky_body_keeps_its_density_and_a_star_its_mass() {
        let mut planet = earth(Kind::Planet);
        let density = planet.density_g_cm3().unwrap();
        planet.set_radius_km(2.0 * EARTH_RADIUS_KM).unwrap();
        assert!((planet.density_g_cm3().unwrap() / density - 1.0).abs() < 1e-12);
        assert_eq!(planet.mass_kg, Some(8.0 * EARTH_MASS_KG));

        let mut star = earth(Kind::Star);
        star.set_radius_km(2.0 * EARTH_RADIUS_KM).unwrap();
        assert_eq!(star.mass_kg, Some(EARTH_MASS_KG));
    }

    #[test]
    fn density_and_gravity_change_the_mass_only() {
        let mut body = earth(Kind::Planet);
        body.set_surface_gravity_g(0.5).unwrap();
        assert!((body.surface_gravity_g().unwrap() - 0.5).abs() < 1e-12);
        body.set_density_g_cm3(3.0).unwrap();
        assert!((body.density_g_cm3().unwrap() - 3.0).abs() < 1e-12);
        assert_eq!(body.radius_km, Some(EARTH_RADIUS_KM));
    }

    #[test]
    fn nonsense_is_refused_and_changes_nothing() {
        let mut body = earth(Kind::Planet);
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(body.set_radius_km(bad), Err(ValueError::NotPositive));
            assert_eq!(body.set_mass_kg(bad), Err(ValueError::NotPositive));
            assert_eq!(body.set_density_g_cm3(bad), Err(ValueError::NotPositive));
        }
        assert_eq!(body, earth(Kind::Planet));
    }
}
