//! The errors of the file on the disk, for the editor's own Problems panel: there
//! they are seen by whoever builds the game, with those of everything else.

use super::text;
use crate::StarSystemEditor;
use orrery_design::checks::{self, Level};
use pulsar_findings::{Action, Category, Finding, Location, Severity};
use rust_i18n::t;

impl StarSystemEditor {
    /// The name its findings are listed under.
    fn report_name(&self) -> String {
        let path = self.path();
        let project = self.project.as_deref();
        let short = project.and_then(|project| path.strip_prefix(project).ok());
        let short = short.unwrap_or(path).to_string_lossy().replace('\\', "/");
        format!("Solar system#{short}")
    }

    fn report(&self) -> Vec<Finding> {
        let Some(map) = self.map() else {
            return Vec::new();
        };
        let map = map.borrow();
        let system = map.system();
        let file = self.file.name().unwrap_or_default();
        let found = checks::check(system, self.problems.links.missing());
        let errors = found.iter().filter(|f| f.level() == Level::Error);
        let errors = errors.map(|finding| {
            let key = format!("{}:{}", finding.check.key(), finding.body);
            let open = Action::OpenFile {
                path: self.path().to_path_buf(),
                line: 0,
                column: 0,
            };
            let title = text::short(system, finding);
            Finding::new(key, Category::Project, Severity::Error, title)
                .detail(text::text(system, finding))
                .subject(file.clone())
                .location(Location::Asset(self.path().to_path_buf()))
                .action(t!("Orrery.Problem.Open").to_string(), open)
        });
        errors.collect()
    }

    /// The file was read: its errors are listed as soon as its links are found.
    pub(crate) fn report_when_ready(&mut self) {
        self.problems.unreported = true;
    }

    /// Lists the errors of a file that was just read, once everything is known.
    pub(super) fn report_opened(&mut self) {
        if !self.problems.unreported || self.problems.links.is_looking() {
            return;
        }
        self.problems.unreported = false;
        // An edit is not in the file yet: then the next save tells.
        if !self.is_unsaved() {
            pulsar_findings::publish(&self.report_name(), self.report());
        }
    }

    /// Remembers what is wrong with the system that is being written now.
    pub(crate) fn report_before_saving(&mut self) {
        self.problems.saving = self.report();
    }

    /// It is in the file.
    pub(crate) fn report_saved(&mut self) {
        self.problems.unreported = false;
        let report = std::mem::take(&mut self.problems.saving);
        pulsar_findings::publish(&self.report_name(), report);
    }

    /// The tab closed, and nobody looks after the list any more.
    pub(crate) fn report_nothing(&self) {
        pulsar_findings::publish(&self.report_name(), Vec::new());
    }
}
