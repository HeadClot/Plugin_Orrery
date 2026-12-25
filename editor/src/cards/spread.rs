//! "Fill" for a structure: copies of it along one orbit or several tilted ones,
//! shown while it is set up.

use super::{answers, frame, row, Card};
use crate::StarSystemEditor;
use gpui::*;
use orrery_core::{BodyId, Random, System};
use orrery_design::edits::spread::{Spread, MANY, MOST, ORBITS};
use orrery_design::edits::What;
use rust_i18n::t;
use ui::slider::{Slider, SliderEvent, SliderState};
use ui::ActiveTheme as _;

pub(crate) struct SpreadCard {
    pub spread: Spread,
    pub of: BodyId,
    count: Entity<SliderState>,
    orbits: Entity<SliderState>,
    _events: [Subscription; 2],
}

impl StarSystemEditor {
    pub(super) fn open_spread(&mut self, of: BodyId, cx: &mut Context<Self>) {
        let spread = Spread::USUAL;
        let slider = |most: usize, now: usize, cx: &mut Context<Self>| {
            let slider = SliderState::new().min(1.0).max(most as f32).step(1.0);
            cx.new(|_| slider.default_value(now as f32))
        };
        let count = slider(MOST, spread.count, cx);
        let orbits = slider(ORBITS, spread.orbits, cx);
        let whole = |value: &SliderEvent| {
            let SliderEvent::Change(value) = value;
            value.end().round().max(1.0) as usize
        };
        let events = [
            cx.subscribe(&count, move |this, _, event: &SliderEvent, cx| {
                let count = whole(event);
                this.set_spread(|spread| spread.count = count, cx);
            }),
            cx.subscribe(&orbits, move |this, _, event: &SliderEvent, cx| {
                let orbits = whole(event);
                this.set_spread(|spread| spread.orbits = orbits, cx);
            }),
        ];
        self.card = Some(Card::Spread(SpreadCard {
            spread,
            of,
            count,
            orbits,
            _events: events,
        }));
        self.card_after_change();
        cx.notify();
    }

    fn set_spread(&mut self, set: impl FnOnce(&mut Spread), cx: &mut Context<Self>) {
        if let Some(Card::Spread(card)) = &mut self.card {
            set(&mut card.spread);
        }
        self.card_after_change();
        cx.notify();
    }

    pub(super) fn accept_spread(&mut self, cx: &mut Context<Self>) {
        let Some(Card::Spread(card)) = self.card.take() else {
            return;
        };
        self.close_card(cx);
        let name = self.name_of(std::slice::from_ref(&card.of));
        let fill = |system: &mut System, random: &mut Random| {
            card.spread.apply(system, &card.of, random)
        };
        if let Some(made) = self.edit(What::Fill, name, fill, cx) {
            self.show_made(made, cx);
        }
    }
}

pub(super) fn card(
    card: &SpreadCard,
    system: &System,
    cx: &mut Context<StarSystemEditor>,
) -> AnyElement {
    let spread = card.spread;
    let name = system.body(&card.of).map_or("", |body| body.name.as_str());
    let heading = t!("Orrery.Spread.Heading", name = name).to_string();
    let count = t!("Orrery.Fill.Count", count = spread.count).to_string();
    let orbits = spread.orbits.min(spread.count);
    let orbits = t!("Orrery.Spread.Orbits", count = orbits).to_string();
    let added = spread.count.saturating_sub(1);
    let faint = cx.theme().muted_foreground;
    let mut shown = frame(heading, cx)
        .child(row(count, Slider::new(&card.count), cx))
        .child(row(orbits, Slider::new(&card.orbits), cx));
    if spread.count >= MANY {
        let text = t!("Orrery.Spread.Many", count = spread.count).to_string();
        shown = shown.child(super::problem(&text, cx));
    } else {
        let text = t!("Orrery.Spread.Note").to_string();
        shown = shown.child(div().text_color(faint).child(text));
    }
    let add = t!("Orrery.Fill.Add", count = added).to_string();
    shown
        .child(answers(
            add,
            added > 0,
            StarSystemEditor::accept_spread,
            cx,
        ))
        .into_any_element()
}
