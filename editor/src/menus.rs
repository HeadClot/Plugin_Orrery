//! The right-click menu of the map and the outliner. Its lines are commands, so
//! it shows the keys that the designer has chosen for them.

use crate::actions;
use crate::StarSystemEditor;
use gpui::*;
use orrery_core::BodyId;
use orrery_design::edits::build::can_become_structure;
use orrery_design::edits::fill::Fill;
use orrery_design::edits::spread::Spread;
use rust_i18n::t;
use ui::menu::popup_menu::PopupMenu;

/// An open menu and where it is.
pub(crate) type OpenMenu = (Point<Pixels>, Entity<PopupMenu>);

/// A line of the menu. `None` is a line between two parts.
type Item = Option<(String, Box<dyn Action>)>;

/// What the menu needs to know about the selection.
struct About {
    /// The middle of the system, which cannot be copied, moved or deleted.
    middle: bool,
    locked: bool,
    /// Something goes round at least one of them.
    children: bool,
    fill: bool,
    /// Copies of a structure along its orbit.
    spread: bool,
    pair: bool,
    /// A marker is selected, which can become a structure.
    build: bool,
    /// Exactly one, which can be kept as a preset.
    preset: bool,
}

impl StarSystemEditor {
    /// Opens the menu for the body that was clicked, and selects it first. `None`
    /// is an empty place: what is chosen there is for the middle of the system.
    pub(crate) fn open_menu(
        &mut self,
        at: Point<Pixels>,
        id: Option<&BodyId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = match id {
            Some(id) => {
                if !self.selected().contains(id) {
                    self.select([id.clone()]);
                }
                self.body_items(id)
            }
            None => {
                self.select([]);
                self.empty_items()
            }
        };
        let focus = self.focus.clone();
        let menu = PopupMenu::build(window, cx, |menu, _, _| {
            let menu = menu.action_context(focus);
            items.into_iter().fold(menu, |menu, item| match item {
                Some((label, action)) => menu.menu(label, action),
                None => menu.separator(),
            })
        });
        self.show_menu(at, menu, window, cx);
    }

    /// Shows a menu at a place in the window until it is done with.
    pub(crate) fn show_menu(
        &mut self,
        at: Point<Pixels>,
        menu: Entity<PopupMenu>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let closes = cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.menu = None;
            cx.notify();
        });
        // The keys go to the menu: arrows choose, and Escape closes it.
        let keys = menu.read(cx).focus_handle(cx);
        window.focus(&keys, cx);
        self.menu = Some(((at, menu), closes));
        cx.notify();
    }

    fn about(&self, id: &BodyId) -> Option<About> {
        let map = self.map()?.borrow();
        let system = map.system();
        let body = system.body(id)?;
        let only = map.marks.only_selected().is_some();
        Some(About {
            middle: body.parent.is_none(),
            locked: body.locked,
            children: {
                let mut selected = map.marks.selected.iter();
                selected.any(|id| !system.children(Some(id)).is_empty())
            },
            fill: only && Fill::around(system, id).is_some(),
            spread: only && Spread::can(system, id),
            build: {
                let mut selected = map.marks.selected.iter();
                selected.any(|id| system.body(id).is_some_and(can_become_structure))
            },
            pair: self.can_pair_selected(),
            preset: only && body.kind != orrery_core::Kind::Barycentre,
        })
    }

    fn body_items(&self, id: &BodyId) -> Vec<Item> {
        let Some(about) = self.about(id) else {
            return Vec::new();
        };
        let mut items: Vec<Item> = Vec::new();
        let mut add = |shown: bool, key: &str, action: Box<dyn Action>| {
            if shown {
                items.push(Some((t!(key).to_string(), action)));
            }
        };
        let movable = !about.middle;
        add(true, "Orrery.Menu.FlyTo", Box::new(actions::FlyTo));
        add(
            movable,
            "Orrery.Menu.Duplicate",
            Box::new(actions::Duplicate),
        );
        add(movable, "Orrery.Menu.Cut", Box::new(actions::Cut));
        add(movable, "Orrery.Menu.Copy", Box::new(actions::Copy));
        add(true, "Orrery.Menu.Paste", Box::new(actions::Paste));
        add(about.fill, "Orrery.Menu.Fill", Box::new(actions::Fill));
        add(about.spread, "Orrery.Menu.Spread", Box::new(actions::Fill));
        add(
            about.fill,
            "Orrery.Menu.GenerateAround",
            Box::new(actions::Generate),
        );
        add(about.build, "Orrery.Menu.Build", Box::new(actions::Build));
        add(about.pair, "Orrery.Menu.Pair", Box::new(actions::MakePair));
        add(movable, "Orrery.Menu.Parent", Box::new(actions::NewParent));
        add(
            about.preset,
            "Orrery.Menu.SaveAsPreset",
            Box::new(actions::SaveAsPreset),
        );
        let lock = if about.locked {
            "Orrery.Menu.Unlock"
        } else {
            "Orrery.Menu.Lock"
        };
        add(true, lock, Box::new(actions::Lock));
        add(true, "Orrery.Menu.Hide", Box::new(actions::Hide));
        if movable {
            items.push(None);
            let key = if about.children {
                "Orrery.Menu.DeleteAll"
            } else {
                "Orrery.Menu.Delete"
            };
            items.push(Some((t!(key).to_string(), Box::new(actions::Delete))));
            if about.children {
                let label = t!("Orrery.Menu.DeleteKeep").to_string();
                items.push(Some((label, Box::new(actions::DeleteKeepChildren))));
            }
        }
        items
    }

    fn empty_items(&self) -> Vec<Item> {
        let hidden = self.map().is_some_and(|map| {
            let map = map.borrow();
            let mut bodies = map.system().bodies.values();
            bodies.any(|body| body.hidden_in_editor)
        });
        let item = |key: &str, action: Box<dyn Action>| Some((t!(key).to_string(), action));
        let mut items = vec![
            item("Orrery.View.FitAll", Box::new(actions::FitAll)),
            item("Orrery.Menu.FillMiddle", Box::new(actions::Fill)),
            item("Orrery.Menu.Generate", Box::new(actions::Generate)),
            item("Orrery.Menu.Paste", Box::new(actions::Paste)),
        ];
        if hidden {
            items.push(item(
                "Orrery.Menu.ShowHidden",
                Box::new(actions::ShowHidden),
            ));
        }
        items
    }

    pub(crate) fn shown_menu(&self) -> Option<impl IntoElement> {
        let ((at, menu), _) = self.menu.as_ref()?;
        let place = anchored()
            .position(*at)
            .snap_to_window_with_margin(px(8.0))
            .child(div().occlude().child(menu.clone()));
        Some(deferred(place).with_priority(1))
    }
}
