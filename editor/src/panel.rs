//! The tab that shows one solar system: buttons above, presets beside the map.

use crate::cards::Card;
use crate::editing::{new_random, Message};
use crate::map::{self, Map};
use crate::menus::OpenMenu;
use crate::palette::palette;
use crate::pointer::{Held, Tip};
use crate::speak::Step;
use editor_task_queue::{TaskDescription, TaskDuration};
use glam::DVec2;
use gpui::*;
use orrery_core::{BodyId, FileNote, Loaded, Random, System};
use orrery_design::edits::parent::Keep;
use plugin_editor_api::{DocumentId, Redo, SharedHistory, Undo, UndoService};
use rust_i18n::t;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use ui::dock::{Panel, PanelEvent};
use ui::{h_flex, v_flex, ActiveTheme as _, IconName, UiAppearance};
use ui_common::in_task::InTask as _;

/// What a tab shows.
enum Content {
    /// The file has not been read yet.
    Opening,
    /// Why the file could not be read. It is never written over.
    Broken(String),
    Open {
        map: Rc<RefCell<Map>>,
        /// What is unusual about the file.
        notes: Vec<String>,
    },
}

/// An open `.starsystem` file.
pub struct StarSystemEditor {
    path: PathBuf,
    content: Content,
    /// The steps that can be undone. The editor's Edit menu sees them too.
    pub(crate) history: SharedHistory<Step>,
    pub(crate) random: Random,
    /// What a mouse button that is down does.
    pub(crate) held: Option<Held>,
    /// Where the pointer last was during a drag.
    pub(crate) last_place: Point<Pixels>,
    pub(crate) tip: Option<Tip>,
    pub(crate) card: Option<Card>,
    pub(crate) menu: Option<(OpenMenu, Subscription)>,
    pub(crate) message: Option<Message>,
    /// Whether dragged values snap. A held key turns it off for a moment.
    pub(crate) snap: bool,
    /// The last answer to what a body keeps with a new parent.
    pub(crate) keep: Keep,
    /// Reads the file. Dropping it with the tab forgets the result.
    _reading: Task<()>,
    pub(crate) focus: FocusHandle,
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
    pub fn new(path: PathBuf, undo: &UndoService, cx: &mut Context<Self>) -> Self {
        let history = SharedHistory::<Step>::default();
        undo.adopt(&DocumentId::for_path(&path), &history);
        let file = path.clone();
        let reading = cx.in_task(
            TaskDescription::new("Read star system", "orrery", TaskDuration::Short),
            move |_| read(&file),
            |editor, loaded, cx| {
                editor.content = match loaded {
                    Ok(Loaded { system, notes }) => Content::Open {
                        notes: notes.iter().map(|note| note_text(&system, note)).collect(),
                        map: Rc::new(RefCell::new(Map::new(system))),
                    },
                    Err(reason) => Content::Broken(reason),
                };
                cx.notify();
            },
        );
        Self {
            content: Content::Opening,
            history,
            random: new_random(),
            held: None,
            last_place: Point::default(),
            tip: None,
            card: None,
            menu: None,
            message: None,
            snap: true,
            keep: Keep::default(),
            _reading: reading,
            path,
            focus: cx.focus_handle(),
        }
    }

    pub(crate) fn map(&self) -> Option<&Rc<RefCell<Map>>> {
        match &self.content {
            Content::Open { map, .. } => Some(map),
            _ => None,
        }
    }

    /// A plain page, for when there is no map.
    fn page(&self, heading: String, line: String, cx: &App) -> Div {
        v_flex()
            .p_4()
            .gap_2()
            .child(div().text_lg().child(heading))
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child(line),
            )
    }

    /// The map with what is written on top of it.
    fn map_area(
        &self,
        map: &Rc<RefCell<Map>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let faint = rgb(0x7c8594);
        let (scale_note, count) = {
            let map = map.borrow();
            let spread = map.goal().is_none_or(|camera| camera.spread > 0.5);
            let note = if spread {
                t!("Orrery.Map.NotToScale")
            } else {
                t!("Orrery.Map.ToScale")
            };
            (note.to_string(), map.system().bodies.len())
        };
        let hint = match (&self.message, count) {
            (Some(message), _) => message.text.clone(),
            (None, 0) => t!("Orrery.Map.Empty").to_string(),
            (None, 1) => t!("Orrery.Map.FirstHint").to_string(),
            (None, _) => t!("Orrery.Map.Hint").to_string(),
        };
        let words = || div().absolute().left_3().text_xs().text_color(faint);
        self.with_pointer(div().id("orrery-map"), cx)
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .child(map::element(map, window))
            .child(words().top_2().child(scale_note))
            .child(words().bottom_2().child(hint))
            .children(self.card(cx))
            .children(self.tip(&map.borrow()))
    }

    /// The text beside the pointer.
    fn tip(&self, map: &Map) -> Option<impl IntoElement> {
        let tip = self.tip.as_ref()?;
        let count = tip.lines.len() + usize::from(tip.snapped.is_some());
        let room = DVec2::new(290.0, 14.0 + 17.0 * count as f64);
        // Beside the pointer, and never past the edge of the map.
        let at = (map.local(tip.at) + DVec2::splat(18.0))
            .min(map.size() - room)
            .max(DVec2::ZERO);
        Some(
            v_flex()
                .absolute()
                .left(px(at.x as f32))
                .top(px(at.y as f32))
                .px_2()
                .py_1()
                .text_xs()
                .rounded_md()
                .border_1()
                .border_color(rgb(0x3f3f46))
                .bg(rgba(0x18181bf2))
                .text_color(rgb(0xd4d8e0))
                .children(tip.lines.iter().map(|line| div().child(line.clone())))
                .children(tip.snapped.iter().map(|why| {
                    let line = div().text_color(rgb(0x60a5fa));
                    line.child(why.clone())
                })),
        )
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = v_flex()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.key_down(event, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.undo(true, cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.undo(false, cx)))
            .bg(cx.theme().background);
        match &self.content {
            Content::Opening => {
                tab.child(self.page(t!("Orrery.Tab.Loading").to_string(), String::new(), cx))
            }
            Content::Broken(reason) => {
                let heading = t!("Orrery.File.Broken").to_string();
                tab.child(self.page(heading, reason.clone(), cx))
            }
            Content::Open { map, notes } => {
                map.borrow_mut().smooth = !UiAppearance::get(cx).reduced_motion;
                let warning = cx.theme().warning;
                let notes = notes.iter().map(|note| {
                    let line = div().px_3().py_1().text_xs().text_color(warning);
                    line.child(note.clone())
                });
                let map = self.map_area(map, window, cx);
                self.with_drags(tab, cx)
                    .child(self.toolbar(cx))
                    .children(notes)
                    .child(
                        h_flex()
                            .flex_1()
                            .min_h_0()
                            .items_stretch()
                            .child(palette(cx))
                            .child(map),
                    )
                    .children(self.shown_menu())
            }
        }
    }
}
