//! One of the designer's own values: its name, what sort it is and what it says.

use super::{answers, field, frame, problem, row, Card};
use crate::inspector::values::shown;
use crate::StarSystemEditor;
use gpui::*;
use orrery_core::{BodyId, OwnValue};
use orrery_design::edits::values::{self, NameProblem};
use orrery_design::edits::What;
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::input::InputState;
use ui::switch::Switch;
use ui::{h_flex, Selectable as _, Sizable as _};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    Number,
    Text,
    Flag,
}

pub(crate) struct ValueCard {
    id: BodyId,
    /// The name it had, when one is being changed.
    old: Option<String>,
    name: Entity<InputState>,
    value: Entity<InputState>,
    sort: Sort,
    on: bool,
    problem: Option<String>,
}

impl ValueCard {
    pub fn body(&self) -> &BodyId {
        &self.id
    }
}

impl StarSystemEditor {
    /// The card for a new value of the selected body, or for the one called `name`.
    pub(crate) fn open_value(
        &mut self,
        name: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_card(cx);
        let [id] = &self.selected()[..] else {
            return;
        };
        let id = id.clone();
        let Some(map) = self.map() else {
            return;
        };
        let value =
            name.and_then(|name| map.borrow().system().body(&id)?.values.get(name).cloned());
        let (sort, on, text) = match &value {
            Some(OwnValue::Flag(on)) => (Sort::Flag, *on, String::new()),
            Some(value @ OwnValue::Number(_)) => (Sort::Number, false, shown(value)),
            Some(value @ OwnValue::Text(_)) => (Sort::Text, false, shown(value)),
            None => (Sort::Text, false, String::new()),
        };
        let old = name.map(str::to_owned);
        let hint = t!("Orrery.OwnValue.NameHint").to_string();
        let filled = old.clone().unwrap_or_default();
        let name = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(filled)
                .placeholder(hint)
        });
        name.update(cx, |name, cx| name.focus(window, cx));
        let value = cx.new(|cx| InputState::new(window, cx).default_value(text));
        self.card = Some(Card::Value(ValueCard {
            id,
            old,
            name,
            value,
            sort,
            on,
            problem: None,
        }));
        cx.notify();
    }

    pub(super) fn accept_value(&mut self, cx: &mut Context<Self>) {
        let Some(Card::Value(card)) = &mut self.card else {
            return;
        };
        let text = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        let (name, typed) = (text(&card.name), text(&card.value));
        let value = match card.sort {
            Sort::Flag => OwnValue::Flag(card.on),
            Sort::Text => OwnValue::Text(typed),
            Sort::Number => match typed.parse::<f64>() {
                Ok(number) if number.is_finite() => OwnValue::Number(number),
                _ => {
                    card.problem = Some(t!("Orrery.OwnValue.NotNumber").to_string());
                    cx.notify();
                    return;
                }
            },
        };
        let (id, old) = (card.id.clone(), card.old.clone());
        let Some(map) = self.map() else {
            return;
        };
        // Tried on a copy first: a refused value must not be a step to undo.
        let tried = map
            .borrow()
            .system()
            .body(&id)
            .cloned()
            .map(|mut body| values::set(&mut body, old.as_deref(), &name, value.clone()));
        let why = match tried {
            None => return,
            Some(Ok(())) => None,
            Some(Err(NameProblem::Letters)) => Some(t!("Orrery.OwnValue.Letters")),
            Some(Err(NameProblem::Taken)) => Some(t!("Orrery.OwnValue.Taken")),
            Some(Err(NameProblem::TooMany)) => Some(t!("Orrery.OwnValue.TooMany")),
        };
        if let Some(why) = why {
            let why = why.to_string();
            if let Some(Card::Value(card)) = &mut self.card {
                card.problem = Some(why);
            }
            cx.notify();
            return;
        }
        let body_name = self.name_of(std::slice::from_ref(&id));
        self.close_card(cx);
        self.edit(
            What::OwnValue,
            body_name,
            move |system, _| {
                if let Some(body) = system.bodies.get_mut(&id) {
                    let _ = values::set(body, old.as_deref(), &name, value);
                }
            },
            cx,
        );
    }

    pub(crate) fn remove_value(&mut self, name: &str, cx: &mut Context<Self>) {
        let ids = self.selected();
        let [id] = &ids[..] else {
            return;
        };
        let (id, name) = (id.clone(), name.to_owned());
        let body_name = self.name_of(&ids);
        self.close_card(cx);
        self.edit(
            What::OwnValue,
            body_name,
            move |system, _| {
                if let Some(body) = system.bodies.get_mut(&id) {
                    body.values.remove(&name);
                }
            },
            cx,
        );
    }

    fn set_sort(&mut self, sort: Sort, cx: &mut Context<Self>) {
        if let Some(Card::Value(card)) = &mut self.card {
            card.sort = sort;
            card.problem = None;
            cx.notify();
        }
    }
}

pub(super) fn card(card: &ValueCard, cx: &mut Context<StarSystemEditor>) -> AnyElement {
    let sorts = [
        (Sort::Text, "orrery-sort-text", t!("Orrery.OwnValue.Text")),
        (
            Sort::Number,
            "orrery-sort-number",
            t!("Orrery.OwnValue.Number"),
        ),
        (Sort::Flag, "orrery-sort-flag", t!("Orrery.OwnValue.Flag")),
    ];
    let sorts = sorts.map(|(sort, id, label)| {
        Button::new(id)
            .label(label.to_string())
            .xsmall()
            .ghost()
            .selected(card.sort == sort)
            .on_click(cx.listener(move |this, _, _, cx| this.set_sort(sort, cx)))
    });
    let value = if card.sort == Sort::Flag {
        Switch::new("orrery-value-on")
            .checked(card.on)
            .on_click(cx.listener(|this, on, _, cx| {
                if let Some(Card::Value(card)) = &mut this.card {
                    card.on = *on;
                    cx.notify();
                }
            }))
            .into_any_element()
    } else {
        field(&card.value).into_any_element()
    };
    let heading = match &card.old {
        Some(_) => t!("Orrery.OwnValue.ChangeHeading"),
        None => t!("Orrery.OwnValue.AddHeading"),
    };
    let mut content = frame(heading.to_string(), cx)
        .child(row(
            t!("Orrery.OwnValue.Name").to_string(),
            field(&card.name),
            cx,
        ))
        .child(row(
            t!("Orrery.OwnValue.Sort").to_string(),
            h_flex().gap_1().children(sorts),
            cx,
        ))
        .child(row(t!("Orrery.OwnValue.Value").to_string(), value, cx));
    if let Some(why) = &card.problem {
        content = content.child(problem(why, cx));
    }
    content
        .child(answers(
            t!("Orrery.OwnValue.Save").to_string(),
            true,
            |this, cx| this.accept_value(cx),
            cx,
        ))
        .into_any_element()
}
