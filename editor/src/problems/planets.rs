//! What the plugin that makes the ground of planets says about those of the open
//! system. Without that plugin there is nothing to find.

use crate::{gaea, StarSystemEditor};
use editor_task_queue::{TaskDescription, TaskDuration};
use gpui::*;
use orrery_core::{BodyId, System};
use orrery_design::checks::{self, Grounds};
use orrery_design::edits::What;
use orrery_design::planets::{self, Ask};
use std::collections::BTreeMap;
use ui_common::in_task::InTask as _;

#[derive(Default)]
pub(super) struct Planets {
    /// What was last asked.
    asked: BTreeMap<BodyId, Ask>,
    /// The files may be others by now, so the same has to be asked again.
    is_old: bool,
    /// Something was dragged, and nothing asked meanwhile.
    waits: bool,
    grounds: Grounds,
    asking: Option<Task<()>>,
}

impl Planets {
    pub fn grounds(&self) -> &Grounds {
        &self.grounds
    }

    /// The files may be others by now. What was said counts until the new answer.
    pub fn forget(&mut self) {
        self.is_old = true;
    }

    pub fn waits(&self) -> bool {
        self.waits
    }
}

impl StarSystemEditor {
    /// Keeps what stands on the ground on it, when that is higher or lower now. It
    /// is no step to undo: it belongs to the edit that moved the one or the other,
    /// and follows again when that is undone.
    pub(super) fn follow_ground(&mut self, cx: &mut Context<Self>) {
        let about = &self.problems.planets;
        let Some(map) = self.map().cloned().filter(|_| !about.waits) else {
            return;
        };
        let heights = checks::follow(map.borrow().system(), &about.grounds);
        if heights.is_empty() {
            return;
        }
        let set = |system: &mut System| checks::set_heights(system, &heights);
        map.borrow_mut().edit(What::Repair, String::new(), set);
        self.follows_outside();
        self.keep_copy(cx);
        cx.notify();
    }

    /// Asks about the ground in the background, unless it was asked the same the
    /// last time.
    pub(super) fn ask_about_ground(&mut self, system: &System, cx: &mut Context<Self>) {
        let about = &mut self.problems.planets;
        // Not for every step of a drag.
        about.waits = self.held.is_some();
        if about.waits {
            return;
        }
        let asks = planets::asks(system);
        let is_same = asks == about.asked;
        if is_same && !about.is_old {
            return;
        }
        about.is_old = false;
        if !is_same {
            // The old answers are about other places.
            about.grounds = Grounds::default();
            about.asked.clone_from(&asks);
        }
        about.asking = None;
        if asks.is_empty() || !gaea::is_there() {
            about.grounds = Grounds::default();
            return;
        }
        let task = TaskDescription::new("Look at the ground", "orrery", TaskDuration::Short);
        about.asking = Some(cx.in_task(
            task,
            move |_| gaea::grounds(&asks),
            |this, grounds, cx| {
                this.problems.planets.asking = None;
                this.problems.planets.grounds = grounds;
                this.check_again(cx);
            },
        ));
    }
}
