//! Every change a designer can make, as plain functions on a system. The mouse,
//! the menus and later the inspector all call the same ones.
//!
//! - [`change`]: what an edit changed, for undo and redo.
//! - [`room`]: distances, free orbits and balanced pairs.
//! - [`names`]: names nobody has yet.
//! - [`copies`]: duplicate, copy and paste.
//! - [`delete`]: with or without what goes round it.
//! - [`parent`]: moving a body to another parent.
//! - [`pair`]: two bodies round a shared balance point.
//! - [`fill`]: several bodies at once.

pub mod change;
pub mod copies;
pub mod delete;
pub mod fill;
pub mod names;
pub mod pair;
pub mod parent;
pub mod room;

pub use change::{record, Change, What};

use orrery_core::{Body, BodyId, Random, System};

/// Adds a body that is already round its parent: gives it an id, a free name, a
/// place in the outliner and, for a field, rocks of its own.
pub fn add(system: &mut System, mut body: Body, random: &mut Random) -> BodyId {
    let parent = body.parent.as_ref().and_then(|id| system.body(id));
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
