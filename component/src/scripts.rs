//! The questions of [`crate::ask`] for scripts and Blueprints: `orrery::...`.
//!
//! Each gives one value, because a Blueprint node of a plugin has one output.
//! For a body that is not there that value is zero or empty; "Has Body" tells
//! the difference. Places are `DVec3`: a `Vec3` has too few digits for a solar
//! system, and would be off by hundreds of kilometres far out.

use glam::DVec3;
use orrery_core::{Body, OwnValue};
use pulsar_scenedb::Entity;
use pulsar_script_vm::{Host, NativeBuilder, NativeFn, Obj};

use crate::ask::StarSystem;
use crate::{galaxy, jump};

/// What the names of the functions start with.
pub const NAMESPACE: &str = "orrery";

pub fn all() -> Vec<NativeFn> {
    vec![
        has_body(),
        day(),
        position(),
        velocity(),
        front(),
        type_name(),
        parent(),
        number(),
        own_number(),
        own_text(),
        own_flag(),
        object(),
        center_on(),
        jump_point_count(),
        jump_point(),
        jump_state(),
        jump_destination(),
        jump_destination_point(),
        jump_distance(),
        lock_jump(),
        reveal_jump(),
        jump_now(),
        cancel_jump(),
        set_traveller(),
        jump_open(),
        jump_changes_in(),
        steer_in_tunnel(),
        set_jump_damage(),
        system_place(),
        system_is_placed(),
        system_distance(),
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

/// The designer's own value `name` of a body, as `read` takes it.
fn own_value<T>(
    host: &Host,
    object: Entity,
    body: &str,
    name: &str,
    read: impl FnOnce(&OwnValue) -> Option<T>,
) -> Option<T> {
    about(host, object, body, |_, star_system, body| {
        star_system.own(body, name).and_then(read)
    })
}

fn own_number() -> NativeFn {
    node(
        "orrery::own_number",
        "Own Number",
        "Your own number `name` of `body`, or `otherwise` if it has no number by that name.",
    )
    .params(["system", "body", "name", "otherwise"])
    .side_effect_free()
    .build(
        |host: &mut Host, system: Entity, body: String, name: String, otherwise: f64| {
            own_value(host, system, &body, &name, |value| match value {
                OwnValue::Number(number) => Some(*number),
                _ => None,
            })
            .unwrap_or(otherwise)
        },
    )
}

fn own_text() -> NativeFn {
    node(
        "orrery::own_text",
        "Own Text",
        "Your own text `name` of `body`, or `otherwise` if it has no text by that name.",
    )
    .params(["system", "body", "name", "otherwise"])
    .side_effect_free()
    .build(
        |host: &mut Host, system: Entity, body: String, name: String, otherwise: String| {
            own_value(host, system, &body, &name, |value| match value {
                OwnValue::Text(text) => Some(text.clone()),
                _ => None,
            })
            .unwrap_or(otherwise)
        },
    )
}

fn own_flag() -> NativeFn {
    node(
        "orrery::own_flag",
        "Own Yes or No",
        "Your own yes or no `name` of `body`, or `otherwise` if it has none by that name.",
    )
    .params(["system", "body", "name", "otherwise"])
    .side_effect_free()
    .build(
        |host: &mut Host, system: Entity, body: String, name: String, otherwise: bool| {
            own_value(host, system, &body, &name, |value| match value {
                OwnValue::Flag(on) => Some(*on),
                _ => None,
            })
            .unwrap_or(otherwise)
        },
    )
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

fn front() -> NativeFn {
    node(
        "orrery::front",
        "Body Front",
        "Which way the front of the structure `body` points in the level now, as a \
         direction one metre long. Zero if there is no such body.",
    )
    .params(["system", "body"])
    .side_effect_free()
    .build(|host: &mut Host, system: Entity, body: String| {
        let front = about(host, system, &body, |host, star_system, body| {
            star_system.front(host.world(), body)
        });
        Obj(front.unwrap_or(DVec3::ZERO))
    })
}

fn type_name() -> NativeFn {
    node(
        "orrery::type_name",
        "Body Type Name",
        "Your own word for what `body` is, such as Shipyard. Empty if it has none.",
    )
    .params(["system", "body"])
    .side_effect_free()
    .build(|host: &mut Host, system: Entity, body: String| {
        about(host, system, &body, |_, _, body| body.type_name.clone()).unwrap_or_default()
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
         orbit_days, distance_km, day_seconds, axial_tilt_deg, longest_side_m, \
         pressure_bar, temperature_k or brightness_suns. 0 if it has no such number.",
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

fn jump_point_count() -> NativeFn {
    node(
        "orrery::jump_point_count",
        "Jump Point Count",
        "How many linked jump points the solar system on `system` has now. Hidden \
         points are not counted until they are revealed.",
    )
    .params(["system"])
    .side_effect_free()
    .build(|host: &mut Host, system: Entity| jump::listed_points(host.world(), system).len() as i64)
}

fn jump_point() -> NativeFn {
    node(
        "orrery::jump_point",
        "Jump Point",
        "The name of a linked jump point: the first has `index` 0. Empty if there \
         is none with that number. Hidden points are left out until they are \
         revealed.",
    )
    .params(["system", "index"])
    .side_effect_free()
    .build(|host: &mut Host, system: Entity, index: i64| {
        usize::try_from(index)
            .ok()
            .and_then(|index| {
                jump::listed_points(host.world(), system)
                    .into_iter()
                    .nth(index)
            })
            .unwrap_or_default()
    })
}

fn jump_state() -> NativeFn {
    node(
        "orrery::jump_state",
        "Jump Point State",
        "What the jump point `point` is doing: hidden, closed, waiting, opening, \
         open, in use or arriving. Empty if it is not a linked jump point.",
    )
    .params(["system", "point"])
    .side_effect_free()
    .build(|host: &mut Host, system: Entity, point: String| {
        jump::state(host.world(), system, &point)
            .map_or_else(String::new, |state| state.name().to_owned())
    })
}

fn jump_destination() -> NativeFn {
    node(
        "orrery::jump_destination",
        "Jump Destination",
        "The name of the solar system the jump point `point` leads to.",
    )
    .params(["system", "point"])
    .side_effect_free()
    .build(|host: &mut Host, system: Entity, point: String| {
        jump::destination(host.world(), system, &point)
            .map(|(far, _)| far)
            .unwrap_or_default()
    })
}

fn jump_destination_point() -> NativeFn {
    node(
        "orrery::jump_destination_point",
        "Jump Destination Point",
        "The name of the point that `point` comes out at. Empty until the other \
         system has been read, which starts when this is first asked.",
    )
    .params(["system", "point"])
    .side_effect_free()
    .build(|host: &mut Host, system: Entity, point: String| {
        jump::destination(host.world(), system, &point)
            .map(|(_, far)| far)
            .unwrap_or_default()
    })
}

fn jump_distance() -> NativeFn {
    node(
        "orrery::jump_distance",
        "Jump Point Distance",
        "Metres from the traveller to the jump point `point`. 0 if there is no \
         such point or no traveller. For where it is, use Body Position.",
    )
    .params(["system", "point"])
    .side_effect_free()
    .build(|host: &mut Host, system: Entity, point: String| {
        jump::distance_m(host.world(), system, &point).unwrap_or_default()
    })
}

fn lock_jump() -> NativeFn {
    node(
        "orrery::lock_jump",
        "Lock Jump Point",
        "Locks (`locked` yes) or unlocks the jump point `point`. A locked point \
         refuses whoever flies in. Saved games keep it.",
    )
    .params(["system", "point", "locked"])
    .build(
        |host: &mut Host, system: Entity, point: String, locked: bool| {
            host.world_mut()
                .is_ok_and(|world| jump::set_locked(world, system, &point, locked))
        },
    )
}

fn reveal_jump() -> NativeFn {
    node(
        "orrery::reveal_jump",
        "Reveal Jump Point",
        "Makes a jump point that was hidden at first work from now on.",
    )
    .params(["system", "point"])
    .build(|host: &mut Host, system: Entity, point: String| {
        host.world_mut()
            .is_ok_and(|world| jump::reveal(world, system, &point))
    })
}

fn jump_now() -> NativeFn {
    node(
        "orrery::jump",
        "Jump",
        "Starts the jump through `point`, for a point that asks first: it has to \
         be open, with the traveller in its mouth. No if it cannot start.",
    )
    .params(["system", "point"])
    .build(|host: &mut Host, system: Entity, point: String| {
        host.world_mut()
            .is_ok_and(|world| jump::start(world, system, &point))
    })
}

fn cancel_jump() -> NativeFn {
    node(
        "orrery::cancel_jump",
        "Cancel Jump",
        "Stops the jump point that is opening. It opens again once the traveller \
         has been away. No if none was.",
    )
    .params(["system"])
    .build(|host: &mut Host, system: Entity| {
        host.world_mut()
            .is_ok_and(|world| jump::cancel(world, system))
    })
}

fn jump_open() -> NativeFn {
    node(
        "orrery::jump_open",
        "Jump Point Is Open",
        "Whether an unstable point is open. A stable one always is.",
    )
    .params(["system", "point"])
    .build(|host: &mut Host, system: Entity, point: String| {
        host.world_mut()
            .ok()
            .and_then(|world| jump::open_for(world, system, &point))
            .is_some_and(|(open, _)| open)
    })
}

fn jump_changes_in() -> NativeFn {
    node(
        "orrery::jump_changes_in",
        "Jump Point Changes In",
        "Seconds until an unstable point opens or shuts. 0 for a stable one.",
    )
    .params(["system", "point"])
    .build(|host: &mut Host, system: Entity, point: String| {
        host.world_mut()
            .ok()
            .and_then(|world| jump::open_for(world, system, &point))
            .map_or(0.0, |(_, seconds)| seconds)
    })
}

fn steer_in_tunnel() -> NativeFn {
    node(
        "orrery::steer_in_tunnel",
        "Steer In Tunnel",
        "Moves the traveller across an unstable tunnel, `right` and `up` from -1 \
         to 1, to get out of the way. Without it, looking steers.",
    )
    .params(["system", "right", "up"])
    .build(|host: &mut Host, system: Entity, right: f64, up: f64| {
        host.world_mut()
            .is_ok_and(|world| jump::steer(world, system, right, up))
    })
}

fn set_jump_damage() -> NativeFn {
    node(
        "orrery::set_jump_damage",
        "Set Jump Damage",
        "Turns the damage of hits in unstable tunnels on or off. The hits are \
         still told, with no damage.",
    )
    .params(["system", "on"])
    .build(|host: &mut Host, system: Entity, on: bool| {
        host.world_mut()
            .is_ok_and(|world| jump::set_damage(world, system, on))
    })
}

fn set_traveller() -> NativeFn {
    node(
        "orrery::set_traveller",
        "Set Traveller",
        "Makes `object` the one the jump points watch and take through, in place \
         of the object the player possesses.",
    )
    .params(["system", "object"])
    .build(|host: &mut Host, system: Entity, object: Entity| {
        host.world_mut()
            .is_ok_and(|world| jump::set_traveller(world, system, object))
    })
}

fn system_place() -> NativeFn {
    node(
        "orrery::system_place",
        "Get Star System Place",
        "Where the solar system of the file `system_file` is in the galaxy, in light \
         years. Zero if it has no place: ask Is Star System Placed.",
    )
    .params(["system_file"])
    .side_effect_free()
    .build(|_: &mut Host, system_file: String| {
        Obj(galaxy::place(&system_file).map_or(DVec3::ZERO, DVec3::from_array))
    })
}

fn system_is_placed() -> NativeFn {
    node(
        "orrery::system_is_placed",
        "Is Star System Placed",
        "Whether the solar system of the file `system_file` has a place in the galaxy.",
    )
    .params(["system_file"])
    .side_effect_free()
    .build(|_: &mut Host, system_file: String| galaxy::place(&system_file).is_some())
}

fn system_distance() -> NativeFn {
    node(
        "orrery::system_distance",
        "Get Distance Between Systems",
        "Light years between the solar systems of two files. -1 if one of them has \
         no place in the galaxy.",
    )
    .params(["from_file", "to_file"])
    .side_effect_free()
    .build(|_: &mut Host, from_file: String, to_file: String| {
        galaxy::distance_ly(&from_file, &to_file).unwrap_or(-1.0)
    })
}
