//! The tab that shows one solar system.

use editor_task_queue::{TaskDescription, TaskDuration};
use gpui::*;
use orrery_core::{BodyId, FileNote, Loaded, System};
use rust_i18n::t;
use std::path::{Path, PathBuf};
use ui::dock::{Panel, PanelEvent};
use ui::{v_flex, ActiveTheme as _, IconName};
use ui_common::in_task::InTask as _;

/// An open `.starsystem` file.
pub struct StarSystemEditor {
    path: PathBuf,
    /// The system, or why its file could not be read. Nothing until the file has
    /// been read. A file that could not be read is never written over.
    loaded: Option<Result<Loaded, String>>,
    /// Reads the file. Dropping it with the tab forgets the result.
    _reading: Task<()>,
    focus: FocusHandle,
}

fn read(path: &Path) -> Result<Loaded, String> {
    let text = engine_fs::virtual_fs::read_to_string(path).map_err(|error| error.to_string())?;
    orrery_core::from_text(&text).map_err(|error| error.to_string())
}

/// What a note about the file says to the designer.
fn note_text(system: &System, note: &FileNote) -> String {
    let name = |id: &BodyId| {
        system
            .body(id)
            .map_or_else(|| id.to_string(), |body| body.name.clone())
    };
    match note {
        FileNote::Newer { .. } => t!("Orrery.File.Newer").to_string(),
        FileNote::MissingParent { body, .. } => {
            t!("Orrery.File.MissingParent", body = name(body)).to_string()
        }
        FileNote::Loop { body } => t!("Orrery.File.Loop", body = name(body)).to_string(),
    }
}

impl StarSystemEditor {
    pub fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
        let file = path.clone();
        let reading = cx.in_task(
            TaskDescription::new("Read star system", "orrery", TaskDuration::Short),
            move |_| read(&file),
            |editor, loaded, cx| {
                editor.loaded = Some(loaded);
                cx.notify();
            },
        );
        Self {
            loaded: None,
            _reading: reading,
            path,
            focus: cx.focus_handle(),
        }
    }

    /// The lines the tab shows: a heading, then plain text.
    fn lines(&self) -> (String, Vec<String>) {
        match &self.loaded {
            None => (t!("Orrery.Tab.Loading").to_string(), Vec::new()),
            Some(Ok(Loaded { system, notes })) => {
                let count = system.bodies.len();
                let mut lines = vec![t!("Orrery.Tab.Bodies", count = count).to_string()];
                lines.extend(notes.iter().map(|note| note_text(system, note)));
                lines.push(t!("Orrery.Tab.Empty").to_string());
                (system.name.clone(), lines)
            }
            Some(Err(reason)) => (t!("Orrery.File.Broken").to_string(), vec![reason.clone()]),
        }
    }
}

impl EventEmitter<PanelEvent> for StarSystemEditor {}

impl Focusable for StarSystemEditor {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for StarSystemEditor {
    fn panel_name(&self) -> &'static str {
        "star_system_editor"
    }

    fn tab_name(&self, _cx: &App) -> Option<SharedString> {
        let name = self.path.file_name()?;
        Some(name.to_string_lossy().into_owned().into())
    }

    fn tab_icon(&self, _cx: &App) -> Option<IconName> {
        Some(crate::provider::ICON)
    }

    fn panel_file_path(&self, _cx: &App) -> Option<PathBuf> {
        Some(self.path.clone())
    }

    fn title(&self, _window: &Window, cx: &App) -> AnyElement {
        self.tab_name(cx)
            .unwrap_or_else(|| t!("Orrery.Tab.Name").to_string().into())
            .into_any_element()
    }
}

impl Render for StarSystemEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (heading, lines) = self.lines();
        v_flex()
            .size_full()
            .track_focus(&self.focus)
            .bg(cx.theme().background)
            .p_4()
            .gap_2()
            .child(div().text_lg().child(heading))
            .children(lines.into_iter().map(|line| {
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(line)
            }))
    }
}
