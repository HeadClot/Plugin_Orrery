//! How the inspector is drawn.

use super::{choice_name, group_name, own, structure};
use crate::file::notices::warning;
use crate::pointer::Command;
use crate::{speak, StarSystemEditor};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use orrery_core::{Body, Kind, System};
use orrery_design::chart::Reach;
use orrery_design::fields::{rows, Control, Field, Group, Row, Shown, Value};
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::color_picker::ColorPicker;
use ui::input::TextInput;
use ui::menu::PopupMenuItem;
use ui::switch::Switch;
use ui::tooltip::Tooltip;
use ui::{h_flex, v_flex, ActiveTheme as _, Icon, IconName, Sizable as _};

const LABEL: Pixels = px(112.0);

impl StarSystemEditor {
    pub(crate) fn inspector(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let ids = self.selected();
        let Some(map) = self.map().cloned() else {
            return div().id("orrery-inspector");
        };
        let rows = rows(map.borrow().system(), &ids);
        self.fresh_fields(&rows, window, cx);
        let mut list = v_flex()
            .id("orrery-inspector")
            .size_full()
            .overflow_y_scroll()
            .p_2()
            .gap_1()
            .text_xs()
            .child(self.head(&rows, cx));
        let simple = self.simple_page(window, cx);
        let has_simple = simple.is_some();
        let own = self.own_page(&rows, cx);
        list = list
            .children(simple)
            .children(own)
            .children(self.values_page(cx));
        if has_simple {
            list = list.child(self.advanced_line(cx));
        }
        if !self.shows_numbers(has_simple) {
            return list;
        }
        let mut last = Group::Identity;
        let is_built = {
            let map = map.borrow();
            let only = map.marks.only_selected();
            let body = only.and_then(|id| map.system().body(id));
            body.is_some_and(|body| body.kind == Kind::Structure)
        };
        let numbers = |row: &&Row| {
            let above = is_built && structure::ROWS.contains(&row.field.key);
            !above && !matches!(row.field.group, Group::Identity | Group::Own)
        };
        for row in rows.iter().filter(numbers) {
            let group = row.field.group;
            if group != last {
                last = group;
                list = list.child(self.group(group, cx));
            }
            if !self.inspector.folded.contains(&group) {
                list = list.child(self.row(row, cx));
            }
        }
        list
    }

    /// Whose values these are, and what is often done with it.
    fn head(&self, rows: &[Row], cx: &mut Context<Self>) -> Div {
        let faint = cx.theme().muted_foreground;
        let small = |text: String| div().text_color(faint).child(text);
        let Some(map) = self.map().map(|map| map.borrow()) else {
            return div();
        };
        let system = map.system();
        let selected: Vec<&Body> = map
            .marks
            .selected
            .iter()
            .filter_map(|id| system.body(id))
            .collect();
        let head = v_flex().gap_1().pb_1();
        let body = match selected.as_slice() {
            [] => return head.child(small(t!("Orrery.Inspector.System").to_string())),
            [body] => *body,
            several => {
                let count = t!("Orrery.Inspector.Several", count = several.len()).to_string();
                return head
                    .child(div().text_sm().child(count))
                    .child(small(t!("Orrery.Inspector.SeveralAbout").to_string()))
                    .child(self.head_buttons(cx));
            }
        };
        let name = rows.iter().find(|row| row.field.group == Group::Identity);
        let name_line = |row: &Row| {
            let control = div().flex_1().min_w_0().child(self.control(row, cx));
            let lock = self.value_lock(row, cx);
            h_flex().gap_1().child(control).children(lock)
        };
        head.children(name.map(name_line))
            .children(name.and_then(|row| self.problem(row.field, cx)))
            .child(small(kind_line(system, body)))
            .children(travel_line(system, body).map(small))
            .children(self.problem_notes(system, &body.id, cx))
            .child(self.head_buttons(cx))
    }

    fn head_buttons(&self, cx: &mut Context<Self>) -> Div {
        let button = |id: &'static str, label: String, tip: String| {
            Button::new(id).label(label).tooltip(tip).xsmall().outline()
        };
        h_flex()
            .gap_1()
            .child(
                button(
                    "orrery-focus",
                    t!("Orrery.Inspector.Focus").to_string(),
                    t!("Orrery.Inspector.FocusTip").to_string(),
                )
                .on_click(cx.listener(|this, _, _, cx| this.run(Command::FlyToSelected, cx))),
            )
            .child(
                button(
                    "orrery-duplicate",
                    t!("Orrery.Menu.Duplicate").to_string(),
                    t!("Orrery.Inspector.DuplicateTip").to_string(),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.finish_typing(cx);
                    this.duplicate(cx);
                })),
            )
            .child(
                button(
                    "orrery-more",
                    t!("Orrery.Inspector.More").to_string(),
                    t!("Orrery.Inspector.MoreTip").to_string(),
                )
                .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                    this.finish_typing(cx);
                    if let Some(id) = this.selected().first().cloned() {
                        this.open_menu(event.position(), Some(&id), window, cx);
                    }
                })),
            )
    }

    /// The heading of a group. A click folds it.
    pub(super) fn group(&self, group: Group, cx: &mut Context<Self>) -> impl IntoElement {
        let folded = self.inspector.folded.contains(&group);
        let icon = if folded {
            IconName::ChevronRight
        } else {
            IconName::ChevronDown
        };
        h_flex()
            .id(ElementId::Name(format!("orrery-group-{group:?}").into()))
            .mt_1()
            .pt_1()
            .gap_1()
            .border_t_1()
            .border_color(cx.theme().border)
            .cursor_pointer()
            .font_weight(FontWeight::SEMIBOLD)
            .child(Icon::new(icon).xsmall())
            .child(group_name(group))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.inspector.folded.remove(&group) {
                    this.inspector.folded.insert(group);
                }
                cx.notify();
            }))
    }

    pub(super) fn row(&self, row: &Row, cx: &mut Context<Self>) -> Div {
        let field = row.field;
        let faint = cx.theme().muted_foreground;
        let mut line = h_flex()
            .gap_1()
            .child(self.label(row, cx))
            .child(div().flex_1().min_w_0().child(self.control(row, cx)));
        if row.worked_out {
            line = line.child(
                div()
                    .text_color(faint)
                    .child(t!("Orrery.Inspector.Auto").to_string()),
            );
        }
        if row.resets {
            let reset = Button::new(ElementId::Name(
                format!("orrery-reset-{}", field.key).into(),
            ))
            .label(t!("Orrery.Inspector.Reset").to_string())
            .tooltip(t!("Orrery.Inspector.ResetTip").to_string())
            .xsmall()
            .ghost()
            .on_click(cx.listener(move |this, _, _, cx| this.reset_value(field, cx)));
            line = line.child(reset);
        }
        line = line.children(self.value_lock(row, cx));
        let in_game = row.in_game.map(|value| {
            let value = field.text(&Value::Number(value));
            let text = t!("Orrery.Inspector.InGame", value = value).to_string();
            div().pl(LABEL).text_color(faint).child(text)
        });
        v_flex()
            .child(line)
            .children(in_game)
            .children(self.problem(field, cx))
    }

    /// Keeps a value when bodies are generated again.
    fn value_lock(&self, row: &Row, cx: &mut Context<Self>) -> Option<Div> {
        let (field, locked) = (row.field, row.locked);
        if !field.can_lock() {
            return None;
        }
        let tip = if locked {
            t!("Orrery.Inspector.UnlockValue")
        } else {
            t!("Orrery.Inspector.LockValue")
        };
        let id = format!("orrery-lock-value-{}", field.key);
        let button = Button::new(ElementId::Name(id.into()))
            .icon(IconName::Lock)
            .tooltip(tip.to_string())
            .xsmall()
            .ghost()
            .on_click(cx.listener(move |this, _, _, cx| this.lock_value(field, !locked, cx)));
        // What is as usual stays in the background.
        let shown = div().flex_none().opacity(if locked { 1.0 } else { 0.2 });
        Some(shown.child(button))
    }

    /// The name of a field. Numbers change when it is dragged.
    fn label(&self, row: &Row, cx: &mut Context<Self>) -> impl IntoElement {
        let field = row.field;
        let (tip, is_number) = (tip(row), matches!(field.control, Control::Number(_)));
        let label = div()
            .id(ElementId::Name(
                format!("orrery-label-{}", field.key).into(),
            ))
            .flex_none()
            .w(LABEL)
            .truncate()
            .text_color(cx.theme().muted_foreground)
            .opacity(if row.idle { 0.5 } else { 1.0 })
            .child(speak::field(field.key))
            // It would cover the values while they are dragged.
            .when(self.held.is_none(), |label| {
                label.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            });
        if !is_number {
            return label;
        }
        label.cursor(CursorStyle::ResizeLeftRight).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                this.take_label(field, event.position, cx);
            }),
        )
    }

    fn control(&self, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let field = row.field;
        match &field.control {
            Control::Number(_) | Control::Line | Control::Lines => {
                let input = self.inspector.texts.get(field.key);
                let input = input.map(|input| TextInput::new(&input.state).small());
                div().children(input).into_any_element()
            }
            Control::Color => {
                let picker = self.inspector.colors.get(field.key);
                let picker = picker.map(|picker| ColorPicker::new(&picker.state).small());
                div().children(picker).into_any_element()
            }
            Control::Flag => {
                let on = matches!(row.shown, Shown::Is(Value::Flag(true)));
                Switch::new(ElementId::Name(format!("orrery-{}", field.key).into()))
                    .checked(on)
                    .small()
                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                        this.choose(field, Value::Flag(*on), cx);
                    }))
                    .into_any_element()
            }
            Control::Choice(choices) => choice(row, choices, cx).into_any_element(),
            Control::Asset(kind) => own::picker(row, *kind, cx).into_any_element(),
        }
    }

    fn problem(&self, field: &Field, cx: &App) -> Option<Div> {
        let (key, why) = self.inspector.problem.as_ref()?;
        let line = warning(why.clone(), cx).py_1();
        (*key == field.key).then_some(line)
    }
}

fn choice(
    row: &Row,
    choices: &'static [&'static str],
    cx: &mut Context<StarSystemEditor>,
) -> impl IntoElement {
    let field = row.field;
    let chosen = row.text();
    let label = match row.shown {
        Shown::Is(_) => choice_name(choices, &chosen),
        Shown::Mixed | Shown::Nothing => t!("Orrery.Inspector.Mixed").to_string(),
    };
    let view = cx.weak_entity();
    Button::new(ElementId::Name(format!("orrery-{}", field.key).into()))
        .label(label)
        .small()
        .dropdown_caret(true)
        .dropdown_menu_with_anchor(Corner::TopLeft, move |menu, _, _| {
            choices.iter().fold(menu, |menu, choice| {
                let view = view.clone();
                let item = PopupMenuItem::new(speak::choice(choice)).checked(*choice == chosen);
                menu.item(item.on_click(move |_, _, cx| {
                    // The tab may be closed by now.
                    let _ = view.update(cx, |this, cx| {
                        this.choose(field, Value::Text((*choice).to_owned()), cx);
                    });
                }))
            })
        })
}

/// What a field does, and what is special about it now.
fn tip(row: &Row) -> String {
    let mut lines = vec![speak::about_field(row.field.key)];
    if row.idle {
        lines.push(t!("Orrery.Inspector.Idle").to_string());
    }
    if row.worked_out {
        lines.push(t!("Orrery.Inspector.AutoTip").to_string());
    }
    if matches!(row.field.control, Control::Number(_)) {
        lines.push(t!("Orrery.Inspector.DragTip").to_string());
    }
    lines.join(" ")
}

/// "Moon of Osmund".
fn kind_line(system: &System, body: &Body) -> String {
    let kind = speak::kind_of(body);
    let parent = body.parent.as_ref().and_then(|id| system.body(id));
    match parent {
        Some(parent) => t!("Orrery.Inspector.Of", kind = kind, parent = parent.name).to_string(),
        None => t!("Orrery.Inspector.Middle", kind = kind).to_string(),
    }
}

/// How long the way from the parent takes.
fn travel_line(system: &System, body: &Body) -> Option<String> {
    let parent = system.body(body.parent.as_ref()?)?;
    let seconds = system.travel_seconds(Reach::of(body).average_km)?;
    let time = speak::trip(seconds);
    Some(t!("Orrery.Say.Travel", from = parent.name, time = time).to_string())
}
