//! The row of buttons above the panels.

use crate::actions::{self, FitAll, Save, SpreadOut, TiltView, TrueScale, CONTEXT};
use crate::pointer::Command;
use crate::StarSystemEditor;
use gpui::*;
use plugin_editor_api::undo::lock;
use plugin_editor_api::{Redo, Undo};
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::{h_flex, ActiveTheme as _, Disableable as _, IconName, Selectable as _, Sizable as _};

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
        h_flex().gap_1().child(snap).child(fill).child(generate)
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
