//! Opens files in tabs of the editor, for buttons and menus that have no window
//! of their own at hand.
//!
//! The editor's own command does the work: it goes to the tab that has the file
//! already, or makes one. It must not run on the thread that draws, so each
//! request gets a short thread.

use crate::assistant;
use editor_task_queue::{spawn_thread, ThreadRole, ThreadSpec};
use gpui::App;
use orrery_core::BodyId;
use pulsar_mcp::{Content, McpToolRegistration, ToolResult};
use std::path::Path;
use std::time::Duration;
use ui::notification::Notification;
use ui::{ContextModal as _, Root};
use ui_common::ui_call;

/// The editor's command that shows a file in a tab.
const OPEN_FILE: &str = "editor_open_file";
/// How long the thread that draws may take for something small.
const WAIT: Duration = Duration::from_secs(10);

/// Shows a solar system on its map, with `body` picked. `file` is a full path or
/// one that starts at the project's folder.
pub(crate) fn open_map(file: String, body: Option<BodyId>) {
    on_a_thread(move || {
        show_tab(Path::new(&file))?;
        let Some(body) = body else {
            return Ok(());
        };
        ui_call::call(WAIT, move |cx| {
            if let Some(tab) = assistant::tab_of(Path::new(&file), cx) {
                tab.update(cx, |tab, cx| tab.pick_when_open(body, cx));
            }
        })
    });
}

/// Shows the map of a system with the card that chooses where `body` leads.
pub(crate) fn pick_again(file: String, body: BodyId) {
    on_a_thread(move || {
        show_tab(Path::new(&file))?;
        ui_call::call(WAIT, move |cx| {
            if let Some(tab) = assistant::tab_of(Path::new(&file), cx) {
                tab.update(cx, |tab, cx| tab.pick_again(body, cx));
            }
        })
    });
}

/// Does `work` beside the thread that draws. Says why when it fails.
pub(crate) fn on_a_thread(work: impl FnOnce() -> Result<(), String> + Send + 'static) {
    let spec = ThreadSpec::new("orrery-open", ThreadRole::Io).owner("orrery");
    let started = spawn_thread(spec, move || {
        if let Err(why) = work() {
            tell_now(why);
        }
    });
    if let Err(error) = started {
        tracing::warn!("orrery could not start a thread: {error}");
    }
}

/// Goes to the tab of `file`, or opens one. Not for the thread that draws.
pub(crate) fn show_tab(file: &Path) -> Result<(), String> {
    let wanted = serde_json::json!({ "path": file.to_string_lossy() });
    use_tool(OPEN_FILE, &wanted).map(|_| ())
}

/// Does what a tool of the editor or of another plugin does, found by its name.
/// Not for the thread that draws.
pub(crate) fn use_tool(name: &str, wanted: &serde_json::Value) -> Result<ToolResult, String> {
    let tool = pulsar_plugins::registered::<McpToolRegistration>()
        .find(|tool| tool.name == name)
        .ok_or_else(|| format!("This editor has no \"{name}\"."))?;
    let answer = (tool.call)(&wanted.to_string());
    if !answer.is_error {
        return Ok(answer);
    }
    let said = answer.content.into_iter().find_map(|part| match part {
        Content::Text(text) => Some(text),
        Content::Image { .. } => None,
    });
    Err(said.unwrap_or_else(|| format!("\"{name}\" did not work.")))
}

/// Shows a message in a corner of the editor, from any thread.
pub(crate) fn tell(message: String) {
    on_a_thread(move || {
        tell_now(message);
        Ok(())
    });
}

fn tell_now(message: String) {
    tracing::info!("orrery: {message}");
    let _ = ui_call::call(WAIT, move |cx: &mut App| {
        // The window in use, or else the main one. Small windows of other kinds
        // cannot show messages.
        let windows = cx.active_window().into_iter().chain(cx.windows());
        let window = windows
            .filter_map(|window| window.downcast::<Root>())
            .next();
        if let Some(window) = window {
            let _ = window.update(cx, |_, window, cx| {
                // Later: the window is being changed right now.
                window.defer(cx, |window, cx| {
                    window.push_notification(Notification::info(message), cx);
                });
            });
        }
    });
}
