//! "Measure": how far apart two bodies are now, and the closest and farthest they
//! get over a span of time. While the card is open, a click on a body measures it.

use super::{frame, row, Card};
use crate::{speak, StarSystemEditor};
use editor_task_queue::{TaskDescription, TaskDuration};
use gpui::*;
use orrery_core::constants::DAYS_PER_YEAR;
use orrery_core::{BodyId, System};
use orrery_design::measure::{self, Apart};
use orrery_design::words;
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::menu::PopupMenuItem;
use ui::{h_flex, v_flex, ActiveTheme as _, Sizable as _};
use ui_common::in_task::InTask as _;

/// The spans to choose from, in days.
const SPANS: [(&str, f64); 6] = [
    ("Orrery.Measure.Month", 30.0),
    ("Orrery.Measure.Year", DAYS_PER_YEAR),
    ("Orrery.Measure.Years10", 10.0 * DAYS_PER_YEAR),
    ("Orrery.Measure.Years100", 100.0 * DAYS_PER_YEAR),
    ("Orrery.Measure.Years1000", 1000.0 * DAYS_PER_YEAR),
    ("Orrery.Measure.Years10000", 10_000.0 * DAYS_PER_YEAR),
];

/// What the closest and farthest were looked up for.
#[derive(Clone, PartialEq)]
struct Asked {
    /// The state of the system.
    edits: u64,
    one: BodyId,
    other: BodyId,
    span: f64,
}

pub(crate) struct MeasureCard {
    /// At most two. A third takes the place of the first.
    picks: Vec<BodyId>,
    span: f64,
    asked: Option<Asked>,
    found: Option<Apart>,
    working: Option<Task<()>>,
}

impl MeasureCard {
    /// The two bodies, once both are chosen.
    pub fn both(&self) -> Option<(BodyId, BodyId)> {
        match self.picks.as_slice() {
            [one, other] => Some((one.clone(), other.clone())),
            _ => None,
        }
    }

    /// Forgets what is not there any more.
    pub fn keep_only(&mut self, there: impl Fn(&BodyId) -> bool) {
        self.picks.retain(there);
    }
}

/// Whether a body has one place of its own. Belts and rings lie all round.
fn has_place(system: &System, id: &BodyId) -> bool {
    let body = system.body(id);
    body.is_some_and(|body| body.field.is_none() || body.orbit.is_some())
}

impl StarSystemEditor {
    pub(crate) fn is_measuring(&self) -> bool {
        matches!(self.card, Some(Card::Measure(_)))
    }

    /// Opens the card with the selected bodies, or closes it.
    pub(crate) fn measure_or_stop(&mut self, cx: &mut Context<Self>) {
        let was_open = self.is_measuring();
        self.close_card(cx);
        let Some(map) = self.map().filter(|_| !was_open) else {
            return;
        };
        let mut picks = self.selected();
        picks.retain(|id| has_place(map.borrow().system(), id));
        picks.truncate(2);
        self.card = Some(Card::Measure(MeasureCard {
            picks,
            span: 10.0 * DAYS_PER_YEAR,
            asked: None,
            found: None,
            working: None,
        }));
        self.show_measured();
    }

    /// A body was clicked while the card is open.
    pub(crate) fn pick_measured(&mut self, id: &BodyId, cx: &mut Context<Self>) {
        let there = self
            .map()
            .is_some_and(|map| has_place(map.borrow().system(), id));
        let Some(Card::Measure(card)) = self.card.as_mut().filter(|_| there) else {
            return;
        };
        if let Some(at) = card.picks.iter().position(|pick| pick == id) {
            card.picks.remove(at);
        } else {
            if card.picks.len() == 2 {
                card.picks.remove(0);
            }
            card.picks.push(id.clone());
        }
        self.show_measured();
        cx.notify();
    }

    /// Draws the line between the two bodies.
    fn show_measured(&mut self) {
        if let (Some(Card::Measure(card)), Some(map)) = (&self.card, self.map()) {
            map.borrow_mut().marks.measured = card.both();
        }
    }

    /// Looks for the closest and farthest again when something changed. The old
    /// answer stays until the new one is there.
    pub(crate) fn fresh_measure(&mut self, cx: &mut Context<Self>) {
        // While a body is dragged, every answer would be too late.
        let Some(map) = self.map().filter(|_| self.held.is_none()).cloned() else {
            return;
        };
        let Some(Card::Measure(card)) = &mut self.card else {
            return;
        };
        let Some((one, other)) = card.both() else {
            (card.asked, card.found, card.working) = (None, None, None);
            return;
        };
        let map = map.borrow();
        let next = Asked {
            edits: map.edits(),
            one,
            other,
            span: card.span,
        };
        if card.asked.as_ref() == Some(&next) {
            return;
        }
        let about_others = |old: &Asked| old.one != next.one || old.other != next.other;
        if card.asked.as_ref().is_none_or(about_others) {
            card.found = None;
        }
        card.asked = Some(next.clone());
        let system = map.system().clone();
        let task = TaskDescription::new("Measure solar system", "orrery", TaskDuration::Short);
        card.working = Some(cx.in_task(
            task,
            move |_| {
                profiling::profile_scope!("Orrery::measure");
                measure::apart(&system, &next.one, &next.other, 0.0, next.span)
            },
            |this, found, cx| {
                if let Some(Card::Measure(card)) = &mut this.card {
                    card.found = found;
                    card.working = None;
                }
                cx.notify();
            },
        ));
    }
}

pub(super) fn card(
    card: &MeasureCard,
    system: &System,
    days: f64,
    cx: &mut Context<StarSystemEditor>,
) -> AnyElement {
    let text = |key: &str| t!(key).to_string();
    let faint = cx.theme().muted_foreground;
    let line = |text: String| div().text_color(faint).child(text);
    let close = Button::new("orrery-card-cancel")
        .label(text("Orrery.Measure.Close"))
        .small()
        .ghost()
        .on_click(cx.listener(|this, _, window, cx| {
            this.close_card(cx);
            window.focus(&this.focus, cx);
        }));
    let close = h_flex().justify_end().child(close);
    let name = |id: &BodyId| system.body(id).map_or("", |body| body.name.as_str());
    let Some((one, other)) = card.both() else {
        let help = match card.picks.first() {
            Some(pick) => t!("Orrery.Measure.Second", name = name(pick)).to_string(),
            None => text("Orrery.Measure.First"),
        };
        return frame(text("Orrery.Measure.Heading"), cx)
            .child(line(help))
            .child(close)
            .into_any_element();
    };
    // With the time a trip takes, when there is a speed.
    let far = |km: f64| {
        let far = words::distance(km);
        match system.travel_seconds(km) {
            Some(seconds) => t!("Orrery.Measure.Far", km = far, time = speak::trip(seconds)),
            None => far.into(),
        }
        .to_string()
    };
    let heading = t!(
        "Orrery.Measure.Between",
        one = name(&one),
        other = name(&other)
    );
    let now = system.distance_km(&one, &other, days).map(far);
    let mut shown = frame(heading.to_string(), cx)
        .child(row(text("Orrery.Measure.Now"), now.unwrap_or_default(), cx))
        .child(row(text("Orrery.Measure.Span"), spans(card.span, cx), cx));
    if let Some(found) = &card.found {
        let ends = [
            (
                "orrery-measure-closest",
                "Orrery.Measure.Closest",
                found.closest_km,
                found.closest_day,
            ),
            (
                "orrery-measure-farthest",
                "Orrery.Measure.Farthest",
                found.farthest_km,
                found.farthest_day,
            ),
        ];
        for (id, key, km, day) in ends {
            let on = t!("Orrery.Measure.On", day = words::number(day)).to_string();
            let go = Button::new(id)
                .label(on)
                .tooltip(text("Orrery.Measure.OnTip"))
                .xsmall()
                .ghost()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.play(0, cx);
                    this.go_to_day(day, cx);
                }));
            let answer = v_flex().child(far(km)).child(h_flex().child(go));
            shown = shown.child(row(text(key), answer, cx));
        }
        if found.rough {
            shown = shown.child(line(text("Orrery.Measure.Rough")));
        }
    } else {
        shown = shown.child(line(text("Orrery.Measure.Working")));
    }
    if system.cruise_speed_km_s > 0.0 {
        let speed = words::number(system.cruise_speed_km_s);
        let steady = t!("Orrery.Measure.Steady", speed = speed).to_string();
        shown = shown.child(line(steady));
    }
    shown.child(close).into_any_element()
}

/// The list of spans.
fn spans(chosen: f64, cx: &mut Context<StarSystemEditor>) -> impl IntoElement {
    let view = cx.weak_entity();
    let label = SPANS.iter().find(|(_, span)| *span == chosen);
    let label = label.map_or_else(String::new, |(key, _)| t!(*key).to_string());
    Button::new("orrery-measure-span")
        .label(label)
        .tooltip(t!("Orrery.Measure.SpanTip").to_string())
        .small()
        .dropdown_caret(true)
        .dropdown_menu_with_anchor(Corner::TopLeft, move |menu, _, _| {
            SPANS.iter().fold(menu, |menu, (key, span)| {
                let view = view.clone();
                let item = PopupMenuItem::new(t!(*key).to_string()).checked(*span == chosen);
                menu.item(item.on_click(move |_, _, cx| {
                    // The tab may be closed by now.
                    let _ = view.update(cx, |this, cx| {
                        if let Some(Card::Measure(card)) = &mut this.card {
                            card.span = *span;
                            cx.notify();
                        }
                    });
                }))
            })
        })
}
