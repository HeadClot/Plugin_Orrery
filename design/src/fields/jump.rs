//! What a linked jump point does when a ship flies into it. Where it leads is
//! chosen on its card, not here.

use orrery_core::model::{Jump, JumpStart};
use orrery_core::units::Quantity;
use orrery_core::Body;

use super::{as_number, degrees, field, into_text, number, Control, Field, Group, Range, Value};

fn is_linked(body: &Body) -> bool {
    body.jump.is_some()
}

/// Sets something of the link. A body without one is left alone.
fn link(body: &mut Body, set: impl FnOnce(&mut Jump)) {
    if let Some(jump) = &mut body.jump {
        set(jump);
    }
}

fn metres(_: f64) -> super::Unit {
    ("m", 1.0)
}

fn seconds(_: f64) -> super::Unit {
    ("s", 1.0)
}

fn metres_a_second(_: f64) -> super::Unit {
    ("m/s", 1.0)
}

pub(super) static FIELDS: &[Field] = &[
    field(
        "jump_start",
        Group::Game,
        Control::Choice(&["fly_in", "ask"]),
        |_, body| {
            let start = match body.jump.as_ref()?.start {
                JumpStart::FlyIn => "fly_in",
                JumpStart::Ask => "ask",
            };
            Some(Value::Text(start.to_owned()))
        },
        |_, body, value| {
            let ask = into_text(value) == "ask";
            link(body, |jump| {
                jump.start = if ask {
                    JumpStart::Ask
                } else {
                    JumpStart::FlyIn
                };
            });
            Ok(())
        },
    )
    .only(is_linked),
    field(
        "jump_mouth",
        Group::Game,
        Control::Number(
            number(Quantity::Plain, metres)
                .pulled(1.0)
                .within(|_| Range::of(10.0, 100_000.0)),
        ),
        |_, body| Some(Value::Number(body.jump.as_ref()?.mouth_m)),
        |_, body, value| {
            link(body, |jump| jump.mouth_m = as_number(&value));
            Ok(())
        },
    )
    .only(is_linked),
    field(
        "jump_tunnel",
        Group::Game,
        Control::Number(
            number(Quantity::Plain, seconds)
                .pulled(0.1)
                .within(|_| Range::of(2.0, 600.0)),
        ),
        |_, body| Some(Value::Number(body.jump.as_ref()?.tunnel_seconds)),
        |_, body, value| {
            link(body, |jump| jump.tunnel_seconds = as_number(&value));
            Ok(())
        },
    )
    .only(is_linked),
    field(
        "jump_exit_speed",
        Group::Game,
        Control::Number(
            number(Quantity::Plain, metres_a_second)
                .pulled(5.0)
                .within(|_| Range::of(0.0, 100_000.0)),
        ),
        |_, body| Some(Value::Number(body.jump.as_ref()?.exit_speed_m_s)),
        |_, body, value| {
            link(body, |jump| jump.exit_speed_m_s = as_number(&value));
            Ok(())
        },
    )
    .only(is_linked),
    field(
        "jump_exit_turn",
        Group::Game,
        Control::Number(
            number(Quantity::Angle, degrees)
                .pulled(1.0)
                .within(|_| Range::of(-180.0, 180.0)),
        ),
        |_, body| Some(Value::Number(body.jump.as_ref()?.exit_turn_deg)),
        |_, body, value| {
            link(body, |jump| jump.exit_turn_deg = as_number(&value));
            Ok(())
        },
    )
    .only(is_linked),
    field(
        "jump_exit_tilt",
        Group::Game,
        Control::Number(
            number(Quantity::Angle, degrees)
                .pulled(1.0)
                .within(|_| Range::of(-90.0, 90.0)),
        ),
        |_, body| Some(Value::Number(body.jump.as_ref()?.exit_tilt_deg)),
        |_, body, value| {
            link(body, |jump| jump.exit_tilt_deg = as_number(&value));
            Ok(())
        },
    )
    .only(is_linked),
    field(
        "jump_hidden",
        Group::Game,
        Control::Flag,
        |_, body| Some(Value::Flag(body.jump.as_ref()?.hidden_at_first)),
        |_, body, value| {
            let hidden = matches!(value, Value::Flag(true));
            link(body, |jump| jump.hidden_at_first = hidden);
            Ok(())
        },
    )
    .only(is_linked),
];
