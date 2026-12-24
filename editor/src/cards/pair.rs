//! "Make pair": two bodies that go round a shared balance point.

use super::{answers, distance_field, field, frame, problem, read_distance, row, Card};
use crate::StarSystemEditor;
use gpui::*;
use orrery_core::{BodyId, Kind, Random, System};
use orrery_design::edits::pair::{can_pair, make_pair, usual_gap_km, Partner};
use orrery_design::edits::What;
use orrery_design::presets::{built_in, Group, Preset};
use rust_i18n::t;
use std::sync::Arc;
use ui::button::Button;
use ui::input::{InputEvent, InputState};
use ui::menu::PopupMenuItem;
use ui::{ActiveTheme as _, Sizable as _};

pub(crate) struct PairCard {
    id: BodyId,
    partner: Choice,
    gap_km: f64,
    gap: Entity<InputState>,
    problem: Option<String>,
    _event: Subscription,
}

enum Choice {
    /// The other selected body.
    Selected(BodyId),
    New(Arc<Preset>),
}

impl PairCard {
    pub(super) fn is_possible(&self, system: &System) -> bool {
        let other = match &self.partner {
            Choice::Selected(other) => can_pair(system, other),
            Choice::New(_) => true,
        };
        other && can_pair(system, &self.id)
    }
}

/// The presets a body can be paired with.
fn partners(kind: &Kind) -> impl Iterator<Item = &'static Arc<Preset>> {
    let group = match kind {
        Kind::Star => Group::Star,
        Kind::Moon => Group::Moon,
        _ => Group::Planet,
    };
    built_in()
        .iter()
        .filter(move |preset| preset.group == group)
}

impl PairCard {
    pub fn is_ready(&self) -> bool {
        self.problem.is_none()
    }
}

impl StarSystemEditor {
    /// Whether the selection can become a pair: one body, or exactly two.
    pub(crate) fn can_pair_selected(&self) -> bool {
        let ids = self.selected();
        let Some(map) = self.map().filter(|_| matches!(ids.len(), 1 | 2)) else {
            return false;
        };
        let map = map.borrow();
        ids.iter().all(|id| can_pair(map.system(), id))
    }

    pub(crate) fn open_pair(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_card(cx);
        let ids = self.selected();
        if self.refuse_locked(&ids, cx) {
            return;
        }
        let found = self.map().and_then(|map| {
            let map = map.borrow();
            let body = map.system().body(ids.first()?)?;
            let partner = match ids.get(1) {
                Some(other) => Choice::Selected(other.clone()),
                None => Choice::New(partners(&body.kind).next()?.clone()),
            };
            let other = ids.get(1).and_then(|id| map.system().body(id));
            let gap = usual_gap_km(body).max(other.map_or(0.0, usual_gap_km));
            Some((body.id.clone(), partner, gap))
        });
        let Some((id, partner, gap_km)) = found else {
            return;
        };
        let gap = distance_field(gap_km, window, cx);
        let event = cx.subscribe(&gap, |this, text, event: &InputEvent, cx| {
            let Some(Card::Pair(card)) = &mut this.card else {
                return;
            };
            if matches!(event, InputEvent::Change) {
                card.problem = match read_distance(&text.read(cx).value(), card.gap_km) {
                    Ok(km) => {
                        card.gap_km = km;
                        None
                    }
                    Err(why) => Some(why),
                };
                cx.notify();
            }
        });
        self.card = Some(Card::Pair(PairCard {
            id,
            partner,
            gap_km,
            gap,
            problem: None,
            _event: event,
        }));
        cx.notify();
    }

    pub(super) fn accept_pair(&mut self, cx: &mut Context<Self>) {
        let Some(Card::Pair(card)) = self.card.take() else {
            return;
        };
        self.close_card(cx);
        let partner = match card.partner {
            Choice::Selected(other) => Partner::Existing(other),
            Choice::New(preset) => {
                let mut body = preset.body.clone();
                body.orbit = None;
                Partner::New(Box::new(body))
            }
        };
        let name = self.name_of(std::slice::from_ref(&card.id));
        let pair = |system: &mut System, random: &mut Random| {
            make_pair(system, &card.id, partner, card.gap_km, random)
        };
        if let Some(Some(point)) = self.edit(What::Pair, name, pair, cx) {
            self.show_made(vec![point], cx);
        }
    }
}

pub(super) fn card(
    card: &PairCard,
    system: &System,
    cx: &mut Context<StarSystemEditor>,
) -> AnyElement {
    let name = |id| system.body(id).map_or("", |body| body.name.as_str());
    let heading = t!("Orrery.Pair.Heading", name = name(&card.id)).to_string();
    let partner = match &card.partner {
        Choice::Selected(other) => div().child(name(other).to_owned()).into_any_element(),
        Choice::New(preset) => {
            let kind = system.body(&card.id).map(|body| body.kind.clone());
            choice(kind.unwrap_or(Kind::Planet), preset, cx).into_any_element()
        }
    };
    let about = div()
        .text_color(cx.theme().muted_foreground)
        .child(t!("Orrery.Pair.About").to_string());
    let mut shown = frame(heading, cx)
        .child(about)
        .child(row(t!("Orrery.Pair.Partner").to_string(), partner, cx))
        .child(row(t!("Orrery.Pair.Gap").to_string(), field(&card.gap), cx));
    if let Some(text) = &card.problem {
        shown = shown.child(problem(text, cx));
    }
    let make = t!("Orrery.Pair.Make").to_string();
    shown
        .child(answers(
            make,
            card.is_ready(),
            StarSystemEditor::accept_pair,
            cx,
        ))
        .into_any_element()
}

fn choice(
    kind: Kind,
    chosen: &Arc<Preset>,
    cx: &mut Context<StarSystemEditor>,
) -> impl IntoElement {
    let (view, chosen) = (cx.weak_entity(), chosen.clone());
    Button::new("orrery-pair-partner")
        .label(chosen.name.clone())
        .small()
        .dropdown_caret(true)
        .dropdown_menu_with_anchor(Corner::TopLeft, move |menu, _, _| {
            partners(&kind).fold(menu, |menu, preset| {
                let view = view.clone();
                let item = PopupMenuItem::new(preset.name.clone());
                let item = item.checked(preset.name == chosen.name);
                menu.item(item.on_click(move |_, _, cx| {
                    // The tab may be closed by now.
                    let _ = view.update(cx, |this, cx| {
                        if let Some(Card::Pair(card)) = &mut this.card {
                            card.partner = Choice::New(preset.clone());
                        }
                        cx.notify();
                    });
                }))
            })
        })
}
