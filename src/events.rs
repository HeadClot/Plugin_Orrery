//! What scripts and Blueprints hear from jump points: `On Jump Arrived` and the
//! others. Each is raised on the object with the solar system, and for the whole
//! game.

use engine_backend::scene::game_hooks::ScriptVariableResolver;
use orrery_component::jump;
use pulsar_events::gamma::{Channel, DynValue, EventDescriptor, FieldType};
use pulsar_events::EventHub;
use pulsar_scenedb::World;
use pulsar_world_registry::pulsar_script_vm::{EventDecl, EventField, Type};
use pulsar_world_registry::ComponentEventRegistration;

/// Every jump event has these, in this order: the object with the solar system,
/// the system and point left from, those led to, and a speed in metres per
/// second (in for "started", out for "arrived").
const FIELDS: [(&str, FieldType); 6] = [
    ("entity", FieldType::U64),
    ("system", FieldType::Str),
    ("point", FieldType::Str),
    ("to_system", FieldType::Str),
    ("to_point", FieldType::Str),
    ("speed", FieldType::F64),
];

fn descriptor(name: &'static str) -> EventDescriptor {
    EventDescriptor::dynamic(name, FIELDS)
}

fn declaration(name: &str) -> EventDecl {
    EventDecl {
        name: name.to_owned(),
        fields: FIELDS
            .iter()
            .map(|(name, ty)| {
                let ty = match ty {
                    FieldType::U64 => Type::Entity,
                    FieldType::F64 => Type::Float,
                    _ => Type::Str,
                };
                EventField::new(*name, ty)
            })
            .collect(),
    }
}

/// Offers an event to scripts as one of the solar system component's.
macro_rules! offer {
    ($($event:expr),* $(,)?) => {$(
        inventory::submit! {
            ComponentEventRegistration {
                class_name: orrery_component::component::CLASS_NAME,
                descriptor: || descriptor($event),
                declaration: || declaration($event),
            }
        }
    )*};
}

offer![
    jump::WOKE,
    jump::OPENED,
    jump::STARTED,
    jump::ARRIVED,
    jump::REFUSED,
    jump::FAILED,
];

/// Raises what the jump points did in this frame.
pub(crate) fn publish(world: &mut World, hub: &EventHub, _: ScriptVariableResolver) {
    for raised in jump::take_events(world) {
        let entity = raised.entity.bits();
        for channel in [Channel::Entity(entity), Channel::Global] {
            let fields = vec![
                DynValue::U64(entity),
                DynValue::Str(raised.system.clone()),
                DynValue::Str(raised.point.clone()),
                DynValue::Str(raised.to_system.clone()),
                DynValue::Str(raised.to_point.clone()),
                DynValue::F64(raised.speed),
            ];
            if let Err(error) = hub.publish_named(channel, raised.name, fields) {
                tracing::warn!(event = raised.name, %error, "jump event was refused");
            }
        }
    }
}
