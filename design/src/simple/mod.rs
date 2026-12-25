//! The simple page of the inspector: choices with a name instead of numbers. Each
//! one is an ordinary edit, so it is one step to undo and the checks see it.
//!
//! - this file: what a planet looks like, and how large it is.
//! - [`place`]: how warm it is there, and how long the trip is.
//! - [`around`]: its moons and its ring, and the suns of the system.

pub mod around;
pub mod place;

use self::place::Climate;
use crate::edits::room;
use crate::fields::round_to;
use crate::presets::{self, Preset};
use orrery_core::model::{Field, FieldShape, SurfaceClass};
use orrery_core::{Body, BodyId, Kind, System};

/// How many digits of a worked-out value are kept.
const DIGITS: usize = 4;
/// Below this share of the usual radius a body is small, above the other large.
const SMALL_TO_LARGE: [f64; 2] = [0.8, 1.3];

/// What a planet or moon looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Rocky,
    Lava,
    Desert,
    Earthlike,
    Ocean,
    Ice,
    GasGiant,
    IceGiant,
}

impl Look {
    pub const ALL: [Self; 8] = [
        Self::Rocky,
        Self::Lava,
        Self::Desert,
        Self::Earthlike,
        Self::Ocean,
        Self::Ice,
        Self::GasGiant,
        Self::IceGiant,
    ];

    /// The look of a body. `None` for one that has none of these.
    pub fn of(body: &Body) -> Option<Self> {
        Some(match body.surface.as_ref()?.class {
            SurfaceClass::Rocky => Self::Rocky,
            SurfaceClass::Lava => Self::Lava,
            SurfaceClass::Desert => Self::Desert,
            SurfaceClass::Earthlike => Self::Earthlike,
            SurfaceClass::Ocean => Self::Ocean,
            SurfaceClass::Ice => Self::Ice,
            SurfaceClass::GasGiant => Self::GasGiant,
            SurfaceClass::IceGiant => Self::IceGiant,
            _ => return None,
        })
    }

    /// The preset with this look. Its name is also the name of the look.
    pub fn preset_name(self) -> &'static str {
        match self {
            Self::Rocky => "Rocky",
            Self::Lava => "Lava",
            Self::Desert => "Desert",
            Self::Earthlike => "Earthlike",
            Self::Ocean => "Ocean",
            Self::Ice => "Ice",
            Self::GasGiant => "Gas giant",
            Self::IceGiant => "Ice giant",
        }
    }

    pub fn preset(self) -> Option<&'static Preset> {
        presets::named(self.preset_name())
    }

    /// Where it would look right. `None` when it does already.
    pub fn better_climate(self, now: Climate) -> Option<Climate> {
        use Climate::{Frozen, Hot, Mild};
        let suits: &[Climate] = match self {
            Self::Rocky | Self::GasGiant => &Climate::ALL,
            Self::Lava => &[Hot],
            Self::Desert => &[Mild, Hot],
            Self::Earthlike | Self::Ocean => &[Mild],
            Self::Ice | Self::IceGiant => &[Frozen],
        };
        (!suits.contains(&now)).then(|| suits[0])
    }

    fn is_giant(self) -> bool {
        matches!(self, Self::GasGiant | Self::IceGiant)
    }

    /// Whether a body can look like this: a moon is never a giant.
    pub fn suits(self, body: &Body) -> bool {
        body.kind != Kind::Moon || !self.is_giant()
    }

    /// The radius of a medium body with this look.
    fn usual_km(self, kind: &Kind) -> f64 {
        let preset = if *kind == Kind::Moon {
            presets::named("Rocky moon")
        } else {
            self.preset()
        };
        preset
            .and_then(|preset| preset.body.radius_km)
            .unwrap_or(5000.0)
    }

    /// The mass of a body this large. Large ones weigh more, just as dense.
    fn mass_kg(self, radius_km: f64) -> Option<f64> {
        let body = &self.preset()?.body;
        let grown = radius_km / body.radius_km?;
        Some(round_to(body.mass_kg? * grown * grown * grown, DIGITS))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Small,
    Medium,
    Large,
}

impl Size {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    /// How large a body is for its look.
    pub fn of(body: &Body) -> Option<Self> {
        let share = body.radius_km? / Look::of(body)?.usual_km(&body.kind);
        Some(match share {
            share if share < SMALL_TO_LARGE[0] => Self::Small,
            share if share > SMALL_TO_LARGE[1] => Self::Large,
            _ => Self::Medium,
        })
    }

    fn share(self) -> f64 {
        match self {
            Self::Small => 0.6,
            Self::Medium => 1.0,
            Self::Large => 1.6,
        }
    }
}

/// Whether the simple choices are about this kind of body.
pub fn has_look(body: &Body) -> bool {
    matches!(body.kind, Kind::Planet | Kind::Moon)
}

/// Gives a body another look. A small body stays a small one.
pub fn set_look(system: &mut System, id: &BodyId, look: Look) {
    let Some(body) = system.bodies.get_mut(id) else {
        return;
    };
    if Look::of(body) == Some(look) || !has_look(body) || !look.suits(body) {
        return;
    }
    let share = Look::of(body)
        .zip(body.radius_km)
        .map_or(1.0, |(old, km)| km / old.usual_km(&body.kind));
    let km = round_to(share * look.usual_km(&body.kind), DIGITS);
    if let Some(preset) = look.preset() {
        body.color.clone_from(&preset.body.color);
        let kept = body.surface.take().map(|surface| surface.other);
        body.surface.clone_from(&preset.body.surface);
        if let Some(surface) = &mut body.surface {
            surface.other = kept.unwrap_or_default();
            if body.kind == Kind::Moon {
                // Too small to hold air.
                surface.pressure_bar = 0.0;
                surface.cloud_cover = 0.0;
                surface.air.clear();
            }
        }
    }
    set_radius(system, id, look, km);
}

pub fn set_size(system: &mut System, id: &BodyId, size: Size) {
    let Some(body) = system.body(id) else {
        return;
    };
    if let Some(look) = Look::of(body).filter(|_| Size::of(body) != Some(size)) {
        let km = round_to(size.share() * look.usual_km(&body.kind), DIGITS);
        set_radius(system, id, look, km);
    }
}

/// Makes a body this large, as heavy as that is for its look. Its rings grow
/// along, or they would be inside it.
fn set_radius(system: &mut System, id: &BodyId, look: Look, km: f64) {
    let Some(body) = system.bodies.get_mut(id) else {
        return;
    };
    let grown = km / body.radius_km.filter(|km| *km > 0.0).unwrap_or(km);
    body.radius_km = Some(km);
    body.mass_kg = look.mass_kg(km).or(body.mass_kg);
    for ring in system.bodies.values_mut() {
        let is_ring = |field: &Field| field.shape == FieldShape::Ring;
        if ring.parent.as_ref() == Some(id) && ring.field.as_ref().is_some_and(is_ring) {
            let average = crate::chart::Reach::of(ring).average_km;
            room::set_average_km(ring, average * grown);
        }
    }
    room::balance(system, id);
}

#[cfg(test)]
mod tests {
    use super::around::{has_ring, moons, set_ring};
    use super::*;
    use crate::chart::Reach;
    use orrery_core::Random;

    fn halcyon() -> System {
        let text = include_str!("../../../samples/halcyon.starsystem");
        orrery_core::from_text(text).unwrap().system
    }

    fn id(system: &System, name: &str) -> BodyId {
        let mut all = system.bodies.values();
        all.find(|body| body.name == name).unwrap().id.clone()
    }

    #[test]
    fn every_look_has_a_preset_with_that_look() {
        for look in Look::ALL {
            assert_eq!(Look::of(&look.preset().unwrap().body), Some(look));
        }
    }

    #[test]
    fn a_new_look_keeps_the_size_and_the_place() {
        let mut system = halcyon();
        let veyra = id(&system, "Veyra");
        set_size(&mut system, &veyra, Size::Large);
        let before = system.clone();
        set_look(&mut system, &veyra, Look::GasGiant);
        let body = system.body(&veyra).unwrap();
        assert_eq!(Look::of(body), Some(Look::GasGiant));
        assert_eq!(Size::of(body), Some(Size::Large));
        assert_eq!(body.orbit, before.body(&veyra).unwrap().orbit);
        for (id, other) in &before.bodies {
            assert!(*id == veyra || system.body(id) == Some(other));
        }
    }

    #[test]
    fn a_ring_stays_outside_its_planet() {
        let mut system = halcyon();
        let osmund = id(&system, "Osmund");
        set_ring(&mut system, &osmund, false, &mut Random::new(1));
        assert!(!has_ring(&system, &osmund));
        set_ring(&mut system, &osmund, true, &mut Random::new(1));
        for size in Size::ALL {
            set_size(&mut system, &osmund, size);
            let children = system.children(Some(&osmund));
            let ring = children.iter().find(|child| child.field.is_some()).unwrap();
            let radius = system.body(&osmund).unwrap().radius_km.unwrap();
            assert!(Reach::of(ring).inner_km > radius, "{size:?}");
        }
        assert_eq!(moons(&system, &osmund).len(), 4);
    }
}
