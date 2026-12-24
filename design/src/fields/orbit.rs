//! Where a body is and how it goes round.

use super::{
    as_number, degrees, far, field, number, plain, Control, Field, Group, Problem, Range, Scale,
    Value,
};
use crate::chart::Reach;
use crate::edits::room;
use crate::grab::{MOST_ROUNDNESS, NEAREST_KM};
use orrery_core::constants::MAX_DISTANCE_KM;
use orrery_core::units::Quantity;
use orrery_core::{Body, Orbit, OrbitMode, System};

/// Follows a path: the numbers of an orbit mean something.
fn goes_round(body: &Body) -> bool {
    let orbit = body.orbit.as_ref();
    body.parent.is_some() && orbit.is_some_and(|orbit| orbit.mode != OrbitMode::Fixed)
}

fn is_fixed(body: &Body) -> bool {
    let orbit = body.orbit.as_ref();
    body.parent.is_some() && orbit.is_some_and(|orbit| orbit.mode == OrbitMode::Fixed)
}

/// Goes round, or is a belt or ring, which lies round its parent.
fn has_distance(body: &Body) -> bool {
    goes_round(body) || (body.parent.is_some() && body.orbit.is_none() && body.field.is_some())
}

fn read(body: &Body, read: fn(&Orbit) -> f64) -> Option<Value> {
    body.orbit.as_ref().map(read).map(Value::Number)
}

fn write(body: &mut Body, write: impl FnOnce(&mut Orbit)) -> Result<(), Problem> {
    body.orbit.as_mut().map(write);
    Ok(())
}

/// How near the closest point may be, as a share of the farthest one.
fn thinnest(orbit: &Orbit) -> f64 {
    // A file may already have a longer orbit than can be made here.
    let most = MOST_ROUNDNESS.max(orbit.roundness);
    (1.0 - most) / (1.0 + most)
}

fn closest_range(body: &Body) -> Range {
    body.orbit.as_ref().map_or(Range::LENGTH, |orbit| {
        let far = orbit.farthest_km();
        Range::of(far * thinnest(orbit), far)
    })
}

fn farthest_range(body: &Body) -> Range {
    body.orbit.as_ref().map_or(Range::LENGTH, |orbit| {
        let near = orbit.closest_km();
        Range::of(
            near,
            (near / thinnest(orbit)).min(MAX_DISTANCE_KM).max(near),
        )
    })
}

/// One of the three numbers of a plain place.
macro_rules! place {
    ($key:literal, $axis:literal) => {
        field(
            $key,
            Group::Orbit,
            Control::Number(
                number(Quantity::Length, far)
                    .within(|_| Range::of(-MAX_DISTANCE_KM, MAX_DISTANCE_KM)),
            ),
            |_, body| {
                let place = body.orbit.as_ref()?.fixed_position_km.unwrap_or_default();
                Some(Value::Number(place[$axis]))
            },
            |_, body, value| {
                write(body, |orbit| {
                    let place = orbit.fixed_position_km.get_or_insert_default();
                    place[$axis] = as_number(&value);
                })
            },
        )
        .only(is_fixed)
        .scaled(Scale::Distance)
    };
}

pub(super) static FIELDS: &[Field] = &[
    field(
        "average_distance",
        Group::Orbit,
        Control::Number(
            number(Quantity::Length, far).within(|_| Range::of(NEAREST_KM, MAX_DISTANCE_KM)),
        ),
        |_, body| Some(Value::Number(Reach::of(body).average_km)),
        |_, body, value| {
            room::set_average_km(body, as_number(&value));
            Ok(())
        },
    )
    .only(has_distance)
    .scaled(Scale::Distance),
    field(
        "closest",
        Group::Orbit,
        Control::Number(number(Quantity::Length, far).within(closest_range)),
        |_, body| read(body, Orbit::closest_km),
        |_, body, value| {
            write(body, |orbit| {
                orbit.set_ends(as_number(&value), orbit.farthest_km());
            })
        },
    )
    .only(goes_round)
    .scaled(Scale::Distance),
    field(
        "farthest",
        Group::Orbit,
        Control::Number(number(Quantity::Length, far).within(farthest_range)),
        |_, body| read(body, Orbit::farthest_km),
        |_, body, value| {
            write(body, |orbit| {
                orbit.set_ends(orbit.closest_km(), as_number(&value));
            })
        },
    )
    .only(goes_round)
    .scaled(Scale::Distance),
    field(
        "roundness",
        Group::Orbit,
        Control::Number(
            number(Quantity::Plain, plain)
                .pulled(0.002)
                .within(|_| Range::of(0.0, MOST_ROUNDNESS)),
        ),
        |_, body| read(body, |orbit| orbit.roundness),
        |_, body, value| write(body, |orbit| orbit.roundness = as_number(&value)),
    )
    .only(goes_round),
    field(
        "tilt",
        Group::Orbit,
        Control::Number(
            number(Quantity::Angle, degrees)
                .pulled(0.25)
                .within(|_| Range::of(0.0, 180.0)),
        ),
        |_, body| read(body, |orbit| orbit.tilt_deg),
        |_, body, value| write(body, |orbit| orbit.tilt_deg = as_number(&value)),
    )
    .only(goes_round),
    field(
        "tilt_direction",
        Group::Orbit,
        Control::Number(
            number(Quantity::Angle, degrees)
                .pulled(1.0)
                .round_and_round(),
        ),
        |_, body| read(body, |orbit| orbit.tilt_direction_deg),
        |_, body, value| write(body, |orbit| orbit.tilt_direction_deg = as_number(&value)),
    )
    .only(goes_round)
    .idle_when(|body| {
        body.orbit
            .as_ref()
            .is_some_and(|orbit| orbit.tilt_deg == 0.0)
    }),
    field(
        "orbit_direction",
        Group::Orbit,
        Control::Number(
            number(Quantity::Angle, degrees)
                .pulled(1.0)
                .round_and_round(),
        ),
        |_, body| read(body, |orbit| orbit.orbit_direction_deg),
        |_, body, value| write(body, |orbit| orbit.orbit_direction_deg = as_number(&value)),
    )
    .only(goes_round)
    .idle_when(|body| {
        body.orbit
            .as_ref()
            .is_some_and(|orbit| orbit.roundness == 0.0)
    }),
    field(
        "phase",
        Group::Orbit,
        Control::Number(
            number(Quantity::Angle, degrees)
                .pulled(1.0)
                .round_and_round(),
        ),
        |_, body| read(body, |orbit| orbit.phase_deg),
        |_, body, value| write(body, |orbit| orbit.phase_deg = as_number(&value)),
    )
    .only(goes_round),
    field(
        "orbit_time",
        Group::Orbit,
        Control::Number(number(Quantity::Time, |_| ("days", 1.0)).within(|_| Range::POSITIVE)),
        |system, body| Some(Value::Number(system.orbit_time_days(body))),
        |_, body, value| {
            write(body, |orbit| {
                orbit.orbit_time_days = Some(as_number(&value))
            })
        },
    )
    .only(goes_round)
    .worked_out_when(|body| {
        let orbit = body.orbit.as_ref();
        orbit.is_none_or(|orbit| orbit.orbit_time_days.is_none())
    })
    .back_with(|body| {
        if let Some(orbit) = &mut body.orbit {
            orbit.orbit_time_days = None;
        }
    }),
    place!("place_x", 0),
    place!("place_y", 1),
    place!("place_z", 2),
];

/// Changes how a body gets its place. One that becomes fixed stays where it is
/// at time zero.
pub(super) fn set_mode(system: &System, body: &mut Body, mode: OrbitMode) {
    let place = system.state_beside_parent(body, 0.0).position_km;
    if let Some(orbit) = &mut body.orbit {
        if mode == OrbitMode::Fixed && orbit.mode != OrbitMode::Fixed {
            orbit.fixed_position_km = Some(place.to_array());
        }
        orbit.mode = mode;
    }
}
