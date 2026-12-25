//! Jump points in a running game: watches the traveller, opens points, takes the
//! traveller through and swaps the solar system on the way. The rules are in
//! [`orrery_core::jump`]; this does to the level what they ask for.
//!
//! Only a game runs this ([`tick`]), never the editor's level.

use std::sync::atomic::{AtomicU64, Ordering};

use glam::{DVec3, EulerRot};
use helio_component::components::highest_priority_camera;
use orrery_core::jump::{self, Event, Failure, Frame, Jumps, PointState, Sight};
use orrery_core::{color, Body, BodyId, System};
use pulsar_scene_model::attachments::enabled_components;
use pulsar_scene_model::hierarchy_transform::{
    set_world_transform, world_matrix_of, world_transform_of,
};
use pulsar_scenedb::{Entity, World};

use crate::component::StarSystemPath;
use crate::{library, models, sync, StarSystem, StarSystemComponent};

/// The names of the events, as scripts hear them: `On <name>`.
pub const WOKE: &str = "JumpPointWoke";
pub const OPENED: &str = "JumpPointOpened";
pub const STARTED: &str = "JumpStarted";
pub const ARRIVED: &str = "JumpArrived";
pub const REFUSED: &str = "JumpRefused";
pub const FAILED: &str = "JumpFailed";

/// Seconds the tunnel takes to come over the view, and to leave it.
const FADE_IN_SECONDS: f64 = 0.6;
const FADE_OUT_SECONDS: f64 = 0.9;
/// What is nearer to the camera than this stays to be seen in the tunnel: the
/// cockpit and the traveller's own ship.
const KEEP_NEAR_M: f32 = 60.0;
/// The physics body of a traveller, which is told its speed.
const RIGID_BODY: &str = "RigidBodyComponent";

/// Something happened at a jump point, waiting to be raised as an event.
#[derive(Clone, Debug)]
pub struct Raised {
    pub name: &'static str,
    /// The object with the solar system.
    pub entity: Entity,
    pub system: String,
    pub point: String,
    pub to_system: String,
    pub to_point: String,
    /// Metres per second: what the traveller went in with, or comes out with.
    pub speed: f64,
}

/// What the tunnel looks like now, for the renderer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tunnel {
    /// How much of the view it covers, from 0 to 1.
    pub strength: f32,
    /// Seconds since the traveller went in.
    pub seconds: f32,
    /// How far through, from 0 to 1.
    pub progress: f32,
    /// The colour of the system left, and of the one ahead.
    pub from: [f32; 3],
    pub to: [f32; 3],
    /// Which way the tunnel runs, one long, in the level.
    pub axis: [f32; 3],
    /// What is nearer than this is not covered.
    pub keep_near_m: f32,
}

/// The jump of one traveller through the tunnel.
struct Trip {
    traveller: Entity,
    /// Where the traveller is held.
    held: DVec3,
    exit_speed: f64,
    /// Which way out, after the swap.
    front: DVec3,
    from_colour: [f32; 3],
    to_colour: [f32; 3],
    axis: DVec3,
    swapped: bool,
    names: Names,
}

#[derive(Clone, Default)]
struct Names {
    system: String,
    point: String,
    to_system: String,
    to_point: String,
}

/// On a solar system component while a game runs.
#[derive(Default)]
pub struct Jumper {
    jumps: Jumps,
    trip: Option<Trip>,
    events: Vec<Raised>,
    /// The body in the middle at the last frame: when it changes, everything is
    /// moved at once, which is not flying.
    origin: String,
}

/// On a solar system component: the object the game named as the traveller.
struct Named(Entity);

/// On an object the local player possessed. The newest one is where the player
/// is.
struct PossessedPawn(u64);

/// Remembers that the local player possesses `pawn`.
pub fn possessed(world: &mut World, pawn: Entity) {
    static ORDER: AtomicU64 = AtomicU64::new(1);
    world.insert(pawn, PossessedPawn(ORDER.fetch_add(1, Ordering::Relaxed)));
}

/// Makes `object` the one that jump points of the solar system on `owner` watch
/// and take through, instead of the possessed object.
pub fn set_traveller(world: &mut World, owner: Entity, object: Entity) -> bool {
    let Some(star_system) = StarSystem::on(world, owner) else {
        return false;
    };
    if !world.is_alive(object) {
        return false;
    }
    world.insert(star_system.component(), Named(object));
    true
}

/// Who jump points watch: the object the game named, or the one the player
/// possesses, or else the camera.
pub fn traveller(world: &World, component: Entity) -> Option<Entity> {
    if let Some(named) = world.get::<Named>(component) {
        if world.is_alive(named.0) {
            return Some(named.0);
        }
    }
    let newest = world
        .query::<&PossessedPawn>()
        .max_by_key(|(_, pawn)| pawn.0)
        .map(|(object, _)| object);
    newest.or_else(|| highest_priority_camera(world).map(|camera| camera.owner))
}

fn place_of(world: &World, object: Entity) -> Option<DVec3> {
    Some(world_matrix_of(world, object)?.transform_point3(DVec3::ZERO))
}

/// The linked points of a system.
pub fn points(system: &System) -> impl Iterator<Item = &Body> {
    system.bodies.values().filter(|body| body.jump.is_some())
}

/// What a point is remembered by when it is locked or revealed: it keeps this
/// across jumps, and in saved games.
fn key(star_system: &StarSystem, file: &str, body: &Body) -> String {
    let id = &star_system.system().id;
    let system = if id.is_empty() { file } else { id };
    format!("{system}/{}", body.id.as_str())
}

/// How a point of the solar system on `owner` is locked or hidden.
fn flags(chosen: &StarSystemComponent, key: &str, body: &Body) -> (bool, bool) {
    let has = |list: &[String]| list.iter().any(|one| one == key);
    let hidden = body.jump.as_ref().is_some_and(|jump| jump.hidden_at_first);
    (
        has(&chosen.locked_jumps),
        hidden && !has(&chosen.revealed_jumps),
    )
}

/// The solar system on `owner`, the point `name` of it, and what it is
/// remembered by.
fn point_of(world: &World, owner: Entity, name: &str) -> Option<(StarSystem, BodyId, String)> {
    let star_system = StarSystem::on(world, owner)?;
    let body = star_system.body(name).filter(|body| body.jump.is_some())?;
    let chosen = world.get::<StarSystemComponent>(star_system.component())?;
    let key = key(&star_system, &chosen.system_asset, body);
    let id = body.id.clone();
    Some((star_system, id, key))
}

/// Locks or unlocks a point. A locked point shows as closed and refuses.
pub fn set_locked(world: &mut World, owner: Entity, point: &str, locked: bool) -> bool {
    let Some((star_system, _, key)) = point_of(world, owner, point) else {
        return false;
    };
    let Some(mut chosen) = world.get_mut::<StarSystemComponent>(star_system.component()) else {
        return false;
    };
    chosen.locked_jumps.retain(|one| *one != key);
    if locked {
        chosen.locked_jumps.push(key);
    }
    true
}

/// Reveals a point that was hidden at first.
pub fn reveal(world: &mut World, owner: Entity, point: &str) -> bool {
    let Some((star_system, _, key)) = point_of(world, owner, point) else {
        return false;
    };
    let Some(mut chosen) = world.get_mut::<StarSystemComponent>(star_system.component()) else {
        return false;
    };
    if !chosen.revealed_jumps.contains(&key) {
        chosen.revealed_jumps.push(key);
    }
    true
}

/// Starts the jump through an open point, when the traveller is in its mouth: for
/// points that ask first. Returns whether it starts.
pub fn start(world: &mut World, owner: Entity, point: &str) -> bool {
    let Some((star_system, id, _)) = point_of(world, owner, point) else {
        return false;
    };
    let component = star_system.component();
    let Some(sight) = sight_of(world, &star_system, &id) else {
        return false;
    };
    let Some(mut jumper) = world.get_mut::<Jumper>(component) else {
        return false;
    };
    let can = jumper.jumps.can_ask(&sight);
    if can {
        jumper.jumps.ask(id);
    }
    can
}

/// Stops the point that is opening. Returns whether one was.
pub fn cancel(world: &mut World, owner: Entity) -> bool {
    let Some(star_system) = StarSystem::on(world, owner) else {
        return false;
    };
    world
        .get_mut::<Jumper>(star_system.component())
        .is_some_and(|mut jumper| jumper.jumps.cancel())
}

/// What `point` of the solar system on `owner` is doing.
pub fn state(world: &World, owner: Entity, point: &str) -> Option<PointState> {
    let (star_system, id, key) = point_of(world, owner, point)?;
    let component = star_system.component();
    let chosen = world.get::<StarSystemComponent>(component)?;
    let (locked, hidden) = flags(chosen, &key, star_system.system().body(&id)?);
    Some(match world.get::<Jumper>(component) {
        Some(jumper) => jumper.jumps.state(&id, locked, hidden),
        None => Jumps::default().state(&id, locked, hidden),
    })
}

/// Metres from the traveller to `point`.
pub fn distance_m(world: &World, owner: Entity, point: &str) -> Option<f64> {
    let (star_system, id, _) = point_of(world, owner, point)?;
    Some(sight_of(world, &star_system, &id)?.from_point.length())
}

/// The names of the far system and point of `point`. The far system is read in
/// the background, so the first answer may be the file's name.
pub fn destination(world: &World, owner: Entity, point: &str) -> Option<(String, String)> {
    let (star_system, id, _) = point_of(world, owner, point)?;
    let jump = star_system.system().body(&id)?.jump.as_ref()?;
    Some(far_names(&jump.to_system_asset, &jump.to_body))
}

fn far_names(asset: &str, body: &BodyId) -> (String, String) {
    let far = library::peek(asset);
    let file = || {
        let stem = std::path::Path::new(asset).file_stem();
        stem.map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
    };
    let system = far.as_ref().map_or_else(file, |far| far.name.clone());
    let point = far
        .as_ref()
        .and_then(|far| far.body(body))
        .map_or_else(String::new, |body| body.name.clone());
    (system, point)
}

fn sight_of(world: &World, star_system: &StarSystem, id: &BodyId) -> Option<Sight> {
    let body = star_system.system().body(id)?;
    let jump = body.jump.as_ref()?;
    let traveller = traveller(world, star_system.component())?;
    let at = star_system.world_position_m(world, body, star_system.days(world))?;
    Some(Sight::of(body, jump, place_of(world, traveller)? - at))
}

/// One frame of every solar system's jump points.
pub fn tick(world: &mut World, seconds: f32) {
    let systems: Vec<(Entity, Entity)> = enabled_components::<StarSystemComponent>(world)
        .filter(|(_, _, chosen)| chosen.enabled && !chosen.system_asset.is_empty())
        .map(|(component, owner, _)| (component, owner))
        .collect();
    for (component, owner) in systems {
        step(world, component, owner, f64::from(seconds));
    }
}

fn step(world: &mut World, component: Entity, owner: Entity, seconds: f64) {
    let Some(chosen) = world.get::<StarSystemComponent>(component) else {
        return;
    };
    // Not read yet: there is nothing to jump through.
    if library::peek(&chosen.system_asset).is_none() {
        return;
    }
    let Some(star_system) = StarSystem::of(world, owner, component) else {
        return;
    };
    let wanted = world
        .get::<Jumper>(component)
        .and_then(|jumper| jumper.jumps.wants().cloned());
    if wanted.is_none() && points(star_system.system()).next().is_none() {
        return;
    }
    let traveller = traveller(world, component);
    let at = traveller.and_then(|object| place_of(world, object));
    let days = star_system.days(world);
    let file = chosen.system_asset.to_string();
    let origin = chosen.origin_body.clone();
    let sights: Vec<Sight> = points(star_system.system())
        .filter_map(|body| {
            let place = star_system.world_position_m(world, body, days)?;
            let mut sight = Sight::of(body, body.jump.as_ref()?, at? - place);
            let key = key(&star_system, &file, body);
            (sight.locked, sight.hidden) = flags(chosen, &key, body);
            // The far system starts to load as the traveller comes near.
            if !sight.hidden && sight.from_point.length() <= sight.wake_m * 4.0 {
                sight.far_ready = is_ready(star_system.system(), &body.id);
            }
            Some(sight)
        })
        .collect();

    if world.get::<Jumper>(component).is_none() {
        world.insert(component, Jumper::default());
    }
    // Taken out while the level is changed around it.
    let Some(mut jumper) = world
        .get_mut::<Jumper>(component)
        .map(|mut jumper| std::mem::take(&mut *jumper))
    else {
        return;
    };
    if jumper.origin != origin {
        jumper.origin.clone_from(&origin);
        jumper.jumps.moved();
    }

    let gone = jumper
        .trip
        .as_ref()
        .is_some_and(|trip| !world.is_alive(trip.traveller));
    if gone || (traveller.is_none() && jumper.trip.is_none()) {
        jumper.jumps.drop_all();
        jumper.trip = None;
    } else {
        let far_ready = jumper
            .jumps
            .tunnel()
            .is_some_and(|(point, ..)| is_ready(star_system.system(), point));
        let shown = !sync::objects_of(world, component).is_empty();
        let frame = Frame {
            seconds,
            far_ready,
            shown,
        };
        let events = jumper.jumps.step(&sights, frame);
        for event in events {
            handle(world, &mut jumper, &star_system, owner, traveller, event);
        }
        hold(world, &jumper);
    }
    world.insert(component, jumper);
}

/// Whether the far end of `point` can be shown. Asking starts the reading.
fn is_ready(system: &System, point: &BodyId) -> bool {
    let Some(jump) = system.body(point).and_then(|body| body.jump.as_ref()) else {
        return false;
    };
    library::peek(&jump.to_system_asset)
        .is_some_and(|far| far.body(&jump.to_body).is_some() && models::are_ready(&far))
}

fn handle(
    world: &mut World,
    jumper: &mut Jumper,
    star_system: &StarSystem,
    owner: Entity,
    traveller: Option<Entity>,
    event: Event,
) {
    let component = star_system.component();
    let names = |point: &BodyId| {
        let system = star_system.system();
        let body = system.body(point);
        let far = body
            .and_then(|body| body.jump.as_ref())
            .map(|jump| far_names(&jump.to_system_asset, &jump.to_body))
            .unwrap_or_default();
        Names {
            system: system.name.clone(),
            point: body.map_or_else(String::new, |body| body.name.clone()),
            to_system: far.0,
            to_point: far.1,
        }
    };
    let raise = |jumper: &mut Jumper, name, names: Names, speed| {
        jumper.events.push(Raised {
            name,
            entity: owner,
            system: names.system,
            point: names.point,
            to_system: names.to_system,
            to_point: names.to_point,
            speed,
        });
    };
    match event {
        Event::Woke(point) => raise(jumper, WOKE, names(&point), 0.0),
        Event::Opened(point) => raise(jumper, OPENED, names(&point), 0.0),
        Event::Refused(point) => raise(jumper, REFUSED, names(&point), 0.0),
        Event::Started { point, speed_m_s } => {
            let names = names(&point);
            let names_of_point = names.clone();
            raise(jumper, STARTED, names.clone(), speed_m_s);
            jumper.trip = traveller.and_then(|traveller| {
                trip(world, star_system, &point, traveller, speed_m_s, names)
            });
            if jumper.trip.is_none() {
                let mut events = Vec::new();
                jumper
                    .jumps
                    .fail(point.clone(), Failure::PointGone, &mut events);
                raise(jumper, FAILED, names_of_point, 0.0);
            }
        }
        Event::Swap(point) => {
            let Some(trip) = &mut jumper.trip else {
                return;
            };
            match swap(world, component, owner, star_system, &point, trip) {
                Some(exit) => {
                    trip.swapped = true;
                    jumper.jumps.swapped(exit);
                }
                None => {
                    let names = trip.names.clone();
                    jumper.trip = None;
                    let mut events = Vec::new();
                    jumper.jumps.fail(point, Failure::PointGone, &mut events);
                    tracing::warn!(
                        "the jump through '{}' failed: the far end is gone",
                        names.point
                    );
                    raise(jumper, FAILED, names, 0.0);
                }
            }
        }
        Event::Arrived(_) => {
            if let Some(trip) = jumper.trip.take() {
                release(world, &trip);
                jumper.jumps.moved();
                raise(jumper, ARRIVED, trip.names, trip.exit_speed);
            }
        }
        Event::Failed { point, why } => {
            let names = match jumper.trip.take() {
                Some(trip) => trip.names,
                None => names(&point),
            };
            let why = match why {
                Failure::NotLoaded => "the other system did not load in time",
                Failure::PointGone => "the point is gone",
            };
            tracing::warn!("the jump through '{}' failed: {why}", names.point);
            raise(jumper, FAILED, names, 0.0);
        }
    }
}

/// The colour a system is seen in: its first star's.
fn colour(system: &System) -> [f32; 3] {
    system
        .bodies
        .values()
        .find_map(|body| body.star.as_ref())
        .map_or([0.45, 0.6, 1.0], color::starlight)
}

/// What is kept of a jump while the traveller is in the tunnel.
fn trip(
    world: &World,
    star_system: &StarSystem,
    point: &BodyId,
    traveller: Entity,
    speed_m_s: f64,
    names: Names,
) -> Option<Trip> {
    let jump = star_system.system().body(point)?.jump.as_ref()?;
    let held = place_of(world, traveller)?;
    let axis = world_matrix_of(world, traveller)?
        .transform_vector3(DVec3::NEG_Z)
        .normalize_or(DVec3::NEG_Z);
    let far = library::peek(&jump.to_system_asset);
    let from_colour = colour(star_system.system());
    Some(Trip {
        traveller,
        held,
        exit_speed: speed_m_s.min(jump.exit_speed_m_s.max(0.0)),
        front: axis,
        from_colour,
        to_colour: far.as_deref().map_or(from_colour, colour),
        axis,
        swapped: false,
        names,
    })
}

/// Changes the solar system on `component` to the far one, with the exit point in
/// the middle, and moves the traveller there. Returns the exit point, or `None`
/// if it is not there.
fn swap(
    world: &mut World,
    component: Entity,
    owner: Entity,
    star_system: &StarSystem,
    point: &BodyId,
    trip: &mut Trip,
) -> Option<BodyId> {
    let entry = star_system.system().body(point)?.jump.as_ref()?.clone();
    let far = library::peek(&entry.to_system_asset)?;
    let exit = far.body(&entry.to_body)?;
    let days = star_system.days(world);

    // Which way out: the front of a structure that was given one, or else toward
    // the middle of the system, turned as the point says.
    let middle = far.bodies.values().find(|body| body.parent.is_none());
    let toward_middle = middle
        .and_then(|middle| far.game_position_m(&middle.id, &exit.id, days))
        .unwrap_or(DVec3::ZERO);
    let turned = exit
        .structure
        .as_ref()
        .is_some_and(|structure| structure.facing.is_some());
    let base = if turned {
        far.facing(exit, days, 0.0) * DVec3::NEG_Z
    } else {
        toward_middle
    };
    let (turn, tilt, mouth) = exit
        .jump
        .as_ref()
        .map_or((0.0, 0.0, entry.mouth_m), |jump| {
            (jump.exit_turn_deg, jump.exit_tilt_deg, jump.mouth_m)
        });
    let direction = jump::exit_direction(base, turn, tilt);
    let exit = exit.id.clone();

    // Every body is made anew, even where both files use the same ids.
    sync::clear(world, component);
    {
        let mut chosen = world.get_mut::<StarSystemComponent>(component)?;
        chosen.system_asset = StarSystemPath(entry.to_system_asset.clone());
        chosen.system_id.clone_from(&entry.to_system_id);
        chosen.origin_body = exit.as_str().to_owned();
    }

    // The exit point is now at the solar system's own object.
    let matrix = world_matrix_of(world, owner)?;
    trip.front = matrix
        .transform_vector3(direction)
        .normalize_or(DVec3::NEG_Z);
    let out = mouth.max(1.0) * 0.5 + jump::CLEAR_OF_MOUTH_M;
    trip.held = matrix.transform_point3(DVec3::ZERO) + trip.front * out;
    face(world, trip.traveller, trip.front);
    // The traveller now looks this way, so the tunnel runs this way too, or it is seen from the side.
    trip.axis = trip.front;
    Some(exit)
}

/// Turns `object` so that its front (-Z) points along `front`.
fn face(world: &World, object: Entity, front: DVec3) {
    let Some(mut pose) = world_transform_of(world, object) else {
        return;
    };
    let yaw = (-front.x).atan2(-front.z);
    let pitch = front.y.clamp(-1.0, 1.0).asin();
    let turn = glam::DQuat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0);
    let (y, x, z) = turn.to_euler(EulerRot::YXZ);
    pose.rotation = [x, y, z].map(|angle| angle.to_degrees() as f32);
    set_world_transform(world, object, pose);
}

fn put(world: &World, object: Entity, place: DVec3) {
    if let Some(mut pose) = world_transform_of(world, object) {
        pose.position = place.to_array();
        set_world_transform(world, object, pose);
    }
}

/// Tells the physics body of `object`, if it has one, how fast it goes.
fn set_speed(world: &mut World, object: Entity, velocity: DVec3) {
    let value = serde_json::json!(velocity.as_vec3().to_array());
    // Most travellers without physics have no such component: that is fine.
    let _ = pulsar_world_registry::set_component_property(
        world,
        object,
        RIGID_BODY,
        0,
        "linear_velocity",
        value,
    );
}

/// Keeps the traveller still while it is in the tunnel. It can still look around.
fn hold(world: &mut World, jumper: &Jumper) {
    if let Some(trip) = &jumper.trip {
        put(world, trip.traveller, trip.held);
        set_speed(world, trip.traveller, DVec3::ZERO);
    }
}

/// Lets the traveller go, out of the exit point.
fn release(world: &mut World, trip: &Trip) {
    face(world, trip.traveller, trip.front);
    put(world, trip.traveller, trip.held);
    set_speed(world, trip.traveller, trip.front * trip.exit_speed);
}

/// The events since the last call.
pub fn take_events(world: &mut World) -> Vec<Raised> {
    let jumpers: Vec<Entity> = world
        .query::<&Jumper>()
        .filter(|(_, jumper)| !jumper.events.is_empty())
        .map(|(component, _)| component)
        .collect();
    jumpers
        .into_iter()
        .filter_map(|component| {
            let mut jumper = world.get_mut::<Jumper>(component)?;
            Some(std::mem::take(&mut jumper.events))
        })
        .flatten()
        .collect()
}

/// The tunnel to draw, while a traveller is in one.
pub fn tunnel(world: &World) -> Option<Tunnel> {
    world.query::<&Jumper>().find_map(|(_, jumper)| {
        let trip = jumper.trip.as_ref()?;
        let (_, seconds, total) = jumper.jumps.tunnel()?;
        let fade_in = seconds / FADE_IN_SECONDS;
        let fade_out = (total - seconds) / FADE_OUT_SECONDS;
        // While the far side is not there yet the tunnel stays, however long.
        let waiting = !trip.swapped && seconds > total - FADE_OUT_SECONDS;
        let strength = if waiting {
            1.0
        } else {
            fade_in.min(fade_out).clamp(0.0, 1.0)
        };
        Some(Tunnel {
            strength: strength as f32,
            seconds: seconds as f32,
            progress: (seconds / total).clamp(0.0, 1.0) as f32,
            from: trip.from_colour,
            to: trip.to_colour,
            axis: trip.axis.as_vec3().to_array(),
            keep_near_m: KEEP_NEAR_M,
        })
    })
}
