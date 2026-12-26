//! *Play the look*: a jump point opening, its tunnel and the way out, played in
//! the editor's level without pressing Play. Only the pictures: nothing moves and
//! nothing is swapped.

use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use glam::DVec3;
use orrery_core::jump::{self as rules, OPENING_SECONDS};
use orrery_core::model::Jump;
use orrery_core::{storm, Body, BodyId, System};
use pulsar_scene_model::attachments::enabled_components;
use pulsar_scene_model::hierarchy_transform::world_matrix_of;
use pulsar_scenedb::{Entity, World};

use crate::jump::{self, Jumper, Portal, Tunnel};
use crate::{library, sync, StarSystemComponent};

/// Seconds the point is seen asleep, before it wakes.
const ASLEEP_SECONDS: f64 = 1.5;
/// Seconds from the start until the tunnel.
const OUTSIDE_SECONDS: f64 = 5.0;
/// The tunnel of a long jump is cut to this.
const LONGEST_TUNNEL_SECONDS: f64 = 15.0;
/// How many ball radii from the point the camera watches from.
const AWAY: f64 = 7.0;

struct Run {
    /// The system file, as the level names it.
    asset: String,
    point: BodyId,
    started: Instant,
}

static RUN: Mutex<Option<Run>> = Mutex::new(None);

/// Plays the point `point` of the system file `asset`, wherever a level shows it.
pub fn start(asset: &str, point: BodyId) {
    *RUN.lock().unwrap_or_else(PoisonError::into_inner) = Some(Run {
        asset: asset.to_owned(),
        point,
        started: Instant::now(),
    });
}

/// Where to watch from, and which way to look: on the side the buoys lead in
/// from. `None` when the point is not in this level.
pub fn view(world: &World, component: Entity, point: &BodyId) -> Option<(DVec3, DVec3)> {
    let chosen = world.get::<StarSystemComponent>(component)?;
    let system = library::peek(&chosen.system_asset)?;
    let body = system.body(point)?;
    let ball_m = body.jump.as_ref()?.mouth_m.max(1.0) * 0.5;
    let (centre, front) = place(world, component, &system, body)?;
    Some((centre + front * ball_m * AWAY, -front))
}

/// The point's middle and the way ships come out of it, in the level.
fn place(world: &World, component: Entity, system: &System, body: &Body) -> Option<(DVec3, DVec3)> {
    let object = *sync::objects_of(world, component).get(&body.id)?;
    let centre = world_matrix_of(world, object)?.transform_point3(DVec3::ZERO);
    let turned = body
        .jump
        .as_ref()
        .map_or((0.0, 0.0), |jump| (jump.exit_turn_deg, jump.exit_tilt_deg));
    let front = jump::way_out(system, body, 0.0, turned);
    Some((centre, front.normalize_or(DVec3::NEG_Z)))
}

/// What is played now in `world`: the component, its system and the seconds so
/// far. Never a running game, which has jumps of its own.
fn played(world: &World) -> Option<(Entity, std::sync::Arc<System>, BodyId, f64, bool)> {
    let run = RUN.lock().unwrap_or_else(PoisonError::into_inner);
    let run = run.as_ref()?;
    let seconds = run.started.elapsed().as_secs_f64();
    let (component, _, chosen) = enabled_components::<StarSystemComponent>(world)
        .find(|(_, _, chosen)| chosen.system_asset.to_string() == run.asset)?;
    if world.get::<Jumper>(component).is_some() {
        return None;
    }
    let calm = chosen.calm_jumps;
    let system = library::peek(&chosen.system_asset)?;
    Some((component, system, run.point.clone(), seconds, calm))
}

fn tunnel_seconds(jump: &Jump) -> f64 {
    jump.tunnel_seconds
        .clamp(rules::LEAST_TUNNEL_SECONDS, LONGEST_TUNNEL_SECONDS)
}

/// The point seen from outside, in the first part of the play.
pub fn portal(world: &World) -> Option<Portal> {
    let (component, system, point, seconds, calm) = played(world)?;
    if seconds >= OUTSIDE_SECONDS {
        return None;
    }
    let body = system.body(&point)?;
    let entry = body.jump.as_ref()?;
    let (centre, front) = place(world, component, &system, body)?;
    let chosen = world.get::<StarSystemComponent>(component)?;
    let (unstable, shut) = if entry.unstable {
        (
            0.3 + 0.7 * entry.instability / 100.0,
            storm::shut_look(seconds, entry.open_seconds, entry.shut_seconds),
        )
    } else {
        (0.0, 0.0)
    };
    Some(Portal {
        centre: centre.to_array(),
        ball_m: (entry.mouth_m.max(1.0) * 0.5) as f32,
        colour: jump::point_colour(&system, &point),
        seconds: seconds as f32,
        woken: ((seconds - ASLEEP_SECONDS) / OPENING_SECONDS).clamp(0.0, 1.0) as f32,
        strength: 1.0,
        veil: 0.0,
        cloud: entry.cloud_scale.max(0.0) as f32,
        opening: entry.opening,
        front: front.as_vec3().to_array(),
        buoys: entry.buoys.min(Jump::MOST_BUOYS),
        calm,
        quality: chosen.jump_quality,
        unstable: unstable as f32,
        shut: shut as f32,
        strike: -1.0,
        strike_seed: 0.0,
    })
}

/// The ride through the tunnel, which follows.
pub fn tunnel(world: &World) -> Option<Tunnel> {
    let (component, system, point, seconds, calm) = played(world)?;
    let body = system.body(&point)?;
    let entry = body.jump.as_ref()?;
    let total = tunnel_seconds(entry);
    let seconds = seconds - OUTSIDE_SECONDS;
    if !(0.0..total).contains(&seconds) {
        return None;
    }
    let (_, front) = place(world, component, &system, body)?;
    let far = library::peek(&entry.to_system_asset);
    let to = far.as_ref().map_or_else(
        || jump::point_colour(&system, &point),
        |far| jump::point_colour(far, &entry.to_body),
    );
    let lead = rules::SWAP_LEAD_SECONDS.min(total * 0.5);
    let (opening, _) = rules::way_out(total - seconds, lead, false);
    let chosen = world.get::<StarSystemComponent>(component)?;
    let fade = (seconds / jump::FADE_IN_SECONDS)
        .min((total - seconds) / jump::FADE_OUT_SECONDS)
        .clamp(0.0, 1.0);
    Some(Tunnel {
        strength: fade as f32,
        seconds: seconds as f32,
        progress: (seconds / total).clamp(0.0, 1.0) as f32,
        from: jump::point_colour(&system, &point),
        to,
        axis: (-front).as_vec3().to_array(),
        keep_near_m: jump::KEEP_NEAR_M,
        opening: opening as f32,
        clear: 0.0,
        zap: if entry.unstable {
            (0.3 + 0.7 * entry.instability / 100.0) as f32
        } else {
            0.0
        },
        hurt: 0.0,
        ship: [0.0, 0.0],
        hazards: [[0.0; 8]; storm::MOST_HAZARDS],
        hazard_count: 0,
        calm,
        quality: chosen.jump_quality,
    })
}
