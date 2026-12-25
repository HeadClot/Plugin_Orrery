//! The questions of [`crate::ask`] for scripts and Blueprints: `orrery::...`.
//!
//! Each gives one value, because a Blueprint node of a plugin has one output.
//! For a body that is not there that value is zero or empty; "Has Body" tells
//! the difference. Places are `DVec3`: a `Vec3` has too few digits for a solar
//! system, and would be off by hundreds of kilometres far out.

use glam::DVec3;
use orrery_core::Body;
use pulsar_scenedb::Entity;
use pulsar_script_vm::{Host, NativeBuilder, NativeFn, Obj};

use crate::ask::StarSystem;

/// What the names of the functions start with.
pub const NAMESPACE: &str = "orrery";

pub fn all() -> Vec<NativeFn> {
    vec![
        has_body(),
        day(),
        position(),
        velocity(),
        parent(),
        number(),
        object(),
        center_on(),
    ]
}

fn node(name: &str, title: &str, doc: &str) -> NativeBuilder {
    NativeFn::builder(name)
        .doc(doc)
        .attr("category", "Solar System")
        .attr("display_name", title)
}

/// Asks `question` about the body `name` of the solar system on `object`.
fn about<T>(
    host: &Host,
    object: Entity,
    name: &str,
    question: impl FnOnce(&Host, &StarSystem, &Body) -> Option<T>,
) -> Option<T> {
    let star_system = StarSystem::on(host.world(), object)?;
    let body = star_system.body(name)?;
    question(host, &star_system, body)
}

fn has_body() -> NativeFn {
    node(
        "orrery::has_body",
        "Has Body",
        "Whether the solar system on `system` has a body with the name or id `body`.",
    )
    .params(["system", "body"])
    .side_effect_free()
    .build(|host: &mut Host, system: Entity, body: String| {
        about(host, system, &body, |_, _, _| Some(())).is_some()
    })
}

fn day() -> NativeFn {
    node(
        "orrery::day",
        "Current Day",
        "How many days after time zero it is in the solar system on `system`. \
         Give this to Body Position for where a body is now.",
    )
    .params(["system"])
    .side_effect_free()
    .build(|host: &mut Host, system: Entity| {
        StarSystem::on(host.world(), system).map_or(0.0, |found| found.days(host.world()))
    })
}

fn position() -> NativeFn {
    node(
        "orrery::position",
        "Body Position",
        "Where `body` (its name or id) of the solar system on `system` is in the \
         level, in metres, `days` after time zero.",
    )
    .params(["system", "body", "days"])
    .side_effect_free()
    .build(|host: &mut Host, system: Entity, body: String, days: f64| {
        let place = about(host, system, &body, |host, star_system, body| {
            star_system.world_position_m(host.world(), body, days)
        });
        Obj(place.unwrap_or(DVec3::ZERO))
    })
}

fn velocity() -> NativeFn {
    node(
        "orrery::velocity",
        "Body Velocity",
        "How fast `body` moves past the body in the middle, in metres per second, \
         `days` after time zero.",
    )
    .params(["system", "body", "days"])
    .side_effect_free()
    .build(|host: &mut Host, system: Entity, body: String, days: f64| {
        let speed = about(host, system, &body, |_, star_system, body| {
            star_system.velocity_m_s(body, days)
        });
        Obj(speed.unwrap_or(DVec3::ZERO))
    })
}

fn parent() -> NativeFn {
    node(
        "orrery::parent",
        "Body Parent",
        "The name of the body that `body` goes round. Empty for the middle of the \
         system.",
    )
    .params(["system", "body"])
    .side_effect_free()
    .build(|host: &mut Host, system: Entity, body: String| {
        about(host, system, &body, |_, star_system, body| {
            Some(star_system.parent(body)?.name.clone())
        })
        .unwrap_or_default()
    })
}

fn number() -> NativeFn {
    node(
        "orrery::number",
        "Body Number",
        "A number of `body`: radius_km, game_radius_m, mass_kg, gravity_g, \
         orbit_days, distance_km, day_seconds, axial_tilt_deg, pressure_bar, \
         temperature_k or brightness_suns. 0 if it has no such number.",
    )
    .params(["system", "body", "name"])
    .side_effect_free()
    .build(
        |host: &mut Host, system: Entity, body: String, name: String| {
            about(host, system, &body, |_, star_system, body| {
                star_system.number(body, &name)
            })
            .unwrap_or_default()
        },
    )
}

fn object() -> NativeFn {
    node(
        "orrery::object",
        "Body Object",
        "The object of `body` in the level. None until the solar system is loaded.",
    )
    .params(["system", "body"])
    .side_effect_free()
    .build(|host: &mut Host, system: Entity, body: String| {
        about(host, system, &body, |host, star_system, body| {
            star_system.object(host.world(), body)
        })
        .unwrap_or(Entity::DANGLING)
    })
}

fn center_on() -> NativeFn {
    node(
        "orrery::center_on",
        "Center On Body",
        "Put `body` in the middle and everything else around it. Do this when the \
         player reaches another planet, so that what is near stays exact. False if \
         there is no such body.",
    )
    .params(["system", "body"])
    .build(|host: &mut Host, system: Entity, body: String| {
        host.world_mut()
            .is_ok_and(|world| StarSystem::center_on(world, system, &body))
    })
}
