//! The tab that shows one solar system: buttons above, and the panels below.

use crate::cards::Card;
use crate::connections::Connections;
use crate::editing::{new_random, Message};
use crate::file::FileState;
use crate::inspector::Inspector;
use crate::layout::Layout;
use crate::level::show::Place;
use crate::library::Library;
use crate::map::{self, Map};
use crate::menus::OpenMenu;
use crate::outliner::Outline;
use crate::pointer::{Held, Tip};
use crate::problems::Problems;
use crate::speak::Step;
use crate::time::TimeBar;
use glam::DVec2;
use gpui::*;
use orrery_core::{BodyId, FileNote, Loaded, Random};
use orrery_design::edits::parent::Keep;
use plugin_editor_api::{DocumentId, Redo, SharedHistory, Undo, UndoService};
use rust_i18n::t;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use ui::dock::{DockAreaState, Panel, PanelEvent};
use ui::input::{InputEvent, InputState};
use ui::{v_flex, ActiveTheme as _, IconName, UiAppearance};

/// What a tab shows.
pub(crate) enum Content {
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

impl Content {
    pub fn open(Loaded { system, notes }: Loaded) -> Self {
        Self::Open {
            notes: notes.iter().filter_map(note_text).collect(),
            map: Rc::new(RefCell::new(Map::new(system))),
        }
    }
}

/// An open `.starsystem` file.
pub struct StarSystemEditor {
    pub(crate) file: FileState,
    /// The project's folder, which holds its presets.
    pub(crate) project: Option<PathBuf>,
    pub(crate) content: Content,
    /// The steps that can be undone. The editor's Edit menu sees them too.
    pub(crate) history: SharedHistory<Step>,
    pub(crate) random: Random,
    /// The body to pick once the file is read: somebody asked for it in the level.
    pub(crate) to_pick: Option<BodyId>,
    /// The body to pick also gets the card that chooses where it leads.
    pub(crate) to_relink: bool,
    /// The links are being looked for before a delete.
    pub(crate) deleting: Option<Task<()>>,
    /// Where the system was at the last look: in a level or not.
    pub(crate) place: Place,
    /// What the levels were last given: the edit, and whether it is unsaved.
    pub(crate) shared: Option<(u64, bool)>,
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
    /// The panels. Built when they are first shown.
    pub(crate) layout: Option<Layout>,
    /// How the panels were in the last session.
    pub(crate) saved_layout: Option<DockAreaState>,
    pub(crate) library: Library,
    pub(crate) preset_search: Entity<InputState>,
    pub(crate) outline: Outline,
    pub(crate) inspector: Inspector,
    pub(crate) problems: Problems,
    pub(crate) time: TimeBar,
    pub(crate) connections: Connections,
    pub(crate) focus: FocusHandle,
    /// This tab, for when only the app is at hand.
    this: WeakEntity<Self>,
    _events: [Subscription; 7],
}

/// What a note about the file says to the designer. The others are in the list of
/// problems, which follows every edit.
fn note_text(note: &FileNote) -> Option<String> {
    match note {
        FileNote::Newer { .. } => Some(t!("Orrery.File.Newer").to_string()),
        FileNote::MissingParent { .. } | FileNote::Loop { .. } => None,
    }
}

impl StarSystemEditor {
    pub fn new(
        path: PathBuf,
        project: Option<PathBuf>,
        undo: &UndoService,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        crate::actions::bind_keys(cx);
        let history = SharedHistory::<Step>::default();
        undo.adopt(&DocumentId::for_path(&path), &history);
        let mut search = |hint: String, cx: &mut Context<Self>| {
            cx.new(|cx| InputState::new(window, cx).placeholder(hint))
        };
        let presets = search(t!("Orrery.Preset.Search").to_string(), cx);
        let bodies = search(t!("Orrery.Outline.Search").to_string(), cx);
        let networked = search(t!("Orrery.Net.Search").to_string(), cx);
        let x_field = search(String::new(), cx);
        let y_field = search(String::new(), cx);
        let typed =
            |this: &mut Self, _: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.place_typed(cx);
                }
            };
        let events = [
            cx.subscribe(&x_field, typed),
            cx.subscribe(&y_field, typed),
            cx.subscribe(&networked, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe(&presets, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(
                &bodies,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::Change => cx.notify(),
                    InputEvent::PressEnter { .. } => this.go_to_found(window, cx),
                    _ => {}
                },
            ),
            // The file may have been changed in another program meanwhile.
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.look_outside(cx);
                }
            }),
            cx.on_release(|this, _| {
                this.close_file();
                this.report_nothing();
            }),
        ];
        let mut this = Self {
            file: FileState::new(path),
            project,
            content: Content::Opening,
            history,
            random: new_random(),
            to_pick: None,
            to_relink: false,
            deleting: None,
            place: Place::NoLevel,
            shared: None,
            held: None,
            last_place: Point::default(),
            tip: None,
            card: None,
            menu: None,
            message: None,
            snap: true,
            keep: Keep::default(),
            layout: None,
            saved_layout: None,
            library: Library::default(),
            preset_search: presets,
            outline: Outline::new(bodies, cx),
            inspector: Inspector::default(),
            problems: Problems::default(),
            time: TimeBar::new(window, cx),
            connections: Connections::new(networked, x_field.clone(), y_field.clone()),
            focus: cx.focus_handle(),
            this: cx.weak_entity(),
            _events: events,
        };
        this.open_file(cx);
        this
    }

    /// Goes to the search field of the outliner.
    pub(crate) fn find_body(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let search = if self.connections.on {
            &self.connections.search
        } else {
            &self.outline.search
        };
        search.update(cx, |search, cx| search.focus(window, cx));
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

    /// The map, and the time bar below it.
    pub(crate) fn map_part(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.follow_time(window, cx);
        v_flex()
            .size_full()
            .child(div().flex_1().min_h_0().child(self.map_area(window, cx)))
            .children(self.time_bar(cx))
            .into_any_element()
    }

    /// The map with what is written on top of it.
    fn map_area(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(map) = self.map() else {
            return div().into_any_element();
        };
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
            .size_full()
            .overflow_hidden()
            .child(map::element(map, window))
            .child(words().top_2().child(scale_note))
            .child(words().bottom_2().child(hint))
            .children(self.card(cx))
            .children(self.tip(&map.borrow()))
            .into_any_element()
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
        Some(self.file.name()?.into())
    }

    fn tab_icon(&self, _cx: &App) -> Option<IconName> {
        Some(crate::provider::ICON)
    }

    fn panel_file_path(&self, _cx: &App) -> Option<PathBuf> {
        Some(self.path().to_path_buf())
    }

    fn tab_unsaved(&self, _cx: &App) -> bool {
        self.is_unsaved()
    }

    fn set_active(&mut self, active: bool, _window: &mut Window, cx: &mut App) {
        if active {
            let this = self.this.clone();
            cx.defer(move |cx| {
                // The tab may be closed by then.
                let _ = this.update(cx, |this, cx| {
                    this.look_outside(cx);
                    // Other systems may have changed meanwhile.
                    if this.connections.on {
                        this.read_network(cx);
                    }
                });
            });
        }
    }

    fn title(&self, _window: &Window, cx: &App) -> AnyElement {
        self.tab_name(cx)
            .unwrap_or_else(|| t!("Orrery.Tab.Name").to_string().into())
            .into_any_element()
    }
}

impl Render for StarSystemEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.look_for_level();
        self.share();
        self.fresh_problems(cx);
        self.fresh_measure(cx);
        self.fresh_network(cx);
        self.fresh_place_fields(window, cx);
        let tab = v_flex()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.key_down(event, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.undo(true, cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.undo(false, cx)))
            .bg(cx.theme().background);
        let notes = match &self.content {
            Content::Open { notes, map } => {
                map.borrow_mut().smooth = !UiAppearance::get(cx).reduced_motion;
                notes
            }
            Content::Opening => {
                let page = self.page(t!("Orrery.Tab.Loading").to_string(), String::new(), cx);
                return tab.child(page);
            }
            Content::Broken(reason) => {
                let heading = t!("Orrery.File.Broken").to_string();
                return tab.child(self.page(heading, reason.clone(), cx));
            }
        };
        let tab = self
            .with_actions(self.with_drags(tab, cx), cx)
            .child(self.toolbar(cx))
            .child(self.notices(notes, cx))
            .children(self.shown_menu());
        let dock = self.dock(window, cx);
        // The dock gets a place of a known size. When the engine measures a dock by
        // its contents, and that comes out as high as the tab, a side that holds a
        // single panel is left without any height: only its title shows.
        let place = div().absolute().inset_0().child(dock);
        tab.child(div().relative().flex_1().min_h_0().child(place))
    }
}
