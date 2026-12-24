//! What suits a place. These are tables to tune: nothing else depends on them, but
//! a change gives other bodies for the same seed. Files that were already made
//! keep theirs.

use crate::fields::round_to;
use orrery_core::{Body, Random};

/// Beyond this, water stays ice: in AU for a star like the Sun.
pub(super) const FROST: f64 = 2.7;
/// Planets heavier than this are giants.
pub(super) const GIANT_KG: f64 = 2e25;

/// What a system looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Rocky planets inside, giants outside.
    LikeOurs,
    /// Small planets close together and close to their star.
    Compact,
    /// Mostly gas giants, some of them hot.
    Giants,
    /// Long, tilted orbits and anything anywhere.
    Wild,
}

impl Style {
    pub const ALL: [Self; 4] = [Self::LikeOurs, Self::Compact, Self::Giants, Self::Wild];

    /// The nearest and farthest planet, in AU for a star like the Sun.
    pub(super) fn reach(self) -> [f64; 2] {
        match self {
            Self::LikeOurs => [0.35, 30.0],
            Self::Compact => [0.05, 0.9],
            Self::Giants => [0.06, 40.0],
            Self::Wild => [0.15, 60.0],
        }
    }

    /// How much farther than the last one the next body may be.
    pub(super) fn widest_ratio(self) -> f64 {
        match self {
            Self::LikeOurs => 2.1,
            Self::Compact => 1.6,
            Self::Giants => 2.6,
            Self::Wild => 2.8,
        }
    }

    /// How often there is a belt.
    pub(super) fn belts(self) -> f64 {
        match self {
            Self::LikeOurs => 0.7,
            Self::Compact => 0.0,
            Self::Giants => 0.4,
            Self::Wild => 0.6,
        }
    }

    /// The preset for a planet as warm as one `au` from the Sun.
    pub(super) fn planet(self, au: f64, random: &mut Random) -> &'static str {
        let all: &[&str] = match self {
            Self::Giants if random.unit() < 0.6 => &["Gas giant", "Gas giant", "Ice giant"],
            Self::Wild if random.unit() < 0.35 => {
                &["Gas giant", "Ice giant", "Rocky", "Barren", "Dwarf"]
            }
            // Far out, a small star's planets stay small.
            Self::Compact if au > 1.7 => &["Ice", "Ice", "Rocky", "Dwarf"],
            _ => match au {
                au if au < 0.4 => &["Lava", "Lava", "Barren"],
                au if au < 0.95 => &["Desert", "Rocky", "Barren", "Desert"],
                au if au < 1.7 => &["Earthlike", "Ocean", "Desert", "Rocky"],
                au if au < FROST => &["Rocky", "Desert", "Barren"],
                au if au < 12.0 => &["Gas giant", "Gas giant", "Ice giant"],
                _ => &["Ice giant", "Ice giant", "Ice", "Dwarf"],
            },
        };
        pick(all, random)
    }

    /// How many moons a planet has.
    pub(super) fn moons(self, mass_kg: f64, au: f64, random: &mut Random) -> usize {
        let most = match mass_kg {
            mass if mass > 3e26 => 5.0,
            mass if mass > GIANT_KG => 4.0,
            // The star pulls the moons of small planets away.
            _ if au < 0.4 => 0.0,
            mass if mass > 1e24 => 2.0,
            _ => 1.0,
        };
        let most = if self == Self::Compact {
            most / 2.0
        } else {
            most
        };
        (random.unit() * (most + 1.0)) as usize
    }

    /// Gives a body an orbit: its shape and its tilt, and where it starts.
    pub(super) fn shape(self, body: &mut Body, random: &mut Random) {
        let (roundness, tilt) = match self {
            Self::LikeOurs => (0.1, 4.0),
            Self::Compact => (0.03, 1.5),
            Self::Giants => (0.15, 5.0),
            Self::Wild => (0.4, 40.0),
        };
        // Small values are more common than large ones.
        let mut small = || random.unit() * random.unit();
        let (roundness, tilt) = (roundness * small(), tilt * small());
        let backwards = self == Self::Wild && random.unit() < 0.12;
        let mut angle = || (360.0 * random.unit()).floor();
        let (start, turned, tilted) = (angle(), angle(), angle());
        let Some(orbit) = &mut body.orbit else {
            return;
        };
        orbit.roundness = round_to(roundness, 2);
        orbit.tilt_deg = round_to(tilt, 2);
        if backwards {
            orbit.tilt_deg = 180.0 - orbit.tilt_deg;
        }
        orbit.phase_deg = start;
        orbit.orbit_direction_deg = turned;
        orbit.tilt_direction_deg = tilted;
    }
}

/// The preset for a moon.
pub(super) fn moon(cold: bool, random: &mut Random) -> &'static str {
    let all: &[&str] = if cold {
        &["Icy moon", "Icy moon", "Rocky moon", "Volcanic moon"]
    } else {
        &["Rocky moon", "Rocky moon", "Volcanic moon"]
    };
    pick(all, random)
}

fn pick(all: &[&'static str], random: &mut Random) -> &'static str {
    all[(random.unit() * all.len() as f64) as usize]
}
