//! "Generate": random planets or moons from a seed. The card stays open, so that
//! "Reroll" can be pressed until the result is good. Each try is one step to undo.

use super::{field, frame, problem, row, Card};
use crate::file::notices::warning;
use crate::pointer::Command;
use crate::StarSystemEditor;
use gpui::*;
use orrery_core::{BodyId, Random, System};
use orrery_design::edits::What;
use orrery_design::generate::{Generate, Made, Style, MOST};
use orrery_design::presets::{built_in, Group};
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::input::{InputEvent, InputState};
use ui::menu::PopupMenuItem;
use ui::slider::{Slider, SliderEvent, SliderState};
use ui::{h_flex, ActiveTheme as _, Disableable as _, Sizable as _};

/// Seeds that the tool picks are below this: short enough to tell somebody.
const SHORT_SEEDS: u64 = 1_000_000;

pub(crate) struct GenerateCard {
    pub settings: Generate,
    /// The body that was selected when the card opened. Its moons, or planets, can
    /// be made alone.
    pub around: Option<BodyId>,
    count: Entity<SliderState>,
    seed: Entity<InputState>,
    /// The seed is no number.
    problem: bool,
    _events: [Subscription; 2],
}

impl GenerateCard {
    pub fn is_ready(&self) -> bool {
        !self.problem
    }
}

impl StarSystemEditor {
    /// Opens the card for the whole system, or for what goes round the selected
    /// body.
    pub(crate) fn open_generate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_card(cx);
        let Some(map) = self.map().cloned() else {
            return;
        };
        let seed = self.random.next() % SHORT_SEEDS;
        let (settings, around) = {
            let map = map.borrow();
            let system = map.system();
            let holds = |id: &&BodyId| {
                let body = system.body(id);
                body.is_some_and(|body| body.parent.is_some() && body.kind.holds_bodies())
            };
            let around = map.marks.only_selected().filter(holds).cloned();
            (Generate::new(system, around.clone(), seed), around)
        };
        let slider = SliderState::new().min(1.0).max(MOST as f32).step(1.0);
        let count = cx.new(|_| slider.default_value(settings.count as f32));
        let text = seed.to_string();
        let seed = cx.new(|cx| InputState::new(window, cx).default_value(text));
        let events = [
            cx.subscribe(&count, |this, _, event: &SliderEvent, cx| {
                let SliderEvent::Change(value) = event;
                let count = value.end().round().max(1.0) as usize;
                this.set_generate(|settings| settings.count = count, cx);
            }),
            cx.subscribe(&seed, |this, text, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let typed = text.read(cx).value().trim().parse::<u64>();
                    if let Some(Card::Generate(card)) = &mut this.card {
                        card.problem = typed.is_err();
                    }
                    this.set_generate(|s| s.seed = typed.unwrap_or(s.seed), cx);
                }
            }),
        ];
        self.card = Some(Card::Generate(GenerateCard {
            settings,
            around,
            count,
            seed,
            problem: false,
            _events: events,
        }));
        cx.notify();
    }

    fn set_generate(&mut self, set: impl FnOnce(&mut Generate), cx: &mut Context<Self>) {
        if let Some(Card::Generate(card)) = &mut self.card {
            set(&mut card.settings);
        }
        cx.notify();
    }

    /// Makes other bodies with the same settings.
    fn reroll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let seed = self.random.next() % SHORT_SEEDS;
        let Some(Card::Generate(card)) = &mut self.card else {
            return;
        };
        card.settings.seed = seed;
        card.problem = false;
        card.seed.update(cx, |state, cx| {
            state.set_value_silent(seed.to_string(), window, cx);
        });
        self.accept_generate(cx);
    }

    pub(super) fn accept_generate(&mut self, cx: &mut Context<Self>) {
        let Some(Card::Generate(card)) = &self.card else {
            return;
        };
        let settings = card.settings.clone();
        let name = match &settings.parent {
            Some(parent) => self.name_of(std::slice::from_ref(parent)),
            None => t!("Orrery.Generate.System").to_string(),
        };
        let generate = |system: &mut System, _: &mut Random| {
            profiling::profile_scope!("Orrery::generate");
            settings.apply(system)
        };
        let Some(Some(made)) = self.edit(What::Generate, name, generate, cx) else {
            self.say(t!("Orrery.Fill.Nothing").to_string(), cx);
            return;
        };
        match &settings.parent {
            None => self.run(Command::FitAll, cx),
            // Its new moons are out of sight when it fills the map.
            Some(parent) => {
                if let Some(map) = self.map() {
                    map.borrow_mut().fly_to(parent);
                }
            }
        }
        self.say(made_text(&made, settings.seed), cx);
    }
}

fn made_text(made: &Made, seed: u64) -> String {
    if made.left_out == 0 {
        t!("Orrery.Generate.Made", seed = seed).to_string()
    } else {
        let wanted = made.count + made.left_out;
        t!(
            "Orrery.Generate.NoRoom",
            count = made.count,
            wanted = wanted,
            seed = seed
        )
        .to_string()
    }
}

fn style_name(style: Style) -> String {
    match style {
        Style::LikeOurs => t!("Orrery.Generate.LikeOurs"),
        Style::Compact => t!("Orrery.Generate.Compact"),
        Style::Giants => t!("Orrery.Generate.Giants"),
        Style::Wild => t!("Orrery.Generate.Wild"),
    }
    .to_string()
}

pub(super) fn card(
    card: &GenerateCard,
    system: &System,
    cx: &mut Context<StarSystemEditor>,
) -> AnyElement {
    let settings = &card.settings;
    let name = |key: &str| t!(key).to_string();
    let count = if settings.makes_moons(system) {
        t!("Orrery.Generate.Moons", count = settings.count)
    } else {
        t!("Orrery.Generate.Planets", count = settings.count)
    };
    let mut shown = frame(name("Orrery.Generate.Heading"), cx);
    if let Some(around) = card.around.as_ref().and_then(|id| system.body(id)) {
        let label = name("Orrery.Generate.For");
        let whole = name("Orrery.Generate.Whole");
        let part = t!("Orrery.Generate.Round", name = around.name).to_string();
        let choices = vec![(whole, None), (part, Some(around.id.clone()))];
        let set = |s: &mut Generate, parent: &Option<BodyId>| s.parent.clone_from(parent);
        let list = list("orrery-generate-for", choices, &settings.parent, set, cx);
        shown = shown.child(row(label, list, cx));
    }
    if settings.can_change_star(system) {
        let stars = built_in().iter().filter(|p| p.group == Group::Star);
        let stars = stars.map(|star| (star.name.clone(), Some(star.name.clone())));
        let keep = if system.bodies.is_empty() {
            name("Orrery.Generate.AnyStar")
        } else {
            name("Orrery.Generate.KeepStar")
        };
        let choices = std::iter::once((keep, None)).chain(stars).collect();
        let set = |s: &mut Generate, star: &Option<String>| s.star.clone_from(star);
        let list = list("orrery-generate-star", choices, &settings.star, set, cx);
        shown = shown.child(row(name("Orrery.Generate.Star"), list, cx));
    }
    let styles = Style::ALL.map(|style| (style_name(style), style)).to_vec();
    let set = |s: &mut Generate, style: &Style| s.style = *style;
    let styles = list("orrery-generate-style", styles, &settings.style, set, cx);
    shown = shown
        .child(row(count.to_string(), Slider::new(&card.count), cx))
        .child(row(name("Orrery.Generate.Style"), styles, cx))
        .child(row(name("Orrery.Generate.Seed"), field(&card.seed), cx));
    if card.problem {
        shown = shown.child(problem(&name("Orrery.Generate.NoSeed"), cx));
    }
    let (gone, stay) = settings.replaces(system);
    let faint = cx.theme().muted_foreground;
    let line = |text: String| div().text_color(faint).child(text);
    let goes = (gone > 0).then(|| t!("Orrery.Generate.Replaces", gone = gone).to_string());
    let stays = (stay > 0).then(|| t!("Orrery.Generate.Stay", stay = stay).to_string());
    shown = shown.children(goes.map(line)).children(stays.map(line));
    let built = settings.replaced_structures(system);
    if !built.is_empty() {
        let text = t!("Orrery.Generate.Built", count = built.len()).to_string();
        let keep = Button::new("orrery-generate-lock")
            .label(t!("Orrery.Generate.LockBuilt").to_string())
            .tooltip(t!("Orrery.Generate.LockBuiltTip").to_string())
            .xsmall()
            .outline()
            .on_click(cx.listener(move |this, _, _, cx| this.lock_bodies(&built, true, cx)));
        shown = shown.child(warning(text, cx)).child(h_flex().child(keep));
    }
    shown.child(buttons(card.is_ready(), cx)).into_any_element()
}

fn buttons(ready: bool, cx: &mut Context<StarSystemEditor>) -> Div {
    let button = |id: &'static str, key: &str| {
        let tip = format!("{key}Tip");
        let button = Button::new(id).label(t!(key).to_string()).small();
        button.tooltip(t!(&tip).to_string())
    };
    h_flex()
        .justify_end()
        .gap_2()
        .child(
            button("orrery-card-cancel", "Orrery.Generate.Close")
                .ghost()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.close_card(cx);
                    window.focus(&this.focus, cx);
                })),
        )
        .child(
            button("orrery-generate-again", "Orrery.Generate.Reroll")
                .outline()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.finish_typing(cx);
                    this.reroll(window, cx);
                    window.focus(&this.focus, cx);
                })),
        )
        .child(
            button("orrery-card-accept", "Orrery.Generate.Generate")
                .primary()
                .disabled(!ready)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.finish_typing(cx);
                    this.accept_generate(cx);
                    window.focus(&this.focus, cx);
                })),
        )
}

/// A button that opens a list to choose from.
fn list<T: Clone + PartialEq + 'static>(
    id: &'static str,
    choices: Vec<(String, T)>,
    chosen: &T,
    set: fn(&mut Generate, &T),
    cx: &mut Context<StarSystemEditor>,
) -> impl IntoElement {
    let label = choices.iter().find(|(_, choice)| choice == chosen);
    let label = label.map_or_else(String::new, |(label, _)| label.clone());
    let (chosen, view) = (chosen.clone(), cx.weak_entity());
    Button::new(id)
        .label(label)
        .small()
        .dropdown_caret(true)
        .dropdown_menu_with_anchor(Corner::TopLeft, move |menu, _, _| {
            choices.iter().fold(menu, |menu, (label, choice)| {
                let (view, picked) = (view.clone(), choice.clone());
                let item = PopupMenuItem::new(label.clone()).checked(*choice == chosen);
                menu.item(item.on_click(move |_, _, cx| {
                    // The tab may be closed by now.
                    let _ = view.update(cx, |this, cx| {
                        this.set_generate(|settings| set(settings, &picked), cx);
                    });
                }))
            })
        })
}
