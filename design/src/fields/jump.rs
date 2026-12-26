//! What a linked jump point does when a ship flies into it. Where it leads is
//! chosen on its card, not here.

use orrery_core::model::{Jump, JumpStart, OnShut, Opening};
use orrery_core::units::Quantity;
use orrery_core::{color, Body};

use super::{
    as_number, degrees, field, into_text, number, text, Asset, Control, Field, Group, Range, Value,
};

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

fn percent(_: f64) -> super::Unit {
    ("%", 1.0)
}

fn is_unstable(body: &Body) -> bool {
    body.jump.as_ref().is_some_and(|jump| jump.unstable)
}

fn times(_: f64) -> super::Unit {
    ("×", 1.0)
}

fn plain(_: f64) -> super::Unit {
    ("", 1.0)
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
        "jump_unstable",
        Group::Game,
        Control::Flag,
        |_, body| Some(Value::Flag(body.jump.as_ref()?.unstable)),
        |_, body, value| {
            let unstable = matches!(value, Value::Flag(true));
            link(body, |jump| jump.unstable = unstable);
            Ok(())
        },
    )
    .only(is_linked),
    field(
        "jump_instability",
        Group::Game,
        Control::Number(
            number(Quantity::Plain, percent)
                .pulled(1.0)
                .within(|_| Range::of(0.0, 100.0)),
        ),
        |_, body| Some(Value::Number(body.jump.as_ref()?.instability)),
        |_, body, value| {
            link(body, |jump| jump.instability = as_number(&value));
            Ok(())
        },
    )
    .only(is_unstable),
    field(
        "jump_open",
        Group::Game,
        Control::Number(
            number(Quantity::Plain, seconds)
                .pulled(0.5)
                .within(|_| Range::of(1.0, 600.0)),
        ),
        |_, body| Some(Value::Number(body.jump.as_ref()?.open_seconds)),
        |_, body, value| {
            link(body, |jump| jump.open_seconds = as_number(&value));
            Ok(())
        },
    )
    .only(is_unstable),
    field(
        "jump_shut",
        Group::Game,
        Control::Number(
            number(Quantity::Plain, seconds)
                .pulled(0.5)
                .within(|_| Range::of(0.0, 600.0)),
        ),
        |_, body| Some(Value::Number(body.jump.as_ref()?.shut_seconds)),
        |_, body, value| {
            link(body, |jump| jump.shut_seconds = as_number(&value));
            Ok(())
        },
    )
    .only(is_unstable),
    field(
        "jump_on_shut",
        Group::Game,
        Control::Choice(&["off_course", "normal", "thrown_back"]),
        |_, body| {
            let what = match body.jump.as_ref()?.on_shut {
                OnShut::OffCourse => "off_course",
                OnShut::Normal => "normal",
                OnShut::ThrownBack => "thrown_back",
            };
            Some(Value::Text(what.to_owned()))
        },
        |_, body, value| {
            let what = match into_text(value).as_str() {
                "normal" => OnShut::Normal,
                "thrown_back" => OnShut::ThrownBack,
                _ => OnShut::OffCourse,
            };
            link(body, |jump| jump.on_shut = what);
            Ok(())
        },
    )
    .only(is_unstable),
    field(
        "jump_hit_damage",
        Group::Game,
        Control::Number(
            number(Quantity::Plain, plain)
                .pulled(1.0)
                .within(|_| Range::of(0.0, 100.0)),
        ),
        |_, body| Some(Value::Number(body.jump.as_ref()?.hit_damage)),
        |_, body, value| {
            link(body, |jump| jump.hit_damage = as_number(&value));
            Ok(())
        },
    )
    .only(is_unstable),
    field(
        "jump_open_sound",
        Group::Game,
        Control::Asset(Asset::Sound),
        |_, body| Some(Value::Text(body.jump.as_ref()?.open_sound_asset.clone())),
        |_, body, value| {
            let file = into_text(value).trim().to_owned();
            link(body, |jump| jump.open_sound_asset = file);
            Ok(())
        },
    )
    .only(is_linked),
    field(
        "jump_tunnel_sound",
        Group::Game,
        Control::Asset(Asset::Sound),
        |_, body| Some(Value::Text(body.jump.as_ref()?.tunnel_sound_asset.clone())),
        |_, body, value| {
            let file = into_text(value).trim().to_owned();
            link(body, |jump| jump.tunnel_sound_asset = file);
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
    field(
        "jump_color",
        Group::Look,
        Control::Color,
        |system, body| {
            let own = body.jump.as_ref()?.color.clone();
            Some(Value::Text(own.unwrap_or_else(|| {
                let star = system.bodies.values().find_map(|body| body.star.as_ref());
                text::color(star.map_or([0.45, 0.6, 1.0], color::starlight))
            })))
        },
        |_, body, value| {
            let chosen = text::read_color(&into_text(value))?;
            link(body, |jump| jump.color = Some(chosen));
            Ok(())
        },
    )
    .only(is_linked)
    .back_with(|body| link(body, |jump| jump.color = None)),
    field(
        "jump_opening",
        Group::Look,
        Control::Choice(&[
            "clear_glass",
            "glowing_skin",
            "no_ball",
            "swirling_threads",
            "dark_ring",
        ]),
        |_, body| {
            let opening = match body.jump.as_ref()?.opening {
                Opening::ClearGlass => "clear_glass",
                Opening::GlowingSkin => "glowing_skin",
                Opening::NoBall => "no_ball",
                Opening::SwirlingThreads => "swirling_threads",
                Opening::DarkRing => "dark_ring",
            };
            Some(Value::Text(opening.to_owned()))
        },
        |_, body, value| {
            let opening = match into_text(value).as_str() {
                "glowing_skin" => Opening::GlowingSkin,
                "no_ball" => Opening::NoBall,
                "swirling_threads" => Opening::SwirlingThreads,
                "dark_ring" => Opening::DarkRing,
                _ => Opening::ClearGlass,
            };
            link(body, |jump| jump.opening = opening);
            Ok(())
        },
    )
    .only(is_linked),
    field(
        "jump_buoys",
        Group::Look,
        Control::Number(
            number(Quantity::Plain, plain)
                .pulled(1.0)
                .within(|_| Range::of(0.0, f64::from(Jump::MOST_BUOYS)))
                .whole(),
        ),
        |_, body| Some(Value::Number(body.jump.as_ref()?.buoys.into())),
        |_, body, value| {
            let pairs = as_number(&value).clamp(0.0, Jump::MOST_BUOYS.into());
            link(body, |jump| jump.buoys = pairs.round() as u32);
            Ok(())
        },
    )
    .only(is_linked),
    field(
        "jump_cloud",
        Group::Look,
        Control::Number(
            number(Quantity::Plain, times)
                .pulled(0.05)
                .within(|_| Range::of(0.0, 5.0)),
        ),
        |_, body| Some(Value::Number(body.jump.as_ref()?.cloud_scale)),
        |_, body, value| {
            link(body, |jump| jump.cloud_scale = as_number(&value));
            Ok(())
        },
    )
    .only(is_linked),
];
