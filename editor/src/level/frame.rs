//! Where the camera goes to look at a body.

use super::upwards;
use glam::DVec3;
use orrery_component::sync::BodyObject;
use orrery_component::StarSystemComponent;
use pulsar_scene_model::attachments::enabled_components_of;
use pulsar_scene_model::hierarchy_transform::world_transform_of;
use pulsar_scenedb::{Entity, World};

/// How many radii from its middle a body is looked at.
const AWAY: f64 = 4.0;
/// Metres. Bodies that show no sphere are looked at as if they had this radius.
const NO_BALL: f64 = 100.0;

/// The camera's place and direction to see all of a body: what the level
/// editor's Focus does for the objects of a solar system. Without this it stops
/// eight metres from the middle, which is inside a planet.
pub fn frame(
    world: &World,
    object: Entity,
    _eye: DVec3,
    forward: DVec3,
) -> Option<Result<(DVec3, DVec3), String>> {
    // Only for the body, or the sphere right under it: what a designer linked to
    // a planet is framed as anything else.
    let body = body_of(world, object).or_else(|| middle_body(world, object))?;
    Some(Ok(from(world, body, forward)?))
}

/// The same, seen from the side that its star lights.
pub(super) fn lit_view(world: &World, body: Entity) -> Option<(DVec3, DVec3)> {
    let place = place(world, body)?;
    let star = world
        .query::<&BodyObject>()
        .filter(|(object, made)| *object != body && made.body.look.light.is_some())
        .filter_map(|(object, _)| self::place(world, object))
        .min_by(|a, b| a.distance(place).total_cmp(&b.distance(place)));
    let light = star.map_or(DVec3::NEG_Z, |star| {
        (place - star).normalize_or(DVec3::NEG_Z)
    });
    let side = light.cross(DVec3::Y).normalize_or(DVec3::X);
    // A little to the side and from above, so that it looks round.
    let forward = (light + side * 0.6 - DVec3::Y * 0.25).normalize();
    from(world, body, forward)
}

fn from(world: &World, body: Entity, forward: DVec3) -> Option<(DVec3, DVec3)> {
    let ball = world.get::<BodyObject>(body)?.body.look.ball.as_ref();
    let radius = ball.map_or(NO_BALL, |ball| f64::from(ball.radius_m));
    Some((place(world, body)? - forward * radius * AWAY, forward))
}

fn place(world: &World, object: Entity) -> Option<DVec3> {
    world_transform_of(world, object).map(|pose| DVec3::from_array(pose.position))
}

/// The body that `object` is, or is the sphere of.
fn body_of(world: &World, object: Entity) -> Option<Entity> {
    upwards(world, object)
        .take(2)
        .find(|object| world.get::<BodyObject>(*object).is_some())
}

/// For the system's own object: the body nearest to it.
pub(super) fn middle_body(world: &World, object: Entity) -> Option<Entity> {
    let systems = enabled_components_of::<StarSystemComponent>(world, object);
    let (component, _) = systems.into_iter().next()?;
    let away = |made: &BodyObject| DVec3::from_array(made.body.place).length();
    world
        .query::<&BodyObject>()
        .filter(|(_, made)| made.system == component)
        .min_by(|(_, a), (_, b)| away(a).total_cmp(&away(b)))
        .map(|(object, _)| object)
}
