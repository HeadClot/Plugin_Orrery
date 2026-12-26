//! The commands of the tab. Each can have keys, which the designer can change in
//! the editor's keyboard shortcuts, and each is in the menu of the tab.

use crate::layout::Part;
use crate::pointer::Command;
use crate::StarSystemEditor;
use gpui::*;
use plugin_editor_api::{Redo, Undo};
use rust_i18n::t;
use ui::menu::popup_menu::PopupMenu;

actions!(
    orrery,
    [
        /// Saves the solar system to its file.
        Save,
        /// Copies the selected bodies beside themselves.
        Duplicate,
        /// Copies the selected bodies.
        Copy,
        /// Copies the selected bodies and takes them away.
        Cut,
        /// Pastes round the selected body, or round the middle.
        Paste,
        /// Deletes the selected bodies with everything round them.
        Delete,
        /// Deletes the selected bodies, and keeps what goes round them.
        DeleteKeepChildren,
        /// Shows real distances.
        TrueScale,
        /// Squeezes distances, so that everything is readable at once.
        SpreadOut,
        /// Looks from the side, or straight down.
        TiltView,
        /// Shows the whole system.
        FitAll,
        /// Flies to the selected body.
        FlyTo,
        /// Turns snapping on or off.
        Snap,
        /// Adds several bodies round the selected one.
        Fill,
        /// Makes random planets or moons.
        Generate,
        /// Makes the selected body half of a pair.
        MakePair,
        /// Gives the selected bodies another parent.
        NewParent,
        /// Makes structures out of the selected markers.
        Build,
        /// Locks the selected bodies, or unlocks them.
        Lock,
        /// Hides the selected bodies in this editor.
        Hide,
        /// Shows all hidden bodies again.
        ShowHidden,
        /// Keeps the selected body as a preset of the project.
        SaveAsPreset,
        /// Searches the bodies by name or tag.
        FindBody,
        /// Lets time run, or stops it.
        PlayTime,
        /// Lets time run back, or stops it.
        ReverseTime,
        /// Goes back to day 0, where the bodies start.
        ToEpoch,
        /// Measures how far apart two bodies are.
        Measure,
        /// Puts the panels back where they were at first.
        ResetLayout,
        /// Shows the presets.
        ShowPresets,
        /// Shows the outliner.
        ShowOutliner,
        /// Shows the map.
        ShowMap,
        /// Shows the inspector.
        ShowInspector,
        /// Shows what is wrong with the system.
        ShowProblems,
    ]
);

/// The tab.
pub(crate) const CONTEXT: &str = "Orrery";
/// The tab, while no text is typed.
const NOT_TYPING: &str = "Orrery && !Input && !OrreryNetwork";
/// The tab while the connections are shown: the keys that edit the map are off.
const NETWORK: &str = "Orrery OrreryNetwork";

struct Bound;

impl Global for Bound {}

/// Gives the commands their keys, the first time a tab opens. Keys the designer
/// chose come before these.
pub(crate) fn bind_keys(cx: &mut App) {
    if cx.has_global::<Bound>() {
        return;
    }
    cx.set_global(Bound);
    let here = Some(NOT_TYPING);
    cx.bind_keys([
        KeyBinding::new("secondary-s", Save, Some(CONTEXT)),
        KeyBinding::new("secondary-f", FindBody, Some(CONTEXT)),
        KeyBinding::new("secondary-d", Duplicate, here),
        KeyBinding::new("secondary-c", Copy, here),
        KeyBinding::new("secondary-x", Cut, here),
        KeyBinding::new("secondary-v", Paste, here),
        KeyBinding::new("delete", Delete, here),
        KeyBinding::new("shift-delete", DeleteKeepChildren, here),
        KeyBinding::new("1", TrueScale, here),
        KeyBinding::new("2", SpreadOut, here),
        KeyBinding::new("t", TiltView, here),
        KeyBinding::new("home", FitAll, here),
        KeyBinding::new("f", FlyTo, here),
        KeyBinding::new("s", Snap, here),
        KeyBinding::new("a", Fill, here),
        KeyBinding::new("g", Generate, here),
        KeyBinding::new("m", Measure, here),
        KeyBinding::new("space", PlayTime, here),
        KeyBinding::new("p", NewParent, here),
        KeyBinding::new("l", Lock, here),
        KeyBinding::new("h", Hide, here),
        KeyBinding::new("shift-h", ShowHidden, here),
    ]);
}

/// Every command, as the menu of the tab shows them.
pub(crate) fn full_menu(menu: PopupMenu, focus: FocusHandle) -> PopupMenu {
    let menu = menu.action_context(focus).max_h(px(640.0)).scrollable();
    let part = |menu: PopupMenu, items: Vec<(&str, Box<dyn Action>)>| {
        let items = items.into_iter();
        items.fold(menu, |menu, (key, action)| {
            menu.menu(t!(key).to_string(), action)
        })
    };
    let menu = part(
        menu,
        vec![
            ("Orrery.Menu.Save", Box::new(Save)),
            ("Orrery.Menu.Undo", Box::new(Undo)),
            ("Orrery.Menu.Redo", Box::new(Redo)),
            ("Orrery.Menu.Find", Box::new(FindBody)),
        ],
    );
    let menu = part(
        menu.separator(),
        vec![
            ("Orrery.Menu.Duplicate", Box::new(Duplicate)),
            ("Orrery.Menu.Cut", Box::new(Cut)),
            ("Orrery.Menu.Copy", Box::new(Copy)),
            ("Orrery.Menu.Paste", Box::new(Paste)),
            ("Orrery.Menu.Delete", Box::new(Delete)),
            ("Orrery.Menu.DeleteKeep", Box::new(DeleteKeepChildren)),
        ],
    );
    let menu = part(
        menu.separator(),
        vec![
            ("Orrery.Menu.FillAround", Box::new(Fill)),
            ("Orrery.Menu.Generate", Box::new(Generate)),
            ("Orrery.Menu.Pair", Box::new(MakePair)),
            ("Orrery.Menu.Parent", Box::new(NewParent)),
            ("Orrery.Menu.Build", Box::new(Build)),
            ("Orrery.Menu.LockOrUnlock", Box::new(Lock)),
            ("Orrery.Menu.Hide", Box::new(Hide)),
            ("Orrery.Menu.ShowHidden", Box::new(ShowHidden)),
            ("Orrery.Menu.SaveAsPreset", Box::new(SaveAsPreset)),
            ("Orrery.Menu.Snap", Box::new(Snap)),
        ],
    );
    let menu = part(
        menu.separator(),
        vec![
            ("Orrery.Menu.FlyTo", Box::new(FlyTo)),
            ("Orrery.View.FitAll", Box::new(FitAll)),
            ("Orrery.View.TrueScale", Box::new(TrueScale)),
            ("Orrery.View.SpreadOut", Box::new(SpreadOut)),
            ("Orrery.Menu.Tilt", Box::new(TiltView)),
            ("Orrery.Menu.Measure", Box::new(Measure)),
        ],
    );
    let menu = part(
        menu.separator(),
        vec![
            ("Orrery.Menu.PlayTime", Box::new(PlayTime)),
            ("Orrery.Menu.ReverseTime", Box::new(ReverseTime)),
            ("Orrery.Time.Epoch", Box::new(ToEpoch)),
        ],
    );
    part(
        menu.separator(),
        vec![
            ("Orrery.Menu.ShowPresets", Box::new(ShowPresets)),
            ("Orrery.Menu.ShowOutliner", Box::new(ShowOutliner)),
            ("Orrery.Menu.ShowMap", Box::new(ShowMap)),
            ("Orrery.Menu.ShowInspector", Box::new(ShowInspector)),
            ("Orrery.Menu.ShowProblems", Box::new(ShowProblems)),
            ("Orrery.Menu.ResetLayout", Box::new(ResetLayout)),
        ],
    )
}

impl StarSystemEditor {
    /// Runs a command, unless a drag is under way: it would change the system
    /// under the pointer.
    fn command(
        &mut self,
        cx: &mut Context<Self>,
        does: impl FnOnce(&mut Self, &mut Context<Self>),
    ) {
        if self.held.is_none() && self.map().is_some() {
            self.finish_typing(cx);
            does(self, cx);
            cx.notify();
        }
    }

    /// Lets every command reach the tab.
    pub(crate) fn with_actions(&self, tab: Div, cx: &mut Context<Self>) -> Div {
        macro_rules! on {
            ($tab:expr, $($action:ident => $does:expr),+ $(,)?) => {
                $tab$(.on_action(cx.listener(|this, _: &$action, window, cx| {
                    let does: fn(&mut Self, &mut Window, &mut Context<Self>) = $does;
                    this.command(cx, |this, cx| does(this, window, cx));
                })))+
            };
        }
        let context = if self.connections.on {
            NETWORK
        } else {
            CONTEXT
        };
        let tab = on!(tab.key_context(context),
            Save => |this, _, cx| this.save(cx),
            Duplicate => |this, _, cx| this.duplicate(cx),
            Copy => |this, _, cx| {
                this.copy(cx);
            },
            Cut => |this, _, cx| {
                if this.copy(cx) {
                    this.delete(false, cx);
                }
            },
            Paste => |this, _, cx| this.paste(cx),
            Delete => |this, _, cx| this.delete(false, cx),
            DeleteKeepChildren => |this, _, cx| this.delete(true, cx),
            Fill => |this, window, cx| this.open_fill(window, cx),
            Generate => |this, window, cx| this.open_generate(window, cx),
            MakePair => |this, window, cx| this.open_pair(window, cx),
            NewParent => |this, _, cx| this.open_parent(cx),
            Build => |this, _, cx| this.build_selected(cx),
            Lock => |this, _, cx| this.lock_or_unlock(cx),
            Hide => |this, _, cx| this.hide(cx),
            ShowHidden => |this, _, cx| this.show_hidden(cx),
            SaveAsPreset => |this, window, cx| this.open_preset(window, cx),
        );
        on!(tab,
            Snap => |this, _, _| this.snap = !this.snap,
            TrueScale => |this, _, cx| this.run(Command::Spread(false), cx),
            SpreadOut => |this, _, cx| this.run(Command::Spread(true), cx),
            TiltView => |this, _, cx| this.run(Command::Tilt(!this.is_tilted()), cx),
            FitAll => |this, _, cx| this.run(Command::FitAll, cx),
            FlyTo => |this, _, cx| this.run(Command::FlyToSelected, cx),
            Measure => |this, _, cx| this.measure_or_stop(cx),
            PlayTime => |this, _, cx| this.play_or_stop(1, cx),
            ReverseTime => |this, _, cx| this.play_or_stop(-1, cx),
            ToEpoch => |this, _, cx| this.go_to_epoch(cx),
            FindBody => |this, window, cx| this.find_body(window, cx),
            ResetLayout => |this, window, cx| this.reset_layout(window, cx),
            ShowPresets => |this, window, cx| this.show_part(Part::Presets, window, cx),
            ShowOutliner => |this, window, cx| this.show_part(Part::Outliner, window, cx),
            ShowMap => |this, window, cx| this.show_part(Part::Map, window, cx),
            ShowInspector => |this, window, cx| this.show_part(Part::Inspector, window, cx),
            ShowProblems => |this, window, cx| this.show_part(Part::Problems, window, cx),
        )
    }
}
