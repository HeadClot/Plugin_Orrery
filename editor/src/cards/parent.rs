//! "New parent": the next body that is clicked holds the selected ones.

use super::{frame, Card};
use crate::StarSystemEditor;
use gpui::*;
use orrery_core::{BodyId, System};
use orrery_design::edits::parent::Keep;
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::{h_flex, ActiveTheme as _, Selectable as _, Sizable as _};

pub(crate) struct ParentCard {
    pub ids: Vec<BodyId>,
}

impl StarSystemEditor {
    pub(crate) fn open_parent(&mut self, cx: &mut Context<Self>) {
        self.close_card(cx);
        let ids = self.selected();
        if !ids.is_empty() && !self.refuse_locked(&ids, cx) {
            self.card = Some(Card::Parent(ParentCard { ids }));
        }
    }

    /// A body was clicked while the card is open.
    pub(crate) fn choose_parent(&mut self, to: &BodyId, cx: &mut Context<Self>) {
        let Some(Card::Parent(card)) = &self.card else {
            return;
        };
        let ids = card.ids.clone();
        if self.move_to(&ids, to, self.keep, cx) {
            self.close_card(cx);
        }
    }
}

pub(super) fn card(
    card: &ParentCard,
    editor: &StarSystemEditor,
    system: &System,
    cx: &mut Context<StarSystemEditor>,
) -> AnyElement {
    let only = card.ids.first().filter(|_| card.ids.len() == 1);
    let heading = match only.and_then(|id| system.body(id)) {
        Some(body) => t!("Orrery.Parent.Heading", name = body.name),
        None => t!("Orrery.Parent.HeadingSeveral", count = card.ids.len()),
    };
    let choice = |id: &'static str, label: String, tip: String, keep: Keep| {
        Button::new(id)
            .label(label)
            .tooltip(tip)
            .small()
            .selected(editor.keep == keep)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.keep = keep;
                cx.notify();
            }))
    };
    let choices = h_flex()
        .gap_1()
        .child(choice(
            "orrery-keep-place",
            t!("Orrery.Parent.KeepPlace").to_string(),
            t!("Orrery.Parent.KeepPlaceTip").to_string(),
            Keep::Place,
        ))
        .child(choice(
            "orrery-keep-numbers",
            t!("Orrery.Parent.KeepNumbers").to_string(),
            t!("Orrery.Parent.KeepNumbersTip").to_string(),
            Keep::Numbers,
        ));
    let cancel = Button::new("orrery-card-cancel")
        .label(t!("Orrery.Card.Cancel").to_string())
        .small()
        .ghost()
        .on_click(cx.listener(|this, _, _, cx| this.close_card(cx)));
    frame(heading.to_string(), cx)
        .child(
            div()
                .text_color(cx.theme().muted_foreground)
                .child(t!("Orrery.Parent.About").to_string()),
        )
        .child(choices)
        .child(h_flex().justify_end().child(cancel))
        .into_any_element()
}
