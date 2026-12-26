//! What only man-made things have, and the type name that every body can have.

use super::{
    as_number, field, into_text, number, write, Control, Field, Group, Problem, Range, Value,
};
use crate::edits::room;
use orrery_core::constants::{MAX_DISTANCE_KM, SECONDS_PER_DAY};
use orrery_core::craft;
use orrery_core::model::{Ground, OwnLook, Structure};
use orrery_core::units::Quantity;
use orrery_core::{Body, Facing, Kind, OrbitMode, System};

const METRE_KM: f64 = 0.001;
/// The most letters of a type name.
const LETTERS: usize = 40;

pub(super) fn is_structure(body: &Body) -> bool {
    body.kind == Kind::Structure
}

fn is_on_ground(body: &Body) -> bool {
    body.ground().is_some()
}

fn is_in_orbit(body: &Body) -> bool {
    if is_on_ground(body) {
        return false;
    }
    let orbit = body.orbit.as_ref();
    let goes = orbit.is_some_and(|orbit| orbit.mode != OrbitMode::Fixed);
    is_structure(body) && body.parent.is_some() && goes
}

fn turns_by_itself(body: &Body) -> bool {
    body.facing() == Facing::Itself
}

fn structure(body: &mut Body) -> &mut Structure {
    body.structure.get_or_insert_with(Structure::default)
}

fn own_length_m(body: &Body) -> Option<f64> {
    let own = body.structure.as_ref()?.longest_side_m;
    own.filter(|long| *long > 0.0)
}

/// The longest side a structure is made with, in metres. `None` for a model or a
/// class: only their files know it.
fn made_m(body: &Body) -> Option<f64> {
    let look = body.look.as_ref();
    let has_model = look.is_some_and(|look| look.mesh_asset.is_some());
    if has_model || body.has_content() {
        return None;
    }
    let shape = look.and_then(|look| look.shape.as_deref());
    Some(craft::named(shape.unwrap_or_default()).made_m)
}

/// How long a structure is, in metres. `None` when only a file of the project knows.
pub fn length_m(body: &Body) -> Option<f64> {
    own_length_m(body).or_else(|| made_m(body))
}

/// Metres for what is near the ground, kilometres above that.
fn high(km: f64) -> super::Unit {
    if km.abs() < 1.0 {
        ("m", METRE_KM)
    } else {
        ("km", 1.0)
    }
}

fn ground_km(system: &System, body: &Body) -> f64 {
    let parent = body.parent.as_ref().and_then(|id| system.body(id));
    parent.and_then(|parent| parent.radius_km).unwrap_or(0.0)
}

/// How high above the ground of its parent a body is, in kilometres.
pub fn height_km(system: &System, body: &Body) -> f64 {
    crate::chart::Reach::of(body).average_km - ground_km(system, body)
}

pub(super) static ORBIT: &[Field] = &[field(
    "height",
    Group::Orbit,
    Control::Number(number(Quantity::Length, high).within(|_| Range::of(0.0, MAX_DISTANCE_KM))),
    |system, body| Some(Value::Number(write::tidy(height_km(system, body)))),
    |system, body, value| {
        let km = ground_km(system, body) + as_number(&value);
        room::set_average_km(body, km);
        Ok(())
    },
)
.only(is_in_orbit)];

/// The rows of the orbit part that are for the ground as well, or instead.
pub(super) const GROUND_KEYS: [&str; 5] =
    ["where", "latitude", "longitude", "ground_height", "heading"];

fn ground(body: &mut Body) -> &mut Ground {
    structure(body).ground.get_or_insert_with(Ground::default)
}

/// Whether it is the ground base that is made in code.
fn is_plain_base(body: &Body) -> bool {
    let look = body.look.as_ref();
    look.is_some_and(|look| look.shape.as_deref() == Some("base") && look.mesh_asset.is_none())
}

pub(crate) fn floor_is_known(body: &Body) -> bool {
    is_plain_base(body) || length_m(body).is_some()
}

/// The height a structure gets when it is set down: the ground base stands on its
/// own floor, and the middle of everything else is half its length up.
pub(crate) fn floor_m(body: &Body) -> f64 {
    if is_plain_base(body) {
        0.0
    } else {
        0.5 * length_m(body).unwrap_or(0.0)
    }
}

/// Sets a structure down right below where it is in its orbit now.
fn set_down(system: &System, body: &mut Body) {
    let place = system.state_beside_parent(body, 0.0).position_km;
    let floor_m = write::tidy(floor_m(body));
    let mut ground = Ground {
        height_m: floor_m,
        above_m: Some(floor_m),
        ..Ground::default()
    };
    if let Some(way) = place.try_normalize() {
        ground.latitude_deg = write::tidy(way.y.clamp(-1.0, 1.0).asin().to_degrees());
        ground.longitude_deg = write::tidy((-way.z).atan2(way.x).to_degrees());
    }
    structure(body).ground = Some(ground);
}

pub(super) static PLACE: &[Field] = &[
    field(
        "where",
        Group::Orbit,
        Control::Choice(&["in_orbit", "on_ground"]),
        |system, body| {
            let parent = body.parent.as_ref().and_then(|id| system.body(id))?;
            let solid = parent.kind.has_substance() && parent.radius_km.is_some();
            let now = if is_on_ground(body) {
                "on_ground"
            } else {
                "in_orbit"
            };
            solid.then(|| Value::Text(now.to_owned()))
        },
        |system, body, value| {
            match into_text(value).as_str() {
                "on_ground" if !is_on_ground(body) => set_down(system, body),
                "in_orbit" => structure(body).ground = None,
                _ => {}
            }
            Ok(())
        },
    )
    .only(is_structure),
    field(
        "latitude",
        Group::Orbit,
        Control::Number(
            number(Quantity::Angle, super::degrees)
                .pulled(1.0)
                .within(|_| Range::of(-90.0, 90.0)),
        ),
        |_, body| Some(Value::Number(body.ground()?.latitude_deg)),
        |_, body, value| {
            ground(body).latitude_deg = as_number(&value);
            Ok(())
        },
    )
    .only(is_on_ground),
    field(
        "longitude",
        Group::Orbit,
        Control::Number(number(Quantity::Angle, super::degrees).pulled(1.0)),
        |_, body| Some(Value::Number(body.ground()?.longitude_deg)),
        |_, body, value| {
            // From -180 to 180.
            let east = (as_number(&value) + 180.0).rem_euclid(360.0) - 180.0;
            ground(body).longitude_deg = write::tidy(east);
            Ok(())
        },
    )
    .only(is_on_ground),
    field(
        "ground_height",
        Group::Orbit,
        Control::Number(number(Quantity::Length, |_| ("m", METRE_KM))),
        |_, body| {
            let ground = body.ground()?;
            let height_m = ground.above_m.unwrap_or(ground.height_m);
            Some(Value::Number(height_m * METRE_KM))
        },
        |_, body, value| {
            let height_m = write::tidy(as_number(&value) / METRE_KM);
            let ground = ground(body);
            match &mut ground.above_m {
                // The hill below it is as high as before.
                Some(above_m) => {
                    ground.height_m = write::tidy(ground.height_m + height_m - *above_m);
                    *above_m = height_m;
                }
                None => ground.height_m = height_m,
            }
            Ok(())
        },
    )
    .only(is_on_ground),
    field(
        "heading",
        Group::Orbit,
        Control::Number(
            number(Quantity::Angle, super::degrees)
                .pulled(1.0)
                .round_and_round(),
        ),
        |_, body| Some(Value::Number(body.ground()?.heading_deg)),
        |_, body, value| {
            ground(body).heading_deg = as_number(&value);
            Ok(())
        },
    )
    .only(is_on_ground),
];

pub(super) static FIELDS: &[Field] = &[
    field(
        "type_name",
        Group::Body,
        Control::Line,
        |_, body| Some(Value::Text(body.type_name.clone().unwrap_or_default())),
        |_, body, value| {
            let text = into_text(value).trim().to_owned();
            if text.chars().count() > LETTERS {
                return Err(Problem::TooLong(LETTERS));
            }
            body.type_name = Some(text).filter(|text| !text.is_empty());
            Ok(())
        },
    )
    .free(),
    field(
        "shape",
        Group::Body,
        Control::Choice(&[
            "station",
            "ring",
            "satellite",
            "relay",
            "telescope",
            "shipyard",
            "gate",
            "platform",
            "derelict",
            "base",
        ]),
        |_, body| {
            let shape = body.look.as_ref().and_then(|look| look.shape.clone());
            Some(Value::Text(shape.unwrap_or_default()))
        },
        |_, body, value| {
            let shape = into_text(value);
            let look = body.look.get_or_insert_with(OwnLook::default);
            look.shape = Some(shape).filter(|shape| !shape.is_empty());
            body.look = body.look.take().filter(|look| !look.is_empty());
            Ok(())
        },
    )
    .only(is_structure)
    // A model or class stands in for it.
    .idle_when(|body| made_m(body).is_none())
    .free(),
    field(
        "longest_side",
        Group::Body,
        Control::Number(number(Quantity::Length, |_| ("m", METRE_KM)).within(|_| Range::LENGTH)),
        |_, body| length_m(body).map(|long| Value::Number(long * METRE_KM)),
        |_, body, value| {
            structure(body).longest_side_m = Some(write::tidy(as_number(&value) / METRE_KM));
            Ok(())
        },
    )
    .only(is_structure)
    .worked_out_when(|body| own_length_m(body).is_none())
    .back_with(|body| {
        if let Some(structure) = &mut body.structure {
            structure.longest_side_m = None;
        }
    }),
    field(
        "facing",
        Group::Body,
        Control::Choice(&["parent", "star", "forward", "itself"]),
        |_, body| Some(Value::Text(body.facing().as_str().to_owned())),
        |_, body, value| {
            structure(body).facing = Some(into_text(value).into());
            Ok(())
        },
    )
    .only(is_structure),
    field(
        "turn_seconds",
        Group::Body,
        Control::Number(number(Quantity::Time, |_| ("s", 1.0 / SECONDS_PER_DAY))),
        |_, body| {
            let own = body.structure.as_ref().and_then(|own| own.turn_seconds);
            let seconds = own.unwrap_or(Structure::TURN_SECONDS);
            Some(Value::Number(seconds / SECONDS_PER_DAY))
        },
        |_, body, value| {
            let seconds = write::tidy(as_number(&value) * SECONDS_PER_DAY);
            if seconds == 0.0 {
                return Err(Problem::Zero);
            }
            structure(body).turn_seconds = Some(seconds);
            Ok(())
        },
    )
    .only(|body| is_structure(body) && turns_by_itself(body)),
    field(
        "seen_within",
        Group::Body,
        Control::Number(
            number(Quantity::Length, |_| ("km", 1.0)).within(|_| Range::of(0.0, MAX_DISTANCE_KM)),
        ),
        |_, body| {
            let own = body.structure.as_ref().and_then(|own| own.seen_within_km);
            Some(Value::Number(own.unwrap_or(0.0)))
        },
        |_, body, value| {
            let km = write::tidy(as_number(&value));
            structure(body).seen_within_km = Some(km).filter(|km| *km > 0.0);
            Ok(())
        },
    )
    .only(is_structure),
];
