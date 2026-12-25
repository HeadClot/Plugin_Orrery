//! "Save as preset": keeps the selected body for the whole project, with what
//! goes round it. The same card renames a preset, and asks before one goes.

use super::{answers, field, frame, problem, row, Card};
use crate::{library, StarSystemEditor};
use editor_task_queue::{TaskContext, TaskDescription, TaskDuration};
use gpui::*;
use orrery_core::{BodyId, System};
use orrery_design::edits::room;
use orrery_design::presets::Preset;
use rust_i18n::t;
use std::path::Path;
use std::sync::Arc;
use ui::input::{InputState, SelectAll};
use ui::switch::Switch;
use ui::{h_flex, ActiveTheme as _, Sizable as _};
use ui_common::in_task::InTask as _;

pub(crate) struct PresetCard {
    mode: Mode,
    name: Entity<InputState>,
    about: Entity<InputState>,
    group: Entity<InputState>,
    problem: Option<String>,
    saving: Option<Task<()>>,
}

enum Mode {
    /// A new preset like this body, with what goes round it if `family`.
    Save { id: BodyId, family: bool },
    /// Another name, description or group for the preset in `file`.
    Change { file: String, preset: Arc<Preset> },
    /// Asks before the preset in `file` goes.
    Delete { file: String, name: String },
}

impl PresetCard {
    pub fn is_ready(&self) -> bool {
        self.saving.is_none()
    }

    /// The body the card is about, which has to stay while it is open.
    pub fn body(&self) -> Option<&BodyId> {
        match &self.mode {
            Mode::Save { id, .. } => Some(id),
            _ => None,
        }
    }
}

impl StarSystemEditor {
    /// The card that saves the selected body.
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
        let mode = Mode::Save { id, family: true };
        self.preset_card(mode, [name, String::new(), String::new()], window, cx);
    }

    /// The card that renames a preset of the project.
    pub(crate) fn open_change_preset(
        &mut self,
        file: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_card(cx);
        let Some(own) = self.library.file(file) else {
            return;
        };
        let preset = own.preset.clone();
        let filled = [
            preset.name.clone(),
            preset.description.clone(),
            preset.palette_group.clone().unwrap_or_default(),
        ];
        let file = file.to_owned();
        self.preset_card(Mode::Change { file, preset }, filled, window, cx);
    }

    pub(crate) fn open_delete_preset(
        &mut self,
        file: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_card(cx);
        let Some(own) = self.library.file(file) else {
            return;
        };
        let mode = Mode::Delete {
            file: file.to_owned(),
            name: own.preset.name.clone(),
        };
        self.preset_card(mode, Default::default(), window, cx);
    }

    fn preset_card(
        &mut self,
        mode: Mode,
        [name, about, group]: [String; 3],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.project.is_none() {
            self.say(t!("Orrery.SavePreset.NoProject").to_string(), cx);
            return;
        }
        let asks_name = !matches!(mode, Mode::Delete { .. });
        let name = cx.new(|cx| InputState::new(window, cx).default_value(name));
        let hint = t!("Orrery.SavePreset.AboutHint").to_string();
        let about = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(about)
                .placeholder(hint)
        });
        let hint = t!("Orrery.SavePreset.GroupHint").to_string();
        let group = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(group)
                .placeholder(hint)
        });
        if asks_name {
            // The name can be typed at once, or taken with Enter.
            name.update(cx, |name, cx| name.focus(window, cx));
            // Its text can be selected once the card has been drawn.
            cx.on_next_frame(window, |_, window, cx| {
                cx.on_next_frame(window, |_, window, cx| {
                    window.dispatch_action(Box::new(SelectAll), cx);
                });
                cx.notify();
            });
        }
        self.card = Some(Card::Preset(PresetCard {
            mode,
            name,
            about,
            group,
            problem: None,
            saving: None,
        }));
        cx.notify();
    }

    pub(super) fn accept_preset(&mut self, cx: &mut Context<Self>) {
        let map = self.map().cloned();
        let Some(Card::Preset(card)) = &mut self.card else {
            return;
        };
        if let Mode::Delete { file, name } = &card.mode {
            let (file, name) = (file.clone(), name.clone());
            self.close_card(cx);
            let done = t!(
                "Orrery.DeletePreset.Done",
                name = name,
                folder = library::TRASH
            );
            self.change_library(
                done.to_string(),
                move |project| library::trash(project, &file),
                cx,
            );
            return;
        }
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        let (name, about, group) = (text(&card.name), text(&card.about), text(&card.group));
        if name.is_empty() {
            card.problem = Some(t!("Orrery.SavePreset.NoName").to_string());
            cx.notify();
            return;
        }
        let (preset, old) = match &card.mode {
            Mode::Save { id, family } => {
                let Some(map) = &map else {
                    return;
                };
                let preset = Preset::of(map.borrow().system(), id, &name, &about, *family);
                (preset, None)
            }
            Mode::Change { file, preset } => {
                let mut changed = Preset::clone(preset);
                // What goes round it is named after the preset.
                for other in &mut changed.others {
                    if let Some(rest) = other.name.strip_prefix(&preset.name) {
                        other.name = format!("{name}{rest}");
                    }
                }
                changed.name.clone_from(&name);
                changed.body.name.clone_from(&name);
                changed.description.clone_from(&about);
                (Some(changed), Some(file.clone()))
            }
            Mode::Delete { .. } => return,
        };
        let Some(mut preset) = preset else {
            return;
        };
        preset.palette_group = Some(group).filter(|group| !group.is_empty());
        let Some(project) = self.project.clone() else {
            return;
        };
        let work = move |_: &TaskContext| {
            let written = library::write(&project, &preset, old.as_deref())?;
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

    /// Writes to the preset folder in a task, reads it again and says `done`.
    pub(crate) fn change_library(
        &mut self,
        done: String,
        change: impl FnOnce(&Path) -> Result<(), String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.project.clone() else {
            return;
        };
        let work = move |_: &TaskContext| {
            let changed = change(&project);
            (changed, library::read(Some(&project)))
        };
        let task = TaskDescription::new("Change presets", "orrery", TaskDuration::Short);
        cx.in_task(task, work, move |this, (changed, library), cx| {
            this.library = library;
            match changed {
                Ok(()) if done.is_empty() => {}
                Ok(()) => this.say(done, cx),
                Err(why) => {
                    this.say(t!("Orrery.SavePreset.Problem", why = why).to_string(), cx);
                }
            }
            cx.notify();
        })
        .detach();
    }

    fn set_family(&mut self, on: bool, cx: &mut Context<Self>) {
        if let Some(Card::Preset(card)) = &mut self.card {
            if let Mode::Save { family, .. } = &mut card.mode {
                *family = on;
                cx.notify();
            }
        }
    }
}

pub(super) fn card(
    card: &PresetCard,
    system: &System,
    cx: &mut Context<StarSystemEditor>,
) -> AnyElement {
    let faint = cx.theme().muted_foreground;
    let explained = |text: String| div().text_color(faint).child(text);
    let (heading, mut shown, accept) = match &card.mode {
        Mode::Save { id, .. } => {
            let name = system.body(id).map_or("", |body| body.name.as_str());
            (
                t!("Orrery.SavePreset.Heading", name = name),
                Some(t!("Orrery.SavePreset.Explained")),
                t!("Orrery.SavePreset.Save"),
            )
        }
        Mode::Change { .. } => (
            t!("Orrery.ChangePreset.Heading"),
            None,
            t!("Orrery.ChangePreset.Save"),
        ),
        Mode::Delete { name, .. } => (
            t!("Orrery.DeletePreset.Heading", name = name),
            Some(t!("Orrery.DeletePreset.Explained", folder = library::TRASH)),
            t!("Orrery.DeletePreset.Delete"),
        ),
    };
    let mut content = frame(heading.to_string(), cx);
    if let Some(text) = shown.take() {
        content = content.child(explained(text.to_string()));
    }
    if !matches!(card.mode, Mode::Delete { .. }) {
        content = content
            .child(row(
                t!("Orrery.SavePreset.Name").to_string(),
                field(&card.name),
                cx,
            ))
            .child(row(
                t!("Orrery.SavePreset.About").to_string(),
                field(&card.about),
                cx,
            ))
            .child(row(
                t!("Orrery.SavePreset.Group").to_string(),
                field(&card.group),
                cx,
            ));
    }
    if let Mode::Save { id, family } = &card.mode {
        let below = room::with_everything_below(system, id)
            .len()
            .saturating_sub(1);
        if below > 0 {
            let switch = Switch::new("orrery-preset-family")
                .checked(*family)
                .small()
                .on_click(cx.listener(|this, on: &bool, _, cx| this.set_family(*on, cx)));
            let label = t!("Orrery.SavePreset.Family", count = below).to_string();
            content = content.child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child(label)
                    .child(switch),
            );
        }
    }
    if let Some(text) = &card.problem {
        content = content.child(problem(text, cx));
    }
    content
        .child(answers(
            accept.to_string(),
            card.is_ready(),
            StarSystemEditor::accept_preset,
            cx,
        ))
        .into_any_element()
}
