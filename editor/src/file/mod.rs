//! The file of the tab: saving it whole, noticing changes from outside, and a
//! recovery copy for when the editor closes unexpectedly.
//!
//! - [`disk`]: the reading and writing itself, in the background.
//! - [`notices`]: the bars that ask what to do.

pub(crate) mod disk;
pub(crate) mod notices;

use crate::panel::Content;
use crate::{layout, library, StarSystemEditor};
use disk::{Keeper, Opened, Print, Saved};
use editor_task_queue::{TaskDescription, TaskDuration};
use gpui::*;
use orrery_component::library as library_of_levels;
use orrery_core::System;
use orrery_design::edits::What;
use plugin_editor_api::undo::lock;
use rust_i18n::t;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ui_common::in_task::InTask as _;

/// How long after an edit the recovery copy is written.
const KEEP_AFTER: Duration = Duration::from_secs(3);

/// Someone else changed the file.
struct Outside {
    print: Print,
    /// It was found while saving, so "Keep mine" saves at once.
    saving: bool,
}

/// What the tab knows about its file.
pub(crate) struct FileState {
    pub path: PathBuf,
    /// The file as it was when it was last read or written.
    base: Option<Print>,
    saving: Option<Task<()>>,
    /// Save was asked for again meanwhile.
    again: bool,
    /// The system is not in the file, whatever the undo history says.
    pub(crate) unwritten: bool,
    /// Why the last save or copy failed.
    problem: Option<String>,
    outside: Option<Outside>,
    /// The copy that was found on opening. Until the designer answers, it is not
    /// touched.
    offer: Option<System>,
    keeper: Keeper,
    /// Counts saves and copies. See [`Keeper`].
    number: u64,
    keep_timer: Option<Task<()>>,
    keeping: Option<Task<()>>,
    /// Reading the file, or looking whether it changed.
    reading: Option<Task<()>>,
}

fn short(name: &'static str) -> TaskDescription {
    TaskDescription::new(name, "orrery", TaskDuration::Short)
}

impl FileState {
    pub fn new(path: PathBuf) -> Self {
        Self {
            keeper: Keeper::beside(&path),
            path,
            base: None,
            saving: None,
            again: false,
            unwritten: false,
            problem: None,
            outside: None,
            offer: None,
            number: 0,
            keep_timer: None,
            keeping: None,
            reading: None,
        }
    }

    pub fn name(&self) -> Option<String> {
        let name = self.path.file_name()?;
        Some(name.to_string_lossy().into_owned())
    }

    fn next_number(&mut self) -> u64 {
        self.number += 1;
        self.number
    }
}

impl StarSystemEditor {
    /// Whether closing the tab now would lose something.
    pub(crate) fn is_unsaved(&self) -> bool {
        self.map().is_some()
            && (self.file.unwritten || self.file.saving.is_some() || lock(&self.history).is_dirty())
    }

    /// The system changed without a step to undo. After an edit it is unsaved
    /// already; otherwise what it follows changed in another file.
    pub(crate) fn follows_outside(&mut self) {
        if !self.is_unsaved() {
            self.file.unwritten = true;
        }
    }

    pub(crate) fn is_file(&self, path: &Path) -> bool {
        let project = self.project.as_deref().unwrap_or(Path::new(""));
        orrery_component::library::is_same_file(&project.join(path), self.path())
    }

    pub(crate) fn path(&self) -> &Path {
        &self.file.path
    }

    /// Reads the file for the first time.
    pub(crate) fn open_file(&mut self, cx: &mut Context<Self>) {
        let (path, keeper) = (self.file.path.clone(), self.file.keeper.clone());
        let project = self.project.clone();
        self.file.reading = Some(cx.in_task(
            short("Read solar system"),
            move |_| {
                let beside = (layout::read(), library::read(project.as_deref()));
                (disk::open(&path, &keeper), beside)
            },
            |this, (opened, (panels, presets)), cx| {
                this.file.reading = None;
                this.saved_layout = panels;
                this.library = presets;
                match opened {
                    Ok(Opened {
                        loaded,
                        print,
                        kept,
                    }) => {
                        this.file.base = Some(print);
                        this.file.offer = kept;
                        this.content = Content::open(loaded);
                        this.report_when_ready();
                        this.follow_moved(cx);
                        if let Some(body) = this.to_pick.take() {
                            if std::mem::take(&mut this.to_relink) {
                                this.pick_again(body, cx);
                            } else {
                                this.pick_when_open(body, cx);
                            }
                        }
                    }
                    Err(reason) => this.content = Content::Broken(reason),
                }
                cx.notify();
            },
        ));
    }

    /// Writes the system to the file.
    pub(crate) fn save(&mut self, cx: &mut Context<Self>) {
        // A value that is still being typed counts, and one that is dragged is not
        // decided yet.
        self.finish_typing(cx);
        let Some(map) = self.map().filter(|_| self.held.is_none()).cloned() else {
            return;
        };
        if self.file.saving.is_some() {
            self.file.again = true;
            return;
        }
        let text = orrery_core::to_text(map.borrow().system());
        let text = match text {
            Ok(text) => text,
            Err(error) => {
                self.file.problem = Some(error.to_string());
                cx.notify();
                return;
            }
        };
        self.report_before_saving();
        let edited = self.is_unsaved();
        // What is edited from now on is not in the file.
        lock(&self.history).mark_saved();
        let number = self.file.next_number();
        let (path, base) = (self.file.path.clone(), self.file.base);
        // The old copy is still to be answered for: leave it there.
        let answered = self.file.offer.is_none();
        let keeper = answered.then(|| self.file.keeper.clone());
        self.file.saving = Some(cx.in_task(
            short("Save solar system"),
            move |_| {
                let saved = disk::save(&path, &text, base, edited);
                let copy = match (&saved, keeper) {
                    (Saved::Done(_), Some(keeper)) => keeper.remove(number),
                    _ => Ok(()),
                };
                (saved, copy.err())
            },
            |this, (saved, copy_problem), cx| this.saved(saved, copy_problem, cx),
        ));
        cx.notify();
    }

    /// How the last save went, for the assistant. `None` while it is under way.
    pub(crate) fn save_result(&self) -> Option<Result<(), String>> {
        if self.file.saving.is_some() {
            return None;
        }
        Some(if self.file.outside.is_some() {
            Err(t!("Orrery.File.Outside").to_string())
        } else {
            self.file.problem.clone().map_or(Ok(()), Err)
        })
    }

    fn saved(&mut self, saved: Saved, copy_problem: Option<String>, cx: &mut Context<Self>) {
        self.file.saving = None;
        self.file.problem = None;
        match saved {
            Saved::Done(print) => {
                self.file.base = Some(print);
                self.file.unwritten = false;
                self.file.outside = None;
                self.report_saved();
                if !self.is_unsaved() {
                    library_of_levels::unsaved_was_saved(self.path());
                }
                self.file.problem =
                    copy_problem.map(|why| t!("Orrery.File.CopyProblem", why = why).to_string());
                self.say(t!("Orrery.File.Saved").to_string(), cx);
            }
            Saved::Changed(print) => {
                self.file.unwritten = true;
                self.file.outside = Some(Outside {
                    print,
                    saving: true,
                });
            }
            Saved::Failed(why) => {
                self.file.unwritten = true;
                self.file.problem = Some(t!("Orrery.File.SaveProblem", why = why).to_string());
            }
        }
        if std::mem::take(&mut self.file.again) && self.file.outside.is_none() {
            self.save(cx);
        }
        self.keep_copy(cx);
        cx.notify();
    }

    /// Looks whether someone changed the file, for when the designer comes back to
    /// the tab.
    pub(crate) fn look_outside(&mut self, cx: &mut Context<Self>) {
        let busy = self.file.reading.is_some() || self.file.saving.is_some();
        if busy || self.file.outside.is_some() || self.map().is_none() {
            return;
        }
        let (path, project) = (self.file.path.clone(), self.project.clone());
        self.file.reading = Some(cx.in_task(
            short("Check solar system"),
            move |_| (disk::print(&path), library::read(project.as_deref())),
            |this, (print, presets), cx| {
                this.file.reading = None;
                // Presets may have been added too.
                this.library = presets;
                this.forget_links(cx);
                // A save may have run meanwhile: it looked for itself.
                if this.file.saving.is_some() {
                    return;
                }
                match print {
                    Ok(Some(print)) if Some(print) != this.file.base => {
                        this.file.outside = Some(Outside {
                            print,
                            saving: false,
                        });
                    }
                    // The file is gone, so it holds nothing of this.
                    Ok(None) => this.file.unwritten = true,
                    // Unchanged, or unreadable at the moment: saving will tell.
                    Ok(Some(_)) | Err(_) => {}
                }
            },
        ));
    }

    /// The designer keeps their own version. The next save replaces the other one.
    fn keep_mine(&mut self, cx: &mut Context<Self>) {
        let Some(outside) = self.file.outside.take() else {
            return;
        };
        self.file.base = Some(outside.print);
        self.file.unwritten = true;
        if outside.saving {
            self.save(cx);
        }
        self.keep_copy(cx);
        cx.notify();
    }

    /// Takes over the file as it is on the disk. It is one step to undo, which
    /// brings back what was here.
    fn load_theirs(&mut self, cx: &mut Context<Self>) {
        self.leave_typing();
        self.cancel_held(cx);
        let (path, keeper) = (self.file.path.clone(), self.file.keeper.clone());
        self.file.reading = Some(cx.in_task(
            short("Read solar system"),
            move |_| disk::open(&path, &keeper),
            |this, opened, cx| {
                this.file.reading = None;
                match opened {
                    Ok(opened) => {
                        this.file.base = Some(opened.print);
                        this.file.outside = None;
                        this.file.unwritten = false;
                        this.file.problem = None;
                        this.take_over(What::Load, opened.loaded.system, cx);
                        lock(&this.history).mark_saved();
                        this.report_when_ready();
                        this.keep_copy(cx);
                    }
                    Err(why) => {
                        let why = t!("Orrery.File.LoadProblem", why = why);
                        this.file.problem = Some(why.to_string());
                    }
                }
                cx.notify();
            },
        ));
    }

    /// Replaces the whole system as one step to undo.
    fn take_over(&mut self, what: What, system: System, cx: &mut Context<Self>) {
        let name = self.file.name().unwrap_or_default();
        self.edit(what, name, |now, _| *now = system, cx);
    }

    fn restore_copy(&mut self, cx: &mut Context<Self>) {
        if let Some(system) = self.file.offer.take() {
            self.leave_typing();
            self.cancel_held(cx);
            self.take_over(What::Restore, system, cx);
        }
    }

    fn drop_copy(&mut self, cx: &mut Context<Self>) {
        self.file.offer = None;
        self.remove_copy(cx);
        // There may be edits already.
        self.keep_copy(cx);
        cx.notify();
    }

    /// Hands the system to the levels that show it, as soon as it differs from the
    /// file. Called after every change, and while something is dragged.
    pub(crate) fn share(&mut self) {
        let Some(map) = self.map().cloned() else {
            return;
        };
        let dragging = self.held.is_some();
        let unsaved = self.is_unsaved() || dragging;
        let now = (map.borrow().edits(), unsaved);
        if self.shared == Some(now) {
            return;
        }
        let nothing_yet = self.shared.is_none();
        self.shared = Some(now);
        if unsaved {
            // Taking hold of something changes nothing by itself.
            if !(nothing_yet && dragging) {
                library_of_levels::show_unsaved(self.path(), map.borrow().system().clone());
            }
        } else {
            library_of_levels::drop_unsaved(self.path());
        }
    }

    /// Writes a recovery copy a little later. Called after every change.
    pub(crate) fn keep_copy(&mut self, cx: &mut Context<Self>) {
        self.share();
        if self.file.keep_timer.is_some() || self.file.offer.is_some() {
            return;
        }
        self.file.keep_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(KEEP_AFTER).await;
            // The tab may be closed by now: then its copy is gone too.
            let _ = this.update(cx, |this, cx| {
                this.file.keep_timer = None;
                this.write_copy(cx);
            });
        }));
    }

    fn write_copy(&mut self, cx: &mut Context<Self>) {
        // A save that is under way takes care of it.
        if self.file.offer.is_some() || self.file.saving.is_some() {
            return;
        }
        if !self.is_unsaved() {
            self.remove_copy(cx);
            return;
        }
        let Some(map) = self.map() else { return };
        // A half-finished drag is a system like any other, so it may be kept.
        let Ok(text) = orrery_core::to_text(map.borrow().system()) else {
            return;
        };
        let (keeper, number) = (self.file.keeper.clone(), self.file.next_number());
        self.file.keeping = Some(cx.in_task(
            short("Keep recovery copy"),
            move |_| keeper.write(number, &text),
            |this, written, cx| {
                if let Err(why) = written {
                    let why = t!("Orrery.File.CopyProblem", why = why);
                    this.file.problem = Some(why.to_string());
                    cx.notify();
                }
            },
        ));
    }

    fn remove_copy(&mut self, cx: &mut Context<Self>) {
        let (keeper, number) = (self.file.keeper.clone(), self.file.next_number());
        self.file.keeping = Some(cx.in_task(
            short("Remove recovery copy"),
            move |_| keeper.remove(number),
            |_, _, _| {},
        ));
    }

    /// The tab closed. Its unsaved changes were given up, or there were none, so
    /// the copy is of no use. One that was not answered for stays.
    pub(crate) fn close_file(&mut self) {
        library_of_levels::drop_unsaved(self.path());
        if self.map().is_none() || self.file.offer.is_some() {
            return;
        }
        let keeper = self.file.keeper.clone();
        editor_task_queue::global().submit(short("Remove recovery copy"), move |_| {
            keeper.remove(u64::MAX)
        });
    }
}
