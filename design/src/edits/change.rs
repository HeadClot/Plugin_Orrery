//! What an edit changed: enough to undo it exactly, and to do it again.

use orrery_core::{Body, BodyId, System};
use std::collections::{BTreeMap, BTreeSet};

/// The kind of an edit, for "Undo ..." in the menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Add,
    Move,
    Reshape,
    Tilt,
    Turn,
    Duplicate,
    Paste,
    Delete,
    Reparent,
    Fill,
    Pair,
    /// Changed where a jump point leads.
    Jump,
    Lock,
    /// Made a structure out of a marker.
    Build,
    Hide,
    /// Set or took away one of the designer's own values.
    OwnValue,
    /// Put right what a check found.
    Repair,
    /// Accepted a warning, or took that back.
    Intend,
    Generate,
    /// An assistant changed several values, or the parent.
    Assist,
    /// Locked a value against Generate, or unlocked it.
    LockValue,
    /// Put a model's middle at the body's.
    Centre,
    /// Swapped everything for a starting point.
    Start,
    /// Chose on the simple page. The key is that of the choice.
    Simple(&'static str),
    /// Changed the field with this key.
    Value(&'static str),
    /// Took over the file as it is on the disk.
    Load,
    /// Took over the copy that was kept when the editor closed unexpectedly.
    Restore,
}

/// One step to undo. It holds only the bodies that changed, before and after.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub what: What,
    /// The body it was done to. Empty when there were several.
    pub name: String,
    bodies: Vec<Swap>,
    /// The system without its bodies, when its own settings changed.
    settings: Option<Box<(System, System)>>,
}

/// One body. `None` where it was not there.
#[derive(Clone, Debug, PartialEq)]
struct Swap {
    id: BodyId,
    before: Option<Body>,
    after: Option<Body>,
}

impl Change {
    /// How `after` differs from `before`. `None` when it does not.
    pub fn between(
        what: What,
        name: impl Into<String>,
        before: &System,
        after: &System,
    ) -> Option<Self> {
        let ids: BTreeSet<&BodyId> = before.bodies.keys().chain(after.bodies.keys()).collect();
        let bodies: Vec<Swap> = ids
            .into_iter()
            .filter(|id| before.body(id) != after.body(id))
            .map(|id| Swap {
                id: id.clone(),
                before: before.body(id).cloned(),
                after: after.body(id).cloned(),
            })
            .collect();
        let settings = (settings(before), settings(after));
        let settings = (settings.0 != settings.1).then(|| Box::new(settings));
        (!bodies.is_empty() || settings.is_some()).then(|| Self {
            what,
            name: name.into(),
            bodies,
            settings,
        })
    }

    /// Takes in a change that followed this one, when both set the same value of the
    /// same bodies: dragging through a colour is one step.
    pub fn absorb(&mut self, next: &Self) -> bool {
        let same = matches!(self.what, What::Value(_))
            && self.what == next.what
            && self.settings.is_none()
            && next.settings.is_none()
            && self.bodies.len() == next.bodies.len();
        let mut both = self.bodies.iter().zip(&next.bodies);
        if !same || !both.all(|(ours, theirs)| ours.id == theirs.id) {
            return false;
        }
        for (ours, theirs) in self.bodies.iter_mut().zip(&next.bodies) {
            ours.after.clone_from(&theirs.after);
        }
        true
    }

    /// Puts everything back as it was before.
    pub fn undo(&self, system: &mut System) {
        for swap in &self.bodies {
            put(system, &swap.id, swap.before.as_ref());
        }
        if let Some(settings) = &self.settings {
            set_settings(system, &settings.0);
        }
    }

    /// Does it again.
    pub fn redo(&self, system: &mut System) {
        for swap in &self.bodies {
            put(system, &swap.id, swap.after.as_ref());
        }
        if let Some(settings) = &self.settings {
            set_settings(system, &settings.1);
        }
    }
}

/// Runs an edit and reports what it changed.
pub fn record<R>(
    system: &mut System,
    what: What,
    name: impl Into<String>,
    edit: impl FnOnce(&mut System) -> R,
) -> (R, Option<Change>) {
    let before = system.clone();
    let result = edit(system);
    let change = Change::between(what, name, &before, system);
    (result, change)
}

fn put(system: &mut System, id: &BodyId, body: Option<&Body>) {
    match body {
        Some(body) => system.insert(body.clone()),
        None => {
            system.bodies.remove(id);
        }
    }
}

/// Everything a system holds besides its bodies.
fn settings(system: &System) -> System {
    System {
        format: system.format,
        // Never part of undo: a file keeps the id it has.
        id: String::new(),
        name: system.name.clone(),
        epoch: system.epoch.clone(),
        size_scale: system.size_scale,
        distance_scale: system.distance_scale,
        cruise_speed_km_s: system.cruise_speed_km_s,
        bodies: BTreeMap::new(),
        other: system.other.clone(),
    }
}

fn set_settings(system: &mut System, settings: &System) {
    let bodies = std::mem::take(&mut system.bodies);
    let id = std::mem::take(&mut system.id);
    *system = System {
        bodies,
        id,
        ..settings.clone()
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_gives_back_the_exact_file_and_redo_the_edit() {
        let text = include_str!("../../../samples/halcyon.starsystem");
        let start = orrery_core::from_text(text).unwrap().system;
        let mut system = start.clone();
        let gone = system.bodies.keys().next().unwrap().clone();
        let ((), change) = record(&mut system, What::Delete, "", |system| {
            system.bodies.remove(&gone);
            system.cruise_speed_km_s = 1.0;
            for body in system.bodies.values_mut() {
                body.notes.push('!');
            }
        });
        let (change, end) = (change.unwrap(), system.clone());
        change.undo(&mut system);
        let as_text = |system: &System| orrery_core::to_text(system).unwrap();
        assert_eq!(as_text(&system), as_text(&start));
        change.redo(&mut system);
        assert_eq!(system, end);
    }

    #[test]
    fn an_edit_that_changes_nothing_is_no_step() {
        let mut system = System::with_one_star("One", BodyId::new("star0000"));
        assert_eq!(record(&mut system, What::Move, "", |_| ()).1, None);
    }
}
