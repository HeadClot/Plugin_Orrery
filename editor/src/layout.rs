//! Where the panels are. They sit in the engine's dock, so the designer can
//! resize them, put them behind each other and close them. The arrangement is
//! kept for the next session.

use crate::StarSystemEditor;
use editor_task_queue::{TaskDescription, TaskDuration};
use engine_fs::virtual_fs;
use gpui::*;
use rust_i18n::t;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use ui::dock::{
    register_panel, DockArea, DockAreaState, DockChannel, DockEvent, DockItem, DockPlacement,
    Panel, PanelEvent, PanelInfo, PanelState, PanelView,
};
use ui::workspace::Workspace;
use ui::IconName;

/// Keeps these panels apart from those of other editors. The others use 0 to 23.
const CHANNEL: DockChannel = DockChannel(24);
/// How long the arrangement must stay the same before it is written.
const SAVE_AFTER: Duration = Duration::from_millis(600);
/// A larger file is not one of ours.
const MOST_BYTES: usize = 256 * 1024;
/// Goes up when there is a new panel, so that older arrangements get it too.
const VERSION: usize = 2;
/// How high the list of problems is at first.
const PROBLEMS_HEIGHT: Pixels = px(130.0);

/// The parts of the tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Presets,
    Outliner,
    Map,
    Inspector,
    Problems,
}

impl Part {
    const ALL: [Self; 5] = [
        Self::Presets,
        Self::Outliner,
        Self::Map,
        Self::Inspector,
        Self::Problems,
    ];

    /// Its name in the saved arrangement.
    fn name(self) -> &'static str {
        match self {
            Self::Presets => "orrery-presets",
            Self::Outliner => "orrery-outliner",
            Self::Map => "orrery-map",
            Self::Inspector => "orrery-inspector",
            Self::Problems => "orrery-problems",
        }
    }

    fn title(self) -> String {
        match self {
            Self::Presets => t!("Orrery.Panel.Presets"),
            Self::Outliner => t!("Orrery.Panel.Outliner"),
            Self::Map => t!("Orrery.Panel.Map"),
            Self::Inspector => t!("Orrery.Panel.Inspector"),
            Self::Problems => t!("Orrery.Panel.Problems"),
        }
        .to_string()
    }

    /// Where it opens when it is shown again.
    fn home(self) -> DockPlacement {
        match self {
            Self::Presets | Self::Outliner => DockPlacement::Left,
            Self::Map => DockPlacement::Center,
            Self::Inspector => DockPlacement::Right,
            Self::Problems => DockPlacement::Bottom,
        }
    }
}

/// The dock, and the task that writes its arrangement.
pub(crate) struct Layout {
    workspace: Entity<Workspace>,
    _changes: Subscription,
    saving: Option<Task<()>>,
}

/// One panel. The tab does the work: a panel only shows its part of it.
struct PartPanel {
    editor: WeakEntity<StarSystemEditor>,
    part: Part,
    focus: FocusHandle,
    _follows: Option<Subscription>,
}

impl PartPanel {
    fn new(editor: WeakEntity<StarSystemEditor>, part: Part, cx: &mut Context<Self>) -> Self {
        let follows = editor
            .upgrade()
            .map(|editor| cx.observe(&editor, |_, _, cx| cx.notify()));
        Self {
            editor,
            part,
            focus: cx.focus_handle(),
            _follows: follows,
        }
    }
}

impl EventEmitter<PanelEvent> for PartPanel {}

impl Focusable for PartPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for PartPanel {
    fn panel_name(&self) -> &'static str {
        self.part.name()
    }

    fn title(&self, _window: &Window, _cx: &App) -> AnyElement {
        let title = div().text_sm().child(self.part.title());
        title.into_any_element()
    }

    fn tab_icon(&self, _cx: &App) -> Option<IconName> {
        None
    }

    fn dump(&self, _cx: &App) -> PanelState {
        PanelState {
            panel_name: self.panel_name().to_owned(),
            ..Default::default()
        }
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }
}

impl Render for PartPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let part = self.part;
        let shown = self.editor.upgrade().map(|editor| {
            // The panel is there, but the tab does the drawing.
            editor.update(cx, |editor, cx| editor.part(part, window, cx))
        });
        div().size_full().track_focus(&self.focus).children(shown)
    }
}

/// The tab whose panels are being built from a saved arrangement. The dock builds
/// them itself, and only knows their names.
struct Restoring(WeakEntity<StarSystemEditor>);

impl Global for Restoring {}

fn register(cx: &mut App) {
    if cx.has_global::<Restoring>() {
        return;
    }
    cx.set_global(Restoring(WeakEntity::new_invalid()));
    for part in Part::ALL {
        register_panel(cx, part.name(), move |_, _, _, _, cx| {
            let editor = cx.global::<Restoring>().0.clone();
            Box::new(cx.new(|cx| PartPanel::new(editor, part, cx)))
        });
    }
}

impl StarSystemEditor {
    fn part(&mut self, part: Part, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.connections.on {
            return match part {
                Part::Presets => self.network_presets(cx),
                Part::Outliner => self.network_list(cx),
                Part::Map => self.graph(window, cx),
                Part::Inspector => self.network_inspector(cx),
                Part::Problems => self.network_problems(cx),
            };
        }
        match part {
            Part::Presets => self.palette(cx).into_any_element(),
            Part::Outliner => self.outliner(cx).into_any_element(),
            Part::Map => self.map_part(window, cx),
            Part::Inspector => self.inspector(window, cx).into_any_element(),
            Part::Problems => self.problems_panel(cx),
        }
    }

    /// The dock with every panel, built when it is first shown.
    pub(crate) fn dock(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<Workspace> {
        if let Some(layout) = &self.layout {
            return layout.workspace.clone();
        }
        register(cx);
        let workspace =
            cx.new(|cx| Workspace::new_with_channel("orrery-workspace", CHANNEL, window, cx));
        let area = workspace.read(cx).dock_area().clone();
        let editor = cx.entity().downgrade();
        let restored = self.saved_layout.take().is_some_and(|mut state| {
            let version = state.version.take().unwrap_or(1);
            let had_problems = version >= VERSION;
            cx.set_global(Restoring(editor.clone()));
            let loaded = DockArea::load(&area, state, window, cx).is_ok();
            if loaded && !had_problems {
                add_problems(&editor, &area, window, cx);
            }
            loaded
        });
        if !restored {
            arrange(&editor, &area, window, cx);
        }
        let changes = cx.subscribe(&area, |this, _, event: &DockEvent, cx| {
            if matches!(event, DockEvent::LayoutChanged) {
                this.save_layout(cx);
            }
        });
        self.layout = Some(Layout {
            workspace: workspace.clone(),
            _changes: changes,
            saving: None,
        });
        workspace
    }

    fn dock_area(&self, cx: &App) -> Option<Entity<DockArea>> {
        let layout = self.layout.as_ref()?;
        Some(layout.workspace.read(cx).dock_area().clone())
    }

    /// Writes the arrangement once it has stopped changing.
    fn save_layout(&mut self, cx: &mut Context<Self>) {
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_AFTER).await;
            // The tab may be closed by now.
            let _ = this.update(cx, |this, cx| {
                let Some(area) = this.dock_area(cx) else {
                    return;
                };
                let mut state = area.read(cx).dump(cx);
                state.version = Some(VERSION);
                let about = TaskDescription::new("Save panels", "orrery", TaskDuration::Short);
                editor_task_queue::global().submit(about, move |_| write(&state));
            });
        });
        if let Some(layout) = &mut self.layout {
            layout.saving = Some(task);
        }
    }

    /// Puts the panels back where they were at first.
    pub(crate) fn reset_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(area) = self.dock_area(cx) {
            arrange(&cx.entity().downgrade(), &area, window, cx);
            self.save_layout(cx);
        }
    }

    /// Opens a panel where it belongs, unless it is open already.
    pub(crate) fn show_part(&mut self, part: Part, window: &mut Window, cx: &mut Context<Self>) {
        let Some(area) = self.dock_area(cx) else {
            return;
        };
        let (state, home) = (area.read(cx).dump(cx), part.home());
        if names(&state).iter().any(|name| name == part.name()) {
            // Its side of the dock may be folded away.
            let sides = [
                DockPlacement::Left,
                DockPlacement::Right,
                DockPlacement::Bottom,
            ];
            area.update(cx, |area, cx| {
                for side in sides {
                    let dock = match side {
                        DockPlacement::Left => &state.left_dock,
                        DockPlacement::Bottom => &state.bottom_dock,
                        _ => &state.right_dock,
                    };
                    let mut there = Vec::new();
                    if let Some(dock) = dock {
                        leaves(dock.panel(), &mut there);
                    }
                    let here = there.iter().any(|name| name == part.name());
                    if here && !area.is_dock_open(side, cx) {
                        area.toggle_dock(side, window, cx);
                    }
                }
            });
            self.say(
                t!("Orrery.Panel.IsOpen", panel = part.title()).to_string(),
                cx,
            );
            return;
        }
        let editor = cx.entity().downgrade();
        let panel: Arc<dyn PanelView> = Arc::new(cx.new(|cx| PartPanel::new(editor, part, cx)));
        area.update(cx, |area, cx| area.add_panel(panel, home, None, window, cx));
    }
}

/// Puts the list of problems below the map.
fn add_problems(
    editor: &WeakEntity<StarSystemEditor>,
    area: &Entity<DockArea>,
    window: &mut Window,
    cx: &mut App,
) {
    let panel = cx.new(|cx| PartPanel::new(editor.clone(), Part::Problems, cx));
    let panel: Arc<dyn PanelView> = Arc::new(panel);
    let problems = DockItem::tabs(vec![panel], Some(0), &area.downgrade(), window, cx);
    area.update(cx, |area, cx| {
        area.set_bottom_dock(problems, Some(PROBLEMS_HEIGHT), true, window, cx);
    });
}

/// Presets above the outliner on the left, the map with the problems below it, and
/// the inspector on the right.
fn arrange(
    editor: &WeakEntity<StarSystemEditor>,
    area: &Entity<DockArea>,
    window: &mut Window,
    cx: &mut App,
) {
    let dock = area.downgrade();
    let tabs = |part: Part, window: &mut Window, cx: &mut App| {
        let panel = cx.new(|cx| PartPanel::new(editor.clone(), part, cx));
        let panel: Arc<dyn PanelView> = Arc::new(panel);
        DockItem::tabs(vec![panel], Some(0), &dock, window, cx)
    };
    let presets = tabs(Part::Presets, window, cx);
    let outliner = tabs(Part::Outliner, window, cx);
    let map = tabs(Part::Map, window, cx);
    let inspector = tabs(Part::Inspector, window, cx);
    let left = DockItem::split_with_sizes(
        Axis::Vertical,
        vec![presets, outliner],
        vec![Some(px(330.0)), None],
        &dock,
        window,
        cx,
    );
    area.update(cx, |area, cx| {
        area.set_center(map, window, cx);
        area.set_left_dock(left, Some(px(240.0)), true, window, cx);
        area.set_right_dock(inspector, Some(px(300.0)), true, window, cx);
    });
    add_problems(editor, area, window, cx);
}

fn leaves(state: &PanelState, found: &mut Vec<String>) {
    if let PanelInfo::Panel(_) = state.info {
        found.push(state.panel_name.clone());
    } else {
        for child in &state.children {
            leaves(child, found);
        }
    }
}

/// The names of all open panels.
fn names(state: &DockAreaState) -> Vec<String> {
    let mut found = Vec::new();
    leaves(&state.center, &mut found);
    let docks = [&state.left_dock, &state.right_dock, &state.bottom_dock];
    for dock in docks.into_iter().flatten() {
        leaves(dock.panel(), &mut found);
    }
    found
}

fn path() -> PathBuf {
    let folder = pulsar_install_layout::appdata_dir().join("configs");
    folder.join("orrery_layout.json")
}

fn write(state: &DockAreaState) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(state).map_err(|error| error.to_string())?;
    let path = path();
    if let Some(folder) = path.parent() {
        virtual_fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    virtual_fs::write_file_atomically(&path, &bytes).map_err(|error| error.to_string())
}

/// The arrangement of the last session. It blocks, so it only runs in a task.
pub(crate) fn read() -> Option<DockAreaState> {
    let bytes = virtual_fs::read_file(&path()).ok()?;
    if bytes.len() > MOST_BYTES {
        return None;
    }
    let state: DockAreaState = serde_json::from_slice(&bytes).ok()?;
    let names = names(&state);
    let ours = |name: &String| Part::ALL.iter().any(|part| part.name() == name);
    (!names.is_empty() && names.iter().all(ours)).then_some(state)
}
