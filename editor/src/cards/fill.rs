//! "Fill": several bodies round one parent at once, shown while it is set up.

use super::{answers, distance_field, field, frame, problem, read_distance, row, Card};
use crate::StarSystemEditor;
use gpui::*;
use orrery_core::{Random, System};
use orrery_design::edits::fill::{Fill, Spacing, MOST};
use orrery_design::edits::spread::Spread;
use orrery_design::edits::What;
use orrery_design::presets::built_in;
use rust_i18n::t;
use ui::button::Button;
use ui::input::{InputEvent, InputState};
use ui::menu::PopupMenuItem;
use ui::slider::{Slider, SliderEvent, SliderState};
use ui::Sizable as _;

pub(crate) struct FillCard {
    pub fill: Fill,
    count: Entity<SliderState>,
    from: Entity<InputState>,
    to: Entity<InputState>,
    /// Why the text in a field was not understood. The last good value counts.
    problems: [Option<String>; 2],
    _events: [Subscription; 3],
}

impl FillCard {
    pub fn is_ready(&self) -> bool {
        self.problems.iter().all(Option::is_none)
    }
}

impl StarSystemEditor {
    /// Opens the card for the selected body, or for the middle.
    pub(crate) fn open_fill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_card(cx);
        let Some(map) = self.map().cloned() else {
            return;
        };
        // A structure is copied along its orbit instead.
        let structure = {
            let map = map.borrow();
            let selected = map.marks.only_selected().cloned();
            selected.filter(|id| Spread::can(map.system(), id))
        };
        if let Some(structure) = structure {
            self.open_spread(structure, cx);
            return;
        }
        let fill = {
            let map = map.borrow();
            let around = |id| Fill::around(map.system(), id);
            let selected = map.marks.only_selected().and_then(around);
            selected.or_else(|| map.chart().root().and_then(around))
        };
        let Some(fill) = fill else {
            self.say(t!("Orrery.Fill.Nothing").to_string(), cx);
            return;
        };
        let most = MOST as f32;
        let slider = SliderState::new().min(1.0).max(most).step(1.0);
        let count = cx.new(|_| slider.default_value(fill.count as f32));
        let from = distance_field(fill.from_km, window, cx);
        let to = distance_field(fill.to_km, window, cx);
        let typed = |at: usize| {
            move |this: &mut Self,
                  text: Entity<InputState>,
                  event: &InputEvent,
                  cx: &mut Context<Self>| {
                if matches!(event, InputEvent::Change) {
                    let text = text.read(cx).value();
                    this.type_distance(at, &text, cx);
                }
            }
        };
        let events = [
            cx.subscribe(&count, |this, _, event: &SliderEvent, cx| {
                let SliderEvent::Change(value) = event;
                let count = value.end().round().max(1.0) as usize;
                this.set_fill(|fill| fill.count = count, cx);
            }),
            cx.subscribe(&from, typed(0)),
            cx.subscribe(&to, typed(1)),
        ];
        // Far enough out to see every orbit.
        let last = fill.distances_km().last().copied().unwrap_or(fill.to_km);
        let parent = fill.parent.clone();
        map.borrow_mut().steer(|motion, system, chart, size| {
            motion.show_out_to(system, chart, &parent, last, size);
        });
        self.card = Some(Card::Fill(FillCard {
            fill,
            count,
            from,
            to,
            problems: [None, None],
            _events: events,
        }));
        self.card_after_change();
        cx.notify();
    }

    fn set_fill(&mut self, set: impl FnOnce(&mut Fill), cx: &mut Context<Self>) {
        if let Some(Card::Fill(card)) = &mut self.card {
            set(&mut card.fill);
        }
        self.card_after_change();
        cx.notify();
    }

    fn type_distance(&mut self, at: usize, text: &str, cx: &mut Context<Self>) {
        let Some(Card::Fill(card)) = &mut self.card else {
            return;
        };
        let km = if at == 0 {
            &mut card.fill.from_km
        } else {
            &mut card.fill.to_km
        };
        card.problems[at] = match read_distance(text, *km) {
            Ok(typed) => {
                *km = typed;
                None
            }
            Err(why) => Some(why),
        };
        self.set_fill(|_| {}, cx);
    }

    pub(super) fn accept_fill(&mut self, cx: &mut Context<Self>) {
        let Some(Card::Fill(card)) = self.card.take() else {
            return;
        };
        self.close_card(cx);
        let days = self.map().map_or(0.0, |map| map.borrow().chart().days());
        let name = self.name_of(std::slice::from_ref(&card.fill.parent));
        let fill = |system: &mut System, random: &mut Random| card.fill.apply(system, days, random);
        if let Some(made) = self.edit(What::Fill, name, fill, cx) {
            self.show_made(made, cx);
        }
    }
}

fn spacing_name(spacing: Spacing) -> String {
    match spacing {
        Spacing::Growing => t!("Orrery.Fill.Growing"),
        Spacing::Even => t!("Orrery.Fill.Even"),
        Spacing::OrbitTimes => t!("Orrery.Fill.OrbitTimes"),
    }
    .to_string()
}

pub(super) fn card(
    card: &FillCard,
    system: &System,
    cx: &mut Context<StarSystemEditor>,
) -> AnyElement {
    let fill = &card.fill;
    let parent = system.body(&fill.parent);
    let parent = parent.map_or("", |body| body.name.as_str());
    let heading = t!("Orrery.Fill.Heading", name = parent).to_string();
    let count = t!("Orrery.Fill.Count", count = fill.count).to_string();
    let mut shown = frame(heading, cx)
        .child(row(count, Slider::new(&card.count), cx))
        .child(row(
            t!("Orrery.Fill.What").to_string(),
            what(fill, system, cx),
            cx,
        ))
        .child(row(
            t!("Orrery.Fill.Spacing").to_string(),
            spacing(fill, cx),
            cx,
        ))
        .child(row(
            t!("Orrery.Fill.From").to_string(),
            field(&card.from),
            cx,
        ));
    if fill.spacing != Spacing::OrbitTimes {
        shown = shown.child(row(t!("Orrery.Fill.To").to_string(), field(&card.to), cx));
    }
    // "To" is not shown, and not used, with orbit times.
    let fields = if fill.spacing == Spacing::OrbitTimes {
        1
    } else {
        2
    };
    let problems = || card.problems.iter().take(fields).flatten();
    for text in problems() {
        shown = shown.child(problem(text, cx));
    }
    if fill.is_too_far_out(system) {
        let text = t!("Orrery.Fill.TooFar", name = parent);
        shown = shown.child(problem(&text, cx));
    }
    let add = t!("Orrery.Fill.Add", count = fill.count).to_string();
    shown
        .child(answers(
            add,
            card.is_ready(),
            StarSystemEditor::accept_fill,
            cx,
        ))
        .into_any_element()
}

/// Chooses a preset for all, or a mix.
fn what(fill: &Fill, system: &System, cx: &mut Context<StarSystemEditor>) -> impl IntoElement {
    let group = fill.group(system);
    let chosen = fill.preset.clone();
    let mix = t!("Orrery.Fill.Mix").to_string();
    let view = cx.weak_entity();
    Button::new("orrery-fill-what")
        .label(chosen.clone().unwrap_or_else(|| mix.clone()))
        .small()
        .dropdown_caret(true)
        .dropdown_menu_with_anchor(Corner::TopLeft, move |menu, _, _| {
            let fitting = built_in().iter().filter(|preset| preset.group == group);
            let names = std::iter::once(None).chain(fitting.map(|p| Some(p.name.clone())));
            names.fold(menu, |menu, name| {
                let view = view.clone();
                let label = name.clone().unwrap_or_else(|| mix.clone());
                let item = PopupMenuItem::new(label).checked(name == chosen);
                menu.item(item.on_click(move |_, _, cx| {
                    // The tab may be closed by now.
                    let _ = view.update(cx, |this, cx| {
                        this.set_fill(|fill| fill.preset.clone_from(&name), cx);
                    });
                }))
            })
        })
}

fn spacing(fill: &Fill, cx: &mut Context<StarSystemEditor>) -> impl IntoElement {
    let chosen = fill.spacing;
    let view = cx.weak_entity();
    Button::new("orrery-fill-spacing")
        .label(spacing_name(chosen))
        .small()
        .dropdown_caret(true)
        .dropdown_menu_with_anchor(Corner::TopLeft, move |menu, _, _| {
            Spacing::ALL.into_iter().fold(menu, |menu, spacing| {
                let view = view.clone();
                let item = PopupMenuItem::new(spacing_name(spacing)).checked(spacing == chosen);
                menu.item(item.on_click(move |_, _, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.set_fill(|fill| fill.spacing = spacing, cx);
                    });
                }))
            })
        })
}
