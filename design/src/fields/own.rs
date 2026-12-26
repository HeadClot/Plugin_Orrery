//! The look a body has of its own: a model, a material, or a level or object of the
//! project in its place.

use super::{
    as_number, degrees, field, into_text, number, plain, write, Asset, Control, Field, Group,
    Number, Problem, Range, Value,
};
use orrery_core::model::OwnLook;
use orrery_core::units::Quantity;
use orrery_core::{Body, BodyId, System};

const METRE_KM: f64 = 0.001;

fn can_have_look(body: &Body) -> bool {
    body.kind.can_have_look()
}

/// Changes the look, and leaves none behind that says nothing.
fn set(body: &mut Body, change: impl FnOnce(&mut OwnLook)) {
    let mut look = body.look.take().unwrap_or_default();
    change(&mut look);
    body.look = Some(look).filter(|look| !look.is_empty());
}

fn has_model(body: &Body) -> bool {
    let model = body.look.as_ref().and_then(|look| look.mesh_asset.as_ref());
    can_have_look(body) && model.is_some_and(|model| !model.trim().is_empty())
}

fn can_have_ground(body: &Body) -> bool {
    body.kind.can_have_ground()
}

fn has_planet(body: &Body) -> bool {
    let planet = body
        .look
        .as_ref()
        .and_then(|look| look.planet_asset.as_ref());
    can_have_ground(body) && planet.is_some_and(|planet| !planet.trim().is_empty())
}

/// Whether something that goes before a model and materials is there.
fn is_covered(body: &Body) -> bool {
    body.has_content() || has_planet(body)
}

fn has_turn(body: &Body) -> bool {
    let has_look = body.look.as_ref().is_some_and(|look| !look.is_empty());
    can_have_look(body) && (has_look || body.has_content())
}

fn turn(body: &Body, axis: usize) -> Option<Value> {
    let turn = body.look.as_ref().map_or(0.0, |look| look.turn_deg[axis]);
    Some(Value::Number(turn))
}

fn set_turn(body: &mut Body, axis: usize, value: &Value) -> Result<(), Problem> {
    set(body, |look| look.turn_deg[axis] = as_number(value));
    Ok(())
}

fn moved(body: &Body, axis: usize) -> Option<Value> {
    let metres = body.look.as_ref().map_or(0.0, |look| look.move_m[axis]);
    Some(Value::Number(metres * METRE_KM))
}

fn set_move(body: &mut Body, axis: usize, value: &Value) -> Result<(), Problem> {
    let metres = write::tidy(as_number(value) / METRE_KM);
    set(body, |look| look.move_m[axis] = metres);
    Ok(())
}

/// Moves the model of a body so that its middle, in metres, is the middle of the
/// body. Nothing happens when it has another model by now.
pub fn centre(system: &mut System, id: &BodyId, model: &str, middle_m: [f64; 3]) {
    let Some(body) = system.bodies.get_mut(id) else {
        return;
    };
    let look = body.look.as_mut();
    if let Some(look) = look.filter(|look| look.mesh_asset.as_deref() == Some(model)) {
        // 0 minus, so that 0 stays 0 and does not become -0.
        look.move_m = middle_m.map(|middle| write::tidy(0.0 - middle));
    }
}

const fn angle() -> Number {
    number(Quantity::Angle, degrees)
        .pulled(1.0)
        .round_and_round()
}

/// In metres of the model itself, which can be a few or many thousands large.
const fn metres() -> Number {
    number(Quantity::Length, |_| ("m", METRE_KM)).pulled(0.05)
}

// Free: Generate never changes them, so there is nothing to lock.
pub(super) static FIELDS: &[Field] = &[
    field(
        "planet",
        Group::Own,
        Control::Asset(Asset::Planet),
        |_, body| {
            let look = body.look.as_ref();
            let planet = look.and_then(|look| look.planet_asset.clone());
            Some(Value::Text(planet.unwrap_or_default()))
        },
        |_, body, value| {
            let planet = into_text(value).trim().to_owned();
            set(body, |look| {
                look.planet_asset = Some(planet).filter(|planet| !planet.is_empty());
                if look.planet_asset.is_none() {
                    look.planet_seed = 0;
                }
            });
            Ok(())
        },
    )
    .only(can_have_ground)
    .idle_when(Body::has_content)
    .free(),
    field(
        "planet_seed",
        Group::Own,
        Control::Number(
            number(Quantity::Plain, plain)
                .within(|_| Range::of(0.0, f64::from(u32::MAX)))
                .whole(),
        ),
        |_, body| {
            let seed = body.look.as_ref().map_or(0, |look| look.planet_seed);
            Some(Value::Number(f64::from(seed)))
        },
        |_, body, value| {
            // Whole and in range: the field sees to that.
            set(body, |look| look.planet_seed = as_number(&value) as u32);
            Ok(())
        },
    )
    .only(has_planet)
    .idle_when(Body::has_content)
    .free(),
    field(
        "model",
        Group::Own,
        Control::Asset(Asset::Model),
        |_, body| {
            let model = body.look.as_ref().and_then(|look| look.mesh_asset.clone());
            Some(Value::Text(model.unwrap_or_default()))
        },
        |_, body, value| {
            let model = into_text(value).trim().to_owned();
            let old = body.look.as_ref().and_then(|look| look.mesh_asset.clone());
            // Its size was that of the look that was there.
            if let Some(structure) = body.structure.as_mut() {
                if old.unwrap_or_default() != model {
                    structure.longest_side_m = None;
                }
            }
            set(body, |look| {
                let model = Some(model).filter(|model| !model.is_empty());
                if look.mesh_asset != model {
                    // They were set for the model that was there.
                    look.turn_deg = [0.0; 3];
                    look.move_m = [0.0; 3];
                }
                look.mesh_asset = model;
            });
            Ok(())
        },
    )
    .only(can_have_look)
    .idle_when(is_covered)
    .free(),
    field(
        "material",
        Group::Own,
        Control::Asset(Asset::Material),
        |_, body| {
            let materials = body
                .look
                .as_ref()
                .map(|look| look.material_assets.join("\n"));
            Some(Value::Text(materials.unwrap_or_default()))
        },
        |_, body, value| {
            let text = into_text(value);
            // An empty line leaves its part of the model as it is.
            let mut all: Vec<String> = text.split('\n').map(|one| one.trim().to_owned()).collect();
            if all.iter().all(String::is_empty) {
                all.clear();
            }
            set(body, |look| look.material_assets = all);
            Ok(())
        },
    )
    .only(can_have_look)
    .idle_when(is_covered)
    .free(),
    field(
        "content",
        Group::Own,
        Control::Asset(Asset::Object),
        |_, body| Some(Value::Text(body.content.clone().unwrap_or_default())),
        |_, body, value| {
            let link = into_text(value).trim().to_owned();
            body.content = Some(link).filter(|link| !link.is_empty());
            Ok(())
        },
    )
    .only(can_have_look)
    .free(),
    field(
        "turn_x",
        Group::Own,
        Control::Number(angle()),
        |_, body| turn(body, 0),
        |_, body, value| set_turn(body, 0, &value),
    )
    .only(has_turn)
    .free(),
    field(
        "turn_y",
        Group::Own,
        Control::Number(angle()),
        |_, body| turn(body, 1),
        |_, body, value| set_turn(body, 1, &value),
    )
    .only(has_turn)
    .free(),
    field(
        "turn_z",
        Group::Own,
        Control::Number(angle()),
        |_, body| turn(body, 2),
        |_, body, value| set_turn(body, 2, &value),
    )
    .only(has_turn)
    .free(),
    field(
        "move_x",
        Group::Own,
        Control::Number(metres()),
        |_, body| moved(body, 0),
        |_, body, value| set_move(body, 0, &value),
    )
    .only(has_model)
    .idle_when(is_covered)
    .free(),
    field(
        "move_y",
        Group::Own,
        Control::Number(metres()),
        |_, body| moved(body, 1),
        |_, body, value| set_move(body, 1, &value),
    )
    .only(has_model)
    .idle_when(is_covered)
    .free(),
    field(
        "move_z",
        Group::Own,
        Control::Number(metres()),
        |_, body| moved(body, 2),
        |_, body, value| set_move(body, 2, &value),
    )
    .only(has_model)
    .idle_when(is_covered)
    .free(),
];
