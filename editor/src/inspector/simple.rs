//! The simple page: choices with a name, above the exact numbers. What each choice
//! does is in `orrery_design::simple`.

use crate::editing::new_random;
use crate::file::notices::warning;
use crate::{pictures, speak, StarSystemEditor};
use gpui::*;
use orrery_core::{Body, BodyId, Kind, Random, System};
use orrery_design::edits::build::can_become_structure;
use orrery_design::edits::What;
use orrery_design::simple::around::{self, Sun};
use orrery_design::simple::place::{self, Climate, Travel, Trip};
use orrery_design::simple::{self, Look, Size};
use orrery_design::starts::{self, Start};
use plugin_editor_api::undo::lock;
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::slider::{Slider, SliderEvent, SliderState};
use ui::switch::Switch;
use ui::tooltip::Tooltip;
use ui::{
    h_flex, v_flex, ActiveTheme as _, Disableable as _, Icon, IconName, Selectable as _,
    Sizable as _,
};

/// The size of a starting point's picture.
const START: [u32; 2] = [132, 75];
const LOOK: u32 = 34;

/// What the simple page remembers.
pub(super) struct Simple {
    /// Whether the exact numbers are shown.
    advanced: bool,
    /// Whether the starting points are shown. `None`: while nothing was changed.
    starting: Option<bool>,
    /// Which surprise comes next.
    seed: u64,
    trip: Option<TripSlider>,
}

struct TripSlider {
    state: Entity<SliderState>,
    /// The planet that is being moved, and how far it may go.
    moving: Option<(BodyId, Trip)>,
    _events: Subscription,
}

impl Default for Simple {
    fn default() -> Self {
        Self {
            advanced: false,
            starting: None,
            seed: new_random().next(),
            trip: None,
        }
    }
}

pub(super) fn text(key: &str) -> String {
    t!(key).to_string()
}

/// One of the buttons of a row of choices.
pub(super) struct Choice {
    pub name: String,
    pub chosen: bool,
    pub choose: fn(&mut StarSystemEditor, usize, &mut Context<StarSystemEditor>),
}

impl StarSystemEditor {
    /// The simple page of what is selected. `None` when there is none, and only the
    /// exact numbers can be shown.
    pub(super) fn simple_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let map = self.map()?.clone();
        let map = map.borrow();
        let system = map.system();
        match self.selected().as_slice() {
            [] if self.shows_starts(system) => Some(self.starts(cx)),
            [] => Some(self.system_page(system, cx)),
            [id] => {
                let body = system.body(id)?;
                if around::main_sun(system).is_some_and(|star| star.id == *id) {
                    return Some(v_flex().gap_1().child(self.suns(system, cx)));
                }
                if body.kind == Kind::Structure {
                    return Some(self.structure_page(system, body, cx));
                }
                if can_become_structure(body) {
                    return Some(self.marker_page(cx));
                }
                simple::has_look(body).then(|| self.body_page(system, body, window, cx))
            }
            _ => None,
        }
    }

    /// Whether the table of exact numbers is open. Without a simple page it always
    /// is.
    pub(super) fn shows_numbers(&self, has_simple: bool) -> bool {
        !has_simple || self.inspector.simple.advanced
    }

    /// The line that opens and closes the exact numbers.
    pub(super) fn advanced_line(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let icon = if self.inspector.simple.advanced {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let tip = t!("Orrery.Simple.AdvancedTip").to_string();
        h_flex()
            .id("orrery-advanced")
            .mt_2()
            .pt_2()
            .gap_1()
            .border_t_1()
            .border_color(cx.theme().border)
            .cursor_pointer()
            .font_weight(FontWeight::SEMIBOLD)
            .child(Icon::new(icon).xsmall())
            .child(t!("Orrery.Simple.Advanced").to_string())
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(cx.listener(|this, _, _, cx| {
                this.finish_typing(cx);
                this.inspector.simple.advanced = !this.inspector.simple.advanced;
                cx.notify();
            }))
    }

    // ---- The whole system ---------------------------------------------------

    fn shows_starts(&self, system: &System) -> bool {
        let chosen = self.inspector.simple.starting;
        chosen.unwrap_or_else(|| starts::is_untouched(system))
    }

    fn starts(&self, cx: &mut Context<Self>) -> Div {
        let faint = cx.theme().muted_foreground;
        let (border, hover) = (cx.theme().border, cx.theme().accent);
        let cards = Start::all(self.inspector.simple.seed).map(|start| {
            let key = start.key();
            let name = text(&format!("Orrery.Start.{key}"));
            let about = text(&format!("Orrery.StartAbout.{key}"));
            let picture = match start {
                Start::Surprise(seed) => format!("start {key} {seed}"),
                _ => format!("start {key}"),
            };
            let picture = pictures::of_system(picture, START, || start.system());
            let [_, height] = START.map(|side| px(side as f32));
            v_flex()
                .id(key)
                .w(relative(0.48))
                .pb_1()
                .rounded_md()
                .border_1()
                .border_color(border)
                .overflow_hidden()
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .children(picture.map(|picture| picture.w_full().h(height)))
                .child(div().px_1p5().pt_1().child(name))
                .child(div().px_1p5().text_color(faint).child(about))
                .on_click(cx.listener(move |this, _, _, cx| this.pick_start(start, cx)))
        });
        let keep = Button::new("orrery-start-keep")
            .label(t!("Orrery.Start.Keep").to_string())
            .tooltip(t!("Orrery.Start.KeepTip").to_string())
            .small()
            .primary()
            .on_click(cx.listener(|this, _, _, cx| this.show_starts(false, cx)));
        v_flex()
            .gap_1p5()
            .child(div().text_sm().child(t!("Orrery.Start.Title").to_string()))
            .child(
                div()
                    .text_color(faint)
                    .child(t!("Orrery.Start.About").to_string()),
            )
            .child(h_flex().flex_wrap().items_start().gap_1p5().children(cards))
            .child(div().pt_1().child(keep))
    }

    fn show_starts(&mut self, on: bool, cx: &mut Context<Self>) {
        self.inspector.simple.starting = Some(on);
        cx.notify();
    }

    fn pick_start(&mut self, start: Start, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        let locked = self.map().and_then(|map| {
            let map = map.borrow();
            let mut bodies = map.system().bodies.values();
            bodies.find(|body| body.locked).map(|body| body.id.clone())
        });
        if locked.is_some_and(|id| self.refuse_locked(&[id], cx)) {
            return;
        }
        let name = text(&format!("Orrery.Start.{}", start.key()));
        let swap = |system: &mut System, _: &mut Random| start.apply(system);
        self.edit(What::Start, name, swap, cx);
        // Another one may be tried straight away.
        self.inspector.simple.starting = Some(true);
        if let Start::Surprise(seed) = start {
            self.inspector.simple.seed = seed.wrapping_add(1);
        }
        self.select([]);
        self.run(crate::pointer::Command::FitAll, cx);
    }

    fn system_page(&self, system: &System, cx: &mut Context<Self>) -> Div {
        let travel = Travel::ALL.map(|travel| Choice {
            name: text(&format!("Orrery.Travel.{travel:?}")),
            chosen: Travel::of(system) == Some(travel),
            choose: |this, k, cx| {
                this.choose_simple("Travel", cx, |system, _, _| Travel::ALL[k].set(system));
            },
        });
        let again = Button::new("orrery-start-again")
            .label(t!("Orrery.Start.Again").to_string())
            .tooltip(t!("Orrery.Start.AgainTip").to_string())
            .small()
            .outline()
            .on_click(cx.listener(|this, _, _, cx| this.show_starts(true, cx)));
        v_flex()
            .gap_1()
            .child(self.suns(system, cx))
            .child(heading("Travel", None, cx))
            .child(choices("travel", travel, cx))
            .child(h_flex().pt_2().child(again))
    }

    /// The kind of sun, and whether there are two.
    fn suns(&self, system: &System, cx: &mut Context<Self>) -> Div {
        let Some(star) = around::main_sun(system) else {
            return div();
        };
        let now = star.star.as_ref().and_then(Sun::of);
        let suns = Sun::ALL.map(|sun| Choice {
            name: text(&format!("Orrery.Sun.{sun:?}")),
            chosen: now == Some(sun),
            choose: |this, k, cx| {
                this.choose_simple("Sun", cx, |system, _, _| {
                    around::set_sun(system, Sun::ALL[k]);
                });
            },
        });
        let two = switch(
            "TwoSuns",
            around::has_two_suns(system),
            cx,
            |this, on, cx| {
                this.choose_simple("TwoSuns", cx, |system, _, random| {
                    around::set_two_suns(system, on, random);
                });
                // The map now goes round something else, at another zoom.
                this.run(crate::pointer::Command::FitAll, cx);
            },
        );
        v_flex()
            .gap_1()
            .child(heading("Sun", None, cx))
            .child(choices("sun", suns, cx))
            .child(two)
    }

    // ---- One planet or moon -------------------------------------------------

    fn body_page(
        &mut self,
        system: &System,
        body: &Body,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let sizes = Size::ALL.map(|size| Choice {
            name: text(&format!("Orrery.Size.{size:?}")),
            chosen: Size::of(body) == Some(size),
            choose: |this, k, cx| {
                this.choose_simple("Size", cx, |system, id, _| {
                    simple::set_size(system, id, Size::ALL[k]);
                });
            },
        });
        let mut page = v_flex()
            .gap_1()
            .child(heading("Look", None, cx))
            .child(looks(body, cx));
        // Without a look there is no usual size.
        if Look::of(body).is_some() {
            page = page
                .child(heading("Size", None, cx))
                .child(choices("size", sizes, cx));
        }
        if let Some(now) = Climate::of(system, body) {
            let climates = Climate::ALL.map(|climate| Choice {
                name: text(&format!("Orrery.Climate.{climate:?}")),
                chosen: now == climate,
                choose: |this, k, cx| {
                    this.choose_simple("Climate", cx, |system, id, _| {
                        place::set_climate(system, id, Climate::ALL[k]);
                    });
                },
            });
            page = page
                .child(heading("Climate", None, cx))
                .child(choices("climate", climates, cx))
                .children(misplaced(body, now, cx));
        }
        if let Some(trip) = Trip::to(system, body) {
            page = page.child(self.trip(system, body, trip, window, cx));
        }
        if body.kind == Kind::Planet {
            page = page.child(self.moons(system, body, cx)).child(switch(
                "Ring",
                around::has_ring(system, &body.id),
                cx,
                |this, on, cx| {
                    this.choose_simple("Ring", cx, |system, id, random| {
                        around::set_ring(system, id, on, random);
                    });
                },
            ));
        }
        page
    }

    fn moons(&self, system: &System, body: &Body, cx: &mut Context<Self>) -> Div {
        let count = around::moons(system, &body.id).len();
        let button = |id: &'static str, label: &'static str, tip: String| {
            Button::new(id).label(label).tooltip(tip).xsmall().outline()
        };
        let fewer = button(
            "orrery-moon-less",
            "−",
            t!("Orrery.Simple.FewerMoons").into(),
        )
        .disabled(count == 0)
        .on_click(cx.listener(|this, _, _, cx| {
            this.choose_simple("Moons", cx, |system, id, _| around::remove_moon(system, id));
        }));
        let more = button(
            "orrery-moon-more",
            "+",
            t!("Orrery.Simple.MoreMoons").into(),
        )
        .disabled(count >= around::MOST_MOONS)
        .on_click(cx.listener(|this, _, _, cx| {
            let days = this.map().map_or(0.0, |map| map.borrow().chart().days());
            let mut added = true;
            this.choose_simple("Moons", cx, |system, id, random| {
                added = around::add_moon(system, id, days, random);
            });
            if !added {
                this.say(t!("Orrery.Simple.NoMoonRoom").to_string(), cx);
            }
        }));
        let number = div().w_4().text_center().child(count.to_string());
        line("Moons", cx).child(h_flex().gap_1().child(fewer).child(number).child(more))
    }

    /// The slider that moves a planet nearer or farther.
    fn trip(
        &mut self,
        system: &System,
        body: &Body,
        trip: Trip,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let from = trip.from.clone();
        let from = from.unwrap_or_else(|| t!("Orrery.Simple.TheSun").to_string());
        let slider = self.inspector.simple.trip.get_or_insert_with(|| {
            let state = SliderState::new().min(0.0).max(1.0).step(0.001);
            let state = cx.new(|_| state);
            let events = cx.subscribe(&state, |this, _, event: &SliderEvent, cx| {
                let SliderEvent::Change(value) = event;
                this.move_trip(value.end(), cx);
            });
            TripSlider {
                state,
                moving: None,
                _events: events,
            }
        });
        // While it is dragged, the hand knows best.
        let is_moving = |(id, _): &(BodyId, Trip)| *id == body.id;
        if !slider.moving.as_ref().is_some_and(is_moving) {
            slider.moving = None;
            let share = trip.share as f32;
            if slider.state.read(cx).value().end() != share {
                slider
                    .state
                    .update(cx, |state, cx| state.set_value(share, window, cx));
            }
        }
        let state = slider.state.clone();
        let time = trip.seconds.map(speak::trip);
        let locked = system.body(&body.id).is_some_and(|body| body.locked);
        let title = t!("Orrery.Simple.Trip", from = from).to_string();
        v_flex()
            .gap_1()
            .child(titled(title, "Trip", time, cx))
            .child(
                div()
                    .px_1()
                    .child(Slider::new(&state).disabled(locked))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.end_trip(cx)),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.end_trip(cx)),
                    ),
            )
    }

    fn move_trip(&mut self, share: f32, cx: &mut Context<Self>) {
        let selected = self.selected();
        let [id] = selected.as_slice() else {
            return;
        };
        let Some(map) = self.map().cloned() else {
            return;
        };
        let start = || {
            let map = map.borrow();
            let body = map.system().body(id)?;
            Some((id.clone(), Trip::to(map.system(), body)?))
        };
        let Some(slider) = &mut self.inspector.simple.trip else {
            return;
        };
        if slider.moving.is_none() {
            slider.moving = start();
        }
        // How far it may go stays the same while it is dragged.
        let Some((id, trip)) = slider.moving.clone() else {
            return;
        };
        let name = self.name_of(std::slice::from_ref(&id));
        let km = trip.km_at(f64::from(share));
        let set = |system: &mut System| place::set_distance(system, &id, km);
        self.edit_on(What::Value("average_distance"), name, set, cx);
    }

    /// Letting go ends the step to undo.
    fn end_trip(&mut self, cx: &mut Context<Self>) {
        let slider = self.inspector.simple.trip.as_mut();
        if slider.and_then(|slider| slider.moving.take()).is_none() {
            return;
        }
        lock(&self.history).seal();
        cx.notify();
    }

    /// Runs one simple choice on the selected body as one step. `what` is its key
    /// among the texts. The function also gets the selected body; for the whole
    /// system it is the main star.
    fn choose_simple(
        &mut self,
        what: &'static str,
        cx: &mut Context<Self>,
        choose: impl FnOnce(&mut System, &BodyId, &mut Random),
    ) {
        self.finish_typing(cx);
        let id = self.selected().into_iter().next().or_else(|| {
            let map = self.map()?.borrow();
            Some(around::main_sun(map.system())?.id.clone())
        });
        let id = id.unwrap_or_else(|| BodyId::new(""));
        if self.refuse_locked(std::slice::from_ref(&id), cx) {
            return;
        }
        let of = self.selected();
        let name = self.name_for(&of);
        let run = |system: &mut System, random: &mut Random| choose(system, &id, random);
        self.edit(What::Simple(what), name, run, cx);
    }
}

/// The pictures to choose a look from.
fn looks(body: &Body, cx: &mut Context<StarSystemEditor>) -> Div {
    let now = Look::of(body);
    let (hover, chosen) = (cx.theme().accent, cx.theme().primary);
    let looks = Look::ALL.into_iter().filter(|look| look.suits(body));
    let tiles = looks.filter_map(|look| {
        let preset = look.preset()?;
        let class = preset.body.surface.as_ref()?.class.as_str();
        let picture = pictures::of_body(&preset.name, &preset.body, LOOK);
        let tile = v_flex()
            .id(look.preset_name())
            .w(relative(0.235))
            .py_1()
            .items_center()
            .gap_0p5()
            .rounded_md()
            .border_1()
            .border_color(if now == Some(look) {
                chosen
            } else {
                transparent_black()
            })
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .children(picture)
            .child(div().truncate().child(speak::choice(class)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.choose_simple("Look", cx, |system, id, _| {
                    simple::set_look(system, id, look);
                });
            }));
        Some(tile)
    });
    h_flex().flex_wrap().gap_1().children(tiles)
}

/// Says when a planet looks wrong for where it is, with a button for it.
fn misplaced(body: &Body, now: Climate, cx: &mut Context<StarSystemEditor>) -> Option<Div> {
    let look = Look::of(body)?;
    let better = look.better_climate(now)?;
    let climate = |climate: Climate| text(&format!("Orrery.ClimateIn.{climate:?}"));
    let class = body.surface.as_ref()?.class.as_str();
    let mut look = speak::choice(class);
    // German writes its nouns with a capital inside a sentence too.
    if !ui_common::locale().starts_with("de") {
        look = look.to_lowercase();
    }
    let text = t!(
        "Orrery.Simple.Misplaced",
        name = body.name,
        look = look,
        now = climate(now)
    );
    let button = Button::new("orrery-better-climate")
        .label(t!("Orrery.Simple.MoveTo", climate = climate(better)).to_string())
        .xsmall()
        .outline()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.choose_simple("Climate", cx, |system, id, _| {
                place::set_climate(system, id, better);
            });
        }));
    let note = v_flex().py_1().gap_1();
    Some(
        note.child(warning(text.to_string(), cx))
            .child(h_flex().child(button)),
    )
}

/// A title with a tooltip, and what is worked out at the right.
fn titled(title: String, key: &'static str, value: Option<String>, cx: &App) -> impl IntoElement {
    let tip = text(&format!("Orrery.SimpleTip.{key}"));
    h_flex()
        .id(SharedString::from(format!("orrery-simple-{key}")))
        .pt_2()
        .justify_between()
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .children(value.map(|value| {
            let value = div().child(value);
            value.text_color(cx.theme().muted_foreground)
        }))
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
}

pub(super) fn heading(key: &'static str, value: Option<String>, cx: &App) -> impl IntoElement {
    titled(speak::simple(key), key, value, cx)
}

/// A name at the left, and room for a control at the right.
fn line(key: &'static str, cx: &App) -> Div {
    h_flex()
        .pt_1()
        .justify_between()
        .items_center()
        .child(heading(key, None, cx))
}

fn switch(
    key: &'static str,
    on: bool,
    cx: &mut Context<StarSystemEditor>,
    choose: fn(&mut StarSystemEditor, bool, &mut Context<StarSystemEditor>),
) -> Div {
    let switch = Switch::new(SharedString::from(format!("orrery-switch-{key}")))
        .checked(on)
        .small()
        .on_click(cx.listener(move |this, on: &bool, _, cx| choose(this, *on, cx)));
    line(key, cx).child(switch)
}

/// A row of buttons, one of them chosen.
pub(super) fn choices<const N: usize>(
    id: &'static str,
    choices: [Choice; N],
    cx: &mut Context<StarSystemEditor>,
) -> Div {
    let buttons = choices.into_iter().enumerate().map(|(k, choice)| {
        let button = Button::new((id, k))
            .label(choice.name)
            .small()
            .outline()
            .selected(choice.chosen)
            .w_full()
            .on_click(cx.listener(move |this, _, _, cx| (choice.choose)(this, k, cx)));
        div().flex_1().min_w_0().child(button)
    });
    h_flex().gap_1().children(buttons)
}
