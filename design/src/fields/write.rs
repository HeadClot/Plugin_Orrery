//! Changing a field of one or several bodies: all of them, or none when one
//! cannot be changed.

use super::{Control, Field, Number, Place, Pull, Range, Value};
use crate::chart::Reach;
use crate::edits::room;
use crate::words;
use orrery_core::constants::MAX_DISTANCE_KM;
use orrery_core::links::ValueError;
use orrery_core::orbit::wrap_degrees;
use orrery_core::units::{self, Quantity, TypingError};
use orrery_core::{Body, BodyId, System};

/// The share of a value that one pixel of a drag adds.
const PULL: f64 = 0.004;
/// Digits that are kept of a typed or worked-out number. Enough for anything, and
/// few enough that 24 hours stay 24.
const DIGITS: usize = 14;
/// Digits that are kept of a dragged number, so that it stays readable.
const DRAGGED_DIGITS: usize = 5;

/// What the designer did to a field.
#[derive(Clone, Debug, PartialEq)]
pub enum Typed<'a> {
    /// Typed this. Numbers may have units, or change the old value.
    Text(&'a str),
    /// Chose this.
    Value(Value),
    /// Dragged the label this many pixels to the right.
    Pull(f64),
    /// Asked for the worked-out value again.
    Reset,
}

/// Why a value was refused. Everything stays as it was.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum Problem {
    #[error(transparent)]
    Typing(#[from] TypingError),
    #[error(transparent)]
    Value(#[from] ValueError),
    #[error("This must be more than 0.")]
    NotPositive,
    #[error("This must not be 0.")]
    Zero,
    #[error("This must be from {0} to {1}.")]
    Between(String, String),
    #[error("This must be at least {0}.")]
    TooSmall(String),
    #[error("A name is needed.")]
    NoName,
    #[error("This must not be longer than {0} letters.")]
    TooLong(usize),
    #[error("\"{0}\" is not a gap. Type it as 2.1 AU to 2.2 AU, with ; between gaps.")]
    Gap(String),
    #[error("\"{0}\" has no share. Type it as rock 80%, ice 20%.")]
    Material(String),
    #[error("Type a colour as #ffd27a.")]
    Color,
    #[error("Type a date as 2950-01-31.")]
    Date,
    #[error("{0} is locked.")]
    Locked(String),
}

/// Something to know about a value that was taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    /// It was more than stays accurate.
    Limited,
    /// So many other bodies now take another time to go round.
    OrbitTimes(usize),
}

/// Changes a field of `ids`, or of the system when there are none.
pub fn write(
    system: &mut System,
    ids: &[BodyId],
    field: &Field,
    typed: &Typed,
) -> Result<Vec<Note>, Problem> {
    let mut next = system.clone();
    let mut limited = false;
    match field.place {
        Place::System { write, .. } => {
            let value = value(field, system, None, typed, &mut limited)?;
            if let Some(value) = value {
                write(&mut next, value)?;
            }
        }
        Place::Body { write, .. } => {
            for id in ids {
                // A pair changes together, so read what was already changed.
                let Some(mut body) = next.body(id).cloned() else {
                    continue;
                };
                if body.locked && !field.free {
                    return Err(Problem::Locked(body.name));
                }
                match (typed, field.reset) {
                    (Typed::Reset, Some(reset)) => reset(&mut body),
                    _ => {
                        let value = value(field, &next, Some(&body), typed, &mut limited)?;
                        let Some(value) = value else { continue };
                        write(&next, &mut body, value)?;
                    }
                }
                next.insert(body);
                room::balance(&mut next, id);
            }
        }
    }
    let mut notes = Vec::new();
    if limited {
        notes.push(Note::Limited);
    }
    let changed = changed_orbit_times(system, &next, ids);
    if changed > 0 {
        notes.push(Note::OrbitTimes(changed));
    }
    *system = next;
    Ok(notes)
}

/// How many bodies beside `ids` and their other halves now go round in another
/// time.
fn changed_orbit_times(before: &System, after: &System, ids: &[BodyId]) -> usize {
    let mates: Vec<BodyId> = ids
        .iter()
        .filter_map(|id| room::mate_of(after, id))
        .collect();
    let others = after
        .bodies
        .values()
        .filter(|body| !ids.contains(&body.id) && !mates.contains(&body.id));
    others
        .filter(|body| {
            let was = before.body(&body.id).map(|was| before.orbit_time_days(was));
            let now = after.orbit_time_days(body);
            was.is_some_and(|was| was != now && (was - now).abs() > 1e-6 * now.abs())
        })
        .count()
}

/// The value to write. `None` when nothing is to be written.
fn value(
    field: &Field,
    system: &System,
    body: Option<&Body>,
    typed: &Typed,
    limited: &mut bool,
) -> Result<Option<Value>, Problem> {
    let Control::Number(how) = &field.control else {
        return Ok(match typed {
            Typed::Text(text) => Some(Value::Text((*text).to_owned())),
            Typed::Value(value) => Some(value.clone()),
            Typed::Pull(_) | Typed::Reset => None,
        });
    };
    let old = match field.read(system, body) {
        Some(Value::Number(old)) => Some(old),
        _ => None,
    };
    let range = body.map_or_else(|| system_range(how), |body| (how.range)(body));
    let number = match typed {
        Typed::Text(text) => {
            let typed = typed_number(how, text, old.unwrap_or(0.0))?;
            if how.quantity == Quantity::Length && typed > MAX_DISTANCE_KM {
                *limited = true;
                range.most.min(MAX_DISTANCE_KM)
            } else {
                check(how, range, typed)?
            }
        }
        Typed::Value(Value::Number(number)) => check(how, range, *number)?,
        Typed::Pull(pixels) => match old {
            Some(old) => pulled(how, range, old, *pixels, body),
            None => return Ok(None),
        },
        Typed::Value(_) | Typed::Reset => return Ok(None),
    };
    Ok(Some(Value::Number(if how.wraps {
        wrap_degrees(number)
    } else {
        number
    })))
}

/// The ranges of the system's settings do not depend on a body.
fn system_range(how: &Number) -> Range {
    let nobody = Body::new(BodyId::new("none"), "", orrery_core::Kind::Marker);
    (how.range)(&nobody)
}

fn typed_number(how: &Number, text: &str, old: f64) -> Result<f64, TypingError> {
    let (label, size) = how.unit(old);
    // Units that only this field has, such as "rocks", can stay behind the number.
    let known = how
        .quantity
        .units()
        .iter()
        .any(|(unit, _)| unit.eq_ignore_ascii_case(label));
    let trimmed = text.trim_end();
    let own = trimmed
        .len()
        .checked_sub(label.len())
        .filter(|at| !known && *at > 0 && trimmed.is_char_boundary(*at))
        .filter(|at| trimmed[*at..].eq_ignore_ascii_case(label));
    let text = own.map_or(trimmed, |at| &trimmed[..at]);
    units::read(text, how.quantity, old, size).map(tidy)
}

fn check(how: &Number, range: Range, number: f64) -> Result<f64, Problem> {
    let number = if how.whole { number.round() } else { number };
    if range.holds(number) {
        return Ok(number);
    }
    // The ends of an orbit are worked out, so what looks equal is equal.
    for end in [range.least, range.most] {
        if !range.above && (number - end).abs() <= 1e-9 * end.abs() {
            return Ok(end);
        }
    }
    let shown = |number: f64| {
        let (label, size) = how.unit(number);
        format!("{} {label}", words::digits(number / size, 5))
            .trim_end()
            .replace(" \u{b0}", "\u{b0}")
    };
    Err(if range.above && number <= range.least {
        Problem::NotPositive
    } else if range.most.is_finite() {
        Problem::Between(shown(range.least), shown(range.most))
    } else {
        Problem::TooSmall(shown(range.least))
    })
}

/// A number after a drag on its label. It stays within its range.
fn pulled(how: &Number, range: Range, old: f64, pixels: f64, body: Option<&Body>) -> f64 {
    // Back at the start is exactly the start.
    if pixels == 0.0 {
        return old;
    }
    let (_, size) = how.unit(old);
    let moved = match how.pull {
        Pull::By(step) => round_to(old / size + pixels.round() * step, 10) * size,
        // A plain place can be 0 or less: it moves by a share of how far out it is.
        Pull::Share if range.least < 0.0 && range.least.is_finite() => {
            let reach = body.map_or(1.0, |body| Reach::of(body).average_km.max(1.0));
            round_to(old + pixels * PULL * reach, DRAGGED_DIGITS)
        }
        // Rounded, so the last digit of this computer's own function never reaches a file.
        Pull::Share => round_to(old / size * (pixels * PULL).exp(), DRAGGED_DIGITS) * size,
    };
    let moved = if how.whole { moved.round() } else { moved };
    let moved = if how.wraps {
        wrap_degrees(moved)
    } else {
        moved
    };
    if range.above && moved <= range.least {
        return old;
    }
    tidy(moved).clamp(range.least, range.most)
}

/// The number with only so many digits that matter.
pub(crate) fn round_to(number: f64, digits: usize) -> f64 {
    let text = format!("{number:.*e}", digits.saturating_sub(1));
    text.parse().unwrap_or(number)
}

/// Without the noise that turning units into each other leaves in the last digits.
pub fn tidy(number: f64) -> f64 {
    round_to(number, DIGITS)
}
