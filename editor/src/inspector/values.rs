//! "Own values": what the designer keeps on a body for the game to ask about.

use super::simple::heading;
use crate::StarSystemEditor;
use gpui::*;
use orrery_core::OwnValue;
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::{h_flex, v_flex, ActiveTheme as _, IconName, Sizable as _};

/// How a value reads in the list and in its box.
pub(crate) fn shown(value: &OwnValue) -> String {
    match value {
        OwnValue::Flag(true) => t!("Orrery.OwnValue.Yes").to_string(),
        OwnValue::Flag(false) => t!("Orrery.OwnValue.No").to_string(),
        OwnValue::Number(number) => number.to_string(),
        OwnValue::Text(text) => text.clone(),
    }
}

impl StarSystemEditor {
    /// The list of one body's own values, with a button to add one.
    pub(super) fn values_page(&self, cx: &mut Context<Self>) -> Option<Div> {
        let map = self.map()?.borrow();
        let [id] = &self.selected()[..] else {
            return None;
        };
        let body = map.system().body(id)?;
        let faint = cx.theme().muted_foreground;
        let mut page = v_flex().gap_1().child(heading("OwnValues", None, cx));
        for (row, (name, value)) in body.values.iter().enumerate() {
            let (edit, remove) = (name.clone(), name.clone());
            let change = Button::new(("orrery-value", row))
                .label(format!("{name}: {}", shown(value)))
                .tooltip(t!("Orrery.OwnValue.ChangeTip").to_string())
                .xsmall()
                .ghost()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_value(Some(&edit), window, cx);
                }));
            let away = Button::new(("orrery-value-remove", row))
                .icon(IconName::Close)
                .tooltip(t!("Orrery.OwnValue.RemoveTip").to_string())
                .xsmall()
                .ghost()
                .on_click(cx.listener(move |this, _, _, cx| this.remove_value(&remove, cx)));
            page = page.child(h_flex().justify_between().child(change).child(away));
        }
        if body.values.is_empty() {
            let note = t!("Orrery.OwnValue.None").to_string();
            page = page.child(div().text_color(faint).child(note));
        }
        let add = Button::new("orrery-value-add")
            .label(t!("Orrery.OwnValue.Add").to_string())
            .xsmall()
            .on_click(cx.listener(|this, _, window, cx| this.open_value(None, window, cx)));
        Some(page.child(h_flex().child(add)))
    }
}
