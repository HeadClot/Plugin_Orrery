//! "Save as preset": keeps the selected body for the whole project.

use super::{answers, field, frame, problem, row, Card};
use crate::{library, StarSystemEditor};
use editor_task_queue::{TaskContext, TaskDescription, TaskDuration};
use gpui::*;
use orrery_core::System;
use orrery_design::presets::Preset;
use rust_i18n::t;
use ui::input::{InputState, SelectAll};
use ui::ActiveTheme as _;
use ui_common::in_task::InTask as _;

pub(crate) struct PresetCard {
    pub id: orrery_core::BodyId,
    name: Entity<InputState>,
    about: Entity<InputState>,
    problem: Option<String>,
    saving: Option<Task<()>>,
}

impl PresetCard {
    pub fn is_ready(&self) -> bool {
        self.saving.is_none()
    }
}

impl StarSystemEditor {
    pub(crate) fn open_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_card(cx);
        let found = self.map().and_then(|map| {
            let map = map.borrow();
            let body = map.system().body(map.marks.only_selected()?)?;
            // Nothing to keep of a balance point.
            Preset::like(body, &body.name, "")?;
            Some((body.id.clone(), body.name.clone()))
        });
        let Some((id, name)) = found else {
            self.say(t!("Orrery.SavePreset.SelectOne").to_string(), cx);
            return;
        };
        if self.project.is_none() {
            self.say(t!("Orrery.SavePreset.NoProject").to_string(), cx);
            return;
        }
        let name = cx.new(|cx| InputState::new(window, cx).default_value(name));
        let hint = t!("Orrery.SavePreset.AboutHint").to_string();
        let about = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        // The name can be typed at once, or taken with Enter.
        name.update(cx, |name, cx| name.focus(window, cx));
        // Its text can be selected once the card has been drawn.
        cx.on_next_frame(window, |_, window, cx| {
            cx.on_next_frame(window, |_, window, cx| {
                window.dispatch_action(Box::new(SelectAll), cx);
            });
            cx.notify();
        });
        self.card = Some(Card::Preset(PresetCard {
            id,
            name,
            about,
            problem: None,
            saving: None,
        }));
        cx.notify();
    }

    pub(super) fn accept_preset(&mut self, cx: &mut Context<Self>) {
        let (Some(map), Some(project)) = (self.map().cloned(), self.project.clone()) else {
            return;
        };
        let Some(Card::Preset(card)) = &mut self.card else {
            return;
        };
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        let (name, about) = (text(&card.name), text(&card.about));
        if name.is_empty() {
            card.problem = Some(t!("Orrery.SavePreset.NoName").to_string());
            cx.notify();
            return;
        }
        let map = map.borrow();
        let body = map.system().body(&card.id);
        let Some(preset) = body.and_then(|body| Preset::like(body, &name, &about)) else {
            return;
        };
        let work = move |_: &TaskContext| {
            let written = library::write(&project, &preset)?;
            Ok::<_, String>((written, library::read(Some(&project))))
        };
        let task = TaskDescription::new("Save preset", "orrery", TaskDuration::Short);
        card.saving = Some(cx.in_task(task, work, move |this, written, cx| {
            let problem = match written {
                Ok((true, library)) => {
                    this.library = library;
                    this.close_card(cx);
                    this.say(t!("Orrery.SavePreset.Done", name = name).to_string(), cx);
                    return;
                }
                Ok((false, _)) => t!("Orrery.SavePreset.Exists").to_string(),
                Err(why) => t!("Orrery.SavePreset.Problem", why = why).to_string(),
            };
            if let Some(Card::Preset(card)) = &mut this.card {
                card.problem = Some(problem);
                card.saving = None;
            }
            cx.notify();
        }));
        cx.notify();
    }
}

pub(super) fn card(
    card: &PresetCard,
    system: &System,
    cx: &mut Context<StarSystemEditor>,
) -> AnyElement {
    let name = system.body(&card.id).map_or("", |body| body.name.as_str());
    let heading = t!("Orrery.SavePreset.Heading", name = name).to_string();
    let explained = div()
        .text_color(cx.theme().muted_foreground)
        .child(t!("Orrery.SavePreset.Explained").to_string());
    let mut shown = frame(heading, cx)
        .child(explained)
        .child(row(
            t!("Orrery.SavePreset.Name").to_string(),
            field(&card.name),
            cx,
        ))
        .child(row(
            t!("Orrery.SavePreset.About").to_string(),
            field(&card.about),
            cx,
        ));
    if let Some(text) = &card.problem {
        shown = shown.child(problem(text, cx));
    }
    let save = t!("Orrery.SavePreset.Save").to_string();
    shown
        .child(answers(
            save,
            card.is_ready(),
            StarSystemEditor::accept_preset,
            cx,
        ))
        .into_any_element()
}
