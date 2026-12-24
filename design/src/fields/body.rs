//! What a body is made of: its size and mass, its ground, light or rocks.

use super::{
    as_number, degrees, field, into_text, km, number, plain, text, Control, Field, Group, Problem,
    Range, Scale, Value,
};
use orrery_core::model::{Cloud, Field as Rocks, FieldShape, Marker, Star, Surface, SurfaceClass};
use orrery_core::units::Quantity;
use orrery_core::{Body, Kind};

/// The most rocks a field may have, so that the number stays exact.
const MOST_ROCKS: f64 = 1e15;
const METRE_KM: f64 = 0.001;
/// Rocks larger than this are bodies of their own.
const LARGEST_ROCK_KM: f64 = 1000.0;
/// The edges of a field never meet.
const EDGE_GAP: f64 = 1.02;

const CLASSES: &[&str] = &[
    "barren",
    "rocky",
    "desert",
    "ocean",
    "earthlike",
    "ice",
    "lava",
    "gas_giant",
    "ice_giant",
    "dwarf",
];

/// Has a size and a mass of its own.
pub(super) fn has_substance(body: &Body) -> bool {
    matches!(
        body.kind,
        Kind::Star | Kind::Planet | Kind::Moon | Kind::Asteroid | Kind::Comet
    )
}

pub(super) fn has_ground(body: &Body) -> bool {
    matches!(body.kind, Kind::Planet | Kind::Moon)
}

pub(super) fn surface(body: &mut Body) -> &mut Surface {
    body.surface.get_or_insert_with(|| Surface {
        class: SurfaceClass::Rocky,
        pressure_bar: 0.0,
        air: String::new(),
        reflectivity: 0.0,
        cloud_cover: 0.0,
        ocean_cover: 0.0,
        other: Default::default(),
    })
}

pub(super) fn star(body: &mut Body) -> &mut Star {
    body.star.get_or_insert_with(|| Star {
        temperature_k: 5_772.0,
        brightness_suns: 1.0,
        color_override: None,
        other: Default::default(),
    })
}

fn is_star(body: &Body) -> bool {
    body.kind == Kind::Star
}

fn is_field(body: &Body) -> bool {
    body.field.is_some()
}

/// A belt or a ring, which has a hole in the middle.
fn has_hole(body: &Body) -> bool {
    let field = body.field.as_ref();
    field.is_some_and(|field| field.shape != FieldShape::Cluster)
}

fn rocks(body: &Body, read: fn(&Rocks) -> f64) -> Option<Value> {
    body.field.as_ref().map(read).map(Value::Number)
}

fn set_rocks(body: &mut Body, write: impl FnOnce(&mut Rocks)) -> Result<(), Problem> {
    body.field.as_mut().map(write);
    Ok(())
}

fn marker(body: &mut Body) -> &mut Marker {
    body.marker.get_or_insert_with(|| Marker {
        icon: "custom".to_owned(),
        capture_radius_km: 0.0,
        other: Default::default(),
    })
}

fn cloud(body: &mut Body) -> &mut Cloud {
    body.cloud.get_or_insert_with(|| Cloud {
        size_km: 1.0,
        density: 0.5,
        other: Default::default(),
    })
}

fn inner_range(body: &Body) -> Range {
    let outer = body.field.as_ref().map(|field| field.outer_km);
    Range::of(0.0, outer.unwrap_or_default() / EDGE_GAP)
}

fn outer_range(body: &Body) -> Range {
    let field = body.field.as_ref().filter(|_| has_hole(body));
    match field.filter(|field| field.inner_km > 0.0) {
        Some(field) => Range::of(field.inner_km * EDGE_GAP, Range::LENGTH.most),
        None => Range::LENGTH,
    }
}

fn smallest_range(body: &Body) -> Range {
    let largest = body.field.as_ref().map(|field| field.largest_rock_m);
    Range {
        most: largest.unwrap_or_default() * METRE_KM,
        ..Range::POSITIVE
    }
}

fn largest_range(body: &Body) -> Range {
    let smallest = body.field.as_ref().map(|field| field.smallest_rock_m);
    Range::of(smallest.unwrap_or_default() * METRE_KM, LARGEST_ROCK_KM)
}

/// Metres for rocks, kilometres for mountains.
fn rock_size(km: f64) -> super::Unit {
    if km.abs() >= 1.0 {
        ("km", 1.0)
    } else {
        ("m", METRE_KM)
    }
}

pub(super) static FIELDS: &[Field] = &[
    field(
        "radius",
        Group::Body,
        Control::Number(number(Quantity::Length, km).within(|_| Range::LENGTH)),
        |_, body| body.radius_km.map(Value::Number),
        |_, body, value| Ok(body.set_radius_km(as_number(&value))?),
    )
    .only(has_substance)
    .scaled(Scale::Size),
    field(
        "mass",
        Group::Body,
        Control::Number(number(Quantity::Mass, |_| ("kg", 1.0)).within(|_| Range::POSITIVE)),
        |_, body| body.mass_kg.map(Value::Number),
        |_, body, value| Ok(body.set_mass_kg(as_number(&value))?),
    )
    .only(has_substance),
    field(
        "gravity",
        Group::Body,
        Control::Number(number(Quantity::Gravity, |_| ("g", 1.0)).within(|_| Range::POSITIVE)),
        |_, body| body.surface_gravity_g().map(Value::Number),
        |_, body, value| Ok(body.set_surface_gravity_g(as_number(&value))?),
    )
    .only(has_substance)
    .worked_out_when(|_| true),
    field(
        "density",
        Group::Body,
        Control::Number(
            number(Quantity::Density, |_| ("g/cm\u{b3}", 1.0)).within(|_| Range::POSITIVE),
        ),
        |_, body| body.density_g_cm3().map(Value::Number),
        |_, body, value| Ok(body.set_density_g_cm3(as_number(&value))?),
    )
    .only(has_substance)
    .worked_out_when(|_| true),
    field(
        "temperature",
        Group::Body,
        Control::Number(number(Quantity::Temperature, |_| ("K", 1.0)).within(|_| Range::POSITIVE)),
        |_, body| Some(Value::Number(body.star.as_ref()?.temperature_k)),
        |_, body, value| {
            star(body).temperature_k = as_number(&value);
            Ok(())
        },
    )
    .only(is_star),
    field(
        "brightness",
        Group::Body,
        Control::Number(
            number(Quantity::Plain, |_| ("Suns", 1.0)).within(|_| Range::of(0.0, f64::INFINITY)),
        ),
        |_, body| Some(Value::Number(body.star.as_ref()?.brightness_suns)),
        |_, body, value| {
            star(body).brightness_suns = as_number(&value);
            Ok(())
        },
    )
    .only(is_star),
    field(
        "class",
        Group::Body,
        Control::Choice(CLASSES),
        |_, body| {
            let class = &body.surface.as_ref()?.class;
            Some(Value::Text(class.as_str().to_owned()))
        },
        |_, body, value| {
            surface(body).class = into_text(value).into();
            Ok(())
        },
    )
    .only(has_ground),
    field(
        "pressure",
        Group::Body,
        Control::Number(
            number(Quantity::Plain, |_| ("bar", 1.0)).within(|_| Range::of(0.0, f64::INFINITY)),
        ),
        |_, body| Some(Value::Number(body.surface.as_ref()?.pressure_bar)),
        |_, body, value| {
            surface(body).pressure_bar = as_number(&value);
            Ok(())
        },
    )
    .only(has_ground),
    field(
        "air",
        Group::Body,
        Control::Line,
        |_, body| Some(Value::Text(body.surface.as_ref()?.air.clone())),
        |_, body, value| {
            surface(body).air = into_text(value);
            Ok(())
        },
    )
    .only(has_ground),
    field(
        "field_shape",
        Group::Body,
        Control::Choice(&["belt", "ring"]),
        |_, body| {
            let shape = &body.field.as_ref()?.shape;
            Some(Value::Text(shape.as_str().to_owned()))
        },
        |_, body, value| set_rocks(body, |field| field.shape = into_text(value).into()),
    )
    // Not for a cluster, which has a place of its own instead of a parent in its middle.
    .only(has_hole),
    field(
        "inner_edge",
        Group::Body,
        Control::Number(number(Quantity::Length, super::far).within(inner_range)),
        |_, body| rocks(body, |field| field.inner_km),
        |_, body, value| set_rocks(body, |field| field.inner_km = as_number(&value)),
    )
    .only(has_hole)
    .scaled(Scale::Distance),
    field(
        "outer_edge",
        Group::Body,
        Control::Number(number(Quantity::Length, super::far).within(outer_range)),
        |_, body| rocks(body, |field| field.outer_km),
        |_, body, value| set_rocks(body, |field| field.outer_km = as_number(&value)),
    )
    .only(is_field)
    .scaled(Scale::Distance),
    field(
        "thickness",
        Group::Body,
        Control::Number(
            number(Quantity::Length, super::far).within(|_| Range::of(0.0, Range::LENGTH.most)),
        ),
        |_, body| rocks(body, |field| field.thickness_km),
        |_, body, value| set_rocks(body, |field| field.thickness_km = as_number(&value)),
    )
    .only(has_hole)
    .scaled(Scale::Distance),
    field(
        "field_tilt",
        Group::Body,
        Control::Number(
            number(Quantity::Angle, degrees)
                .pulled(0.25)
                .within(|_| Range::of(0.0, 180.0)),
        ),
        |_, body| rocks(body, |field| field.tilt_deg),
        |_, body, value| set_rocks(body, |field| field.tilt_deg = as_number(&value)),
    )
    .only(has_hole),
    field(
        "field_tilt_direction",
        Group::Body,
        Control::Number(
            number(Quantity::Angle, degrees)
                .pulled(1.0)
                .round_and_round(),
        ),
        |_, body| rocks(body, |field| field.tilt_direction_deg),
        |_, body, value| set_rocks(body, |field| field.tilt_direction_deg = as_number(&value)),
    )
    .only(has_hole)
    .idle_when(|body| {
        body.field
            .as_ref()
            .is_some_and(|field| field.tilt_deg == 0.0)
    }),
    field(
        "amount",
        Group::Body,
        Control::Number(
            number(Quantity::Plain, |_| ("rocks", 1.0))
                .within(|_| Range::of(0.0, MOST_ROCKS))
                .whole(),
        ),
        |_, body| rocks(body, |field| field.amount as f64),
        |_, body, value| set_rocks(body, |field| field.amount = as_number(&value) as u64),
    )
    .only(is_field),
    field(
        "smallest_rock",
        Group::Body,
        Control::Number(number(Quantity::Length, rock_size).within(smallest_range)),
        |_, body| rocks(body, |field| field.smallest_rock_m * METRE_KM),
        |_, body, value| {
            let metres = super::write::tidy(as_number(&value) / METRE_KM);
            set_rocks(body, |field| field.smallest_rock_m = metres)
        },
    )
    .only(is_field),
    field(
        "largest_rock",
        Group::Body,
        Control::Number(number(Quantity::Length, rock_size).within(largest_range)),
        |_, body| rocks(body, |field| field.largest_rock_m * METRE_KM),
        |_, body, value| {
            let metres = super::write::tidy(as_number(&value) / METRE_KM);
            set_rocks(body, |field| field.largest_rock_m = metres)
        },
    )
    .only(is_field),
    field(
        "gaps",
        Group::Body,
        Control::Line,
        |_, body| Some(Value::Text(text::gaps(&body.field.as_ref()?.gaps_km))),
        |_, body, value| {
            let gaps = text::read_gaps(&into_text(value))?;
            set_rocks(body, |field| field.gaps_km = gaps)
        },
    )
    .only(has_hole),
    field(
        "materials",
        Group::Body,
        Control::Line,
        |_, body| {
            Some(Value::Text(text::materials(
                &body.field.as_ref()?.materials,
            )))
        },
        |_, body, value| {
            let materials = text::read_materials(&into_text(value))?;
            set_rocks(body, |field| field.materials = materials)
        },
    )
    .only(is_field),
    field(
        "seed",
        Group::Body,
        Control::Number(
            number(Quantity::Plain, plain)
                .pulled(1.0)
                .within(|_| Range::of(0.0, MOST_ROCKS))
                .whole(),
        ),
        |_, body| rocks(body, |field| field.seed as f64),
        |_, body, value| set_rocks(body, |field| field.seed = as_number(&value) as u64),
    )
    .only(is_field),
    field(
        "icon",
        Group::Body,
        Control::Choice(&["station", "beacon", "jump_point", "custom"]),
        |_, body| Some(Value::Text(body.marker.as_ref()?.icon.clone())),
        |_, body, value| {
            marker(body).icon = into_text(value);
            Ok(())
        },
    )
    .only(|body| body.kind == Kind::Marker),
    field(
        "capture_radius",
        Group::Body,
        Control::Number(
            number(Quantity::Length, km).within(|_| Range::of(0.0, Range::LENGTH.most)),
        ),
        |_, body| Some(Value::Number(body.marker.as_ref()?.capture_radius_km)),
        |_, body, value| {
            marker(body).capture_radius_km = as_number(&value);
            Ok(())
        },
    )
    .only(|body| body.kind == Kind::Marker)
    .scaled(Scale::Distance),
    field(
        "cloud_size",
        Group::Body,
        Control::Number(number(Quantity::Length, super::far).within(|_| Range::LENGTH)),
        |_, body| Some(Value::Number(body.cloud.as_ref()?.size_km)),
        |_, body, value| {
            cloud(body).size_km = as_number(&value);
            Ok(())
        },
    )
    .only(|body| body.kind == Kind::Cloud)
    .scaled(Scale::Distance),
    field(
        "cloud_density",
        Group::Body,
        Control::Number(
            number(Quantity::Plain, plain)
                .pulled(0.005)
                .within(|_| Range::SHARE),
        ),
        |_, body| Some(Value::Number(body.cloud.as_ref()?.density)),
        |_, body, value| {
            cloud(body).density = as_number(&value);
            Ok(())
        },
    )
    .only(|body| body.kind == Kind::Cloud),
];
