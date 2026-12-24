//! Changing the system while the map shows it.

use super::Map;
use glam::DVec2;
use orrery_core::{BodyId, System};
use orrery_design::chart::{Curves, Reach};
use orrery_design::edits::{self, room, Change, What};
use orrery_design::grab::{Drag, Moved};
use orrery_design::Chart;

/// How long distances take to settle after an edit.
const SECONDS: f64 = 0.25;
/// Below this size on the screen, what goes round a body is not what is looked at.
const SEEN_PX: f64 = 60.0;

/// The "Spread out" distances on their way from before an edit to after it.
pub(super) struct Glide {
    from: Curves,
    to: Curves,
    seconds: f64,
    still: Still,
}

/// What stays the same size on the screen meanwhile: these distances from this
/// body.
type Still = Option<(BodyId, Vec<f64>)>;

impl Map {
    /// Runs an edit, shows the result and reports what it changed.
    pub fn edit<R>(
        &mut self,
        what: What,
        name: String,
        edit: impl FnOnce(&mut System) -> R,
    ) -> (R, Option<Change>) {
        let before = self.system.clone();
        let (result, change) = edits::record(&mut self.system, what, name, edit);
        if change.is_some() {
            self.show_change(&before);
        }
        (result, change)
    }

    /// Takes a step back, or does it again.
    pub fn step(&mut self, change: &Change, back: bool) {
        let before = self.system.clone();
        if back {
            change.undo(&mut self.system);
        } else {
            change.redo(&mut self.system);
        }
        self.show_change(&before);
    }

    /// The system is another one now.
    fn edited(&mut self) {
        self.revision += 1;
        self.edits += 1;
    }

    /// A number that is another one after every change to the system.
    pub fn edits(&self) -> u64 {
        self.edits
    }

    /// One step of a drag. The curves of the map stand still meanwhile.
    pub fn drag(&mut self, drag: &Drag, at: DVec2, snap: bool) -> Option<Moved> {
        self.glide = None;
        let moved = drag.to(&self.view()?, at, snap)?;
        self.system.insert(moved.body.clone());
        room::balance(&mut self.system, drag.id());
        let mate = room::mate_of(&self.system, drag.id());
        let changed = std::iter::once(drag.id()).chain(&mate);
        self.chart.follow(&self.system, changed);
        self.edited();
        Some(moved)
    }

    /// Shows the system with other values of `changed`, while one is dragged by its
    /// label. The curves stand still meanwhile.
    pub fn show_step(&mut self, system: System, changed: &[BodyId]) {
        self.glide = None;
        self.system = system;
        let mates = changed
            .iter()
            .filter_map(|id| room::mate_of(&self.system, id));
        let mates: Vec<BodyId> = mates.collect();
        self.chart
            .follow(&self.system, changed.iter().chain(&mates));
        self.edited();
    }

    /// Lets go. `before` is the system from when the drag began.
    pub fn end_drag(&mut self, before: &System, what: What, name: &str) -> Option<Change> {
        let change = Change::between(what, name, before, &self.system);
        self.show_change(before);
        change
    }

    /// Puts the system back as it was when a drag began.
    pub fn cancel_drag(&mut self, before: System) {
        let dragged = std::mem::replace(&mut self.system, before);
        self.show_change(&dragged);
    }

    /// Shows the system after a change to it. `before` is what was shown.
    fn show_change(&mut self, before: &System) {
        let days = self.chart.days();
        let chart = Chart::new(&self.system, days);
        let old = std::mem::replace(&mut self.chart, chart);
        self.keep_looking(before, &old);
        let (from, to) = (old.curves().clone(), self.chart.curves().clone());
        self.glide = None;
        if from != to {
            let still = self.still(before);
            self.chart.set_curves(from.towards(&to, 0.0));
            if self.smooth {
                self.glide = Some(Glide {
                    from,
                    to,
                    seconds: 0.0,
                    still,
                });
            } else {
                self.set_curves(to, &still);
            }
        }
        let system = &self.system;
        let marks = &mut self.marks;
        marks.selected.retain(|id| system.body(id).is_some());
        marks.hovered = None;
        marks.held = None;
        self.edited();
    }

    /// Keeps the camera on something that is still there.
    fn keep_looking(&mut self, before: &System, old: &Chart) {
        let Some(motion) = &mut self.motion else {
            return;
        };
        let focus = motion.camera().focus.clone();
        let Some(root) = self.chart.root().cloned() else {
            self.motion = None;
            return;
        };
        if self.system.body(&focus).is_none() {
            let above = before.ancestors(&focus).into_iter().map(|body| &body.id);
            let mut left = above.chain(old.root());
            match left.find(|id| self.system.body(id).is_some()) {
                Some(id) => motion.follow(before, old, id),
                // The map starts over with the whole system in view.
                None => self.motion = None,
            }
        } else if old.root() == Some(&focus) && root != focus {
            motion.follow(&self.system, &self.chart, &root);
        }
    }

    /// The distances that should look the same after an edit: those of the bodies
    /// in view that it left alone.
    fn still(&self, before: &System) -> Still {
        let focus = &self.motion.as_ref()?.camera().focus;
        let view = self.view()?;
        let system = &self.system;
        let far = |id: &BodyId| {
            let children = system.children(Some(id));
            let reaches = children.iter().map(|body| Reach::of(body).average_km);
            view.pixels(Some(id), reaches.fold(0.0, f64::max))
        };
        let parent = system.body(focus)?.parent.as_ref();
        let around = parent.filter(|_| far(focus) < SEEN_PX).unwrap_or(focus);
        let children = system.children(Some(around));
        let left_alone = |id: &BodyId| before.body(id) == system.body(id);
        let all = |alone: bool| -> Vec<f64> {
            let kept = children
                .iter()
                .filter(|body| !alone || left_alone(&body.id));
            kept.map(|body| Reach::of(body).average_km).collect()
        };
        let some = Some(all(true)).filter(|kept| !kept.is_empty());
        Some((around.clone(), some.unwrap_or_else(|| all(false))))
    }

    /// Changes the distances on the map, and the camera so that what is in view
    /// stays as large as it was.
    fn set_curves(&mut self, curves: Curves, still: &Still) {
        if let (Some((parent, at_km)), Some(motion)) = (still, &mut self.motion) {
            let chart = &self.chart;
            motion.stretch(|spread| chart.stretch(&curves, parent, at_km, spread));
        }
        self.chart.set_curves(curves);
    }

    /// Ends the glide at once, for when the camera goes somewhere of its own: a
    /// place that is measured halfway would be wrong at the end.
    pub(super) fn end_glide(&mut self) {
        if let Some(glide) = self.glide.take() {
            self.chart.set_curves(glide.to);
            self.revision += 1;
        }
    }

    /// Moves the distances on. `true` while there is more to come.
    pub(super) fn glide_on(&mut self, seconds: f64) -> bool {
        let Some(mut glide) = self.glide.take() else {
            return false;
        };
        glide.seconds += seconds;
        let left = (1.0 - glide.seconds / SECONDS).max(0.0);
        // Fast at first, and slow at the end.
        let curves = if left > 0.0 {
            glide.from.towards(&glide.to, 1.0 - left * left * left)
        } else {
            glide.to.clone()
        };
        self.set_curves(curves, &glide.still);
        self.revision += 1;
        if left > 0.0 {
            self.glide = Some(glide);
        }
        self.glide.is_some()
    }
}
