//! Starting points for a new system. Each is an ordinary solar system file in
//! `design/starts/`: open one in Orrery to change it.

use crate::generate::{Generate, Style};
use crate::simple::around::{set_sun, set_two_suns, Sun};
use crate::simple::place::Travel;
use orrery_core::{Random, System};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    QuietFamily,
    TwinSuns,
    RingedGiant,
    /// Another one for each seed.
    Surprise(u64),
    Empty,
}

impl Start {
    /// All of them. `seed` is for the surprise.
    pub fn all(seed: u64) -> [Self; 5] {
        [
            Self::QuietFamily,
            Self::TwinSuns,
            Self::RingedGiant,
            Self::Surprise(seed),
            Self::Empty,
        ]
    }

    /// Its key among the texts.
    pub fn key(self) -> &'static str {
        match self {
            Self::QuietFamily => "QuietFamily",
            Self::TwinSuns => "TwinSuns",
            Self::RingedGiant => "RingedGiant",
            Self::Surprise(_) => "Surprise",
            Self::Empty => "Empty",
        }
    }

    /// The system it stands for. `None` when its file does not read: a test makes
    /// sure that all of them do.
    pub fn system(self) -> Option<System> {
        match self {
            Self::QuietFamily => files().first().cloned(),
            Self::TwinSuns => files().get(1).cloned(),
            Self::RingedGiant => files().get(2).cloned(),
            Self::Empty => files().get(3).cloned(),
            Self::Surprise(seed) => surprise(seed),
        }
    }

    /// Puts it in the place of everything in `system`. Its name and date stay.
    pub fn apply(self, system: &mut System) {
        if let Some(start) = self.system() {
            system.bodies = start.bodies;
            system.cruise_speed_km_s = start.cruise_speed_km_s;
            system.size_scale = start.size_scale;
            system.distance_scale = start.distance_scale;
        }
    }
}

/// Whether nobody changed anything since a starting point was picked.
pub fn is_untouched(system: &System) -> bool {
    system.bodies.len() <= 1 || files().iter().any(|start| start.bodies == system.bodies)
}

fn files() -> &'static [System] {
    static FILES: OnceLock<Vec<System>> = OnceLock::new();
    FILES.get_or_init(|| {
        [
            include_str!("../starts/quiet_family.starsystem"),
            include_str!("../starts/twin_suns.starsystem"),
            include_str!("../starts/ringed_giant.starsystem"),
            include_str!("../starts/empty.starsystem"),
        ]
        .into_iter()
        .filter_map(|text| Some(orrery_core::from_text(text).ok()?.system))
        .collect()
    })
}

fn surprise(seed: u64) -> Option<System> {
    let mut system = Start::Empty.system()?;
    let mut random = Random::new(seed);
    let mut one_of = |count: usize| ((random.unit() * count as f64) as usize).min(count - 1);
    let sun = [Sun::Red, Sun::Yellow, Sun::Yellow, Sun::White, Sun::Blue][one_of(5)];
    // Compact ones have hardly any climates to choose from.
    let style = [Style::LikeOurs, Style::LikeOurs, Style::Giants][one_of(3)];
    let (count, twin) = (4 + one_of(4), one_of(5) == 0);
    set_sun(&mut system, sun);
    let mut generate = Generate::new(&system, None, seed);
    generate.count = count;
    generate.style = style;
    generate.apply(&mut system)?;
    if twin {
        set_two_suns(&mut system, true, &mut Random::new(seed));
    }
    Travel::Normal.set(&mut system);
    Some(system)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::checks::{check, Level};
    use std::collections::BTreeSet;

    #[test]
    fn every_start_reads_and_has_nothing_wrong_with_it() {
        assert_eq!(files().len(), 4);
        for start in Start::all(7)
            .into_iter()
            .chain((8..40).map(Start::Surprise))
        {
            let system = start.system().unwrap();
            let bad: Vec<_> = check(&system, &BTreeSet::new())
                .into_iter()
                .filter(|finding| finding.level() == Level::Error)
                .collect();
            assert!(bad.is_empty(), "{start:?}: {bad:?}");
        }
    }

    #[test]
    fn a_seed_always_gives_the_same_surprise() {
        assert_eq!(Start::Surprise(3).system(), Start::Surprise(3).system());
        assert_ne!(Start::Surprise(3).system(), Start::Surprise(4).system());
    }

    #[test]
    fn a_start_keeps_the_name_and_is_untouched_until_it_is_edited() {
        let mut system = Start::Empty.system().unwrap();
        system.name = "Mine".to_owned();
        Start::RingedGiant.apply(&mut system);
        assert_eq!(system.name, "Mine");
        assert!(is_untouched(&system));
        set_sun(&mut system, Sun::Red);
        assert!(!is_untouched(&system));
    }
}
