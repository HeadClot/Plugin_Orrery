//! The right-click menu of the map.

use crate::StarSystemEditor;
use gpui::*;
use orrery_core::BodyId;
use orrery_design::edits::fill::Fill;
use orrery_design::Hit;
use rust_i18n::t;
use ui::menu::popup_menu::PopupMenu;

/// An open menu and where it is.
pub(crate) type OpenMenu = (Point<Pixels>, Entity<PopupMenu>);

/// What the menu needs to know about the selection.
struct About {
    /// The middle of the system, which cannot be copied, moved or deleted.
    middle: bool,
    locked: bool,
    /// Something goes round at least one of them.
    children: bool,
    fill: bool,
    pair: bool,
}

type Does = fn(&mut StarSystemEditor, &mut Window, &mut Context<StarSystemEditor>);

impl StarSystemEditor {
    /// Opens the menu for what was clicked, and selects that first.
    pub(crate) fn open_menu(
        &mut self,
        at: Point<Pixels>,
        hit: Option<&Hit>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let id = hit.map(Hit::id);
        if let Some(id) = id {
            if !self.selected().contains(id) {
                self.select([id.clone()]);
            }
        }
        let items = match id {
            Some(id) => self.body_items(id),
            None => self.empty_items(),
        };
        let (view, focus) = (cx.weak_entity(), self.focus.clone());
        let menu = PopupMenu::build(window, cx, |menu, _, _| {
            let menu = menu.action_context(focus);
            items.into_iter().fold(menu, |menu, item| {
                let Some((label, does)) = item else {
                    return menu.separator();
                };
                let view = view.clone();
                menu.menu_handler(label, move |window, cx| {
                    // The tab may be closed by now.
                    let _ = view.update(cx, |this, cx| does(this, window, cx));
                })
            })
        });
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
        Some(About {
            middle: body.parent.is_none(),
            locked: body.locked,
            children: {
                let mut selected = map.marks.selected.iter();
                selected.any(|id| !system.children(Some(id)).is_empty())
            },
            fill: map.marks.only_selected().is_some() && Fill::around(system, id).is_some(),
            pair: self.can_pair_selected(),
        })
    }

    fn body_items(&self, id: &BodyId) -> Vec<Option<(String, Does)>> {
        let Some(about) = self.about(id) else {
            return Vec::new();
        };
        let mut items: Vec<Option<(String, Does)>> = Vec::new();
        let mut add = |shown: bool, label: std::borrow::Cow<str>, does: Does| {
            if shown {
                items.push(Some((label.into_owned(), does)));
            }
        };
        add(true, t!("Orrery.Menu.FlyTo"), |this, _, cx| {
            this.run(crate::pointer::Command::FlyToSelected, cx);
        });
        add(!about.middle, t!("Orrery.Menu.Duplicate"), |this, _, cx| {
            this.duplicate(cx);
        });
        add(!about.middle, t!("Orrery.Menu.Copy"), |this, _, cx| {
            this.copy(cx);
        });
        add(true, t!("Orrery.Menu.Paste"), |this, _, cx| this.paste(cx));
        add(about.fill, t!("Orrery.Menu.Fill"), |this, window, cx| {
            this.open_fill(window, cx);
        });
        add(about.pair, t!("Orrery.Menu.Pair"), |this, window, cx| {
            this.open_pair(window, cx);
        });
        add(!about.middle, t!("Orrery.Menu.Parent"), |this, _, cx| {
            this.open_parent(cx);
        });
        add(!about.locked, t!("Orrery.Menu.Lock"), |this, _, cx| {
            this.lock(true, cx);
        });
        add(about.locked, t!("Orrery.Menu.Unlock"), |this, _, cx| {
            this.lock(false, cx);
        });
        add(true, t!("Orrery.Menu.Hide"), |this, _, cx| this.hide(cx));
        if !about.middle {
            items.push(None);
            let delete: Does = |this, _, cx| this.delete(false, cx);
            let label = if about.children {
                t!("Orrery.Menu.DeleteAll")
            } else {
                t!("Orrery.Menu.Delete")
            };
            items.push(Some((label.to_string(), delete)));
            if about.children {
                let keep: Does = |this, _, cx| this.delete(true, cx);
                items.push(Some((t!("Orrery.Menu.DeleteKeep").to_string(), keep)));
            }
        }
        items
    }

    fn empty_items(&self) -> Vec<Option<(String, Does)>> {
        let hidden = self.map().is_some_and(|map| {
            let map = map.borrow();
            let mut bodies = map.system().bodies.values();
            bodies.any(|body| body.hidden_in_editor)
        });
        let mut items: Vec<Option<(String, Does)>> = vec![
            Some((t!("Orrery.View.FitAll").to_string(), |this, _, cx| {
                this.run(crate::pointer::Command::FitAll, cx);
            })),
            Some((
                t!("Orrery.Menu.FillMiddle").to_string(),
                |this, window, cx| {
                    this.select([]);
                    this.open_fill(window, cx);
                },
            )),
            Some((t!("Orrery.Menu.Paste").to_string(), |this, _, cx| {
                this.select([]);
                this.paste(cx);
            })),
        ];
        if hidden {
            items.push(Some((
                t!("Orrery.Menu.ShowHidden").to_string(),
                |this, _, cx| this.show_hidden(cx),
            )));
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
