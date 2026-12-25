//! What is at a body: its sphere, its light and its linked content.
//!
//! Meshes, lights and sub-levels are named by class and made from JSON. If the
//! plugin of one is switched off, that part is missing. Only the mesh of a belt is
//! filled in here: see [`crate::belts`].

use std::path::PathBuf;

use engine_backend::scene::classes::{instance_entities, project_class_registry};
use meshes_component::StaticMeshComponent;
use pulsar_class::world::instantiate_class;
use pulsar_class::{ClassDefinition, ClassInstance};
use pulsar_scene_model::attachments::NewInstance;
use pulsar_scene_model::level_instances::mark_member;
use pulsar_scene_model::world_ext::{SceneError, SceneWorldExt, SpawnObject};
use pulsar_scene_model::TransformValue;
use pulsar_scenedb::{Entity, World};
use pulsar_world_registry::instances::{attach_component, ComponentPayload};
use serde_json::{json, Value};

use crate::belts;
use crate::wanted::{Ball, Belt, Content, Light, Look};

const SPHERE: &str = "meshes/primitives/SM_Sphere.fbx";
/// The engine's sphere at scale 1.
const SPHERE_RADIUS_M: f32 = 100.0;
/// How brightly a star's own surface glows.
const STAR_GLOW: f32 = 8.0;
/// A star lights a ring only along its flat side, so some light has to be its own.
const BELT_GLOW: f32 = 0.35;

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
            let data = json!({ "enabled": true, "level": level });
            attach(world, object, "SubLevelDisplayComponent", data);
        }
        Some(Content::Class(class)) => add_class(world, owner, object, id, class),
        None => {}
    }
}

/// An object of its own: the body stays at scale 1, or its content would grow
/// as large as the planet.
fn add_ball(world: &mut World, owner: Entity, object: Entity, id: &str, ball: &Ball) {
    let mut sphere = SpawnObject::new("Sphere").with_id(format!("{id}/sphere"));
    sphere.parent = Some(object);
    sphere.transform = TransformValue {
        scale: [ball.radius_m / SPHERE_RADIUS_M; 3],
        ..TransformValue::default()
    };
    match world.spawn_object(sphere) {
        Ok(sphere) => {
            mark_member(world, owner, sphere);
            let glow = if ball.glows { STAR_GLOW } else { 0.0 };
            attach(
                world,
                sphere,
                "StaticMeshComponent",
                mesh_data(ball.color, glow),
            );
        }
        Err(error) => tracing::warn!("the sphere of '{id}' could not be made: {error}"),
    }
}

/// An object of its own, as large as the belt.
fn add_belt(world: &mut World, owner: Entity, object: Entity, id: &str, belt: &Belt) {
    let data = mesh_data(belt.color, BELT_GLOW);
    let mesh = match serde_json::from_value::<StaticMeshComponent>(data) {
        Ok(mut mesh) => {
            belts::fill(&mut mesh, belt);
            mesh
        }
        Err(error) => {
            tracing::warn!("the rocks of '{id}' could not be made: {error}");
            return;
        }
    };
    let mut rocks = SpawnObject::new("Rocks").with_id(format!("{id}/rocks"));
    rocks.parent = Some(object);
    rocks.transform = TransformValue {
        scale: [belt.edges_m[1] as f32; 3],
        ..TransformValue::default()
    };
    match world.spawn_object(rocks) {
        Ok(rocks) => {
            mark_member(world, owner, rocks);
            let spec = NewInstance::new("StaticMeshComponent");
            let mesh = ComponentPayload::Value(Box::new(mesh));
            if let Err(error) = attach_component(world, rocks, spec, mesh) {
                tracing::warn!("a belt of a solar system stays unseen: {error}");
            }
        }
        Err(error) => tracing::warn!("the rocks of '{id}' could not be placed: {error}"),
    }
}

/// A mesh with one plain colour that also shines by itself.
fn mesh_data(color: [f32; 3], glow: f32) -> Value {
    let [r, g, b] = color.map(linear);
    json!({
        "mesh_asset": SPHERE,
        "movability": "Movable",
        "material_slots": { "slots": [{
            "source_material": null,
            "name": "Material 1",
            "surface_override": {
                "base_color": [r, g, b, 1.0],
                "roughness": 0.9,
                "metallic": 0.0,
                "emissive": [r, g, b],
                "emissive_intensity": glow,
                "alpha": 1.0,
                "double_sided": false,
                "alpha_cutoff": null
            }
        }] }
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

/// A class by the path of its folder, or by its name.
fn class_called(class: &str) -> Option<ClassDefinition> {
    let registry = project_class_registry();
    let root = engine_state::get_project_path().map_or_else(PathBuf::new, PathBuf::from);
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
