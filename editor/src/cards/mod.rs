//! Small cards over the map for things that need a few answers first.
//!
//! - [`fill`]: several bodies at once.
//! - [`generate`]: random planets or moons.
//! - [`jump`]: where a jump point leads.
//! - [`measure`]: how far apart two bodies are.
//! - [`new_body`]: a preset of the project's own.
//! - [`pair`]: a body and its partner.
//! - [`parent`]: a new parent for the selected bodies.
//! - [`preset`]: keeps a body as a preset of the project.
//! - [`value`]: one of the designer's own values on a body.

pub(crate) mod delete;
pub(crate) mod fill;
pub(crate) mod generate;
pub(crate) mod jump;
pub(crate) mod measure;
pub(crate) mod new_body;
pub(crate) mod pair;
pub(crate) mod parent;
pub(crate) mod preset;
pub(crate) mod spread;
pub(crate) mod value;

use crate::file::notices::warning;
use crate::StarSystemEditor;
use gpui::*;
use orrery_core::constants::AU_KM;
use orrery_core::units::{self, Quantity};
use orrery_core::BodyId;
use orrery_design::words;
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::input::{InputState, TextInput};
use ui::{h_flex, v_flex, ActiveTheme as _, Sizable as _};

pub(crate) enum Card {
    Delete(delete::DeleteCard),
    Fill(fill::FillCard),
    Generate(generate::GenerateCard),
    Jump(jump::JumpCard),
    Measure(measure::MeasureCard),
    NewBody(new_body::NewBodyCard),
    Pair(pair::PairCard),
    Parent(parent::ParentCard),
    Preset(preset::PresetCard),
    Spread(spread::SpreadCard),
    Value(value::ValueCard),
}

impl StarSystemEditor {
    pub(crate) fn close_card(&mut self, cx: &mut Context<Self>) {
        self.card = None;
        self.tip = None;
        if let Some(map) = self.map() {
            let marks = &mut map.borrow_mut().marks;
            marks.ghosts.clear();
            marks.zone = None;
            marks.measured = None;
        }
        cx.notify();
    }

    /// Enter in a text field of the card: the same as its main button.
    fn accept_card(&mut self, cx: &mut Context<Self>) {
        match &self.card {
            Some(Card::Fill(card)) if card.is_ready() => self.accept_fill(cx),
            Some(Card::Generate(card)) if card.is_ready() => self.accept_generate(cx),
            Some(Card::Jump(card)) if card.is_ready() => self.accept_jump(cx),
            Some(Card::Pair(card)) if card.is_ready() => self.accept_pair(cx),
            Some(Card::Preset(card)) if card.is_ready() => self.accept_preset(cx),
            Some(Card::NewBody(card)) if card.is_ready() => self.accept_new_body(true, cx),
            Some(Card::Value(_)) => self.accept_value(cx),
            Some(Card::Spread(_)) => self.accept_spread(cx),
            _ => {}
        }
    }

    /// Brings the open card up to date after the system changed. It closes when
    /// what it is about is gone.
    pub(crate) fn card_after_change(&mut self) {
        let Some(map) = self.map().cloned() else {
            return;
        };
        let mut map = map.borrow_mut();
        let system = map.system();
        let there = |id: &BodyId| system.body(id).is_some();
        if let Some(Card::Measure(card)) = &mut self.card {
            card.keep_only(there);
        }
        let stays = match &self.card {
            None => return,
            Some(Card::Fill(card)) => there(&card.fill.parent),
            Some(Card::Generate(card)) => card.settings.parent.as_ref().is_none_or(there),
            Some(Card::Delete(card)) => card.ids().iter().any(there),
            Some(Card::Jump(card)) => there(card.body()),
            Some(Card::Measure(_) | Card::NewBody(_)) => true,
            Some(Card::Pair(card)) => card.is_possible(system),
            Some(Card::Parent(card)) => card.ids.iter().all(there),
            Some(Card::Preset(card)) => card.body().is_none_or(there),
            Some(Card::Value(card)) => there(card.body()),
            Some(Card::Spread(card)) => there(&card.of),
        };
        map.marks.ghosts = match &self.card {
            Some(Card::Fill(card)) if stays => card.fill.preview(system, map.chart().days()),
            Some(Card::Spread(card)) if stays => card.spread.preview(system, &card.of),
            _ => Vec::new(),
        };
        map.marks.measured = match &self.card {
            Some(Card::Measure(card)) => card.both(),
            _ => None,
        };
        if !stays {
            map.marks.zone = None;
            self.card = None;
        }
    }

    pub(crate) fn card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let map = self.map()?.borrow();
        let system = map.system();
        let content = match self.card.as_ref()? {
            Card::Delete(card) => delete::card(card, cx),
            Card::Fill(card) => fill::card(card, system, cx),
            Card::Generate(card) => generate::card(card, system, cx),
            Card::Jump(card) => jump::card(card, system, cx),
            Card::Measure(card) => measure::card(card, system, map.days(), cx),
            Card::NewBody(card) => new_body::card(card, cx),
            Card::Pair(card) => pair::card(card, system, cx),
            Card::Parent(card) => parent::card(card, self, system, cx),
            Card::Preset(card) => preset::card(card, system, cx),
            Card::Value(card) => value::card(card, cx),
            Card::Spread(card) => spread::card(card, system, cx),
        };
        let place = div().absolute().top_3().right_3().on_key_down(cx.listener(
            |this, event: &KeyDownEvent, window, cx| {
                // Enter on a button presses that button.
                let in_text = window.context_stack().iter().any(|c| c.contains("Input"));
                if event.keystroke.key == "enter" && in_text {
                    cx.stop_propagation();
                    this.accept_card(cx);
                    if this.card.is_none() {
                        window.focus(&this.focus, cx);
                    }
                }
            },
        ));
        Some(place.child(content).into_any_element())
    }
}

/// The frame of every card. Clicks on it do not reach the map.
fn frame(heading: String, cx: &App) -> Div {
    v_flex()
        .occlude()
        .w(px(270.0))
        .p_3()
        .gap_2()
        .rounded_lg()
        .border_1()
        .border_color(rgb(0x3f3f46))
        .bg(rgba(0x151517f7))
        .text_xs()
        .text_color(cx.theme().foreground)
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(heading),
        )
}

/// One question with its answer beside it.
fn row(name: String, answer: impl IntoElement, cx: &App) -> Div {
    let name = div()
        .w(px(76.0))
        .text_color(cx.theme().muted_foreground)
        .child(name);
    h_flex()
        .gap_2()
        .child(name)
        .child(div().flex_1().child(answer))
}

fn problem(text: &str, cx: &App) -> Div {
    warning(text.to_owned(), cx)
}

/// "Cancel" and the button that does it.
fn answers(
    label: String,
    allowed: bool,
    accept: impl Fn(&mut StarSystemEditor, &mut Context<StarSystemEditor>) + 'static,
    cx: &mut Context<StarSystemEditor>,
) -> Div {
    use ui::Disableable as _;
    let cancel = cx.listener(|this, _, window, cx| {
        this.close_card(cx);
        // The map has the keys again.
        window.focus(&this.focus, cx);
    });
    h_flex()
        .justify_end()
        .gap_2()
        .child(
            Button::new("orrery-card-cancel")
                .label(t!("Orrery.Card.Cancel").to_string())
                .small()
                .ghost()
                .on_click(cancel),
        )
        .child(
            Button::new("orrery-card-accept")
                .label(label)
                .small()
                .primary()
                .disabled(!allowed)
                .on_click(cx.listener(move |this, _, window, cx| {
                    accept(this, cx);
                    window.focus(&this.focus, cx);
                })),
        )
}

/// A text field for a distance, which starts with `km`.
fn distance_field(
    km: f64,
    window: &mut Window,
    cx: &mut Context<StarSystemEditor>,
) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx).default_value(words::distance(km)))
}

fn field(state: &Entity<InputState>) -> TextInput {
    TextInput::new(state).small()
}

/// Reads a typed distance. A plain number is in the unit that was shown.
fn read_distance(text: &str, old_km: f64) -> Result<f64, String> {
    let shown = if old_km > 0.02 * AU_KM { AU_KM } else { 1.0 };
    let km = units::read(text, Quantity::Length, old_km, shown).map_err(|e| e.to_string())?;
    if km > 0.0 {
        Ok(km)
    } else {
        Err(t!("Orrery.Card.NotPositive").to_string())
    }
}
