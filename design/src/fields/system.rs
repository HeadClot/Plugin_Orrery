//! The settings of the whole system, shown while no body is selected.

use super::{
    as_number, into_text, number, plain, text, Control, Field, Group, Place, Problem, Range, Scale,
    Value,
};
use orrery_core::units::Quantity;
use orrery_core::System;

const fn setting(
    key: &'static str,
    control: Control,
    read: fn(&System) -> Value,
    write: fn(&mut System, Value) -> Result<(), Problem>,
) -> Field {
    Field {
        key,
        group: Group::System,
        control,
        place: Place::System { read, write },
        has: |_| false,
        idle: |_| false,
        worked_out: |_| false,
        reset: None,
        scale: Scale::Real,
        free: true,
    }
}

pub(super) static FIELDS: &[Field] = &[
    setting(
        "system_name",
        Control::Line,
        |system| Value::Text(system.name.clone()),
        |system, value| {
            let name = into_text(value);
            if name.trim().is_empty() {
                return Err(Problem::NoName);
            }
            name.trim().clone_into(&mut system.name);
            Ok(())
        },
    ),
    setting(
        "cruise_speed",
        Control::Number(number(Quantity::Speed, |_| ("km/s", 1.0)).within(|_| Range::POSITIVE)),
        |system| Value::Number(system.cruise_speed_km_s),
        |system, value| {
            system.cruise_speed_km_s = as_number(&value);
            Ok(())
        },
    ),
    setting(
        "distance_scale",
        Control::Number(number(Quantity::Plain, plain).within(|_| Range::POSITIVE)),
        |system| Value::Number(system.distance_scale),
        |system, value| {
            system.distance_scale = as_number(&value);
            Ok(())
        },
    ),
    setting(
        "size_scale",
        Control::Number(number(Quantity::Plain, plain).within(|_| Range::POSITIVE)),
        |system| Value::Number(system.size_scale),
        |system, value| {
            system.size_scale = as_number(&value);
            Ok(())
        },
    ),
    setting(
        "epoch",
        Control::Line,
        |system| Value::Text(system.epoch.clone()),
        |system, value| {
            system.epoch = text::read_date(&into_text(value))?;
            Ok(())
        },
    ),
];
