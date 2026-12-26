//! The inspector: every value of the selected bodies, or the settings of the
//! system when none is selected. What there is to show comes from the table in
//! `orrery_design::fields`.
//!
//! - `simple`: the page of choices with a name, shown first.
//! - `structure`: the same for something man-made.
//! - `rows`: the exact numbers below it, under "Advanced".
//! - `own`: the body's own model, material or object, picked from lists.
//! - `drag`: changing a number by its label.
//!
//! A text field is only brought up to date while it is not typed in. What was
//! typed is written when Enter is pressed or something else is clicked, for the
//! bodies that were selected when the typing began.

pub(crate) mod drag;
pub(crate) mod own;
mod planet;
mod rows;
mod simple;
mod structure;
pub(crate) mod values;

use crate::{speak, StarSystemEditor};
use gpui::*;
use orrery_core::{BodyId, System};
use orrery_design::edits::What;
use orrery_design::fields::{self, Control, Field, Group, Note, Problem, Row, Shown, Typed, Value};
use rust_i18n::t;
use std::collections::{BTreeMap, BTreeSet};
use ui::color_picker::{ColorPickerEvent, ColorPickerState};
use ui::input::{InputEvent, InputState};

/// A text field and what it shows while nobody types.
struct TextField {
    state: Entity<InputState>,
    shown: String,
    _events: Subscription,
}

struct ColorField {
    state: Entity<ColorPickerState>,
    shown: String,
    _events: Subscription,
}

/// Text that is not written yet.
struct Typing {
    field: &'static Field,
    ids: Vec<BodyId>,
}

/// What the inspector remembers.
#[derive(Default)]
pub(crate) struct Inspector {
    texts: BTreeMap<&'static str, TextField>,
    colors: BTreeMap<&'static str, ColorField>,
    typing: Option<Typing>,
    /// Why the last value of a field was refused.
    problem: Option<(&'static str, String)>,
    /// The bodies the problem is about. It goes away with them.
    problem_ids: Vec<BodyId>,
    folded: BTreeSet<Group>,
    simple: simple::Simple,
    planet: planet::Planet,
    /// Reads the middle of a model for "Centre".
    centring: Option<Task<()>>,
}

impl StarSystemEditor {
    pub(crate) fn is_typing(&self) -> bool {
        self.inspector.typing.is_some()
    }

    /// Forgets what is being typed. The field shows the old value again.
    pub(crate) fn leave_typing(&mut self) {
        self.inspector.typing = None;
        self.inspector.problem = None;
    }

    /// Writes what is being typed. A value that makes no sense is given up, and
    /// the field says why.
    pub(crate) fn finish_typing(&mut self, cx: &mut Context<Self>) {
        let Some(Typing { field, ids }) = self.inspector.typing.take() else {
            return;
        };
        let Some(input) = self.inspector.texts.get(field.key) else {
            return;
        };
        let text = input.state.read(cx).value();
        if text.trim() != input.shown.trim() {
            self.set_value(field, &ids, &Typed::Text(&text), cx);
        }
        cx.notify();
    }

    /// Changes a value of `ids` as one step.
    fn set_value(
        &mut self,
        field: &'static Field,
        ids: &[BodyId],
        typed: &Typed,
        cx: &mut Context<Self>,
    ) {
        let name = self.name_for(ids);
        let write = |system: &mut System, _: &mut _| fields::write(system, ids, field, typed);
        match self.edit(What::Value(field.key), name, write, cx) {
            Some(Ok(notes)) => {
                self.inspector.problem = None;
                self.say_notes(&notes, cx);
            }
            Some(Err(why)) => {
                self.refuse_value(field, ids, &why);
                // Its body may be left by the same click.
                let field = speak::field(field.key);
                let text = t!("Orrery.Say.Refused", field = field, why = why);
                self.say(text.to_string(), cx);
            }
            None => {}
        }
    }

    fn refuse_value(&mut self, field: &'static Field, ids: &[BodyId], why: &Problem) {
        self.inspector.problem = Some((field.key, why.to_string()));
        self.inspector.problem_ids = ids.to_vec();
    }

    /// What a value is of, for the undo menu.
    fn name_for(&self, ids: &[BodyId]) -> String {
        match self.map().filter(|_| ids.is_empty()) {
            Some(map) => map.borrow().system().name.clone(),
            None => self.name_of(ids),
        }
    }

    fn say_notes(&mut self, notes: &[Note], cx: &mut Context<Self>) {
        for note in notes {
            let text = match note {
                Note::Limited => t!("Orrery.Say.Limited"),
                Note::OrbitTimes(1) => t!("Orrery.Say.OneOrbitTime"),
                Note::OrbitTimes(count) => t!("Orrery.Say.OrbitTimes", count = count),
            };
            self.say(text.to_string(), cx);
        }
    }

    /// Brings all fields up to date with the selected bodies.
    fn fresh_fields(&mut self, rows: &[Row], window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.selected();
        if self.inspector.problem_ids != selected {
            self.inspector.problem = None;
        }
        for row in rows {
            match row.field.control {
                Control::Number(_) | Control::Line | Control::Lines => {
                    self.fresh_text(row, window, cx);
                }
                Control::Color => self.fresh_color(row, window, cx),
                Control::Choice(_) | Control::Flag | Control::Asset(_) => {}
            }
        }
    }

    fn fresh_text(&mut self, row: &Row, window: &mut Window, cx: &mut Context<Self>) {
        let field = row.field;
        let texts = &mut self.inspector.texts;
        let input = texts.entry(field.key).or_insert_with(|| {
            let state = cx.new(|cx| {
                let state = InputState::new(window, cx);
                if matches!(field.control, Control::Lines) {
                    state.auto_grow(3, 8)
                } else {
                    state
                }
            });
            let events = cx.subscribe(&state, move |this, _, event: &InputEvent, cx| {
                this.text_event(field, event, cx);
            });
            TextField {
                state,
                shown: String::new(),
                _events: events,
            }
        });
        let typed_in = self.inspector.typing.as_ref();
        if typed_in.is_some_and(|typing| typing.field == field) {
            return;
        }
        let text = row.text();
        let hint = match row.shown {
            Shown::Mixed => t!("Orrery.Inspector.Mixed").to_string(),
            Shown::Nothing => t!("Orrery.Inspector.Nothing").to_string(),
            Shown::Is(_) => String::new(),
        };
        input.state.update(cx, |state, cx| {
            // Neither does anything when nothing changed.
            if text.is_empty() {
                state.set_placeholder(hint, window, cx);
            }
            state.set_value_silent(text.clone(), window, cx);
        });
        input.shown = text;
    }

    fn text_event(&mut self, field: &'static Field, event: &InputEvent, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change if self.held.is_none() => {
                let same = |typing: &Typing| typing.field == field;
                if !self.inspector.typing.as_ref().is_some_and(same) {
                    self.finish_typing(cx);
                    let ids = self.selected();
                    self.inspector.typing = Some(Typing { field, ids });
                }
                self.inspector.problem = None;
                cx.notify();
            }
            InputEvent::PressEnter { .. } if !matches!(field.control, Control::Lines) => {
                self.finish_typing(cx);
            }
            InputEvent::Blur => {
                let typing = self.inspector.typing.as_ref();
                if typing.is_some_and(|typing| typing.field == field) {
                    self.finish_typing(cx);
                }
            }
            _ => {}
        }
    }

    fn fresh_color(&mut self, row: &Row, window: &mut Window, cx: &mut Context<Self>) {
        let field = row.field;
        let colors = &mut self.inspector.colors;
        let picker = colors.entry(field.key).or_insert_with(|| {
            let state = cx.new(|cx| ColorPickerState::new(window, cx));
            let events = cx.subscribe(&state, move |this, _, event: &ColorPickerEvent, cx| {
                let ColorPickerEvent::Change(Some(color)) = event else {
                    return;
                };
                this.pick_color(field, Rgba::from(*color), cx);
            });
            ColorField {
                state,
                shown: String::new(),
                _events: events,
            }
        });
        let text = row.text();
        if text == picker.shown {
            return;
        }
        if let Some(color) = read_color(&text) {
            picker
                .state
                .update(cx, |state, cx| state.set_value(color.into(), window, cx));
        }
        picker.shown = text;
    }

    fn pick_color(&mut self, field: &'static Field, color: Rgba, cx: &mut Context<Self>) {
        let ids = self.selected();
        let text = fields::color_text([color.r, color.g, color.b]);
        let Some(picker) = self.inspector.colors.get_mut(field.key) else {
            return;
        };
        if self.held.is_some() || picker.shown == text {
            return;
        }
        // The picker shows it already.
        picker.shown.clone_from(&text);
        let name = self.name_for(&ids);
        let mut problem = None;
        let write = |system: &mut System| {
            let typed = Typed::Value(Value::Text(text));
            problem = fields::write(system, &ids, field, &typed).err();
        };
        self.edit_on(What::Value(field.key), name, write, cx);
        match problem {
            Some(why) => {
                self.refuse_value(field, &ids, &why);
                // It shows a colour that was not taken.
                if let Some(picker) = self.inspector.colors.get_mut(field.key) {
                    picker.shown.clear();
                }
            }
            None => self.inspector.problem = None,
        }
    }

    /// Chose from a list, or turned a switch.
    fn choose(&mut self, field: &'static Field, value: Value, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        let ids = self.selected();
        self.set_value(field, &ids, &Typed::Value(value), cx);
        cx.notify();
    }

    /// Locks a value of the selected bodies against Generate, or unlocks it.
    fn lock_value(&mut self, field: &'static Field, on: bool, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        let ids = self.selected();
        let name = self.name_for(&ids);
        let lock = |system: &mut System, _: &mut _| fields::lock(system, &ids, field, on);
        self.edit(What::LockValue, name, lock, cx);
    }

    /// Goes back to the worked-out value.
    fn reset_value(&mut self, field: &'static Field, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        let ids = self.selected();
        self.set_value(field, &ids, &Typed::Reset, cx);
        cx.notify();
    }
}

fn read_color(text: &str) -> Option<Rgba> {
    let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6)?;
    Some(rgb(u32::from_str_radix(digits, 16).ok()?))
}

/// The heading of a group.
fn group_name(group: Group) -> String {
    match group {
        Group::Identity => t!("Orrery.Group.Identity"),
        Group::Orbit => t!("Orrery.Group.Orbit"),
        Group::Body => t!("Orrery.Group.Body"),
        Group::Spin => t!("Orrery.Group.Spin"),
        Group::Look => t!("Orrery.Group.Look"),
        Group::Own => t!("Orrery.Group.Own"),
        Group::Game => t!("Orrery.Group.Game"),
        Group::System => t!("Orrery.Group.System"),
    }
    .to_string()
}

/// One of the choices of a field. A file may hold one that this version does not
/// know: that is shown as it is.
fn choice_name(known: &[&str], choice: &str) -> String {
    if known.contains(&choice) {
        speak::choice(choice)
    } else {
        choice.to_owned()
    }
}
