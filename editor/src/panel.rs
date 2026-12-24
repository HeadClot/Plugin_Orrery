//! The tab that shows one solar system: a row of buttons above the map.

use crate::map::{self, Map};
use crate::pointer::{Command, Drag};
use editor_task_queue::{TaskDescription, TaskDuration};
use glam::DVec2;
use gpui::*;
use orrery_core::{BodyId, FileNote, Loaded, System};
use orrery_design::chart::Reach;
use orrery_design::words;
use rust_i18n::t;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use ui::button::{Button, ButtonVariants as _};
use ui::dock::{Panel, PanelEvent};
use ui::{h_flex, v_flex, ActiveTheme as _, IconName, Selectable as _, Sizable as _, UiAppearance};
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
    /// The mouse button that is held down on the map, and what it does.
    pub(crate) drag: Option<Drag>,
    /// Where the pointer is on the map, while it is over a body or an orbit.
    pub(crate) pointer: Option<Point<Pixels>>,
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
    pub fn new(path: PathBuf, cx: &mut Context<Self>) -> Self {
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
            drag: None,
            pointer: None,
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

    /// The buttons that choose how the map is seen.
    fn toolbar(&self, map: &RefCell<Map>, cx: &mut Context<Self>) -> impl IntoElement {
        let map = map.borrow();
        let goal = map.goal();
        let spread = goal.is_none_or(|camera| camera.spread > 0.5);
        let tilted = goal.is_some_and(|camera| camera.tilt > 0.05);
        let button = |id: &'static str, label: String, tip: String, on: bool, does: Command| {
            Button::new(id)
                .label(label)
                .tooltip(tip)
                .small()
                .ghost()
                .selected(on)
                .on_click(cx.listener(move |this, _, _, cx| this.run(does, cx)))
        };
        let gap = || div().w_px().h_4().mx_1().bg(cx.theme().border);
        h_flex()
            .flex_none()
            .px_2()
            .py_1()
            .gap_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(button(
                "orrery-true-scale",
                t!("Orrery.View.TrueScale").to_string(),
                t!("Orrery.View.TrueScaleTip").to_string(),
                !spread,
                Command::Spread(false),
            ))
            .child(button(
                "orrery-spread-out",
                t!("Orrery.View.SpreadOut").to_string(),
                t!("Orrery.View.SpreadOutTip").to_string(),
                spread,
                Command::Spread(true),
            ))
            .child(gap())
            .child(button(
                "orrery-top",
                t!("Orrery.View.Top").to_string(),
                t!("Orrery.View.TopTip").to_string(),
                !tilted,
                Command::Tilt(false),
            ))
            .child(button(
                "orrery-tilted",
                t!("Orrery.View.Tilted").to_string(),
                t!("Orrery.View.TiltedTip").to_string(),
                tilted,
                Command::Tilt(true),
            ))
            .child(gap())
            .child(button(
                "orrery-fit-all",
                t!("Orrery.View.FitAll").to_string(),
                t!("Orrery.View.FitAllTip").to_string(),
                false,
                Command::FitAll,
            ))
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
        let hint = if count == 0 {
            t!("Orrery.Map.Empty")
        } else {
            t!("Orrery.Map.Hint")
        };
        let words = || div().absolute().left_3().text_xs().text_color(faint);
        self.with_pointer(div().id("orrery-map"), cx)
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .child(map::element(map, window))
            .child(words().top_2().child(scale_note))
            .child(words().bottom_2().child(hint.to_string()))
            .children(self.tip(&map.borrow()))
    }

    /// What the pointer is on: its name, how far out it is and how long it takes.
    fn tip(&self, map: &Map) -> Option<impl IntoElement> {
        const ROOM: DVec2 = DVec2::new(180.0, 74.0);
        let at = map.local(self.pointer?);
        let body = map.system().body(map.hovered.as_ref()?)?;
        let mut lines = vec![body.name.clone()];
        let reach = Reach::of(body);
        if body.field.is_some() {
            let (from, to) = (
                words::distance(reach.inner_km),
                words::distance(reach.outer_km),
            );
            lines.push(t!("Orrery.Map.Reach", from = from, to = to).to_string());
        } else if body.parent.is_some() {
            lines.push(words::distance(reach.average_km));
            lines.extend(words::days(map.system().orbit_time_days(body)));
        }
        // Beside the pointer, and never past the edge of the map.
        let at = (at + DVec2::splat(18.0))
            .min(map.size() - ROOM)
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
                .children(lines.into_iter().map(|line| div().child(line))),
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
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                this.key_down(event, cx);
            }))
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
                tab.child(self.toolbar(map, cx))
                    .children(notes)
                    .child(self.map_area(map, window, cx))
            }
        }
    }
}
