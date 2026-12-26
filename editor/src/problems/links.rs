//! Whether the levels, classes, models and materials of bodies are in the project.
//! They are found the way the game finds them.

use super::links_of;
use crate::StarSystemEditor;
use editor_task_queue::{TaskDescription, TaskDuration};
use engine_fs::virtual_fs;
use gpui::*;
use orrery_component::library;
use orrery_core::model::Jump;
use orrery_core::{Body, System};
use orrery_design::checks::{far_end_key, FarEnd, NO_WAY_IN};
use std::collections::BTreeSet;
use std::path::Path;
use ui_common::in_task::InTask as _;

#[derive(Default)]
pub(super) struct Links {
    /// The links that were last looked for.
    asked: BTreeSet<String>,
    missing: BTreeSet<String>,
    looking: Option<Task<()>>,
}

impl Links {
    pub fn missing(&self) -> &BTreeSet<String> {
        &self.missing
    }

    pub fn is_looking(&self) -> bool {
        self.looking.is_some()
    }
}

impl StarSystemEditor {
    /// Looks for the links of the system in the background, unless they are the
    /// same as the last time.
    pub(super) fn look_for_links(&mut self, system: &System, cx: &mut Context<Self>) {
        let mut asked = links_of(system);
        // A system with no way out may have none in either.
        if system.bodies.values().all(|body| body.jump.is_none()) {
            let project = self.project.as_ref();
            let own = project.and_then(|project| crate::linking::asset_of(project, self.path()));
            asked.extend(own.map(|own| format!("{WAY_IN}{own}")));
        }
        let links = &mut self.problems.links;
        if asked == links.asked {
            return;
        }
        links.asked.clone_from(&asked);
        let Some(project) = self.project.clone().filter(|_| !asked.is_empty()) else {
            links.missing.clear();
            links.looking = None;
            return;
        };
        let about = TaskDescription::new("Find linked content", "orrery", TaskDuration::Short);
        links.looking = Some(cx.in_task(
            about,
            move |_| missing(&project, asked),
            |this, missing, cx| {
                this.problems.links.missing = missing;
                this.problems.links.looking = None;
                this.check_again(cx);
            },
        ));
    }

    /// Files may have been added or deleted meanwhile.
    pub(crate) fn forget_links(&mut self, cx: &mut Context<Self>) {
        self.problems.links.asked.clear();
        self.problems.planets.forget();
        self.forget_planet_picture();
        self.check_again(cx);
    }
}

/// The line of the set of links that asks whether any link leads to a system.
const WAY_IN: char = '\u{2}';

/// Whether there are links in the project and none leads to the file `asset`.
fn no_way_in(project: &Path, asset: &str) -> bool {
    let own = System::with_one_star("", orrery_core::BodyId::new("star0000"));
    // It has no way out, so what is in it does not matter here.
    let own = library::now(asset)
        .map(|system| System::clone(&system))
        .or_else(|| crate::linking::read(project, asset))
        .unwrap_or(own);
    crate::linking::network_now(project, asset, &own).no_way_in(asset)
}

/// What a jump point asks about its far end, as one line of the set of links. The
/// parts are kept apart by a character no name holds.
const JUMP: char = '\u{1}';

pub(super) fn ask(system: &System, body: &Body, jump: &Jump) -> String {
    let jump_text = serde_json::to_string(jump).unwrap_or_default();
    format!("{JUMP}{}{JUMP}{}{JUMP}{jump_text}", system.id, body.id)
}

/// The key of what is wrong with the far end `line` asks about.
fn far_end(project: &Path, line: &str) -> Option<String> {
    let mut parts = line.strip_prefix(JUMP)?.splitn(3, JUMP);
    let mut from = System::with_one_star("", orrery_core::BodyId::new("star0000"));
    from.id = parts.next()?.to_owned();
    let mut body = from.bodies.values().next()?.clone();
    body.id = orrery_core::BodyId::new(parts.next()?);
    let jump: Jump = serde_json::from_str(parts.next()?).ok()?;
    // What is open with unsaved changes counts, not what is on the disk.
    let there = if library::is_unsaved(&project.join(&jump.to_system_asset)) {
        library::now(&jump.to_system_asset).map(|far| System::clone(&far))
    } else {
        crate::linking::read(project, &jump.to_system_asset)
    };
    let fault = FarEnd::of(&from, &body, &jump, there.as_ref())?;
    Some(far_end_key(fault, &body, &jump))
}

fn missing(project: &Path, links: BTreeSet<String>) -> BTreeSet<String> {
    let (jumps, links): (BTreeSet<String>, BTreeSet<String>) =
        links.into_iter().partition(|line| line.starts_with(JUMP));
    let wrong = jumps.iter().filter_map(|line| far_end(project, line));
    let mut wrong: BTreeSet<String> = wrong.collect();
    let (ways, links): (BTreeSet<String>, BTreeSet<String>) =
        links.into_iter().partition(|line| line.starts_with(WAY_IN));
    let mut ways = ways.iter().filter_map(|line| line.strip_prefix(WAY_IN));
    if ways.any(|asset| no_way_in(project, asset)) {
        wrong.insert(NO_WAY_IN.to_owned());
    }
    let mut classes = None;
    let mut is_there = |link: &String| {
        let path = link.replace('\\', "/");
        let path = path.trim_end_matches('/');
        let places = [project.join(path), project.join("assets").join(path)];
        // What cannot be looked at now is not called missing.
        if places
            .iter()
            .any(|place| virtual_fs::exists(place).unwrap_or(true))
        {
            return true;
        }
        let is_file = [".level", ".mesh", ".material", ".mat"];
        let lower = path.to_ascii_lowercase();
        if is_file.iter().any(|ending| lower.ends_with(ending)) {
            return false;
        }
        // A class can also be linked by its name alone. Looking for all of them
        // takes a while, so only when one is needed.
        let name = path.rsplit('/').next().unwrap_or(path);
        let name = pulsar_class::strip_class_ext(name);
        let classes = classes.get_or_insert_with(|| {
            let folders = pulsar_class::find_class_dirs(project).into_iter();
            let names = folders.map(|folder| pulsar_class::class_name_of_dir(&folder));
            names.collect::<BTreeSet<String>>()
        });
        classes.contains(name)
    };
    wrong.extend(links.into_iter().filter(|link| !is_there(link)));
    wrong
}
