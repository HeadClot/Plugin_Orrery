//! The row of buttons above the panels.

use crate::actions::{self, FitAll, Save, SpreadOut, TiltView, TrueScale, CONTEXT};
use crate::level::show::{place_of, show, Place, Request};
use crate::pointer::Command;
use crate::StarSystemEditor;
use gpui::*;
use orrery_design::Overlays;
use plugin_editor_api::undo::lock;
use plugin_editor_api::{Redo, Undo};
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::menu::PopupMenuItem;
use ui::{h_flex, ActiveTheme as _, Disableable as _, IconName, Selectable as _, Sizable as _};

/// One overlay: whether it is shown.
type Part = fn(&mut Overlays) -> &mut bool;

/// The overlays by name.
const OVERLAYS: [(&str, Part); 6] = [
    ("Orrery.Overlay.Rings", |on| &mut on.rings),
    ("Orrery.Overlay.Names", |on| &mut on.names),
    ("Orrery.Overlay.Habitable", |on| &mut on.habitable),
    ("Orrery.Overlay.Frost", |on| &mut on.frost),
    ("Orrery.Overlay.Capture", |on| &mut on.capture),
    ("Orrery.Overlay.BreakUp", |on| &mut on.break_up),
];

/// A button that does what a command does, with its keys in the tooltip.
fn button(id: &'static str, tip: String, action: &dyn Action) -> Button {
    let button = Button::new(id).small().ghost();
    button.tooltip_with_action(tip, action, Some(CONTEXT))
}

impl StarSystemEditor {
    pub(crate) fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .flex_none()
            .px_2()
            .py_1()
            .gap_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(self.save_button(cx))
            .child(gap(cx))
            .child(self.undo_buttons(cx))
            .child(gap(cx))
            .child(self.view_buttons(cx))
            .child(gap(cx))
            .child(self.tool_buttons(cx))
            .child(div().flex_1())
            .child(self.level_button(cx))
            .child(self.menu_button())
    }

    /// Stands out while there is something to save.
    fn save_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let unsaved = self.is_unsaved();
        let save = button("orrery-save", t!("Orrery.Tool.SaveTip").to_string(), &Save)
            .icon(IconName::FloppyDisk)
            .label(t!("Orrery.Tool.Save").to_string())
            .on_click(cx.listener(|this, _, _, cx| this.save(cx)));
        if unsaved {
            save.primary()
        } else {
            save
        }
    }

    /// Looks whether a level shows this system. Keeps the last answer while the
    /// level is busy.
    pub(crate) fn look_for_level(&mut self) {
        let place = self.project.as_deref();
        let place = place.map_or(Some(Place::NoLevel), |project| {
            place_of(self.path(), project)
        });
        self.place = place.unwrap_or(self.place);
    }

    /// Goes to the level, or puts the system there first.
    fn level_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (label, tip) = match self.place {
            Place::InALevel => (t!("Orrery.Level.Show"), t!("Orrery.Level.ShowTip")),
            Place::NotYet => (t!("Orrery.Level.Put"), t!("Orrery.Level.PutTip")),
            Place::NoLevel => (t!("Orrery.Level.Show"), t!("Orrery.Level.NoneOpen")),
        };
        Button::new("orrery-show-in-level")
            .small()
            .ghost()
            .icon(IconName::Cube)
            .label(label.to_string())
            .tooltip(tip.to_string())
            .disabled(self.place == Place::NoLevel || self.map().is_none())
            .on_click(cx.listener(|this, _, _, _| this.show_in_level()))
    }

    fn show_in_level(&self) {
        let (Some(map), Some(project)) = (self.map(), self.project.clone()) else {
            return;
        };
        let selected = self.selected();
        show(Request {
            file: self.path().to_path_buf(),
            project,
            name: map.borrow().system().name.clone(),
            // Of several, the first: the camera can look at one.
            body: selected.into_iter().next(),
        });
    }

    /// Every command, for whoever does not know its key.
    fn menu_button(&self) -> impl IntoElement {
        let focus = self.focus.clone();
        Button::new("orrery-menu")
            .icon(IconName::Menu)
            .tooltip(t!("Orrery.Tool.MenuTip").to_string())
            .small()
            .ghost()
            .dropdown_menu_with_anchor(Corner::TopRight, move |menu, _, _| {
                actions::full_menu(menu, focus.clone())
            })
    }

    fn undo_buttons(&self, cx: &mut Context<Self>) -> Div {
        let (can_undo, can_redo) = {
            let history = lock(&self.history);
            (history.can_undo(), history.can_redo())
        };
        let undo = button("orrery-undo", t!("Orrery.Tool.UndoTip").to_string(), &Undo)
            .icon(IconName::Undo)
            .disabled(!can_undo)
            .on_click(cx.listener(|this, _, _, cx| this.undo(true, cx)));
        let redo = button("orrery-redo", t!("Orrery.Tool.RedoTip").to_string(), &Redo)
            .icon(IconName::Redo)
            .disabled(!can_redo)
            .on_click(cx.listener(|this, _, _, cx| this.undo(false, cx)));
        h_flex().gap_1().child(undo).child(redo)
    }

    fn tool_buttons(&self, cx: &mut Context<Self>) -> Div {
        let tip = t!("Orrery.Tool.SnapTip").to_string();
        let snap = button("orrery-snap", tip, &actions::Snap)
            .label(t!("Orrery.Tool.Snap").to_string())
            .selected(self.snap)
            .on_click(cx.listener(|this, _, _, cx| {
                this.snap = !this.snap;
                cx.notify();
            }));
        let tip = t!("Orrery.Tool.FillTip").to_string();
        let fill = button("orrery-fill", tip, &actions::Fill)
            .label(t!("Orrery.Tool.Fill").to_string())
            .on_click(cx.listener(|this, _, window, cx| {
                this.finish_typing(cx);
                this.open_fill(window, cx);
            }));
        let tip = t!("Orrery.Tool.GenerateTip").to_string();
        let generate = button("orrery-generate", tip, &actions::Generate)
            .label(t!("Orrery.Tool.Generate").to_string())
            .on_click(cx.listener(|this, _, window, cx| {
                this.finish_typing(cx);
                this.open_generate(window, cx);
            }));
        let tip = t!("Orrery.Tool.MeasureTip").to_string();
        let measure = button("orrery-measure", tip, &actions::Measure)
            .label(t!("Orrery.Tool.Measure").to_string())
            .selected(self.is_measuring())
            .on_click(cx.listener(|this, _, _, cx| {
                this.finish_typing(cx);
                this.measure_or_stop(cx);
                cx.notify();
            }));
        h_flex()
            .gap_1()
            .child(snap)
            .child(fill)
            .child(generate)
            .child(measure)
            .child(self.overlay_button(cx))
    }

    /// The list of what can be laid over the map.
    fn overlay_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let on = self.map().map(|map| map.borrow().marks.overlays);
        let on = on.unwrap_or_default();
        Button::new("orrery-overlays")
            .label(t!("Orrery.Overlay.Name").to_string())
            .tooltip(t!("Orrery.Overlay.Tip").to_string())
            .small()
            .ghost()
            .dropdown_caret(true)
            .dropdown_menu_with_anchor(Corner::TopLeft, move |menu, _, _| {
                OVERLAYS.iter().fold(menu, |menu, (key, part)| {
                    let view = view.clone();
                    let item = PopupMenuItem::new(t!(*key).to_string());
                    let item = item.checked(*part(&mut on.clone()));
                    menu.item(item.on_click(move |_, _, cx| {
                        // The tab may be closed by now.
                        let _ = view.update(cx, |this, cx| {
                            if let Some(map) = this.map() {
                                let mut map = map.borrow_mut();
                                let shown = part(&mut map.marks.overlays);
                                *shown = !*shown;
                                cx.notify();
                            }
                        });
                    }))
                })
            })
    }

    /// The buttons that choose how the map is seen.
    fn view_buttons(&self, cx: &mut Context<Self>) -> Div {
        let goal = self.map().and_then(|map| map.borrow().goal().cloned());
        let spread = goal.as_ref().is_none_or(|camera| camera.spread > 0.5);
        let tilted = self.is_tilted();
        let view = |button: Button, label: String, on: bool, does: Command| {
            let button = button.label(label).selected(on);
            button.on_click(cx.listener(move |this, _, _, cx| this.run(does, cx)))
        };
        let tip = |text: std::borrow::Cow<str>| text.into_owned();
        h_flex()
            .gap_1()
            .child(view(
                button(
                    "orrery-true-scale",
                    tip(t!("Orrery.View.TrueScaleTip")),
                    &TrueScale,
                ),
                tip(t!("Orrery.View.TrueScale")),
                !spread,
                Command::Spread(false),
            ))
            .child(view(
                button(
                    "orrery-spread-out",
                    tip(t!("Orrery.View.SpreadOutTip")),
                    &SpreadOut,
                ),
                tip(t!("Orrery.View.SpreadOut")),
                spread,
                Command::Spread(true),
            ))
            .child(gap(cx))
            .child(view(
                button("orrery-top", tip(t!("Orrery.View.TopTip")), &TiltView),
                tip(t!("Orrery.View.Top")),
                !tilted,
                Command::Tilt(false),
            ))
            .child(view(
                button("orrery-tilted", tip(t!("Orrery.View.TiltedTip")), &TiltView),
                tip(t!("Orrery.View.Tilted")),
                tilted,
                Command::Tilt(true),
            ))
            .child(gap(cx))
            .child(view(
                button("orrery-fit-all", tip(t!("Orrery.View.FitAllTip")), &FitAll),
                tip(t!("Orrery.View.FitAll")),
                false,
                Command::FitAll,
            ))
    }
}

fn gap(cx: &App) -> Div {
    div().w_px().h_4().mx_1().bg(cx.theme().border)
}
