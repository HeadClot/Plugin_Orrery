//! The row of buttons above the map.

use crate::pointer::Command;
use crate::StarSystemEditor;
use gpui::*;
use plugin_editor_api::undo::lock;
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::{h_flex, ActiveTheme as _, Disableable as _, IconName, Selectable as _, Sizable as _};

impl StarSystemEditor {
    pub(crate) fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let unsaved = lock(&self.history).is_dirty().then(|| {
            div()
                .text_xs()
                .text_color(cx.theme().warning)
                .child(t!("Orrery.File.NotSaved").to_string())
        });
        h_flex()
            .flex_none()
            .px_2()
            .py_1()
            .gap_1()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(self.undo_buttons(cx))
            .child(gap(cx))
            .child(self.view_buttons(cx))
            .child(gap(cx))
            .child(self.tool_buttons(cx))
            .child(div().flex_1())
            .children(unsaved)
    }

    fn undo_buttons(&self, cx: &mut Context<Self>) -> Div {
        let (can_undo, can_redo) = {
            let history = lock(&self.history);
            (history.can_undo(), history.can_redo())
        };
        let button = |id: &'static str, icon, tip: String, can: bool, back: bool| {
            Button::new(id)
                .icon(icon)
                .tooltip(tip)
                .small()
                .ghost()
                .disabled(!can)
                .on_click(cx.listener(move |this, _, _, cx| this.undo(back, cx)))
        };
        let undo = t!("Orrery.Tool.UndoTip").to_string();
        let redo = t!("Orrery.Tool.RedoTip").to_string();
        h_flex()
            .gap_1()
            .child(button("orrery-undo", IconName::Undo, undo, can_undo, true))
            .child(button("orrery-redo", IconName::Redo, redo, can_redo, false))
    }

    fn tool_buttons(&self, cx: &mut Context<Self>) -> Div {
        let snap = Button::new("orrery-snap")
            .label(t!("Orrery.Tool.Snap").to_string())
            .tooltip(t!("Orrery.Tool.SnapTip").to_string())
            .small()
            .ghost()
            .selected(self.snap)
            .on_click(cx.listener(|this, _, _, cx| {
                this.snap = !this.snap;
                cx.notify();
            }));
        let fill = Button::new("orrery-fill")
            .label(t!("Orrery.Tool.Fill").to_string())
            .tooltip(t!("Orrery.Tool.FillTip").to_string())
            .small()
            .ghost()
            .on_click(cx.listener(|this, _, window, cx| this.open_fill(window, cx)));
        h_flex().gap_1().child(snap).child(fill)
    }

    /// The buttons that choose how the map is seen.
    fn view_buttons(&self, cx: &mut Context<Self>) -> Div {
        let goal = self.map().and_then(|map| map.borrow().goal().cloned());
        let spread = goal.as_ref().is_none_or(|camera| camera.spread > 0.5);
        let tilted = goal.as_ref().is_some_and(|camera| camera.tilt > 0.05);
        let button = |id: &'static str, label: String, tip: String, on: bool, does: Command| {
            Button::new(id)
                .label(label)
                .tooltip(tip)
                .small()
                .ghost()
                .selected(on)
                .on_click(cx.listener(move |this, _, _, cx| this.run(does, cx)))
        };
        h_flex()
            .gap_1()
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
            .child(gap(cx))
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
            .child(gap(cx))
            .child(button(
                "orrery-fit-all",
                t!("Orrery.View.FitAll").to_string(),
                t!("Orrery.View.FitAllTip").to_string(),
                false,
                Command::FitAll,
            ))
    }
}

fn gap(cx: &App) -> Div {
    div().w_px().h_4().mx_1().bg(cx.theme().border)
}
