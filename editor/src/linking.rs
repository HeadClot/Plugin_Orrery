//! Reading the systems of a project, and changing links between them. A system
//! that is open in a tab is changed in that tab, as a step that can be undone,
//! and left unsaved. A closed one is written to its file. What to change is
//! worked out in `orrery_design::linking`.

use crate::{assistant, StarSystemEditor};
use editor_task_queue::{TaskDescription, TaskDuration};
use engine_fs::virtual_fs;
use gpui::*;
use orrery_component::library;
use orrery_core::{Random, System};
use orrery_design::edits::What;
use orrery_design::linking::{self, Refusal, Request, Step, Systems};
use orrery_design::network::{Network, Node};
use rust_i18n::t;
use std::collections::BTreeMap;
use std::path::Path;
use ui_common::in_task::InTask as _;

/// The text of a system file, as it is read.
pub(crate) fn read(project: &Path, asset: &str) -> Option<System> {
    let path = project.join(asset);
    let text = virtual_fs::read_to_string(&path).ok()?;
    let system = orrery_core::from_text(&text).ok()?.system;
    Some(system)
}

/// The path of a file as a project writes it.
pub(crate) fn asset_of(project: &Path, path: &Path) -> Option<String> {
    let rest = path.strip_prefix(project).unwrap_or(path);
    rest.is_relative()
        .then(|| rest.to_string_lossy().replace('\\', "/"))
}

/// The links of the project as they are now: what is open with unsaved changes
/// counts, and `own` stands for the file `asset`. Not for the drawing thread.
pub(crate) fn network_now(project: &Path, asset: &str, own: &System) -> Network {
    let mut systems = all_systems(project);
    for (other, system) in &mut systems {
        if library::is_unsaved(&project.join(other)) {
            if let Some(now) = library::now(other) {
                *system = System::clone(&now);
            }
        }
    }
    systems.insert(asset.to_owned(), own.clone());
    let nodes = systems.iter();
    Network::new(
        nodes
            .map(|(asset, system)| Node::of(asset, system, false))
            .collect(),
    )
}

/// Every system file of the project, by the path the project writes.
pub(crate) fn all_systems(project: &Path) -> BTreeMap<String, System> {
    let mut folders = vec![project.to_path_buf()];
    let mut found = BTreeMap::new();
    while let Some(folder) = folders.pop() {
        for entry in virtual_fs::list_dir(&folder).into_iter().flatten() {
            let path = folder.join(&entry.name);
            if entry.is_dir {
                // Build output and the engine's own folders hold copies.
                if !entry.name.starts_with('.') && entry.name != "target" {
                    folders.push(path);
                }
            } else if library::is_system_file(&path) {
                let Some(asset) = asset_of(project, &path) else {
                    continue;
                };
                if let Some(system) = read(project, &asset) {
                    found.insert(asset, system);
                }
            }
        }
    }
    found
}

/// Every system of a project by the path of its file.
pub(crate) struct Projected {
    pub systems: BTreeMap<String, System>,
}

/// The open tabs of the project's systems, newest first for each file, and what
/// they show now.
pub(crate) fn open_systems(
    project: &Path,
    cx: &App,
) -> BTreeMap<String, (Entity<StarSystemEditor>, System, bool)> {
    let mut open = BTreeMap::new();
    for tab in assistant::open_tabs(cx).into_iter().rev() {
        let shown = tab.read(cx);
        let (Some(map), Some(asset)) = (shown.map(), asset_of(project, shown.path())) else {
            continue;
        };
        let system = map.borrow().system().clone();
        let unsaved = shown.is_unsaved();
        open.entry(asset).or_insert((tab.clone(), system, unsaved));
    }
    open
}

/// Writes a whole file or nothing.
fn write(path: &Path, system: &System) -> Result<(), String> {
    let text = orrery_core::to_text(system).map_err(|error| error.to_string())?;
    virtual_fs::write_file_atomically(path, text.as_bytes()).map_err(|error| error.to_string())
}

fn refusal(why: &Refusal) -> String {
    match why {
        Refusal::Unreadable(file) => t!("Orrery.Jump.UnreadableFile", file = file),
        Refusal::Gone => t!("Orrery.Jump.Gone"),
        Refusal::Taken(name) => t!("Orrery.Jump.Taken", name = name),
        Refusal::Itself => t!("Orrery.Jump.Itself"),
        Refusal::Locked(name) => t!("Orrery.Say.Locked", name = name),
    }
    .to_string()
}

/// Works out the steps of `requests`, one after the other, and writes the files
/// that are not in `open`. Returns the steps for those that are. Blocks.
fn work(
    project: &Path,
    requests: &[Request],
    open: Systems,
) -> Result<BTreeMap<String, Vec<Step>>, String> {
    let mut systems = open.clone();
    // The closed files as they were, to put back if a later one cannot be written.
    let mut before = Systems::new();
    let mut steps: BTreeMap<String, Vec<Step>> = BTreeMap::new();
    let mut random = crate::editing::new_random();
    for request in requests {
        let needed = linking::files_of(request, |asset| {
            systems.get(asset).cloned().or_else(|| read(project, asset))
        });
        for (asset, system) in needed {
            if !open.contains_key(&asset) {
                before
                    .entry(asset.clone())
                    .or_insert_with(|| system.clone());
            }
            systems.entry(asset).or_insert(system);
        }
        let made = linking::plan(request, &systems, &mut random).map_err(|why| refusal(&why))?;
        for step in made {
            if let Some(system) = systems.get_mut(&step.asset) {
                linking::apply(system, std::slice::from_ref(&step));
            }
            steps.entry(step.asset.clone()).or_default().push(step);
        }
    }
    let mut written: Vec<&String> = Vec::new();
    for asset in steps.keys().filter(|asset| !open.contains_key(*asset)) {
        let (Some(system), Some(old)) = (systems.get(asset), before.get(asset)) else {
            continue;
        };
        if system == old {
            continue;
        }
        let path = project.join(asset);
        if let Err(why) = write(&path, system) {
            for earlier in written {
                let path = project.join(earlier);
                if let Some(Err(error)) = before.get(earlier).map(|old| write(&path, old)) {
                    tracing::warn!("orrery could not put {earlier} back: {error}");
                }
                library::changed(&path);
            }
            return Err(t!("Orrery.Jump.WriteProblem", file = asset, why = why).to_string());
        }
        library::changed(&path);
        written.push(asset);
    }
    steps.retain(|asset, _| open.contains_key(asset));
    Ok(steps)
}

/// What a change of links came to: how many open tabs now have unsaved changes
/// other than the one that asked, or why nothing was changed.
pub(crate) type Outcome = Result<usize, String>;

impl StarSystemEditor {
    /// Makes `requests` happen, then tells `done`. Called from this tab.
    pub(crate) fn change_links(
        &mut self,
        requests: Vec<Request>,
        done: impl FnOnce(&mut Self, Outcome, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(project) = self.project.clone() else {
            return;
        };
        let this = cx.entity();
        // Later: this tab is one of those that are read, and it is in use now.
        cx.defer(move |cx| {
            let open = open_systems(&project, cx);
            let shown: Systems = open
                .iter()
                .map(|(asset, (_, system, _))| (asset.clone(), system.clone()))
                .collect();
            let tabs: BTreeMap<String, Entity<Self>> = open
                .into_iter()
                .map(|(asset, (tab, ..))| (asset, tab))
                .collect();
            this.update(cx, |_, cx| {
                let about =
                    TaskDescription::new("Change jump links", "orrery", TaskDuration::Short);
                cx.in_task(
                    about,
                    move |_| work(&project, &requests, shown),
                    move |this, result, cx| {
                        let outcome = result.map(|steps| this.apply_steps(steps, &tabs, cx));
                        this.forget_links(cx);
                        done(this, outcome, cx);
                    },
                )
                .detach();
            });
        });
    }

    /// Writes the steps into the open tabs. Returns how many others were changed.
    fn apply_steps(
        &mut self,
        steps: BTreeMap<String, Vec<Step>>,
        tabs: &BTreeMap<String, Entity<Self>>,
        cx: &mut Context<Self>,
    ) -> usize {
        let own = cx.entity();
        let mut others = 0;
        for (asset, steps) in steps {
            let Some(tab) = tabs.get(&asset) else {
                continue;
            };
            if *tab == own {
                self.apply_here(&steps, cx);
            } else {
                others += 1;
                tab.update(cx, |tab, cx| {
                    tab.apply_here(&steps, cx);
                    tab.forget_links(cx);
                });
            }
        }
        others
    }

    fn apply_here(&mut self, steps: &[Step], cx: &mut Context<Self>) {
        let name = steps.first().map_or_else(String::new, |step| {
            step.added.as_ref().map_or_else(
                || self.name_of(std::slice::from_ref(&step.body)),
                |body| body.name.clone(),
            )
        });
        let apply = |system: &mut System, _: &mut Random| linking::apply(system, steps);
        self.edit(What::Jump, name, apply, cx);
        // An id is no step to undo, so the history does not show the change.
        if steps.iter().any(|step| step.new_id.is_some()) {
            self.file.unwritten = true;
        }
    }

    /// Links to files that were renamed or moved are pointed at where they are
    /// now, and copied files get ids of their own, once, when a file is opened.
    pub(crate) fn follow_moved(&mut self, cx: &mut Context<Self>) {
        let (Some(project), Some(map)) = (self.project.clone(), self.map().cloned()) else {
            return;
        };
        let Some(own) = asset_of(&project, self.path()) else {
            return;
        };
        let system = map.borrow().system().clone();
        let about = TaskDescription::new("Find moved systems", "orrery", TaskDuration::Short);
        cx.in_task(
            about,
            move |_| to_mend(&project, &own, &system),
            |this, requests: Vec<Request>, cx| {
                if requests.is_empty() {
                    return;
                }
                let copied = requests
                    .iter()
                    .any(|request| matches!(request, Request::NewId { .. }));
                this.change_links(
                    requests,
                    move |this, outcome, cx| {
                        let text = match outcome {
                            Ok(_) if copied => t!("Orrery.Jump.Copied").to_string(),
                            Ok(_) => t!("Orrery.Jump.Followed").to_string(),
                            Err(why) => why,
                        };
                        this.say(text, cx);
                    },
                    cx,
                );
            },
        )
        .detach();
    }
}

/// What opening `system` sets right: files that are copies of each other, and
/// its links to files that are elsewhere now. Blocks.
fn to_mend(project: &Path, own: &str, system: &System) -> Vec<Request> {
    let mut all = all_systems(project);
    all.insert(own.to_owned(), system.clone());
    let mut requests = copies(project, &all);
    let moved = network_of(&all, |_| false).moved().into_iter();
    requests.extend(
        moved
            .filter(|(asset, ..)| asset == own)
            .map(|(asset, body, to)| Request::Repath { asset, body, to }),
    );
    requests
}

/// The files that are to get an id of their own. Blocks.
pub(crate) fn copies(project: &Path, systems: &Systems) -> Vec<Request> {
    let galaxy = crate::galaxy::read(project).unwrap_or_default();
    let entries = galaxy.systems.into_iter();
    let placed = entries.map(|entry| entry.system_asset).collect();
    linking::copies(systems, &placed)
}

pub(crate) fn network_of(
    systems: &BTreeMap<String, System>,
    unsaved: impl Fn(&str) -> bool,
) -> orrery_design::network::Network {
    let nodes = systems
        .iter()
        .map(|(asset, system)| orrery_design::network::Node::of(asset, system, unsaved(asset)));
    orrery_design::network::Network::new(nodes.collect())
}
