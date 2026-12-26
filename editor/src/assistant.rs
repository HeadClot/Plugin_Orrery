//! The tools with which an assistant works on an open solar system. They make the
//! same edits as the designer, so each is one step to undo.
//!
//! What they read and change is in `orrery_design::assist`. A call comes in on a
//! thread of its own and waits for the thread that draws, where the tab lives.

use crate::galaxy::{self, Change};
use crate::{connections, library, linking, StarSystemEditor};
use gpui::*;
use orrery_core::{BodyId, Random, System, EXTENSION};
use orrery_design::assist::{self, Wanted};
use orrery_design::checks::Level;
use orrery_design::edits::What;
use orrery_design::galaxy as galaxy_of;
use orrery_design::linking::{End, Request};
use orrery_design::network;
use orrery_design::presets::{self, Preset};
use plugin_editor_api::AiToolDefinition;
use rust_i18n::t;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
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
const PRESETS: &str = "orrery_list_presets";
const KEEP: &str = "orrery_save_preset";
const CONNECTIONS: &str = "orrery_list_connections";
const LINK: &str = "orrery_link_jump";
const UNLINK: &str = "orrery_unlink_jump";
const PLACES: &str = "orrery_list_places";
const PLACE: &str = "orrery_set_place";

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

/// Every open tab, the oldest first.
pub(crate) fn open_tabs(cx: &App) -> Vec<Entity<StarSystemEditor>> {
    let tabs = cx.try_global::<Tabs>().map(|tabs| tabs.0.as_slice());
    let tabs = tabs.unwrap_or_default().iter();
    tabs.filter_map(WeakEntity::upgrade).collect()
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
    let presets = format!(
        "Name of a preset: one of the project's own (see orrery_list_presets), or of these: {}.",
        presets.join(", ")
    );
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
            "Adds a body to the open solar system from a preset, with everything the preset keeps round it, on the next free orbit unless `values` say otherwise. Stations, satellites and bases are presets too. One step to undo. Answers with the new body and what is wrong with it.",
            json!({
                "preset": { "type": "string", "description": presets },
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
            "Deletes one body of the open solar system, together with everything that goes round it. One step to undo. Answers with the bodies that were deleted and those that got a new parent, and in links_broken_from the systems whose links now lead nowhere. Refuses locked bodies and the middle of the system.",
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
            PRESETS,
            "Lists the presets: those that come with Orrery and the project's own, with their kind, group, how many bodies they bring along and which of their files are missing.",
            json!({}),
            json!([]),
        ),
        tool(
            KEEP,
            "Keeps a body of the open solar system as a preset of the project, a file in assets/body_presets.",
            json!({
                "body": { "type": "string", "description": "Id or name." },
                "name": { "type": "string", "description": "Name of the preset." },
                "about": { "type": "string", "description": "One line, shown as a tooltip." },
                "group": { "type": "string", "description": "Heading in the palette. Leave it out to go by its kind." },
                "with_family": { "type": "boolean", "description": "false: without what goes round it. Default: true." },
                "replace": { "type": "boolean", "description": "true: write over the project's preset of this name. Default: false." }
            }),
            json!(["body", "name"]),
        ),
        tool(
            CONNECTIONS,
            "Lists every solar system of the project, their jump points, the links between them and what is wrong with a link.",
            json!({}),
            json!([]),
        ),
        tool(
            LINK,
            "Links the open solar system to another one (or to itself, as a shortcut). Without a point, a new one is made. The open system is changed as one step to undo and not saved; a closed other system file is written at once.",
            json!({
                "point": { "type": "string", "description": "Jump point of the open system, id or name. Leave it out to make a new one." },
                "to_system": { "type": "string", "description": "Name or project path of the other system, as orrery_list_connections shows it." },
                "to_point": { "type": "string", "description": "Jump point there, id or name. Leave it out to make a new one." },
                "one_way": { "type": "boolean", "description": "true: the far end does not lead back. Default: false." }
            }),
            json!(["to_system"]),
        ),
        tool(
            UNLINK,
            "Takes the link of a jump point of the open system away, at both ends. The points stay.",
            json!({ "point": { "type": "string", "description": "Id or name." } }),
            json!(["point"]),
        ),
        tool(
            PLACES,
            "Where every solar system of the project is in the galaxy, in light years.",
            json!({}),
            json!([]),
        ),
        tool(
            PLACE,
            "Puts a solar system at a place in the galaxy, in light years. Written to the galaxy file at once.",
            json!({
                "system": { "type": "string", "description": "Name or project path, as orrery_list_places shows it." },
                "x": { "type": "number" },
                "y": { "type": "number" },
                "z": { "type": "number", "description": "Leave it out to keep the height." }
            }),
            json!(["system", "x", "y"]),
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
        DELETE => delete(file, asked),
        CHECK => in_tab(file, |tab, cx| {
            Ok(json!({ "problems": tab.problems_as_json(None, cx) }))
        }),
        SAVE => save(file),
        PRESETS => in_tab(file, |tab, _| Ok(tab.presets_as_json())),
        KEEP => keep_preset(file, asked),
        CONNECTIONS => connections(file),
        LINK => link(file, asked),
        UNLINK => unlink(file, asked),
        PLACES => list_places(file),
        PLACE => set_place(file, asked),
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

    /// A number, or `None` when it is left out.
    fn number(&self, key: &str) -> Result<Option<f64>, String> {
        match self.0.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => value
                .as_f64()
                .filter(|number| number.is_finite())
                .map(Some)
                .ok_or(format!("\"{key}\" must be a number.")),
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

/// What is needed to tell which links a delete broke: the project, the file, the
/// system as it was, and the bodies that are gone.
type Broke = (PathBuf, String, System, Vec<BodyId>);

/// Deletes a body and names the systems whose links that broke. The other files
/// are read here, on the call's own thread.
fn delete(file: Option<PathBuf>, asked: Asked) -> Result<Value, String> {
    let (mut answer, broke) = in_tab(file, move |tab, cx| tab.delete_for_assistant(&asked, cx))?;
    if let Some((project, asset, before, gone)) = broke {
        let network = linking::network_now(&project, &asset, &before);
        answer["links_broken_from"] = json!(network.leading_to(&asset, &gone));
    }
    Ok(answer)
}

/// Keeps a body as a preset. The file is written here, on the call's own thread,
/// so that the editor does not wait for the disk.
fn keep_preset(file: Option<PathBuf>, asked: Asked) -> Result<Value, String> {
    let family = !matches!(asked.0.get("with_family"), Some(Value::Bool(false)));
    let replace = asked.flag("replace")?;
    let body = asked
        .text("body")
        .ok_or("Say which body to keep.")?
        .to_owned();
    let name = asked
        .text("name")
        .ok_or("Give the preset a name.")?
        .trim()
        .to_owned();
    let about = asked.text("about").unwrap_or_default().to_owned();
    let group = asked.text("group").map(str::to_owned);
    let (project, preset) = in_tab(file.clone(), move |tab, _| {
        let mut preset = tab.with_system(|system| {
            let id = assist::find(system, &body)?;
            Preset::of(system, &id, &name, &about, family)
                .ok_or("That body cannot be a preset.".to_owned())
        })?;
        preset.palette_group = group;
        let project = tab.project.clone().ok_or("Open a project first.")?;
        Ok((project, preset))
    })?;
    let written = presets::file_name(&preset.name);
    let old = library::read(Some(&project));
    let old = old
        .file(&written)
        .filter(|_| replace)
        .map(|_| written.as_str());
    if !library::write(&project, &preset, old)? {
        return Err("There is a preset with this name already.".to_owned());
    }
    let library = library::read(Some(&project));
    in_tab(file, move |tab, cx| {
        tab.library = library;
        cx.notify();
        Ok(json!({ "saved": format!("assets/body_presets/{written}") }))
    })
}

/// The path of the tab's file in the project, and every system of the project,
/// with what is open counting over what is in the files.
fn read_project(file: Option<PathBuf>) -> Result<(String, linking::Projected), String> {
    let (_, own, systems) = read_project_with_path(file)?;
    Ok((own, systems))
}

/// The same, and where the project is.
fn read_project_with_path(
    file: Option<PathBuf>,
) -> Result<(String, String, linking::Projected), String> {
    let (project, own, open) = in_tab(file, |tab, cx| {
        let project = tab.project.clone().ok_or("Open a project first.")?;
        let own =
            linking::asset_of(&project, tab.path()).ok_or("The file is not in the project.")?;
        let this = cx.entity();
        // Without this tab: it is in use now.
        let mut open: Vec<(String, System)> = Vec::new();
        for other in open_tabs(cx) {
            if other == this {
                continue;
            }
            let shown = other.read(cx);
            let asset = linking::asset_of(&project, shown.path());
            if let (Some(map), Some(asset)) = (shown.map(), asset) {
                open.push((asset, map.borrow().system().clone()));
            }
        }
        tab.with_system(|system| {
            open.push((own.clone(), system.clone()));
            Ok(())
        })?;
        Ok((project, own, open))
    })?;
    let mut systems = linking::all_systems(&project);
    systems.extend(open);
    let project = project.to_string_lossy().into_owned();
    Ok((project, own, linking::Projected { systems }))
}

fn connections(file: Option<PathBuf>) -> Result<Value, String> {
    let (own, project) = read_project(file)?;
    Ok(assist::connections(
        &linking::network_of(&project.systems, |_| false),
        &own,
    ))
}

fn list_places(file: Option<PathBuf>) -> Result<Value, String> {
    let (project, _, systems) = read_project_with_path(file)?;
    let network = linking::network_of(&systems.systems, |_| false);
    let read = galaxy::read(Path::new(&project))?;
    let matched = galaxy_of::matched(&read, &network);
    let shown: Vec<Value> = network
        .nodes
        .iter()
        .zip(matched)
        .map(|(node, entry)| {
            let place = entry.map(|entry| read.systems[entry].place);
            json!({ "name": node.name, "path": node.asset, "place_ly": place })
        })
        .collect();
    Ok(json!({ "systems": shown }))
}

fn set_place(file: Option<PathBuf>, asked: Asked) -> Result<Value, String> {
    let wanted = asked.text("system").ok_or("Say which system to place.")?;
    let (x, y) = (asked.number("x")?, asked.number("y")?);
    let (x, y) = x.zip(y).ok_or("Say x and y, in light years.")?;
    let z = asked.number("z")?;
    let (project, _, systems) = read_project_with_path(file.clone())?;
    let project = PathBuf::from(project);
    let asset = assist::find_system(&systems.systems, wanted)?;
    let network = linking::network_of(&systems.systems, |_| false);
    let read = galaxy::read(&project)?;
    let matched = galaxy_of::matched(&read, &network);
    // The first place makes the file, with every system where it is seen.
    let shown = if read.is_empty() {
        network::places(&network, &connections::old_places(&project))
    } else {
        Vec::new()
    };
    let changes: Vec<Change> = network
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(at, node)| {
            let before = matched[at].map(|entry| read.systems[entry].place);
            let after = if node.asset == asset {
                let z = z.unwrap_or_else(|| before.map_or(0.0, |place| place[2]));
                [x, y, z]
            } else {
                galaxy_of::to_place(*shown.get(at)?, 0.0)
            };
            Some(Change {
                asset: node.asset.clone(),
                id: node.id.clone(),
                before,
                after: Some(after),
                was: None,
                now: None,
            })
        })
        .collect();
    galaxy::queue(project, changes);
    galaxy::flush()?;
    in_tab(file, |tab, cx| {
        tab.fresh_places(cx);
        Ok(())
    })?;
    Ok(json!({ "done": true, "place_ly": orrery_core::galaxy::rounded([x, y, z.unwrap_or(0.0)]) }))
}

/// Changes links in the tab and waits until that is done.
fn change(file: Option<PathBuf>, request: Request) -> Result<Value, String> {
    let (send, done) = std::sync::mpsc::channel();
    in_tab(file, move |tab, cx| {
        tab.change_links(
            vec![request],
            move |_, outcome, _| {
                // The caller may have given up.
                let _ = send.send(outcome);
            },
            cx,
        );
        Ok(())
    })?;
    let others = done
        .recv_timeout(SAVING)
        .map_err(|_| "The link is still being made.".to_owned())??;
    Ok(json!({ "done": true, "other_tabs_left_unsaved": others }))
}

fn link(file: Option<PathBuf>, asked: Asked) -> Result<Value, String> {
    let one_way = asked.flag("one_way")?;
    let wanted = asked
        .text("to_system")
        .ok_or("Say which system to link to.")?;
    let (own, project) = read_project(file.clone())?;
    let far = assist::find_system(&project.systems, wanted)?;
    let point = |asset: &str, key: &str| -> Result<Option<BodyId>, String> {
        let system = project
            .systems
            .get(asset)
            .ok_or("That system cannot be read.")?;
        asked
            .text(key)
            .map(|name| assist::find(system, name))
            .transpose()
    };
    let request = Request::Link {
        from: End {
            body: point(&own, "point")?,
            asset: own,
        },
        to: End {
            body: point(&far, "to_point")?,
            asset: far,
        },
        two_way: !one_way,
    };
    change(file, request)
}

fn unlink(file: Option<PathBuf>, asked: Asked) -> Result<Value, String> {
    let wanted = asked.text("point").ok_or("Say which point to unlink.")?;
    let (own, project) = read_project(file.clone())?;
    let system = project
        .systems
        .get(&own)
        .ok_or("No solar system is open.")?;
    let body = assist::find(system, wanted)?;
    change(file, Request::Unlink { asset: own, body })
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

    fn presets_as_json(&self) -> Value {
        let one = |preset: &Preset, own: bool, missing: &[String]| {
            json!({
                "name": preset.name,
                "about": preset.description,
                "kind": preset.body.kind,
                "group": preset.palette_group,
                "bodies_along": preset.others.len(),
                "of_the_project": own,
                "missing_files": missing,
            })
        };
        let ours = self.library.presets.iter();
        let ours = ours.map(|own| one(&own.preset, true, &own.missing));
        let shipped = presets::built_in()
            .iter()
            .map(|preset| one(preset, false, &[]));
        json!({ "presets": ours.chain(shipped).collect::<Vec<_>>() })
    }

    /// The preset called `name`: the project's own come first.
    fn preset_named(&self, name: &str) -> Option<Arc<Preset>> {
        let ours = self.library.presets.iter().map(|own| &own.preset);
        let mut all = ours.chain(presets::built_in());
        all.find(|preset| preset.name == name).cloned()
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
        let preset = self
            .preset_named(name)
            .ok_or(format!("There is no preset \"{name}\"."))?;
        let values = asked.values()?;
        let days = self.map().map_or(0.0, |map| map.borrow().days());
        let wanted = Wanted {
            preset: &preset,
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
    ) -> Result<(Value, Option<Broke>), String> {
        self.finish_typing(cx);
        let keep_children = asked.flag("keep_children")?;
        let body = asked.text("body").ok_or("Say which body to delete.")?;
        let id = self.with_system(|system| assist::find(system, body))?;
        let name = self.name_of(std::slice::from_ref(&id));
        let before = self.with_system(|system| Ok(system.clone()))?;
        let delete =
            |system: &mut System, _: &mut Random| assist::remove(system, &id, keep_children);
        let answer = self
            .edit(What::Delete, name, delete, cx)
            .ok_or("No solar system is open.")??;
        let gone = crate::editing::goes(&before, std::slice::from_ref(&id), keep_children);
        let broke = self.project.clone().and_then(|project| {
            let asset = linking::asset_of(&project, self.path())?;
            Some((project, asset, before, gone))
        });
        Ok((answer, broke))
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
