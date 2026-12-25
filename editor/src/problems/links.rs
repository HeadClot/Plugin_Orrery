//! Whether the levels, classes, models and materials of bodies are in the project.
//! They are found the way the game finds them.

use super::links_of;
use crate::StarSystemEditor;
use editor_task_queue::{TaskDescription, TaskDuration};
use engine_fs::virtual_fs;
use gpui::*;
use orrery_core::System;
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
        let asked = links_of(system);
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
        self.check_again(cx);
    }
}

fn missing(project: &Path, links: BTreeSet<String>) -> BTreeSet<String> {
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
    links.into_iter().filter(|link| !is_there(link)).collect()
}
