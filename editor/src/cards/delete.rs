//! Asked before a delete that breaks links of other points.

use super::{answers, frame, Card};
use crate::StarSystemEditor;
use gpui::*;
use orrery_core::BodyId;
use rust_i18n::t;
use ui::ActiveTheme as _;

pub(crate) struct DeleteCard {
    ids: Vec<BodyId>,
    keep_children: bool,
    name: String,
    /// The systems with a link to something that would go.
    systems: Vec<String>,
}

impl DeleteCard {
    pub(crate) fn new(
        ids: Vec<BodyId>,
        keep_children: bool,
        name: String,
        systems: Vec<String>,
    ) -> Self {
        Self {
            ids,
            keep_children,
            name,
            systems,
        }
    }

    pub(super) fn ids(&self) -> &[BodyId] {
        &self.ids
    }
}

pub(super) fn card(card: &DeleteCard, cx: &mut Context<StarSystemEditor>) -> AnyElement {
    let heading = if card.name.is_empty() {
        t!("Orrery.Delete.HeadingMany").to_string()
    } else {
        t!("Orrery.Delete.Heading", name = card.name).to_string()
    };
    let systems = card.systems.join(", ");
    let breaks = t!("Orrery.Delete.Breaks", systems = systems).to_string();
    let note = div()
        .text_color(cx.theme().muted_foreground)
        .child(t!("Orrery.Delete.Note").to_string());
    frame(heading, cx)
        .child(breaks)
        .child(note)
        .child(answers(
            t!("Orrery.Delete.Delete").to_string(),
            true,
            |this, cx| {
                if let Some(Card::Delete(card)) = &this.card {
                    let (ids, keep, systems) =
                        (card.ids.clone(), card.keep_children, card.systems.clone());
                    this.close_card(cx);
                    this.delete_now(ids, keep, &systems, cx);
                }
            },
            cx,
        ))
        .into_any_element()
}
