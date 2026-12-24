//! Time on the map: which moment is shown, and whether it goes on by itself.
//!
//! The moment is not part of the system. It changes no file and makes no step to
//! undo.

use super::Map;
use orrery_design::calendar::MOST_DAYS;

/// The longest step in seconds: after a long wait time goes on from where it was.
const LONGEST_STEP: f64 = 0.25;
/// How fast time goes at first, in days a second.
const USUAL_SPEED: f64 = 10.0;

pub struct Clock {
    /// Which way it runs: 1, -1 for back in time, or 0 for not at all.
    way: i8,
    /// Days that go by in a second.
    pub speed: f64,
    /// Stands still while a body is held, so that it does not run away from the
    /// pointer.
    pub held: bool,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            way: 0,
            speed: USUAL_SPEED,
            held: false,
        }
    }
}

impl Clock {
    pub fn way(&self) -> i8 {
        self.way
    }
}

impl Map {
    /// The moment that is shown, in days after time zero.
    pub fn days(&self) -> f64 {
        self.chart.days()
    }

    /// Goes to a moment. The camera stays with the body it looks at.
    pub fn set_days(&mut self, days: f64) {
        let days = days.clamp(-MOST_DAYS, MOST_DAYS);
        if days.is_finite() && days != self.days() {
            self.chart.set_days(&self.system, days);
            self.revision += 1;
        }
    }

    /// Lets time run on, back, or not at all.
    pub fn play(&mut self, way: i8) {
        self.clock.way = way.signum();
    }

    /// Moves time on. `true` while it runs.
    pub(super) fn run_clock(&mut self, seconds: f64) -> bool {
        if self.clock.way == 0 || self.clock.held {
            return false;
        }
        let step = seconds.min(LONGEST_STEP) * self.clock.speed;
        self.set_days(self.days() + step * f64::from(self.clock.way));
        if self.days().abs() >= MOST_DAYS {
            self.clock.way = 0;
        }
        self.clock.way != 0
    }
}
