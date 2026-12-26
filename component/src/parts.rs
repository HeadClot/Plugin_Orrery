//! What is at a body: its sphere, its light and its linked content.
//!
//! Meshes, lights and sub-levels are named by class and made from JSON. If the
//! plugin of one is switched off, that part is missing. Only the spheres and the
//! rocks get their shape here: see [`crate::ball`] and [`crate::belts`].

use std::path::PathBuf;

use engine_backend::scene::classes::instance_entities;
use glam::{DQuat, DVec3, EulerRot};
use meshes_component::StaticMeshComponent;
use orrery_core::craft::{self, Paint};
use pulsar_class::world::instantiate_class;
use pulsar_class::{ClassDefinition, ClassInstance, ClassRegistry};
use pulsar_scene_model::attachments::NewInstance;
use pulsar_scene_model::level_instances::mark_member;
use pulsar_scene_model::world_ext::{SceneError, SceneWorldExt, SpawnObject};
use pulsar_scene_model::TransformValue;
use pulsar_scenedb::{Entity, World};
use pulsar_world_registry::instances::{attach_component, ComponentPayload};
use serde_json::{json, Value};

use crate::models::{Model, Part};
use crate::wanted::{Ball, Belt, Content, Light, Look, Worn};
use crate::{ball, belts, shapes};

/// How brightly a star's own surface glows.
const STAR_GLOW: f32 = 8.0;
/// A star lights a ring only along its flat side, so some light has to be its own.
const BELT_GLOW: f32 = 0.35;
/// How brightly the lamps of a structure shine.
const LAMP_GLOW: f32 = 6.0;

/// What spheres, models, shapes and rocks are drawn with.
const MESH_CLASS: &str = "StaticMeshComponent";
/// Draws the ground of a planet file. From Gaea, which a project can be without.
const GROUND_CLASS: &str = "PlanetTerrainComponent";

/// Fills `object`, the still empty object of a body of the solar system on
/// `owner`.
pub fn fill(world: &mut World, owner: Entity, object: Entity, id: &str, look: &Look) {
    if let Some(ball) = &look.ball {
        add_ball(world, owner, object, id, ball);
    }
    if let Some(belt) = &look.belt {
        add_belt(world, owner, object, id, belt);
    }
    if let Some(light) = &look.light {
        attach(world, object, "LightComponent", light_data(light));
    }
    match &look.content {
        Some(Content::Level(level)) => {
            let data = json!({ "enabled": true, "level": level_path(level) });
            attach(world, object, "SubLevelDisplayComponent", data);
        }
        Some(Content::Class(class)) => add_class(world, owner, object, id, class),
        None => {}
    }
}

/// The sphere or model. An object of its own: the body stays at scale 1, or its
/// content would grow as large as the planet.
fn add_ball(world: &mut World, owner: Entity, object: Entity, id: &str, ball: &Ball) {
    let sphere = |data: Value| {
        filled(id, data, ball::fill).map(|mesh| (mesh, ball.radius_m, [0.0; 3], "Sphere"))
    };
    let made = match &ball.worn {
        Worn::Planet {
            asset,
            seed,
            radius_m,
        } if pulsar_world_registry::world_component(GROUND_CLASS).is_some() => {
            let ground = ground_data(asset, *seed, *radius_m);
            Some((ComponentPayload::Json(ground), 1.0, [0.0; 3], "Ground"))
        }
        Worn::Plain | Worn::Planet { .. } => {
            let glow = if ball.glows { STAR_GLOW } else { ball.night };
            sphere(mesh_data(ball.color, glow))
        }
        Worn::Shape(key) => {
            let fill = |mesh: &mut StaticMeshComponent| shapes::fill(mesh, craft::named(key));
            let mesh = filled(id, painted_data(ball.color, ball.night), fill);
            mesh.map(|mesh| (mesh, ball.radius_m, [0.0; 3], "Shape"))
        }
        Worn::Material(material) => sphere(worn_data(ball.color, material)),
        Worn::Model {
            asset,
            model,
            move_m,
            materials,
        } => {
            let mesh = ComponentPayload::Json(model_data(asset, model, materials));
            let scale = ball.radius_m / model.half_m;
            Some((mesh, scale, *move_m, "Model"))
        }
    };
    let Some((mesh, scale, move_m, name)) = made else {
        return;
    };
    let [x, y, z] = ball.turn_deg.map(|part| f64::from(part).to_radians());
    // The model is moved first, then made larger and turned.
    let turn = DQuat::from_euler(EulerRot::YXZ, y, x, z);
    let place = TransformValue {
        position: (turn * (DVec3::from(move_m) * f64::from(scale))).to_array(),
        rotation: ball.turn_deg,
        scale: [scale; 3],
    };
    let class = if name == "Ground" {
        GROUND_CLASS
    } else {
        MESH_CLASS
    };
    add_part(
        world,
        owner,
        object,
        format!("{id}/sphere"),
        name,
        place,
        (class, mesh),
    );
}

/// An object of its own, as large as the belt.
fn add_belt(world: &mut World, owner: Entity, object: Entity, id: &str, belt: &Belt) {
    let data = mesh_data(belt.color, BELT_GLOW);
    let Some(mesh) = filled(id, data, |mesh| belts::fill(mesh, belt)) else {
        return;
    };
    let place = TransformValue {
        scale: [belt.edges_m[1] as f32; 3],
        ..TransformValue::default()
    };
    add_part(
        world,
        owner,
        object,
        format!("{id}/rocks"),
        "Rocks",
        place,
        (MESH_CLASS, mesh),
    );
}

/// A mesh from its settings, with a shape that is made here.
fn filled(
    id: &str,
    data: Value,
    fill: impl FnOnce(&mut StaticMeshComponent),
) -> Option<ComponentPayload> {
    match serde_json::from_value::<StaticMeshComponent>(data) {
        Ok(mut mesh) => {
            fill(&mut mesh);
            Some(ComponentPayload::Value(Box::new(mesh)))
        }
        Err(error) => {
            tracing::warn!("the shape of '{id}' could not be made: {error}");
            None
        }
    }
}

/// Places an object with one component under the body `parent`.
fn add_part(
    world: &mut World,
    owner: Entity,
    parent: Entity,
    id: String,
    name: &str,
    place: TransformValue,
    (class, data): (&str, ComponentPayload),
) {
    let mut spawn = SpawnObject::new(name).with_id(id.clone());
    spawn.parent = Some(parent);
    spawn.transform = place;
    match world.spawn_object(spawn) {
        Ok(object) => {
            mark_member(world, owner, object);
            let spec = NewInstance::new(class);
            if let Err(error) = attach_component(world, object, spec, data) {
                tracing::warn!("'{id}' of a solar system stays unseen: {error}");
            }
        }
        Err(error) => tracing::warn!("'{id}' could not be placed: {error}"),
    }
}

/// A sound of the project at `parent`, started at once. Gone when its object is
/// removed. Without the audio plugin it is silent.
pub(crate) fn add_sound(
    world: &mut World,
    parent: Entity,
    asset: &str,
    looping: bool,
) -> Option<Entity> {
    if asset.is_empty() {
        return None;
    }
    let under = world.stable_id_of(parent).unwrap_or("orrery");
    let kind = if looping { "tunnel" } else { "open" };
    let mut spawn = SpawnObject::new("Jump sound").with_id(format!("{under}/jump_{kind}_sound"));
    spawn.parent = Some(parent);
    let object = match world.spawn_object(spawn) {
        Ok(object) => object,
        Err(error) => {
            tracing::warn!("a jump sound could not be placed: {error}");
            return None;
        }
    };
    let data = json!({
        "enabled": true,
        "sound_asset": asset,
        "looping": looping,
        "play_on_start": true,
        "min_distance": 1000.0,
        "max_distance": 100_000.0,
        "ignores_walls": true,
    });
    attach(world, object, "AudioSourceComponent", data);
    Some(object)
}

/// The sphere with a material of the project. The body's own colour shows until
/// the material is there, and if it is missing.
fn worn_data(color: [f32; 3], material: &str) -> Value {
    let mut data = mesh_data(color, 0.0);
    let slot = &mut data["material_slots"]["slots"][0];
    let surface = slot["surface_override"].take();
    slot["imported_surface"] = surface;
    slot["material_asset"] = json!(material);
    data
}

/// Its size is in the radius, never in the scale of its object.
fn ground_data(asset: &str, seed: u32, radius_m: f64) -> Value {
    json!({
        "enabled": true,
        "radius_m": radius_m,
        "planet_asset": asset,
        "seed": seed,
    })
}

/// A model of the project. Its parts are told apart as the engine does it, and
/// those that are not named here keep the material they came with.
fn model_data(asset: &str, model: &Model, materials: &[(Part, String)]) -> Value {
    let slots = materials.iter().map(|(part, material)| {
        json!({
            "source_material": part.source,
            "name": part.name,
            "material_asset": material,
        })
    });
    json!({
        "mesh_asset": asset,
        "movability": "Movable",
        "virtual_geometry": model.is_virtual,
        "impostor": model.is_impostor,
        "material_slots": { "slots": slots.collect::<Vec<_>>() },
    })
}

/// A mesh with one plain colour that also shines by itself.
fn mesh_data(color: [f32; 3], glow: f32) -> Value {
    slots_data(vec![slot_data("Material 1", color, glow, 0.9)])
}

/// One material for each paint, in the order of [`Paint::ALL`].
fn painted_data(own: [f32; 3], night: f32) -> Value {
    let slots = Paint::ALL.into_iter().map(|paint| {
        let glow = if paint == Paint::Lamp {
            LAMP_GLOW
        } else {
            night
        };
        slot_data(&format!("{paint:?}"), paint.color(own), glow, 0.6)
    });
    slots_data(slots.collect())
}

fn slots_data(slots: Vec<Value>) -> Value {
    json!({
        // No file: the shape is made here.
        "mesh_asset": "",
        "movability": "Movable",
        "material_slots": { "slots": slots }
    })
}

fn slot_data(name: &str, color: [f32; 3], glow: f32, roughness: f32) -> Value {
    let [r, g, b] = color.map(linear);
    json!({
        "source_material": null,
        "name": name,
        "surface_override": {
            "base_color": [r, g, b, 1.0],
            "roughness": roughness,
            "metallic": 0.0,
            "emissive": [r, g, b],
            "emissive_intensity": glow,
            "alpha": 1.0,
            "double_sided": false,
            "alpha_cutoff": null
        }
    })
}

/// The light sits inside the star's own sphere, and spheres this large break
/// the shadows of things near the camera, so it casts none.
fn light_data(light: &Light) -> Value {
    let [r, g, b] = light.color.map(linear);
    json!({
        "general": { "light_type": "Point", "movability": "Movable" },
        "intensity": { "intensity": light.candelas, "intensity_units": "Candelas" },
        "color": { "color": [r, g, b, 1.0] },
        "attenuation": { "range": light.reach_m },
        "shadows": { "cast_shadows": false }
    })
}

/// A colour as on a screen, turned into an amount of light.
fn linear(part: f32) -> f32 {
    if part <= 0.040_45 {
        part / 12.92
    } else {
        ((part + 0.055) / 1.055).powf(2.4)
    }
}

fn attach(world: &mut World, object: Entity, class: &str, data: Value) {
    let spec = NewInstance::new(class);
    if let Err(error) = attach_component(world, object, spec, ComponentPayload::Json(data)) {
        tracing::warn!("a body of a solar system goes without its {class}: {error}");
    }
}

/// Places the linked class as an object under the body.
fn add_class(world: &mut World, owner: Entity, object: Entity, id: &str, class: &str) {
    let Some(definition) = class_called(class) else {
        tracing::warn!("the class '{class}', linked to '{id}', is not in this project");
        return;
    };
    match place_class(world, object, id, &definition) {
        Ok(Some(root)) => {
            for part in instance_entities(world, root) {
                mark_member(world, owner, part);
            }
        }
        Ok(None) => tracing::warn!("the class '{class}' has nothing to place"),
        Err(error) => tracing::warn!("the class '{class}' could not be placed: {error}"),
    }
}

fn place_class(
    world: &mut World,
    object: Entity,
    id: &str,
    class: &ClassDefinition,
) -> Result<Option<Entity>, SceneError> {
    let mut spawn = SpawnObject::new(class.name.clone()).with_id(format!("{id}/content"));
    spawn.parent = Some(object);
    let instance = ClassInstance::new(class.id.clone(), class.name.clone());
    Ok(instantiate_class(world, class, instance, spawn)?.root)
}

/// The folder of a packaged game's classes and levels. The project path is then
/// another folder, with only the unpacked models and pictures.
fn packaged_content() -> Option<PathBuf> {
    let content = pulsar_content::current()?;
    content.is_packaged().then(|| content.root().to_path_buf())
}

/// A linked level as the engine finds it. It looks for a short path below the
/// project path, where a packaged game has no levels, so there it gets a full one.
fn level_path(level: &str) -> String {
    packaged_content().map_or_else(
        || level.to_owned(),
        |root| root.join(level).to_string_lossy().into_owned(),
    )
}

/// A class by the path of its folder, or by its name.
fn class_called(class: &str) -> Option<ClassDefinition> {
    let root =
        packaged_content().or_else(|| engine_state::get_project_path().map(PathBuf::from))?;
    let registry = ClassRegistry::scan(&root);
    let name = class.trim_end_matches(['/', '\\']);
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let entry = registry
        .by_asset(&root, class)
        .or_else(|| registry.by_name(name))?;
    entry
        .load_definition()
        .map_err(|error| tracing::warn!("the class '{class}' could not be read: {error}"))
        .ok()
}
