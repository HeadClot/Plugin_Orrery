//! Makes the level match its solar systems, in the editor and in the game.
//!
//! Looked at every frame, and done with quickly while nothing changed. When a
//! file is saved or a choice changes, only the bodies that differ are touched,
//! so linked content that stays the same keeps running.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use glam::DVec3;
use helio_component::components::highest_priority_camera;
use orrery_core::{BodyId, System};
use pulsar_class::world::is_generated_child;
use pulsar_scene_model::attachments::enabled_components;
use pulsar_scene_model::hierarchy_transform::{reparent_keeping_world, world_matrix_of};
use pulsar_scene_model::level_instances::{is_member, mark_member};
use pulsar_scene_model::world_ext::{SceneWorldExt, SpawnObject};
use pulsar_scene_model::{Name, Parent, Transform, TransformValue};
use pulsar_scenedb::phase::SimulateA;
use pulsar_scenedb::{Entity, Subsystem, World};

use crate::component::StarSystemPath;
use crate::wanted::{bodies, find, Choices, Wanted};
use crate::{library, models, parts, StarSystemComponent};

/// How many objects above a solar system are looked at, so that parents that go
/// round in a circle cannot stop the editor.
const DEEPEST: usize = 256;

/// On the object of a body: which solar system made it, and how.
pub struct BodyObject {
    /// The solar system component, as an entity.
    pub system: Entity,
    pub body: Wanted,
}

/// On a solar system component: what the level shows of it now.
struct Shown {
    system: Arc<System>,
    choices: Choices,
    /// What was known of the models: see [`models::revision`].
    models: u64,
    /// How many objects without a parent the level had at the last look for
    /// strays. See [`remove_strays`].
    tops: usize,
}

/// On a solar system component while a game runs: how much time went by. It is not
/// there while the level is edited.
#[derive(Clone, Copy, Default)]
struct Clock {
    /// Days of the solar system, as fast as the designer lets them pass.
    days: f64,
    /// Seconds of the game. Structures turn by these, whatever the speed of the
    /// planets is.
    seconds: f64,
}

/// A solar system component that wants its bodies in the level.
struct Placed {
    component: Entity,
    owner: Entity,
    file: String,
    choices: Choices,
}

/// Runs [`sync`] for every scene.
#[derive(Default)]
pub struct StarSystems;

impl StarSystems {
    pub const NAME: &'static str = "pulsar.orrery.star_systems";
}

impl Subsystem for StarSystems {
    fn name(&self) -> &'static str {
        Self::NAME
    }

    fn simulate_a(&mut self, world: &mut World, _witness: &SimulateA) {
        sync(world);
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// Points a solar system at its file again after that was renamed or moved, and
/// remembers which file it is for the next time.
fn follow_file(world: &mut World, placed: &Placed) {
    let known = |world: &World| {
        let chosen = world.get::<StarSystemComponent>(placed.component);
        chosen.map_or_else(String::new, |chosen| chosen.system_id.clone())
    };
    let known = known(world);
    let moved = library::moved_to(&placed.file, &known);
    let id = library::id(&placed.file).filter(|id| moved.is_none() && *id != known);
    if moved.is_none() && id.is_none() {
        return;
    }
    if let Some(mut chosen) = world.get_mut::<StarSystemComponent>(placed.component) {
        if let Some(moved) = moved {
            chosen.system_asset = StarSystemPath(moved);
        }
        if let Some(id) = id {
            chosen.system_id = id;
        }
    }
}

/// Lets time go by in a game. Never runs while a level is edited.
pub fn tick(world: &mut World, seconds: f32) {
    let seconds = f64::from(seconds);
    let running: Vec<(Entity, f64)> = enabled_components::<StarSystemComponent>(world)
        .map(|(component, _, chosen)| {
            let speed = if chosen.planets_move {
                f64::from(chosen.days_per_second)
            } else {
                0.0
            };
            (component, speed * seconds)
        })
        .collect();
    for (component, passed) in running {
        let clock = clock(world, component);
        let clock = Clock {
            days: clock.days + passed,
            seconds: clock.seconds + seconds,
        };
        world.insert(component, clock);
    }
}

/// How many days after time zero the bodies of `component` are shown.
pub fn days(world: &World, component: Entity) -> f64 {
    clock(world, component).days
}

/// How many seconds the game of `component` has run.
pub fn seconds(world: &World, component: Entity) -> f64 {
    clock(world, component).seconds
}

fn clock(world: &World, component: Entity) -> Clock {
    let clock = world.get::<Clock>(component);
    clock.map(|clock| *clock).unwrap_or_default()
}

/// Brings every solar system up to date.
pub fn sync(world: &mut World) {
    let placed = placed(world);
    remove_left_overs(world, &placed);
    for mut star_system in placed {
        follow_file(world, &star_system);
        // Not read yet: what is shown stays until it is.
        let Some(system) = library::peek(&star_system.file) else {
            continue;
        };
        complete(world, &mut star_system, &system);
        if !is_shown(world, &star_system, &system) {
            // Asked first: what arrives from here on makes it look again.
            let models = models::revision();
            if !models::are_ready(&system) {
                continue;
            }
            show(world, &star_system, &system);
            let shown = Shown {
                system,
                choices: star_system.choices.clone(),
                models,
                tops: 0,
            };
            world.insert(star_system.component, shown);
        }
        remove_strays(world, &star_system);
    }
}

/// Fills in the choices that depend on what is in the file and in the level.
fn complete(world: &World, placed: &mut Placed, system: &System) {
    if placed.choices.turn_hours.is_some() {
        placed.choices.still = carrying(world, placed.component);
    }
    let running = world.get::<Clock>(placed.component).is_some();
    if !running || !system.has_far_structures() {
        return;
    }
    let camera = highest_priority_camera(world)
        .and_then(|camera| world_matrix_of(world, camera.owner))
        .zip(world_matrix_of(world, placed.owner));
    // Without a camera of its own the game looks from anywhere: all is shown.
    let Some((camera, owner)) = camera else {
        return;
    };
    let eye = owner
        .inverse()
        .transform_point3(camera.transform_point3(DVec3::ZERO));
    placed.choices.eye = Some(eye.to_array());
    placed.choices.near = objects_of(world, placed.component)
        .into_iter()
        .filter(|(id, object)| {
            system.seen_within_m(id).is_some()
                && world.get::<BodyObject>(*object).is_some_and(|made| {
                    made.body.look.ball.is_some() || made.body.look.content.is_some()
                })
        })
        .map(|(id, _)| id)
        .collect();
}

/// What of the choices says how planets have turned, for questions about places.
pub(crate) fn turning(world: &World, component: Entity, chosen: &StarSystemComponent) -> Choices {
    let passed = seconds(world, component);
    let turns = chosen.planets_turn;
    Choices {
        origin: chosen.origin_body.clone(),
        star_light: chosen.star_light,
        light_strength: chosen.light_strength,
        night_light: chosen.night_light,
        easy: false,
        days: days(world, component),
        seconds: passed,
        turn_hours: turns.then(|| passed * f64::from(chosen.turn_hours_per_second)),
        still: if turns {
            carrying(world, component)
        } else {
            BTreeSet::new()
        },
        eye: None,
        near: BTreeSet::new(),
    }
}

/// The bodies with something of the designer's under them.
pub(crate) fn carrying(world: &World, component: Entity) -> BTreeSet<BodyId> {
    objects_of(world, component)
        .into_iter()
        .filter(|(_, object)| {
            let own =
                |child: &Entity| !is_member(world, *child) && !is_generated_child(world, *child);
            world.children_of(Some(*object)).iter().any(own)
        })
        .map(|(id, _)| id)
        .collect()
}

/// Removes what the engine leaves of a linked level that it could not load to
/// the end: objects with no parent and no mark, which would be saved with this
/// level. Looks only when the number of objects without a parent changed.
fn remove_strays(world: &mut World, placed: &Placed) {
    let tops = world.children_of(None);
    let seen = world.get::<Shown>(placed.component).map(|shown| shown.tops);
    if seen == Some(tops.len()) {
        return;
    }
    let start = id_start(world, placed.owner);
    let mut left = tops.len();
    for object in tops {
        let is_stray = world
            .stable_id_of(object)
            .is_some_and(|id| id.starts_with(&start));
        if is_stray {
            world.despawn_tree(object);
            left -= 1;
        }
    }
    if let Some(mut shown) = world.get_mut::<Shown>(placed.component) {
        shown.tops = left;
    }
}

/// Whether a solar system is not in the level as it should be yet. The editor
/// looks at a level only when it changes; this makes it look again when a file
/// has been read.
pub fn needs_steps(world: &World) -> bool {
    placed(world).into_iter().any(|mut star_system| {
        if library::is_waiting(&star_system.file) {
            return true;
        }
        library::peek(&star_system.file).is_some_and(|system| {
            complete(world, &mut star_system, &system);
            !is_shown(world, &star_system, &system)
        })
    })
}

fn is_shown(world: &World, placed: &Placed, system: &Arc<System>) -> bool {
    world.get::<Shown>(placed.component).is_some_and(|shown| {
        Arc::ptr_eq(&shown.system, system)
            && shown.choices == placed.choices
            && shown.models == models::revision()
    })
}

fn placed(world: &World) -> Vec<Placed> {
    enabled_components::<StarSystemComponent>(world)
        .filter(|(_, owner, chosen)| {
            chosen.enabled
                && !chosen.system_asset.is_empty()
                && !is_inside_itself(world, *owner, chosen)
        })
        .map(|(component, owner, chosen)| Placed {
            component,
            owner,
            file: chosen.system_asset.to_string(),
            choices: Choices {
                origin: chosen.origin_body.clone(),
                star_light: chosen.star_light,
                light_strength: chosen.light_strength,
                night_light: chosen.night_light,
                easy: chosen.easy_to_see_in_editor && world.get::<Clock>(component).is_none(),
                days: days(world, component),
                seconds: seconds(world, component),
                turn_hours: chosen
                    .planets_turn
                    .then(|| seconds(world, component) * f64::from(chosen.turn_hours_per_second)),
                still: BTreeSet::new(),
                eye: None,
                near: BTreeSet::new(),
            },
        })
        .collect()
}

/// Whether the solar system `chosen` on `owner` is part of what is linked to one
/// of its own bodies. Showing it would go on without end.
fn is_inside_itself(world: &World, owner: Entity, chosen: &StarSystemComponent) -> bool {
    let above = std::iter::successors(Some(owner), |object| {
        world.get::<Parent>(*object).map(|parent| parent.0)
    });
    above.take(DEEPEST).any(|object| {
        world
            .get::<BodyObject>(object)
            .and_then(|made| world.get::<StarSystemComponent>(made.system))
            .is_some_and(|around| *around.system_asset == *chosen.system_asset)
    })
}

/// Removes the bodies of solar systems that were switched off or taken away.
fn remove_left_overs(world: &mut World, placed: &[Placed]) {
    let gone: Vec<(Entity, Entity)> = world
        .query::<&BodyObject>()
        .filter(|(_, made)| placed.iter().all(|one| one.component != made.system))
        .map(|(object, made)| (object, made.system))
        .collect();
    for (object, component) in gone {
        if world.is_alive(object) {
            remove(world, object);
        }
        if world.is_alive(component) {
            world.remove::<Shown>(component);
        }
    }
}

/// Removes bodies of `owner` that lost their marks. When Play stops, the editor
/// brings back every object as an ordinary one, ours too: they would stand in
/// the way of the new ones, and be saved with the level.
fn remove_unmarked(world: &mut World, owner: Entity) {
    let start = id_start(world, owner);
    let unmarked = |object: &Entity| {
        let ours = |id: &str| id.starts_with(&start);
        world.stable_id_of(*object).is_some_and(ours) && world.get::<BodyObject>(*object).is_none()
    };
    let objects: Vec<Entity> = world
        .children_of(Some(owner))
        .into_iter()
        .filter(unmarked)
        .collect();
    for object in objects {
        remove(world, object);
    }
}

/// Removes the object of a body with all we made under it. What a designer put
/// there moves to the solar system's own object, and stays where it is.
fn remove(world: &mut World, body: Entity) {
    let owner = world.parent_of(body);
    let start = id_start(world, body);
    let mut waiting = vec![body];
    while let Some(object) = waiting.pop() {
        for child in world.children_of(Some(object)) {
            let ours = is_member(world, child)
                || is_generated_child(world, child)
                || world
                    .stable_id_of(child)
                    .is_some_and(|id| id.starts_with(&start));
            if ours {
                waiting.push(child);
            } else if let Err(error) = {
                tracing::warn!(
                    "an object placed under a body stays when the body goes: give it to the \
                     body as a linked class or level instead"
                );
                reparent_keeping_world(world, child, owner)
            } {
                tracing::warn!("an object could not leave a body that is removed: {error}");
            }
        }
    }
    world.despawn_tree(body);
}

/// What the ids of everything we make under `object` start with.
fn id_start(world: &World, object: Entity) -> String {
    format!("{}/", world.stable_id_of(object).unwrap_or("star_system"))
}

fn show(world: &mut World, placed: &Placed, system: &System) {
    profiling::profile_scope!("Orrery::show");
    let origin = &placed.choices.origin;
    if !origin.trim().is_empty() && find(system, origin).is_none() {
        tracing::warn!(
            "'{origin}' is not in '{}', so the middle of the system is at its place",
            placed.file
        );
    }
    let wanted = bodies(system, &placed.choices, &models::peek);
    remove_unmarked(world, placed.owner);
    let mut there = objects_of(world, placed.component);
    let stay: BTreeSet<&BodyId> = wanted.iter().map(|body| &body.id).collect();
    there.retain(|id, object| {
        let stays = stay.contains(id);
        if !stays {
            remove(world, *object);
        }
        stays
    });
    for body in wanted {
        match there.get(&body.id) {
            Some(object) => update(world, placed, *object, body),
            None => add(world, placed, body),
        }
    }
}

/// Removes every body of `component`, so that the next look makes all of them
/// anew. What a designer put under a body moves to the solar system's own
/// object.
pub(crate) fn clear(world: &mut World, component: Entity) {
    for (_, object) in objects_of(world, component) {
        if world.is_alive(object) {
            remove(world, object);
        }
    }
    world.remove::<Shown>(component);
}

/// The object of each body the component made.
pub fn objects_of(world: &World, component: Entity) -> BTreeMap<BodyId, Entity> {
    world
        .query::<&BodyObject>()
        .filter(|(_, made)| made.system == component)
        .map(|(object, made)| (made.body.id.clone(), object))
        .collect()
}

fn update(world: &mut World, placed: &Placed, object: Entity, body: Wanted) {
    let Some(old) = world.get::<BodyObject>(object).map(|made| &made.body) else {
        return;
    };
    if *old == body {
        return;
    }
    if old.look != body.look {
        remove(world, object);
        add(world, placed, body);
        return;
    }
    world.insert(object, Name(body.name.clone()));
    world.insert(object, Transform::new(at(&body)));
    let system = placed.component;
    world.insert(object, BodyObject { system, body });
}

fn add(world: &mut World, placed: &Placed, body: Wanted) {
    let id = id_start(world, placed.owner) + body.id.as_str();
    let mut spawn = SpawnObject::new(body.name.clone()).with_id(id.clone());
    spawn.parent = Some(placed.owner);
    spawn.transform = at(&body);
    let object = match world.spawn_object(spawn) {
        Ok(object) => object,
        Err(error) => {
            tracing::warn!("'{}' could not be placed: {error}", body.name);
            return;
        }
    };
    mark_member(world, placed.owner, object);
    parts::fill(world, placed.owner, object, &id, &body.look);
    let system = placed.component;
    world.insert(object, BodyObject { system, body });
}

fn at(body: &Wanted) -> TransformValue {
    TransformValue {
        position: body.place,
        rotation: body.turn_deg,
        ..TransformValue::default()
    }
}
