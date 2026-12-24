//! The name, how a body turns and looks, and what it is in the game.

use super::body::{has_ground, has_substance, star, surface};
use super::orbit::set_mode;
use super::{
    as_number, degrees, field, into_text, number, plain, text, write, Control, Field, Group,
    Number, Problem, Range, Value,
};
use orrery_core::model::{Rock, Spin};
use orrery_core::units::Quantity;
use orrery_core::{Body, Kind};

const HOUR_DAYS: f64 = 1.0 / 24.0;

fn spin(body: &mut Body) -> &mut Spin {
    body.spin.get_or_insert_with(|| Spin {
        day_hours: 24.0,
        axial_tilt_deg: 0.0,
        start_deg: 0.0,
        tidally_locked: false,
        other: Default::default(),
    })
}

fn rock(body: &mut Body) -> &mut Rock {
    body.rock.get_or_insert_with(|| Rock {
        stretch: 1.0,
        wobble_deg: 0.0,
        tail: false,
        other: Default::default(),
    })
}

/// Asteroids, comets, and moons that were once asteroids.
fn is_rock(body: &Body) -> bool {
    matches!(body.kind, Kind::Asteroid | Kind::Comet) || body.rock.is_some()
}

fn is_locked_to_parent(body: &Body) -> bool {
    body.spin.as_ref().is_some_and(|spin| spin.tidally_locked)
}

/// A share from 0 to 1.
const fn share() -> Number {
    number(Quantity::Plain, plain)
        .pulled(0.005)
        .within(|_| Range::SHARE)
}

fn is_on(value: &Value) -> bool {
    matches!(value, Value::Flag(true))
}

pub(super) static NAME: &[Field] = &[field(
    "name",
    Group::Identity,
    Control::Line,
    |_, body| Some(Value::Text(body.name.clone())),
    |_, body, value| {
        let name = into_text(value);
        if name.trim().is_empty() {
            return Err(Problem::NoName);
        }
        name.trim().clone_into(&mut body.name);
        Ok(())
    },
)];

pub(super) static FIELDS: &[Field] = &[
    field(
        "day",
        Group::Spin,
        Control::Number(number(Quantity::Time, |_| ("hours", HOUR_DAYS))),
        |_, body| Some(Value::Number(body.spin.as_ref()?.day_hours * HOUR_DAYS)),
        |_, body, value| {
            let hours = write::tidy(as_number(&value) / HOUR_DAYS);
            if hours == 0.0 {
                return Err(Problem::Zero);
            }
            spin(body).day_hours = hours;
            Ok(())
        },
    )
    .only(has_substance)
    .idle_when(is_locked_to_parent),
    field(
        "axis_tilt",
        Group::Spin,
        Control::Number(
            number(Quantity::Angle, degrees)
                .pulled(0.5)
                .within(|_| Range::of(0.0, 180.0)),
        ),
        |_, body| Some(Value::Number(body.spin.as_ref()?.axial_tilt_deg)),
        |_, body, value| {
            spin(body).axial_tilt_deg = as_number(&value);
            Ok(())
        },
    )
    .only(has_substance),
    field(
        "start_turn",
        Group::Spin,
        Control::Number(
            number(Quantity::Angle, degrees)
                .pulled(1.0)
                .round_and_round(),
        ),
        |_, body| Some(Value::Number(body.spin.as_ref()?.start_deg)),
        |_, body, value| {
            spin(body).start_deg = as_number(&value);
            Ok(())
        },
    )
    .only(has_substance),
    field(
        "tidally_locked",
        Group::Spin,
        Control::Flag,
        |_, body| Some(Value::Flag(is_locked_to_parent(body))),
        |_, body, value| {
            spin(body).tidally_locked = is_on(&value);
            Ok(())
        },
    )
    .only(|body| has_substance(body) && body.parent.is_some()),
    field(
        "color",
        Group::Look,
        Control::Color,
        |_, body| Some(Value::Text(text::color(crate::picture::body_color(body)))),
        |_, body, value| {
            body.color = Some(text::read_color(&into_text(value))?);
            Ok(())
        },
    ),
    field(
        "star_color",
        Group::Look,
        Control::Color,
        |_, body| {
            let star = body.star.as_ref()?;
            let own = star.color_override.clone();
            Some(Value::Text(own.unwrap_or_else(|| {
                text::color(text::star_color(star.temperature_k))
            })))
        },
        |_, body, value| {
            star(body).color_override = Some(text::read_color(&into_text(value))?);
            Ok(())
        },
    )
    .only(|body| body.kind == Kind::Star)
    .worked_out_when(|body| {
        let star = body.star.as_ref();
        star.is_none_or(|star| star.color_override.is_none())
    })
    .back_with(|body| {
        if let Some(star) = &mut body.star {
            star.color_override = None;
        }
    }),
    field(
        "reflectivity",
        Group::Look,
        Control::Number(share()),
        |_, body| Some(Value::Number(body.surface.as_ref()?.reflectivity)),
        |_, body, value| {
            surface(body).reflectivity = as_number(&value);
            Ok(())
        },
    )
    .only(has_ground),
    field(
        "cloud_cover",
        Group::Look,
        Control::Number(share()),
        |_, body| Some(Value::Number(body.surface.as_ref()?.cloud_cover)),
        |_, body, value| {
            surface(body).cloud_cover = as_number(&value);
            Ok(())
        },
    )
    .only(has_ground),
    field(
        "ocean_cover",
        Group::Look,
        Control::Number(share()),
        |_, body| Some(Value::Number(body.surface.as_ref()?.ocean_cover)),
        |_, body, value| {
            surface(body).ocean_cover = as_number(&value);
            Ok(())
        },
    )
    .only(has_ground),
    field(
        "stretch",
        Group::Look,
        Control::Number(
            number(Quantity::Plain, plain)
                .pulled(0.01)
                .within(|_| Range::of(1.0, 20.0)),
        ),
        |_, body| Some(Value::Number(body.rock.as_ref()?.stretch)),
        |_, body, value| {
            rock(body).stretch = as_number(&value);
            Ok(())
        },
    )
    .only(is_rock),
    field(
        "wobble",
        Group::Look,
        Control::Number(
            number(Quantity::Angle, degrees)
                .pulled(0.25)
                .within(|_| Range::of(0.0, 90.0)),
        ),
        |_, body| Some(Value::Number(body.rock.as_ref()?.wobble_deg)),
        |_, body, value| {
            rock(body).wobble_deg = as_number(&value);
            Ok(())
        },
    )
    .only(is_rock),
    field(
        "tail",
        Group::Look,
        Control::Flag,
        |_, body| {
            Some(Value::Flag(
                body.rock.as_ref().is_some_and(|rock| rock.tail),
            ))
        },
        |_, body, value| {
            rock(body).tail = is_on(&value);
            Ok(())
        },
    )
    .only(is_rock),
    field(
        "movement",
        Group::Game,
        Control::Choice(&["moving", "held", "fixed"]),
        |_, body| {
            let mode = &body.orbit.as_ref()?.mode;
            Some(Value::Text(mode.as_str().to_owned()))
        },
        |system, body, value| {
            set_mode(system, body, into_text(value).into());
            Ok(())
        },
    )
    .only(|body| body.parent.is_some() && body.orbit.is_some()),
    field(
        "content",
        Group::Game,
        Control::Line,
        |_, body| Some(Value::Text(body.content.clone().unwrap_or_default())),
        |_, body, value| {
            let link = into_text(value).trim().to_owned();
            body.content = Some(link).filter(|link| !link.is_empty());
            Ok(())
        },
    )
    .only(has_substance),
    field(
        "tags",
        Group::Game,
        Control::Line,
        |_, body| Some(Value::Text(body.tags.join(", "))),
        |_, body, value| {
            body.tags = text::list(&into_text(value));
            Ok(())
        },
    )
    .free(),
    field(
        "notes",
        Group::Game,
        Control::Lines,
        |_, body| Some(Value::Text(body.notes.clone())),
        |_, body, value| {
            body.notes = into_text(value);
            Ok(())
        },
    )
    .free(),
    field(
        "locked",
        Group::Game,
        Control::Flag,
        |_, body| Some(Value::Flag(body.locked)),
        |_, body, value| {
            body.locked = is_on(&value);
            Ok(())
        },
    )
    .free(),
    field(
        "hidden",
        Group::Game,
        Control::Flag,
        |_, body| Some(Value::Flag(body.hidden_in_editor)),
        |_, body, value| {
            body.hidden_in_editor = is_on(&value);
            Ok(())
        },
    )
    .free(),
];
