//! What the tab can do to the system: each is one step to undo.

use crate::cards::{delete::DeleteCard, Card};
use crate::linking;
use crate::pointer::Command;
use crate::speak::{self, Step};
use crate::StarSystemEditor;
use editor_task_queue::{TaskDescription, TaskDuration};
use gpui::*;
use orrery_core::{BodyId, Random, System};
use orrery_design::edits::jump::can_link;
use orrery_design::edits::parent::{may_reparent, reparent, Keep};
use orrery_design::edits::{self, copies, delete, room, What};
use orrery_design::grab::{self, Landing};
use orrery_design::presets::Preset;
use plugin_editor_api::undo::lock;
use rust_i18n::t;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ui_common::in_task::InTask as _;

/// How long a message stays.
const MESSAGE: Duration = Duration::from_secs(6);

/// Something for the designer to know, shown at the bottom of the map.
pub(crate) struct Message {
    pub text: String,
    /// Takes it away again.
    _timer: Task<()>,
}

/// Random numbers for new ids and belts. No two runs give the same.
pub(crate) fn new_random() -> Random {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    Random::new(now.map_or(0, |time| time.as_nanos() as u64))
}

impl StarSystemEditor {
    /// Shows a line of text for a while.
    pub(crate) fn say(&mut self, text: String, cx: &mut Context<Self>) {
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(MESSAGE).await;
            // The tab may be closed by now: then there is nothing to take away.
            let _ = this.update(cx, |this, cx| {
                this.message = None;
                cx.notify();
            });
        });
        self.message = Some(Message {
            text,
            _timer: timer,
        });
        cx.notify();
    }

    /// Runs an edit and records it as one step.
    pub(crate) fn edit<R>(
        &mut self,
        what: What,
        name: String,
        edit: impl FnOnce(&mut System, &mut Random) -> R,
        cx: &mut Context<Self>,
    ) -> Option<R> {
        let map = self.map()?.clone();
        let random = &mut self.random;
        let edit = |system: &mut System| edit(system, random);
        let (result, change) = map.borrow_mut().edit(what, name, edit);
        self.record(change, cx);
        Some(result)
    }

    /// Like [`Self::edit`] for a value that changes all the time while it is set,
    /// such as a colour. Together that is one step.
    pub(crate) fn edit_on(
        &mut self,
        what: What,
        name: String,
        edit: impl FnOnce(&mut System),
        cx: &mut Context<Self>,
    ) {
        let Some(map) = self.map().cloned() else {
            return;
        };
        let ((), change) = map.borrow_mut().edit(what, name, edit);
        if let Some(change) = change {
            lock(&self.history).push(Step(change));
        }
        self.changed(cx);
    }

    pub(crate) fn record(&mut self, change: Option<edits::Change>, cx: &mut Context<Self>) {
        if let Some(change) = change {
            let mut history = lock(&self.history);
            history.push(Step(change));
            history.seal();
        }
        self.changed(cx);
    }

    /// The system is another one now.
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.card_after_change();
        self.keep_copy(cx);
        cx.notify();
    }

    pub(crate) fn undo(&mut self, back: bool, cx: &mut Context<Self>) {
        if self.connections.on {
            self.undo_move(back, cx);
            return;
        }
        // A drag that is under way is the last thing done: only that is undone.
        if self.held.is_some() {
            self.cancel_held(cx);
            return;
        }
        let Some(map) = self.map().cloned() else {
            return;
        };
        let apply = |step: &mut Step| {
            map.borrow_mut().step(&step.0, back);
            true
        };
        let mut history = lock(&self.history);
        if back {
            history.undo(apply);
        } else {
            history.redo(apply);
        }
        drop(history);
        // What it said may no longer be so.
        self.message = None;
        self.changed(cx);
    }

    pub(crate) fn selected(&self) -> Vec<BodyId> {
        self.map()
            .map(|map| map.borrow().marks.selected.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// The name of a single body, for the undo menu. Empty for several.
    pub(crate) fn name_of(&self, ids: &[BodyId]) -> String {
        let map = self.map().filter(|_| ids.len() == 1);
        map.and_then(|map| Some(map.borrow().system().body(&ids[0])?.name.clone()))
            .unwrap_or_else(|| t!("Orrery.Undo.Several").to_string())
    }

    pub(crate) fn select(&mut self, ids: impl IntoIterator<Item = BodyId>) {
        if let Some(map) = self.map() {
            map.borrow_mut().marks.selected = ids.into_iter().collect();
        }
    }

    /// Picks the body that was chosen in the level, now or when the file is read.
    pub(crate) fn pick_when_open(&mut self, body: BodyId, cx: &mut Context<Self>) {
        let Some(map) = self.map() else {
            self.to_pick = Some(body);
            return;
        };
        let is_moon = {
            let map = map.borrow();
            let system = map.system();
            if system.body(&body).is_none() {
                return; // Deleted on the map, and the level does not know yet.
            }
            system.ancestors(&body).len() > 1
        };
        self.select([body]);
        // A moon is too small to be seen with the whole system in view.
        self.run(
            if is_moon {
                Command::FlyToSelected
            } else {
                Command::FitAll
            },
            cx,
        );
        cx.notify();
    }

    /// Adds a body to the selection, or takes it away.
    pub(crate) fn select_also(&mut self, id: &BodyId) {
        if let Some(map) = self.map() {
            let selected = &mut map.borrow_mut().marks.selected;
            if !selected.remove(id) {
                selected.insert(id.clone());
            }
        }
    }

    /// Selects what was made, and says so when it cannot stay there.
    pub(crate) fn show_made(&mut self, made: Vec<BodyId>, cx: &mut Context<Self>) {
        let warning = self.map().and_then(|map| {
            let map = map.borrow();
            let system = map.system();
            let bodies = made.iter().filter_map(|id| system.body(id));
            let mut far = bodies.filter(|body| room::is_too_far_out(system, body));
            far.next().map(|body| too_far(system, body))
        });
        self.select(made);
        if let Some(warning) = warning {
            self.say(warning, cx);
        }
    }

    pub(crate) fn drop_preset(
        &mut self,
        landing: Landing,
        preset: &Preset,
        cx: &mut Context<Self>,
    ) {
        let name = landing.body.name.clone();
        let add = |system: &mut System, random: &mut Random| {
            let id = edits::add(system, landing.body, random);
            // The whole family comes in one step, so one undo takes it away.
            copies::add_family(system, &id, preset, random);
            id
        };
        if let Some(id) = self.edit(What::Add, name, add, cx) {
            self.show_made(vec![id], cx);
        }
    }

    /// Adds a preset without pointing at a place: round the selected body, or
    /// round the middle. The first body of all becomes the middle.
    pub(crate) fn add_preset(&mut self, preset: &Preset, cx: &mut Context<Self>) {
        let Some(map) = self.map().cloned() else {
            return;
        };
        let body = {
            let map = map.borrow();
            let system = map.system();
            let selected = map.marks.only_selected();
            let around = |id| grab::around(system, preset, id, map.chart().days());
            if system.bodies.is_empty() {
                let mut body = preset.body.clone();
                body.orbit = None;
                Some(body).filter(|body| body.field.is_none())
            } else {
                selected
                    .and_then(around)
                    .or_else(|| map.chart().root().and_then(around))
            }
        };
        if let Some(body) = body {
            let snapped = None;
            self.drop_preset(Landing { body, snapped }, preset, cx);
        }
    }

    pub(crate) fn duplicate(&mut self, cx: &mut Context<Self>) {
        let ids = self.selected();
        let name = self.name_of(&ids);
        let copy =
            |system: &mut System, random: &mut Random| copies::duplicate(system, &ids, random);
        match self.edit(What::Duplicate, name, copy, cx) {
            Some(made) if !made.is_empty() => self.show_made(made, cx),
            _ if ids.is_empty() => {}
            _ => self.say(t!("Orrery.Say.CannotCopy").to_string(), cx),
        }
    }

    /// Copies the selected bodies. Returns whether there was something to copy.
    pub(crate) fn copy(&mut self, cx: &mut Context<Self>) -> bool {
        let ids = self.selected();
        let Some(map) = self.map().filter(|_| !ids.is_empty()) else {
            return false;
        };
        let copied = copies::copy(map.borrow().system(), &ids);
        match copied {
            Ok(Some(text)) => {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                true
            }
            Ok(None) => {
                self.say(t!("Orrery.Say.CannotCopy").to_string(), cx);
                false
            }
            Err(error) => {
                self.say(error.to_string(), cx);
                false
            }
        }
    }

    /// Pastes round the selected body, or round the middle.
    pub(crate) fn paste(&mut self, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|item| item.text());
        let parent = self.map().and_then(|map| {
            let map = map.borrow();
            let selected = map.marks.only_selected();
            let holds = |id: &&BodyId| {
                let text = text.as_deref().unwrap_or_default();
                copies::can_paste(map.system(), text, id)
            };
            selected.filter(holds).or(map.chart().root()).cloned()
        });
        let (Some(text), Some(parent)) = (text, parent) else {
            return;
        };
        let name = t!("Orrery.Undo.Several").to_string();
        let paste = |system: &mut System, random: &mut Random| {
            copies::paste(system, &text, &parent, random)
        };
        match self.edit(What::Paste, name, paste, cx) {
            Some(made) if !made.is_empty() => self.show_made(made, cx),
            _ => self.say(t!("Orrery.Say.CannotPaste").to_string(), cx),
        }
    }

    /// `true` when one of `ids` is locked, and then says which.
    pub(crate) fn refuse_locked(&mut self, ids: &[BodyId], cx: &mut Context<Self>) -> bool {
        let locked = self.map().and_then(|map| {
            let map = map.borrow();
            let mut bodies = ids.iter().filter_map(|id| map.system().body(id));
            bodies
                .find(|body| body.locked)
                .map(|body| body.name.clone())
        });
        let Some(name) = locked else {
            return false;
        };
        self.say(t!("Orrery.Say.Locked", name = name).to_string(), cx);
        true
    }

    /// Deletes the selection. When links lead to what would go, it asks first.
    pub(crate) fn delete(&mut self, keep_children: bool, cx: &mut Context<Self>) {
        let ids = self.selected();
        if ids.is_empty() || self.deleting.is_some() || self.refuse_locked(&ids, cx) {
            return;
        }
        let Some(map) = self.map() else {
            return;
        };
        let before = map.borrow().system().clone();
        let gone = goes(&before, &ids, keep_children);
        let can_be_led_to = gone.iter().filter_map(|id| before.body(id)).any(can_link);
        let project = self.project.clone();
        let asked = project.and_then(|project| {
            let asset = linking::asset_of(&project, self.path())?;
            can_be_led_to.then_some((project, asset))
        });
        let Some((project, asset)) = asked else {
            self.delete_now(ids, keep_children, &[], cx);
            return;
        };
        let name = self.name_of(&ids);
        // The other files are read beside the thread that draws.
        let about = TaskDescription::new("Find links", "orrery", TaskDuration::Short);
        self.deleting = Some(cx.in_task(
            about,
            move |_| linking::network_now(&project, &asset, &before).leading_to(&asset, &gone),
            move |this, systems, cx| {
                this.deleting = None;
                if systems.is_empty() {
                    this.delete_now(ids, keep_children, &[], cx);
                } else {
                    this.close_card(cx);
                    this.card = Some(Card::Delete(DeleteCard::new(
                        ids,
                        keep_children,
                        name,
                        systems,
                    )));
                    cx.notify();
                }
            },
        ));
    }

    /// Deletes without asking. `broken` names the systems whose links break.
    pub(crate) fn delete_now(
        &mut self,
        ids: Vec<BodyId>,
        keep_children: bool,
        broken: &[String],
        cx: &mut Context<Self>,
    ) {
        if self.refuse_locked(&ids, cx) {
            return;
        }
        let name = self.name_of(&ids);
        let delete =
            |system: &mut System, _: &mut Random| delete::delete(system, &ids, keep_children);
        if self.edit(What::Delete, name.clone(), delete, cx) == Some(true) {
            self.say(t!("Orrery.Say.CannotDelete").to_string(), cx);
        } else if !broken.is_empty() {
            let systems = broken.join(", ");
            let text = t!("Orrery.Say.LinksBroken", name = name, systems = systems);
            self.say(text.to_string(), cx);
        }
    }

    /// Chooses another point for a jump point to lead to.
    pub(crate) fn pick_again(&mut self, body: BodyId, cx: &mut Context<Self>) {
        self.show_connections(false, cx);
        if self.map().is_none() {
            self.to_pick = Some(body);
            self.to_relink = true;
            return;
        }
        self.pick_when_open(body.clone(), cx);
        if self.selected() == [body] {
            self.open_jump(cx);
        }
    }

    /// Locks or unlocks bodies.
    pub(crate) fn lock_bodies(&mut self, ids: &[BodyId], on: bool, cx: &mut Context<Self>) {
        let name = self.name_of(ids);
        let lock = |system: &mut System, _: &mut Random| {
            for id in ids {
                if let Some(body) = system.bodies.get_mut(id) {
                    body.locked = on;
                }
            }
        };
        self.edit(What::Lock, name, lock, cx);
    }

    /// Locks the selected bodies. When all of them are, unlocks them.
    pub(crate) fn lock_or_unlock(&mut self, cx: &mut Context<Self>) {
        let ids = self.selected();
        let locked = self.map().is_some_and(|map| {
            let map = map.borrow();
            let mut bodies = ids.iter().filter_map(|id| map.system().body(id));
            bodies.all(|body| body.locked)
        });
        if !ids.is_empty() {
            self.lock_bodies(&ids, !locked, cx);
        }
    }

    pub(crate) fn hide(&mut self, cx: &mut Context<Self>) {
        let ids = self.selected();
        if ids.is_empty() {
            return;
        }
        self.hide_bodies(&ids, true, cx);
        self.select([]);
        self.say(t!("Orrery.Say.Hidden").to_string(), cx);
    }

    /// Hides or shows bodies in this editor. The game does not care.
    pub(crate) fn hide_bodies(&mut self, ids: &[BodyId], on: bool, cx: &mut Context<Self>) {
        let name = self.name_of(ids);
        let hide = |system: &mut System, _: &mut Random| {
            for id in ids {
                if let Some(body) = system.bodies.get_mut(id) {
                    body.hidden_in_editor = on;
                }
            }
        };
        self.edit(What::Hide, name, hide, cx);
    }

    pub(crate) fn show_hidden(&mut self, cx: &mut Context<Self>) {
        let name = t!("Orrery.Undo.Several").to_string();
        let show = |system: &mut System, _: &mut Random| {
            for body in system.bodies.values_mut() {
                body.hidden_in_editor = false;
            }
        };
        self.edit(What::Hide, name, show, cx);
    }

    /// Moves bodies round another one. Says why when one cannot.
    pub(crate) fn move_to(
        &mut self,
        ids: &[BodyId],
        to: &BodyId,
        keep: Keep,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Err(why) = self.may_move_to(ids, to) {
            self.say(why, cx);
            return false;
        }
        let days = self.map().map_or(0.0, |map| map.borrow().chart().days());
        let name = self.name_of(ids);
        let turn = |system: &mut System, _: &mut Random| {
            for id in ids {
                // Asked above: none of them is refused.
                let _ = reparent(system, id, to, keep, days);
            }
        };
        self.edit(What::Reparent, name, turn, cx);
        self.show_made(ids.to_vec(), cx);
        true
    }

    /// Whether all of `ids` may go round `to`, or else why not.
    pub(crate) fn may_move_to(&self, ids: &[BodyId], to: &BodyId) -> Result<(), String> {
        let Some(map) = self.map() else {
            return Ok(());
        };
        let map = map.borrow();
        let name = |id| {
            let body = map.system().body(id);
            body.map_or("", |body| body.name.as_str())
        };
        ids.iter().try_for_each(|id| {
            may_reparent(map.system(), id, to)
                .map_err(|why| speak::refusal(why, name(id), name(to)))
        })
    }
}

/// That a body is farther out than its parent can hold it.
fn too_far(system: &System, body: &orrery_core::Body) -> String {
    let parent = body.parent.as_ref().and_then(|id| system.body(id));
    let parent = parent.map_or("", |parent| parent.name.as_str());
    t!("Orrery.Say.TooFar", name = body.name, parent = parent).to_string()
}

/// The bodies a delete of `ids` would take away.
pub(crate) fn goes(system: &System, ids: &[BodyId], keep_children: bool) -> Vec<BodyId> {
    let mut next = system.clone();
    delete::delete(&mut next, ids, keep_children);
    let gone = system.bodies.keys().filter(|id| next.body(id).is_none());
    gone.cloned().collect()
}
