//! Jumping through a point: when it opens, when a ship goes in, and how it comes
//! out. No engine: the level side (`orrery_component::jump`) says where the
//! traveller is and does what the [`Event`]s ask for.

use glam::DVec3;

use crate::model::{Jump, JumpStart};
use crate::{Body, BodyId};

/// How long a point takes to open once a traveller is near and the far system is
/// read.
pub const OPENING_SECONDS: f64 = 1.5;
/// How long the far system may take before the jump is given up.
pub const GIVE_UP_SECONDS: f64 = 30.0;
/// The swap happens this long before the tunnel ends, so that a game saved while
/// in the tunnel counts as saved before the jump.
pub const SWAP_LEAD_SECONDS: f64 = 1.5;
/// How long a point says "arriving" after a ship came out of it.
pub const ARRIVING_SECONDS: f64 = 2.0;
/// The shortest tunnel: the picture has to fade in, swap and fade out.
pub const LEAST_TUNNEL_SECONDS: f64 = 2.0;
/// How near a traveller must be to wake a point that has no size of its own.
pub const WAKE_M: f64 = 1_000_000.0;
/// How far outside the mouth a ship comes out, beyond its edge.
pub const CLEAR_OF_MOUTH_M: f64 = 20.0;

/// How near a traveller must be for `body` to open.
pub fn wake_m(body: &Body) -> f64 {
    body.marker
        .as_ref()
        .map(|marker| marker.capture_radius_km * 1000.0)
        .filter(|metres| *metres > 0.0)
        .unwrap_or(WAKE_M)
}

/// Whether the way from `from` to `to`, both measured from the middle of a ball,
/// touches the ball. A fast ship cannot skip a mouth this way.
pub fn crosses(from: DVec3, to: DVec3, radius: f64) -> bool {
    let way = to - from;
    let length = way.length_squared();
    let at = if length > 0.0 {
        (-from.dot(way) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (from + way * at).length_squared() <= radius * radius
}

/// Which way a ship comes out, one long. `toward_middle` is from the point to the
/// middle of its system. Y is up.
pub fn exit_direction(toward_middle: DVec3, turn_deg: f64, tilt_deg: f64) -> DVec3 {
    let flat = (toward_middle.x * toward_middle.x + toward_middle.z * toward_middle.z).sqrt();
    let (yaw, pitch) = if toward_middle.length_squared() > 0.0 {
        (
            libm::atan2(-toward_middle.x, -toward_middle.z),
            libm::atan2(toward_middle.y, flat),
        )
    } else {
        (0.0, 0.0)
    };
    let yaw = yaw + turn_deg.to_radians();
    let limit = std::f64::consts::FRAC_PI_2;
    let pitch = (pitch + tilt_deg.to_radians()).clamp(-limit, limit);
    DVec3::new(
        -libm::sin(yaw) * libm::cos(pitch),
        libm::sin(pitch),
        -libm::cos(yaw) * libm::cos(pitch),
    )
}

/// What a point is doing, for a game's own interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointState {
    /// The game has not revealed it yet.
    Hidden,
    /// Locked.
    Closed,
    Waiting,
    Opening,
    Open,
    /// A ship is in the tunnel.
    InUse,
    /// A ship has just come out of it.
    Arriving,
}

impl PointState {
    pub fn name(self) -> &'static str {
        match self {
            Self::Hidden => "hidden",
            Self::Closed => "closed",
            Self::Waiting => "waiting",
            Self::Opening => "opening",
            Self::Open => "open",
            Self::InUse => "in use",
            Self::Arriving => "arriving",
        }
    }
}

/// A linked point of the system the traveller is in, as it is now.
#[derive(Clone, Debug)]
pub struct Sight {
    pub id: BodyId,
    /// The traveller, measured from the point, in metres.
    pub from_point: DVec3,
    pub wake_m: f64,
    pub mouth_m: f64,
    pub tunnel_seconds: f64,
    pub start: JumpStart,
    pub locked: bool,
    pub hidden: bool,
    /// The far system can be shown.
    pub far_ready: bool,
    /// It opens and shuts, and is shut at the moment.
    pub unstable: bool,
    pub shut: bool,
}

impl Sight {
    /// The settings of `jump`, for a traveller `from_point` away.
    pub fn of(body: &Body, jump: &Jump, from_point: DVec3) -> Self {
        Self {
            id: body.id.clone(),
            from_point,
            wake_m: wake_m(body),
            mouth_m: jump.mouth_m.max(1.0),
            tunnel_seconds: jump.tunnel_seconds.max(LEAST_TUNNEL_SECONDS),
            start: jump.start,
            locked: false,
            hidden: false,
            far_ready: false,
            unstable: jump.unstable,
            shut: false,
        }
    }

    fn radius(&self) -> f64 {
        self.mouth_m * 0.5
    }
}

/// Why a jump was given up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The far system, or the point in it, was not there in time.
    NotLoaded,
    /// The point is no longer in the system.
    PointGone,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A traveller came near, and the point starts to open.
    Woke(BodyId),
    Opened(BodyId),
    /// The traveller is in the tunnel. `speed_m_s` is what it went in with.
    Started {
        point: BodyId,
        speed_m_s: f64,
    },
    /// Change the system and put the traveller at the far end.
    Swap(BodyId),
    /// The tunnel is over.
    Arrived(BodyId),
    /// A locked point was flown into.
    Refused(BodyId),
    Failed {
        point: BodyId,
        why: Failure,
    },
}

/// What the world is like this frame.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub seconds: f64,
    /// In the tunnel: the far system can be shown.
    pub far_ready: bool,
    /// After the swap: the bodies of the new system are in the level.
    pub shown: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Phase {
    Idle,
    Opening {
        point: BodyId,
        seconds: f64,
        open: bool,
    },
    Inside {
        point: BodyId,
        seconds: f64,
        tunnel_seconds: f64,
        swapped: bool,
    },
    Arriving {
        point: BodyId,
        seconds: f64,
    },
}

/// The jumps of one solar system in a level.
#[derive(Clone, Debug)]
pub struct Jumps {
    phase: Phase,
    /// A point the traveller has to leave before it works again.
    must_leave: Option<BodyId>,
    /// Where the traveller was at the last frame, seen from a point.
    last: Vec<(BodyId, DVec3)>,
    /// The speed of the traveller past the nearest point.
    speed_m_s: f64,
    asked: Option<BodyId>,
}

impl Default for Jumps {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            must_leave: None,
            last: Vec::new(),
            speed_m_s: 0.0,
            asked: None,
        }
    }
}

impl Jumps {
    /// The point being jumped through, and how far into the tunnel, from 0 to 1.
    pub fn tunnel(&self) -> Option<(&BodyId, f64, f64)> {
        match &self.phase {
            Phase::Inside {
                point,
                seconds,
                tunnel_seconds,
                ..
            } => Some((point, *seconds, *tunnel_seconds)),
            _ => None,
        }
    }

    /// The point that is opening or in use, whose far system is wanted.
    pub fn wants(&self) -> Option<&BodyId> {
        match &self.phase {
            Phase::Opening { point, .. } | Phase::Inside { point, .. } => Some(point),
            _ => None,
        }
    }

    pub fn state(&self, point: &BodyId, locked: bool, hidden: bool) -> PointState {
        match &self.phase {
            Phase::Inside { point: used, .. } if used == point => PointState::InUse,
            Phase::Arriving { point: used, .. } if used == point => PointState::Arriving,
            _ if hidden => PointState::Hidden,
            _ if locked => PointState::Closed,
            Phase::Opening {
                point: used, open, ..
            } if used == point => {
                if *open {
                    PointState::Open
                } else {
                    PointState::Opening
                }
            }
            _ => PointState::Waiting,
        }
    }

    /// The game starts the jump through `point`. It happens at the next frame, if
    /// the point is open and the traveller is in its mouth.
    pub fn ask(&mut self, point: BodyId) {
        self.asked = Some(point);
    }

    /// Stops a point from opening. It works again once the traveller has been
    /// away. Returns whether one was opening or open.
    pub fn cancel(&mut self) -> bool {
        let Phase::Opening { point, .. } = &self.phase else {
            return false;
        };
        self.must_leave = Some(point.clone());
        self.phase = Phase::Idle;
        true
    }

    /// Whether an open `point` has the traveller in its mouth.
    pub fn can_ask(&self, sight: &Sight) -> bool {
        matches!(&self.phase, Phase::Opening { point, open: true, .. } if *point == sight.id)
            && sight.from_point.length() <= sight.radius()
    }

    /// Forgets where the traveller was. Call when it, or everything else, was
    /// moved at once, so that the move does not count as flying.
    pub fn moved(&mut self) {
        self.last.clear();
        self.speed_m_s = 0.0;
    }

    /// The traveller left the level, or there is none: a jump is dropped.
    pub fn drop_all(&mut self) {
        *self = Self::default();
    }

    /// The swap has been done: the traveller is at the far end, which is
    /// `exit`.
    pub fn swapped(&mut self, exit: BodyId) {
        if let Phase::Inside { swapped, .. } = &mut self.phase {
            *swapped = true;
        }
        self.must_leave = Some(exit);
        self.moved();
    }

    /// Goes on by one frame. `points` are the linked points of the system the
    /// traveller is in.
    pub fn step(&mut self, points: &[Sight], frame: Frame) -> Vec<Event> {
        let mut events = Vec::new();
        let asked = self.asked.take();
        match self.phase.clone() {
            Phase::Inside {
                point,
                seconds,
                tunnel_seconds,
                swapped,
            } => self.inside(&point, seconds, tunnel_seconds, swapped, frame, &mut events),
            Phase::Arriving { point, seconds } => {
                let seconds = seconds + frame.seconds;
                self.phase = if seconds < ARRIVING_SECONDS {
                    Phase::Arriving { point, seconds }
                } else {
                    Phase::Idle
                };
                self.remember(points);
            }
            _ => {
                self.outside(points, frame, asked.as_ref(), &mut events);
                self.remember(points);
            }
        }
        events
    }

    fn inside(
        &mut self,
        point: &BodyId,
        mut seconds: f64,
        tunnel_seconds: f64,
        swapped: bool,
        frame: Frame,
        events: &mut Vec<Event>,
    ) {
        seconds += frame.seconds;
        let swap_at = (tunnel_seconds - SWAP_LEAD_SECONDS).max(tunnel_seconds * 0.5);
        if !swapped && seconds >= swap_at {
            if frame.far_ready {
                events.push(Event::Swap(point.clone()));
            } else if seconds >= swap_at + GIVE_UP_SECONDS {
                self.fail(point.clone(), Failure::NotLoaded, events);
                return;
            }
        }
        // The tunnel lasts longer while the far side is not ready.
        let over = swapped && seconds >= tunnel_seconds;
        if over && (frame.shown || seconds >= tunnel_seconds + GIVE_UP_SECONDS) {
            let exit = self.must_leave.clone().unwrap_or_else(|| point.clone());
            events.push(Event::Arrived(point.clone()));
            self.phase = Phase::Arriving {
                point: exit,
                seconds: 0.0,
            };
            return;
        }
        self.phase = Phase::Inside {
            point: point.clone(),
            seconds,
            tunnel_seconds,
            swapped,
        };
    }

    fn outside(
        &mut self,
        points: &[Sight],
        frame: Frame,
        asked: Option<&BodyId>,
        events: &mut Vec<Event>,
    ) {
        // Left the mouth that was in the way: clear of it by half its width, so
        // that a ship that has just come out has to fly away first.
        if let Some(blocked) = &self.must_leave {
            let still_there = points
                .iter()
                .any(|sight| sight.id == *blocked && sight.from_point.length() <= sight.mouth_m);
            if !still_there {
                self.must_leave = None;
            }
        }
        // Of two points that overlap, the nearer one counts.
        let near = points
            .iter()
            .filter(|sight| !sight.hidden && sight.from_point.length() <= sight.wake_m)
            .min_by(|a, b| {
                let far = |sight: &Sight| sight.from_point.length_squared();
                far(a).total_cmp(&far(b))
            });
        // A fast ship may be past the point already, and out of reach of it.
        let passed = points.iter().find(|sight| {
            !sight.hidden
                && self
                    .last_from(&sight.id)
                    .is_some_and(|last| crosses(last, sight.from_point, sight.radius()))
        });
        let Some(sight) = passed.or(near) else {
            self.phase = Phase::Idle;
            return;
        };
        let last = self.last_from(&sight.id);
        if let Some(last) = last {
            if frame.seconds > 0.0 {
                self.speed_m_s = (sight.from_point - last).length() / frame.seconds;
            }
        }
        let entered = crosses(
            last.unwrap_or(sight.from_point),
            sight.from_point,
            sight.radius(),
        );
        let blocked = self.must_leave.as_ref() == Some(&sight.id);
        if sight.locked {
            self.phase = Phase::Idle;
            if entered && !blocked {
                self.must_leave = Some(sight.id.clone());
                events.push(Event::Refused(sight.id.clone()));
            }
            return;
        }
        if blocked {
            self.phase = Phase::Idle;
            return;
        }
        let (mut seconds, mut open) = match &self.phase {
            Phase::Opening {
                point,
                seconds,
                open,
            } if *point == sight.id => (*seconds, *open),
            _ => {
                events.push(Event::Woke(sight.id.clone()));
                (0.0, false)
            }
        };
        seconds += frame.seconds;
        // Flying in opens it at once, if the far side can be shown.
        if !open && sight.far_ready && (seconds >= OPENING_SECONDS || entered) {
            open = true;
            events.push(Event::Opened(sight.id.clone()));
        }
        if !open && !sight.far_ready && seconds >= GIVE_UP_SECONDS {
            self.fail(sight.id.clone(), Failure::NotLoaded, events);
            return;
        }
        let wants = match sight.start {
            // A ship waiting in the mouth of a shut point goes in as it opens.
            JumpStart::FlyIn => {
                entered || (sight.unstable && sight.from_point.length() <= sight.radius())
            }
            JumpStart::Ask => {
                asked == Some(&sight.id) && sight.from_point.length() <= sight.radius()
            }
        };
        if open && wants && !sight.shut {
            events.push(Event::Started {
                point: sight.id.clone(),
                speed_m_s: self.speed_m_s,
            });
            self.phase = Phase::Inside {
                point: sight.id.clone(),
                seconds: 0.0,
                tunnel_seconds: sight.tunnel_seconds,
                swapped: false,
            };
            return;
        }
        self.phase = Phase::Opening {
            point: sight.id.clone(),
            seconds,
            open,
        };
    }

    /// Gives up the jump through `point`.
    pub fn fail(&mut self, point: BodyId, why: Failure, events: &mut Vec<Event>) {
        self.must_leave = Some(point.clone());
        self.phase = Phase::Idle;
        events.push(Event::Failed { point, why });
    }

    fn last_from(&self, point: &BodyId) -> Option<DVec3> {
        let found = self.last.iter().find(|(id, _)| id == point);
        found.map(|(_, from)| *from)
    }

    fn remember(&mut self, points: &[Sight]) {
        self.last = points
            .iter()
            .map(|sight| (sight.id.clone(), sight.from_point))
            .collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sight(from_point: DVec3) -> Sight {
        Sight {
            id: BodyId::new("point000"),
            from_point,
            wake_m: 10_000.0,
            mouth_m: 200.0,
            tunnel_seconds: 4.0,
            start: JumpStart::FlyIn,
            locked: false,
            hidden: false,
            far_ready: true,
            unstable: false,
            shut: false,
        }
    }

    fn frame(seconds: f64) -> Frame {
        Frame {
            seconds,
            far_ready: true,
            shown: true,
        }
    }

    #[test]
    fn a_fast_ship_cannot_skip_the_mouth() {
        let mut jumps = Jumps::default();
        jumps.step(&[sight(DVec3::new(0.0, 0.0, 5000.0))], frame(0.1));
        let events = jumps.step(&[sight(DVec3::new(0.0, 0.0, -50_000.0))], frame(0.1));
        assert!(events
            .iter()
            .any(|event| matches!(event, Event::Started { .. })));
    }

    #[test]
    fn a_whole_jump_and_no_way_straight_back() {
        let mut jumps = Jumps::default();
        let inside = [sight(DVec3::ZERO)];
        let events = jumps.step(&inside, frame(0.1));
        assert!(matches!(events.last(), Some(Event::Started { .. })));
        let mut seen = Vec::new();
        for _ in 0..60 {
            for event in jumps.step(&[], frame(0.1)) {
                if matches!(event, Event::Swap(_)) {
                    jumps.swapped(BodyId::new("point000"));
                }
                seen.push(event);
            }
        }
        assert!(matches!(
            seen.as_slice(),
            [Event::Swap(_), Event::Arrived(_)]
        ));
        for _ in 0..40 {
            assert!(jumps.step(&inside, frame(0.1)).is_empty());
        }
    }

    #[test]
    fn a_locked_point_refuses_once() {
        let mut jumps = Jumps::default();
        let mut locked = sight(DVec3::ZERO);
        locked.locked = true;
        let first = jumps.step(std::slice::from_ref(&locked), frame(0.1));
        assert_eq!(first, [Event::Refused(locked.id.clone())]);
        assert!(jumps.step(&[locked], frame(0.1)).is_empty());
    }

    #[test]
    fn a_ship_comes_out_facing_the_middle() {
        let out = exit_direction(DVec3::new(3.0, 0.0, 0.0), 0.0, 0.0);
        assert!(out.distance(DVec3::X) < 1e-9, "{out}");
    }
}

/// How far the way out has opened, `left` seconds before the tunnel ends, when the
/// far system is swapped in `lead` seconds before the end. Returns the radius of
/// the opening, as a part of the view's height (1.5 covers any view), and how much
/// of it shows the far system itself rather than its glow, from 0 to 1.
pub fn way_out(left: f64, lead: f64, swapped: bool) -> (f64, f64) {
    // While the far side is not there yet the opening waits, small.
    let left = if swapped { left } else { left.max(lead) };
    let widest = (lead - 0.15).max(0.1);
    let radius = if left > lead {
        let near = (1.0 - (left - lead) / 2.5).clamp(0.0, 1.0);
        0.09 * near * near
    } else {
        let through = ((lead - left) / widest).clamp(0.0, 1.0);
        0.09 * libm::pow(1.5 / 0.09, through)
    };
    let clear = if swapped {
        ((lead - left) / 0.4).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (radius, clear)
}
