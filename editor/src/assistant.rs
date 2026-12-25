//! The tools with which an assistant works on an open solar system. They make the
//! same edits as the designer, so each is one step to undo.
//!
//! What they read and change is in `orrery_design::assist`. A call comes in on a
//! thread of its own and waits for the thread that draws, where the tab lives.

use crate::StarSystemEditor;
use gpui::*;
use orrery_core::{BodyId, Random, System, EXTENSION};
use orrery_design::assist::{self, Wanted};
use orrery_design::checks::Level;
use orrery_design::edits::What;
use orrery_design::presets;
use plugin_editor_api::AiToolDefinition;
use rust_i18n::t;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use ui_common::ui_call;

/// How long a call waits for the tab.
const WAIT: Duration = Duration::from_secs(10);
/// How long it waits for a file to be written, and how often it looks.
const SAVING: Duration = Duration::from_secs(30);
const LOOK: Duration = Duration::from_millis(50);

const LIST: &str = "orrery_list_bodies";
const ADD: &str = "orrery_add_body";
const EDIT: &str = "orrery_edit_body";
const DELETE: &str = "orrery_delete_body";
const CHECK: &str = "orrery_check";
const SAVE: &str = "orrery_save";

/// The tabs that were opened. Closed ones are let go of when the next one opens.
#[derive(Default)]
struct Tabs(Vec<WeakEntity<StarSystemEditor>>);

impl Global for Tabs {}

/// Lets the tools find a new tab.
pub(crate) fn remember(tab: &Entity<StarSystemEditor>, cx: &mut App) {
    let tabs = &mut cx.default_global::<Tabs>().0;
    tabs.retain(|tab| tab.upgrade().is_some());
    tabs.push(tab.downgrade());
}

/// The tab of a file, if it is open.
pub(crate) fn tab_of(file: &Path, cx: &App) -> Option<Entity<StarSystemEditor>> {
    let tabs = &cx.try_global::<Tabs>()?.0;
    let mut open = tabs.iter().rev().filter_map(WeakEntity::upgrade);
    open.find(|tab| tab.read(cx).is_file(file))
}

pub(crate) fn tools() -> Vec<AiToolDefinition> {
    let tool = |name: &str, about: &str, properties: Value, required: Value| {
        let schema = json!({ "type": "object", "properties": properties, "required": required });
        AiToolDefinition::new(name, about, schema).with_category("solar system")
    };
    let presets: Vec<&str> = presets::built_in()
        .iter()
        .map(|p| p.name.as_str())
        .collect();
    let values = json!({
        "type": "object",
        "description": "New values by key, such as {\"average_distance\": \"1.2 AU\", \"roundness\": 0.05}. The keys are those that orrery_list_bodies shows for one body. Text may have a unit (km, AU, earth, jupiter, sun, h, days, years) or change the old value (*1.2). A plain JSON number is in km, kg, days or degrees. null goes back to the worked-out value. All values are taken, or none."
    });
    vec![
        tool(
            LIST,
            "Shows the open solar system: its settings and every body in short. With `body`, everything about that one body.",
            json!({ "body": { "type": "string", "description": "Id or name of one body. Leave it out for all." } }),
            json!([]),
        ),
        tool(
            ADD,
            "Adds a body to the open solar system from a preset, on the next free orbit unless `values` say otherwise. One step to undo. Answers with the new body and what is wrong with it.",
            json!({
                "preset": { "type": "string", "enum": presets },
                "around": { "type": "string", "description": "Id or name of the body it goes round. Leave it out for the middle of the system." },
                "values": values
            }),
            json!(["preset"]),
        ),
        tool(
            EDIT,
            "Changes values of one body of the open solar system, or of the system itself when `body` is left out. One step to undo. Answers with the changed body and what is wrong with it.",
            json!({
                "body": { "type": "string", "description": "Id or name. Leave it out to change the settings of the system." },
                "around": { "type": "string", "description": "Id or name of a new parent. Distances stay the same numbers." },
                "values": values
            }),
            json!([]),
        ),
        tool(
            DELETE,
            "Deletes one body of the open solar system, together with everything that goes round it. One step to undo. Answers with the bodies that were deleted and those that got a new parent. Refuses locked bodies and the middle of the system.",
            json!({
                "body": { "type": "string", "description": "Id or name." },
                "keep_children": { "type": "boolean", "description": "true: what goes round it stays, and goes round its parent instead. Default: false." }
            }),
            json!(["body"]),
        ),
        tool(
            CHECK,
            "Lists what is wrong with the open solar system, worst first: what, why it matters, and what would be right. Problems never stop it from being saved.",
            json!({}),
            json!([]),
        ),
        tool(
            SAVE,
            "Saves the open solar system to its file.",
            json!({}),
            json!([]),
        ),
    ]
}

/// Runs a tool. `file` may name the system it is for.
pub(crate) fn run(file: &Path, tool: &str, arguments: Value) -> Result<Value, String> {
    let is_system = file.extension().is_some_and(|ending| ending == EXTENSION);
    let file = is_system.then(|| file.to_path_buf());
    let asked = Asked(arguments.as_object().cloned().unwrap_or_default());
    match tool {
        LIST => in_tab(file, move |tab, _| tab.told_bodies(&asked)),
        ADD => in_tab(file, move |tab, cx| tab.add_for_assistant(&asked, cx)),
        EDIT => in_tab(file, move |tab, cx| tab.edit_for_assistant(&asked, cx)),
        DELETE => in_tab(file, move |tab, cx| tab.delete_for_assistant(&asked, cx)),
        CHECK => in_tab(file, |tab, cx| {
            Ok(json!({ "problems": tab.problems_as_json(None, cx) }))
        }),
        SAVE => save(file),
        _ => Err(format!("There is no tool \"{tool}\".")),
    }
}

/// What came with a call.
struct Asked(Map<String, Value>);

impl Asked {
    fn text(&self, key: &str) -> Option<&str> {
        let text = self.0.get(key).and_then(Value::as_str);
        text.filter(|text| !text.trim().is_empty())
    }

    /// Yes or no, and no when it is left out.
    fn flag(&self, key: &str) -> Result<bool, String> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(false),
            Some(Value::Bool(on)) => Ok(*on),
            Some(_) => Err(format!("\"{key}\" must be true or false.")),
        }
    }

    /// The new values. A mistake in how they are given is said, not passed over.
    fn values(&self) -> Result<Map<String, Value>, String> {
        match self.0.get("values") {
            None | Some(Value::Null) => Ok(Map::new()),
            Some(Value::Object(values)) => Ok(values.clone()),
            Some(_) => Err("\"values\" must be an object.".to_owned()),
        }
    }
}

/// Does something in the tab that shows `file`, or in the only open one.
fn in_tab<R: Send + 'static>(
    file: Option<PathBuf>,
    does: impl FnOnce(&mut StarSystemEditor, &mut Context<StarSystemEditor>) -> Result<R, String>
        + Send
        + 'static,
) -> Result<R, String> {
    ui_call::call(WAIT, move |cx| {
        let tab = find_tab(file.as_deref(), cx)?;
        tab.update(cx, |tab, cx| {
            tab.is_ready_for_assistant()?;
            does(tab, cx)
        })
    })?
}

fn find_tab(file: Option<&Path>, cx: &mut App) -> Result<Entity<StarSystemEditor>, String> {
    let tabs = cx.default_global::<Tabs>().0.iter();
    let tabs: Vec<_> = tabs.filter_map(WeakEntity::upgrade).collect();
    let fits = |tab: &&Entity<StarSystemEditor>| {
        file.is_none_or(|file| tab.read(cx).path().ends_with(file))
    };
    let fitting: Vec<_> = tabs.iter().filter(fits).collect();
    match (fitting.as_slice(), file) {
        ([tab], _) => Ok((*tab).clone()),
        ([], Some(file)) => Err(format!("{} is not open. Open it first.", file.display())),
        ([], None) => Err("No solar system is open. Open one first.".to_owned()),
        (several, _) => {
            // In full: the engine refuses a path from the project's folder.
            let paths = several.iter().map(|tab| tab.read(cx).path());
            let paths: Vec<String> = paths.map(|path| path.display().to_string()).collect();
            let paths = paths.join(", ");
            Err(format!(
                "Several solar systems are open. Say which with file_path, one of: {paths}"
            ))
        }
    }
}

/// Saves, and waits until it is known how that went.
fn save(file: Option<PathBuf>) -> Result<Value, String> {
    in_tab(file.clone(), |tab, cx| {
        tab.save(cx);
        Ok(())
    })?;
    let start = Instant::now();
    loop {
        match in_tab(file.clone(), |tab, _| Ok(tab.save_result()))? {
            Some(Ok(())) => return Ok(json!({ "saved": true })),
            Some(Err(why)) => return Err(why),
            None if start.elapsed() > SAVING => {
                return Err("The file is still being written.".to_owned());
            }
            None => std::thread::sleep(LOOK),
        }
    }
}

impl StarSystemEditor {
    /// Nothing is changed under the designer's hands.
    fn is_ready_for_assistant(&self) -> Result<(), String> {
        if self.map().is_none() {
            Err("The file is not open yet, or could not be read.".to_owned())
        } else if self.held.is_some() {
            Err("The designer is dragging something. Try again in a moment.".to_owned())
        } else {
            Ok(())
        }
    }

    fn told_bodies(&self, asked: &Asked) -> Result<Value, String> {
        self.with_system(|system| match asked.text("body") {
            Some(body) => Ok(assist::describe(system, &assist::find(system, body)?)),
            None => Ok(assist::list(system)),
        })
    }

    fn with_system<R>(&self, does: impl FnOnce(&System) -> Result<R, String>) -> Result<R, String> {
        let map = self.map().ok_or("No solar system is open.")?;
        let map = map.borrow();
        does(map.system())
    }

    fn add_for_assistant(
        &mut self,
        asked: &Asked,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        self.finish_typing(cx);
        let name = asked.text("preset").unwrap_or_default();
        let preset = presets::named(name).ok_or(format!("There is no preset \"{name}\"."))?;
        let values = asked.values()?;
        let days = self.map().map_or(0.0, |map| map.borrow().days());
        let wanted = Wanted {
            preset,
            around: asked.text("around"),
            values: &values,
        };
        let add =
            |system: &mut System, random: &mut Random| assist::add(system, &wanted, days, random);
        let made = self.edit(What::Add, preset.name.clone(), add, cx);
        let id = made.ok_or("No solar system is open.")??;
        self.show_made(vec![id.clone()], cx);
        self.answer(Some(&id), cx)
    }

    fn edit_for_assistant(
        &mut self,
        asked: &Asked,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        self.finish_typing(cx);
        let values = asked.values()?;
        let id = match asked.text("body") {
            Some(body) => Some(self.with_system(|system| assist::find(system, body))?),
            None => None,
        };
        let name = match &id {
            Some(id) => self.name_of(std::slice::from_ref(id)),
            None => t!("Orrery.Generate.System").to_string(),
        };
        let days = self.map().map_or(0.0, |map| map.borrow().days());
        let around = asked.text("around");
        let edit = |system: &mut System, _: &mut Random| {
            assist::edit(system, id.as_ref(), around, &values, days)
        };
        self.edit(What::Assist, name, edit, cx)
            .ok_or("No solar system is open.")??;
        self.answer(id.as_ref(), cx)
    }

    fn delete_for_assistant(
        &mut self,
        asked: &Asked,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        self.finish_typing(cx);
        let keep_children = asked.flag("keep_children")?;
        let body = asked.text("body").ok_or("Say which body to delete.")?;
        let id = self.with_system(|system| assist::find(system, body))?;
        let name = self.name_of(std::slice::from_ref(&id));
        let delete =
            |system: &mut System, _: &mut Random| assist::remove(system, &id, keep_children);
        self.edit(What::Delete, name, delete, cx)
            .ok_or("No solar system is open.")?
    }

    /// The body as it is now, with its problems. Without a body, the system.
    fn answer(&mut self, id: Option<&BodyId>, cx: &mut Context<Self>) -> Result<Value, String> {
        let mut shown = self.with_system(|system| {
            Ok(match id {
                Some(id) => assist::describe(system, id),
                None => json!({ "system": assist::list(system)["system"] }),
            })
        })?;
        shown["problems"] = self.problems_as_json(id, cx);
        Ok(shown)
    }

    /// What is wrong with a body, or with everything.
    fn problems_as_json(&mut self, id: Option<&BodyId>, cx: &mut Context<Self>) -> Value {
        let found = self.told_problems(cx).into_iter();
        let found = found.filter(|(finding, _)| id.is_none_or(|id| finding.is_about(id)));
        let shown = found.map(|(finding, text)| {
            let level = match finding.level() {
                Level::Error => "error",
                Level::Warning => "warning",
                Level::Info => "info",
            };
            let mut shown = json!({ "level": level, "body": finding.body.as_str(), "text": text });
            if let Some(reason) = &finding.intended {
                shown["intended"] = json!(reason);
            }
            shown
        });
        shown.collect()
    }
}
