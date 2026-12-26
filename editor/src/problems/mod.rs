//! What is wrong with the open system: found again whenever it changes, shown in
//! the Problems panel, the outliner and the inspector, and put right with a click.
//!
//! - `panel`: how the list is drawn.
//! - `text`: what a finding says.
//! - `links`: whether linked levels and classes are in the project.
//! - `planets`: what stands on the ground of planet files.
//! - `report`: the errors of the saved file, for the editor's own Problems panel.

mod links;
mod panel;
mod planets;
mod report;
mod text;

use crate::level::show::carried_by_hand;
use crate::pointer::Command;
use crate::StarSystemEditor;
use gpui::*;
use orrery_core::{BodyId, Random, System};
use orrery_design::checks::{self, Check, Finding, Level, Stuck};
use orrery_design::edits::What;
use rust_i18n::t;
use std::collections::{BTreeMap, BTreeSet};
use ui::input::{InputEvent, InputState};

/// The reason for keeping a warning, while it is typed.
struct Asking {
    check: Check,
    body: BodyId,
    reason: Entity<InputState>,
    _events: Subscription,
}

/// What the tab knows about problems.
#[derive(Default)]
pub(crate) struct Problems {
    found: Vec<Finding>,
    /// Which finding matters most for each body, as its place in the list.
    worst: BTreeMap<BodyId, usize>,
    /// The state of the system they were found in.
    seen: Option<u64>,
    links: links::Links,
    planets: planets::Planets,
    /// The bodies with something placed by hand under them, in the open levels.
    carried: BTreeSet<BodyId>,
    /// Also lists what was accepted.
    show_intended: bool,
    asking: Option<Asking>,
    /// The errors of the system that is being saved.
    saving: Vec<pulsar_findings::Finding>,
    /// The file was read, and its errors are not reported yet.
    unreported: bool,
}

impl StarSystemEditor {
    /// Looks again when the system changed since the last time.
    pub(crate) fn fresh_problems(&mut self, cx: &mut Context<Self>) {
        let Some(map) = self.map().cloned() else {
            return;
        };
        let map = map.borrow();
        // A level can change without the system changing.
        let carried = self
            .project
            .as_ref()
            .and_then(|project| carried_by_hand(self.path(), project));
        if let Some(carried) = carried.filter(|carried| *carried != self.problems.carried) {
            self.problems.carried = carried;
            self.problems.seen = None;
        }
        let must_ask = self.problems.planets.waits() && self.held.is_none();
        if self.problems.seen == Some(map.edits()) && !must_ask {
            return;
        }
        profiling::profile_scope!("Orrery::check");
        self.look_for_links(map.system(), cx);
        self.ask_about_ground(map.system(), cx);
        drop(map);
        self.follow_ground(cx);
        let Some(map) = self.map().cloned() else {
            return;
        };
        let map = map.borrow();
        let mut found = checks::check(map.system(), self.problems.links.missing());
        // Worst first stays: a warning goes before the first note.
        let mut warnings = checks::placed_by_hand(map.system(), &self.problems.carried);
        let grounds = self.problems.planets.grounds();
        warnings.extend(checks::on_planets(map.system(), grounds));
        let at = found.partition_point(|finding| finding.level() <= Level::Warning);
        found.splice(at..at, warnings);
        let mut worst = BTreeMap::new();
        for (at, finding) in found.iter().enumerate() {
            if finding.intended.is_none() {
                // They are sorted: the first one is the worst.
                worst.entry(finding.body.clone()).or_insert(at);
            }
        }
        let problems = &mut self.problems;
        problems.seen = Some(map.edits());
        problems.found = found;
        problems.worst = worst;
        let there = |asking: &Asking| {
            let mut found = problems.found.iter();
            found.any(|f| f.check == asking.check && f.body == asking.body)
        };
        if !problems.asking.as_ref().is_some_and(there) {
            problems.asking = None;
        }
        drop(map);
        self.report_opened();
    }

    /// Every finding with its text, for the assistant.
    pub(crate) fn told_problems(&mut self, cx: &mut Context<Self>) -> Vec<(Finding, String)> {
        self.fresh_problems(cx);
        let Some(map) = self.map().map(|map| map.borrow()) else {
            return Vec::new();
        };
        let found = self.problems.found.iter();
        found
            .map(|finding| (finding.clone(), text::text(map.system(), finding)))
            .collect()
    }

    /// Looks again at the next chance, although the system is the same.
    fn check_again(&mut self, cx: &mut Context<Self>) {
        self.problems.seen = None;
        cx.notify();
    }

    /// The finding that matters most for a body, unless it was accepted.
    fn worst_of(&self, id: &BodyId) -> Option<&Finding> {
        let at = *self.problems.worst.get(id)?;
        self.problems.found.get(at)
    }

    fn fix(&mut self, finding: &Finding, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        let name = self.name_of(std::slice::from_ref(&finding.body));
        let fix = |system: &mut System, random: &mut Random| checks::fix(system, finding, random);
        let text = match self.edit(What::Repair, name.clone(), fix, cx) {
            Some(Ok(())) => t!("Orrery.Problem.Fixed", name = name),
            Some(Err(Stuck::Locked(name))) => t!("Orrery.Say.Locked", name = name),
            Some(Err(Stuck::NoRoom)) => t!("Orrery.Problem.NoRoom", name = name),
            None => return,
        };
        self.say(text.to_string(), cx);
    }

    /// Asks why a warning is kept. The answer may be empty.
    fn ask_reason(&mut self, finding: &Finding, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        let hint = t!("Orrery.Problem.ReasonHint").to_string();
        let reason = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        reason.update(cx, |reason, cx| reason.focus(window, cx));
        let events = cx.subscribe_in(
            &reason,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.accept_problem(cx);
                    window.focus(&this.focus, cx);
                }
            },
        );
        self.problems.asking = Some(Asking {
            check: finding.check,
            body: finding.body.clone(),
            reason,
            _events: events,
        });
        cx.notify();
    }

    /// Keeps the warning whose reason was asked for.
    fn accept_problem(&mut self, cx: &mut Context<Self>) {
        let Some(asking) = self.problems.asking.take() else {
            return;
        };
        let mut found = self.problems.found.iter();
        let finding = found.find(|f| f.check == asking.check && f.body == asking.body);
        let Some(finding) = finding.cloned() else {
            return;
        };
        let reason = asking.reason.read(cx).value();
        let name = self.name_of(std::slice::from_ref(&finding.body));
        let accept =
            |system: &mut System, _: &mut Random| checks::accept(system, &finding, &reason);
        self.edit(What::Intend, name.clone(), accept, cx);
        let text = t!("Orrery.Problem.Accepted", name = name).to_string();
        self.say(text, cx);
    }

    /// Shows an accepted warning again.
    fn take_back_problem(&mut self, finding: &Finding, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        let name = self.name_of(std::slice::from_ref(&finding.body));
        let take_back = |system: &mut System, _: &mut Random| checks::take_back(system, finding);
        self.edit(What::Intend, name, take_back, cx);
    }

    /// Selects the body of a finding and flies there.
    fn go_to_problem(&mut self, id: &BodyId, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        self.select([id.clone()]);
        self.run(Command::FlyToSelected, cx);
        cx.notify();
    }

    /// How many findings of a level there are, without the accepted ones.
    fn count_problems(&self, level: Level) -> usize {
        let found = self.problems.found.iter();
        let open = found.filter(|f| f.intended.is_none() && f.level() == level);
        open.count()
    }
}

/// Which links of a system lead somewhere is looked up for these.
fn links_of(system: &System) -> BTreeSet<String> {
    let bodies = system.bodies.values();
    let links = bodies.clone().filter_map(|b| b.content.as_deref());
    let files = bodies
        .filter_map(|b| b.look.as_ref())
        .flat_map(|look| look.files());
    let links = links.map(str::trim).filter(|link| !link.is_empty());
    let mut links: BTreeSet<String> = links.chain(files).map(str::to_owned).collect();
    // Jump points whose far end is in another file.
    for body in system.bodies.values() {
        let Some(jump) = &body.jump else { continue };
        if system.id.is_empty() || jump.to_system_id != system.id {
            links.insert(links::ask(system, body, jump));
        }
    }
    links
}
