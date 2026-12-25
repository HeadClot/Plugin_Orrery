//! Every change a designer can make, as plain functions on a system. The mouse,
//! the menus and later the inspector all call the same ones.
//!
//! - [`change`]: what an edit changed, for undo and redo.
//! - [`room`]: distances, free orbits and balanced pairs.
//! - [`names`]: names nobody has yet.
//! - [`build`]: making a structure out of a marker.
//! - [`copies`]: duplicate, copy and paste.
//! - [`delete`]: with or without what goes round it.
//! - [`parent`]: moving a body to another parent.
//! - [`pair`]: two bodies round a shared balance point.
//! - [`fill`]: several bodies at once.
//! - [`jump`]: the two ends of a jump point.

pub mod build;
pub mod change;
pub mod copies;
pub mod delete;
pub mod fill;
pub mod jump;
pub mod names;
pub mod pair;
pub mod parent;
pub mod room;
pub mod spread;
pub mod values;

pub use change::{record, Change, What};

use orrery_core::{Body, BodyId, Kind, Random, System};

/// Adds a body that is already round its parent: gives it an id, a free name, a
/// place in the outliner and, for a field, rocks of its own.
pub fn add(system: &mut System, mut body: Body, random: &mut Random) -> BodyId {
    let parent = body.parent.as_ref().and_then(|id| system.body(id));
    // Every planet can have a "Relay", so its planet's name comes first.
    if let Some(parent) = parent.filter(|_| body.kind == Kind::Structure) {
        body.name = format!("{} {}", parent.name, body.name);
    }
    body.name = names::free_name(system, &body.name, &body.kind, parent);
    body.id = system.free_id(random);
    body.order = room::next_order(system);
    if let Some(field) = &mut body.field {
        field.seed = random.next() >> 32;
    }
    let id = body.id.clone();
    system.insert(body);
    id
}
