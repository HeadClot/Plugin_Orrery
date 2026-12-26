//! Unstable jump points: when they are open and shut, and what comes at a
//! traveller in their tunnel. Everything follows from a seed, the time and where
//! the traveller steers, so that two rides flown the same way meet the same.

use crate::random::Random;

/// Seconds before a point shuts that it is warned of.
pub const WARN_SECONDS: f64 = 3.0;
/// How far across the passage a traveller can steer, from its middle.
pub const STEER_REACH: f64 = 1.6;
/// The most bolts and pillars there are at once.
pub const MOST_HAZARDS: usize = 8;

/// A hit is anything nearer than this to the traveller as it passes.
const HIT_WITHIN: f64 = 0.45;
/// How far ahead each starts, and how fast it comes, in the tunnel's own units.
/// Both give more than three seconds of warning.
const BOLT_FROM: f64 = 32.0;
const BOLT_SPEED: f64 = 10.0;
const PILLAR_FROM: f64 = 24.0;
/// The ride itself passes the walls this fast: a pillar stands in them.
const PILLAR_SPEED: f64 = 7.0;
/// Nothing new comes when less than this much of the ride is left.
const QUIET_END_SECONDS: f64 = 5.5;
/// Never two new ones closer together than this: there is always a way past.
const APART_SECONDS: f64 = 0.35;

/// Seconds of warning before lightning in the gas strikes a straying ship.
pub const STRAY_WARN_SECONDS: f64 = 1.6;

/// Whether a ship at `from_point` (metres from the point) moving at `velocity`
/// (metres a second) has left the line into the mouth: it is under way, and
/// neither close by nor headed there.
pub fn off_line(from_point: [f64; 3], velocity: [f64; 3], mouth_m: f64) -> bool {
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let far = libm::sqrt(dot(from_point, from_point));
    let speed = libm::sqrt(dot(velocity, velocity));
    if far <= mouth_m * 1.5 || speed < 5.0 {
        return false;
    }
    let until = -dot(from_point, velocity) / (speed * speed);
    if until <= 0.0 {
        return true;
    }
    let miss = [0, 1, 2].map(|i| from_point[i] + velocity[i] * until);
    libm::sqrt(dot(miss, miss)) > mouth_m
}

/// The lightning in the gas of an unstable point, against a ship that strays. It
/// is after a ship only once that has been outside the gas or on the line in, so
/// that one who has just come out is left alone.
#[derive(Clone, Debug, Default)]
pub struct Stray {
    armed: bool,
    charge: Option<f64>,
    since: Option<f64>,
    wait: f64,
    /// How many bolts have come: which one this is.
    pub bolts: u32,
}

impl Stray {
    /// Moves on by `seconds`. Returns whether the ship was hit: a bolt strikes
    /// after its warning, and misses a ship that is back on the line by then.
    pub fn step(&mut self, seconds: f64, in_gas: bool, off: bool, instability: f64) -> bool {
        if !in_gas || !off {
            self.armed = true;
        }
        self.since = self
            .since
            .map(|since| since + seconds)
            .filter(|since| *since < 0.8);
        self.wait = (self.wait - seconds).max(0.0);
        if let Some(charge) = self.charge {
            let charge = charge + seconds;
            if charge < STRAY_WARN_SECONDS {
                self.charge = Some(charge);
                return false;
            }
            self.charge = None;
            self.since = Some(0.0);
            self.wait = 3.5 - 2.0 * instability.clamp(0.0, 1.0);
            return in_gas && off;
        }
        if self.armed && in_gas && off && self.wait <= 0.0 {
            self.charge = Some(0.0);
            self.bolts += 1;
        }
        false
    }

    /// For the picture: below 0 there is no bolt, up to 1 it is warning, and
    /// then 1 and the seconds since it struck.
    pub fn phase(&self) -> f64 {
        match (self.charge, self.since) {
            (Some(charge), _) => charge / STRAY_WARN_SECONDS,
            (None, Some(since)) => 1.0 + since,
            _ => -1.0,
        }
    }
}

/// Whether a point that opens and shuts is open `seconds` into the game, and how
/// long until that changes. It starts open.
pub fn cycle(seconds: f64, open_seconds: f64, shut_seconds: f64) -> (bool, f64) {
    let open = open_seconds.max(1.0);
    let round = open + shut_seconds.max(0.0);
    let at = libm::fmod(seconds.max(0.0), round);
    if at < open {
        (true, open - at)
    } else {
        (false, round - at)
    }
}

/// How shut the point looks, from 0 to 1: it closes and opens over a second.
pub fn shut_look(seconds: f64, open_seconds: f64, shut_seconds: f64) -> f64 {
    let (open, left) = cycle(seconds, open_seconds, shut_seconds);
    let shut = shut_seconds.max(0.0);
    if open {
        0.0
    } else {
        (shut - left).min(left).clamp(0.0, 1.0)
    }
}

/// The damage of one hit, of 100, for a point `instability` unstable (0 to 1).
pub fn damage(instability: f64) -> f64 {
    6.0 + 18.0 * instability.clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HazardKind {
    /// Lightning jumping out of a wall: it creeps out, then strikes.
    Bolt,
    /// The wall stretching across the passage until its two sides join.
    Pillar,
}

/// Something that comes at the traveller: a line across the passage, from its
/// root in the wall (`a`) to its tip (`b`), measured from the passage's middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hazard {
    pub kind: HazardKind,
    /// How far ahead it still is.
    pub distance: f64,
    pub a: [f64; 2],
    pub b: [f64; 2],
}

impl Hazard {
    /// How far it has formed, from 0 to 1: a bolt strikes at 1, and the two
    /// sides of a pillar meet.
    pub fn grown(&self) -> f64 {
        let (from, over) = match self.kind {
            HazardKind::Bolt => (BOLT_FROM, 17.0),
            HazardKind::Pillar => (PILLAR_FROM, 18.0),
        };
        ((from - self.distance) / over).clamp(0.0, 1.0)
    }

    fn distance_to(&self, at: [f64; 2]) -> f64 {
        let along = [self.b[0] - self.a[0], self.b[1] - self.a[1]];
        let length = along[0] * along[0] + along[1] * along[1];
        let part = (((at[0] - self.a[0]) * along[0] + (at[1] - self.a[1]) * along[1])
            / length.max(1e-9))
        .clamp(0.0, 1.0);
        libm::hypot(
            at[0] - self.a[0] - along[0] * part,
            at[1] - self.a[1] - along[1] * part,
        )
    }
}

/// What comes at a traveller on one ride through an unstable point.
#[derive(Clone, Debug)]
pub struct Storm {
    random: Random,
    instability: f64,
    seconds: f64,
    next_bolt: f64,
    next_pillar: f64,
    last_new: f64,
    pub hazards: Vec<Hazard>,
}

impl Storm {
    pub fn new(seed: u64, instability: f64) -> Self {
        Self {
            random: Random::new(seed),
            instability: instability.clamp(0.0, 1.0),
            seconds: 0.0,
            next_bolt: 1.0,
            next_pillar: 1.6,
            last_new: 0.0,
            hazards: Vec::new(),
        }
    }

    pub fn instability(&self) -> f64 {
        self.instability
    }

    /// Moves everything on by `seconds`, with the traveller at `ship` and
    /// `left` seconds of the ride to go. Returns what hit it.
    pub fn step(&mut self, seconds: f64, ship: [f64; 2], left: f64) -> Vec<HazardKind> {
        self.seconds += seconds;
        let power = self.instability;
        let bolts = self
            .hazards
            .iter()
            .filter(|hazard| hazard.kind == HazardKind::Bolt)
            .count();
        let room = self.hazards.len() < MOST_HAZARDS
            && left > QUIET_END_SECONDS
            && self.seconds - self.last_new >= APART_SECONDS;
        if room && self.seconds >= self.next_pillar {
            self.add(HazardKind::Pillar, ship);
            self.next_pillar = self.seconds + 2.6 - 1.5 * power;
        } else if room && self.seconds >= self.next_bolt && bolts < 2 + (4.0 * power + 0.5) as usize
        {
            self.add(HazardKind::Bolt, ship);
            self.next_bolt = self.seconds + 1.05 - 0.7 * power;
        }
        let mut hits = Vec::new();
        self.hazards.retain_mut(|hazard| {
            hazard.distance -= seconds
                * match hazard.kind {
                    HazardKind::Bolt => BOLT_SPEED,
                    HazardKind::Pillar => PILLAR_SPEED,
                };
            let passing = hazard.distance <= 0.25;
            if passing && hazard.distance_to(ship) < HIT_WITHIN {
                hits.push(hazard.kind);
            }
            !passing
        });
        hits
    }

    /// A new one, aimed near where the traveller is now.
    fn add(&mut self, kind: HazardKind, ship: [f64; 2]) {
        let turn = self.random.between(0.0, std::f64::consts::TAU);
        let way = [libm::cos(turn), libm::sin(turn)];
        let aim = [
            ship[0] + self.random.between(-0.25, 0.25),
            ship[1] + self.random.between(-0.25, 0.25),
        ];
        // A pillar joins wall to wall; a bolt stops a little past its mark.
        let past = match kind {
            HazardKind::Bolt => self.random.between(0.3, 1.0),
            HazardKind::Pillar => 3.2,
        };
        self.hazards.push(Hazard {
            kind,
            distance: match kind {
                HazardKind::Bolt => BOLT_FROM,
                HazardKind::Pillar => PILLAR_FROM,
            },
            a: [aim[0] + way[0] * 3.2, aim[1] + way[1] * 3.2],
            b: [aim[0] - way[0] * past, aim[1] - way[1] * past],
        });
        self.last_new = self.seconds;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_open_then_shut() {
        assert_eq!(cycle(0.0, 20.0, 8.0), (true, 20.0));
        assert_eq!(cycle(22.0, 20.0, 8.0), (false, 6.0));
        assert_eq!(cycle(28.0, 20.0, 8.0), (true, 20.0));
    }

    #[test]
    fn only_a_ship_off_the_line_is_struck() {
        let at = [0.0, 0.0, 1000.0];
        assert!(!off_line(at, [0.0, 0.0, -100.0], 200.0));
        assert!(off_line(at, [100.0, 0.0, 0.0], 200.0));
        let mut stray = Stray::default();
        stray.step(0.1, false, false, 0.5);
        assert!((0..30).any(|_| stray.step(0.1, true, true, 0.5)));
    }

    #[test]
    fn two_rides_flown_the_same_way_meet_the_same() {
        let mut one = Storm::new(7, 0.5);
        let mut other = Storm::new(7, 0.5);
        for frame in 0..600 {
            let left = 12.0 - f64::from(frame) / 60.0;
            let hits = one.step(1.0 / 60.0, [0.0, 0.0], left);
            assert_eq!(hits, other.step(1.0 / 60.0, [0.0, 0.0], left));
            assert_eq!(one.hazards, other.hazards);
        }
    }
}
