//! The outliner: every body as a tree, to find, select, hide, lock and give
//! another parent.

use crate::palette::search;
use crate::StarSystemEditor;
use gpui::*;
use orrery_core::BodyId;
use orrery_design::outline::{self, Line};
use orrery_design::picture::body_color;
use rust_i18n::t;
use std::collections::BTreeSet;
use std::ops::Range;
use ui::button::{Button, ButtonVariants as _};
use ui::input::InputState;
use ui::{h_flex, v_flex, ActiveTheme as _, Icon, IconName, Sizable as _};

const ROW: Pixels = px(24.0);
/// How far a body is moved to the right of its parent.
const STEP: f32 = 12.0;

/// What the outliner remembers.
pub(crate) struct Outline {
    pub search: Entity<InputState>,
    folded: BTreeSet<BodyId>,
    lines: Vec<Line>,
    /// The selection it last scrolled to.
    seen: BTreeSet<BodyId>,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
}

impl Outline {
    pub fn new(search: Entity<InputState>, cx: &App) -> Self {
        Self {
            search,
            folded: BTreeSet::new(),
            lines: Vec::new(),
            seen: BTreeSet::new(),
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }
}

/// Bodies that are dragged onto their new parent, and the text beside the pointer.
#[derive(Clone)]
struct Carried {
    ids: Vec<BodyId>,
    text: SharedString,
}

impl Render for Carried {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_2()
            .py_1()
            .rounded_md()
            .text_xs()
            .bg(cx.theme().popover)
            .text_color(cx.theme().popover_foreground)
            .child(self.text.clone())
    }
}

impl StarSystemEditor {
    pub(crate) fn outliner(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let words = self.outline.search.read(cx).value();
        self.fresh_lines(&words);
        let count = self.outline.lines.len();
        let shown = if count == 0 && !words.trim().is_empty() {
            let text = t!("Orrery.Outline.NothingFound").to_string();
            let line = div().px_3().text_xs();
            let line = line.text_color(cx.theme().muted_foreground);
            line.child(text).into_any_element()
        } else {
            let rows =
                cx.processor(|this, range: Range<usize>, _, cx| this.outline_rows(range, cx));
            uniform_list("orrery-outline", count, rows)
                .track_scroll(&self.outline.scroll)
                .size_full()
                .into_any_element()
        };
        v_flex()
            .size_full()
            .child(search(&self.outline.search))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .track_focus(&self.outline.focus)
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                        if this.outline_key(event, cx) {
                            cx.stop_propagation();
                        }
                    }))
                    .child(shown),
            )
    }

    /// Brings the tree up to date, and scrolls to a body that was selected on the
    /// map.
    fn fresh_lines(&mut self, words: &str) {
        let Some(map) = self.map().cloned() else {
            return;
        };
        let map = map.borrow();
        let (system, selected) = (map.system(), &map.marks.selected);
        let outline = &mut self.outline;
        let is_new = *selected != outline.seen;
        if is_new {
            for id in selected {
                outline::unfold_to(system, id, &mut outline.folded);
            }
            outline.seen.clone_from(selected);
        }
        outline.lines = outline::lines(system, &outline.folded, words);
        let place = |line: &Line| selected.contains(&line.id);
        if let (true, Some(at)) = (is_new, outline.lines.iter().position(place)) {
            outline.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
        }
    }

    fn outline_rows(&self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let lines = self.outline.lines.get(range).unwrap_or_default();
        lines
            .iter()
            .filter_map(|line| Some(self.outline_row(line, cx)?.into_any_element()))
            .collect()
    }

    fn outline_row(&self, line: &Line, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let map = self.map()?.borrow();
        let body = map.system().body(&line.id)?;
        let sign = self.problem_sign(map.system(), &line.id, cx);
        let selected = map.marks.selected.contains(&line.id);
        let theme = cx.theme();
        let (chosen, hover) = (theme.list_active, theme.list_hover);
        let (faint, good, bad) = (
            theme.muted_foreground,
            theme.list_active.opacity(0.9),
            theme.danger.opacity(0.25),
        );
        let [r, g, b] = body_color(body);
        let ball = Rgba { r, g, b, a: 1.0 };
        let ids: Vec<BodyId> = if selected {
            map.marks.selected.iter().cloned().collect()
        } else {
            vec![line.id.clone()]
        };
        let text = match ids.len() {
            1 => body.name.clone(),
            count => t!("Orrery.Outline.Several", count = count).to_string(),
        };
        let carried = Carried {
            ids,
            text: text.into(),
        };
        let name = div().flex_1().min_w_0().truncate().child(body.name.clone());
        let mut row = h_flex()
            .id(ElementId::Name(format!("orrery-line-{}", line.id).into()))
            .h(ROW)
            .w_full()
            .pr_1()
            .pl(px(4.0 + STEP * line.depth as f32))
            .gap_1()
            .text_xs()
            .hover(move |style| style.bg(hover))
            .child(self.fold_button(line, cx))
            .child(div().flex_none().size_2().rounded_full().bg(ball))
            .child(name);
        if selected {
            row = row.bg(chosen);
        }
        if body.hidden_in_editor {
            row = row.text_color(faint);
        }
        let (over, dropped) = (cx.weak_entity(), line.id.clone());
        let to = line.id.clone();
        row = row
            .children(sign)
            .child(self.lock_button(&line.id, body.locked, cx))
            .child(self.hide_button(&line.id, body.hidden_in_editor, cx));
        Some(
            self.with_line_mouse(row, &line.id, cx)
                .on_drag(carried, |carried, _, _, cx| cx.new(|_| carried.clone()))
                // Tells while dragging whether it may go round this one.
                .drag_over(move |style, carried: &Carried, _, cx| {
                    let may = over
                        .upgrade()
                        .is_some_and(|this| this.read(cx).may_move_to(&carried.ids, &to).is_ok());
                    style.bg(if may { good } else { bad })
                })
                .on_drop(cx.listener(move |this, carried: &Carried, _, cx| {
                    this.finish_typing(cx);
                    if !this.refuse_locked(&carried.ids, cx) {
                        this.move_to(&carried.ids, &dropped, this.keep, cx);
                    }
                })),
        )
    }

    /// Clicks on a row: select, add to the selection, fly there, and the menu.
    fn with_line_mouse(
        &self,
        row: Stateful<Div>,
        id: &BodyId,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (clicked, menu) = (id.clone(), id.clone());
        row.on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
            this.finish_typing(cx);
            window.focus(&this.outline.focus, cx);
            let modifiers = event.modifiers();
            if modifiers.shift || modifiers.secondary() {
                this.select_also(&clicked);
            } else {
                this.select([clicked.clone()]);
                if event.click_count() >= 2 {
                    this.run(crate::pointer::Command::FlyToSelected, cx);
                }
            }
            this.outline.seen = this.selected().into_iter().collect();
            cx.notify();
        }))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                this.finish_typing(cx);
                this.open_menu(event.position, Some(&menu), window, cx);
            }),
        )
    }

    fn fold_button(&self, line: &Line, cx: &mut Context<Self>) -> impl IntoElement {
        let id = line.id.clone();
        let button = div()
            .id(ElementId::Name(format!("orrery-fold-{id}").into()))
            .flex_none()
            .size_4();
        if !line.parent {
            return button.into_any_element();
        }
        let icon = if line.folded {
            IconName::ChevronRight
        } else {
            IconName::ChevronDown
        };
        button
            .cursor_pointer()
            .child(Icon::new(icon).xsmall())
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                if !this.outline.folded.remove(&id) {
                    this.outline.folded.insert(id.clone());
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn lock_button(&self, id: &BodyId, locked: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let tip = if locked {
            t!("Orrery.Outline.Unlock")
        } else {
            t!("Orrery.Outline.Lock")
        };
        let ids = vec![id.clone()];
        let button = Button::new(ElementId::Name(format!("orrery-lock-{id}").into()))
            .icon(IconName::Lock)
            .tooltip(tip.to_string())
            .xsmall()
            .ghost()
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.lock_bodies(&ids, !locked, cx);
            }));
        // What is as usual stays in the background.
        div().opacity(if locked { 1.0 } else { 0.25 }).child(button)
    }

    fn hide_button(&self, id: &BodyId, hidden: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let (icon, tip) = if hidden {
            (IconName::EyeOff, t!("Orrery.Outline.Show"))
        } else {
            (IconName::Eye, t!("Orrery.Outline.Hide"))
        };
        let ids = vec![id.clone()];
        let button = Button::new(ElementId::Name(format!("orrery-hide-{id}").into()))
            .icon(icon)
            .tooltip(tip.to_string())
            .xsmall()
            .ghost()
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.hide_bodies(&ids, !hidden, cx);
            }));
        div().opacity(if hidden { 1.0 } else { 0.4 }).child(button)
    }

    /// The arrows walk through the tree. Returns whether the key was used.
    fn outline_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if event.keystroke.modifiers.modified() {
            return false;
        }
        let selected = self.selected();
        let lines = &self.outline.lines;
        let at = lines.iter().position(|line| selected.contains(&line.id));
        let next = match (event.keystroke.key.as_str(), at) {
            ("up", Some(at)) => at.saturating_sub(1),
            ("down", Some(at)) => at + 1,
            ("up" | "down", None) => 0,
            ("left", Some(at)) if lines[at].parent && !lines[at].folded => {
                let id = lines[at].id.clone();
                self.outline.folded.insert(id);
                cx.notify();
                return true;
            }
            ("right", Some(at)) if lines[at].folded => {
                let id = lines[at].id.clone();
                self.outline.folded.remove(&id);
                cx.notify();
                return true;
            }
            ("enter", Some(_)) => {
                self.run(crate::pointer::Command::FlyToSelected, cx);
                return true;
            }
            _ => return false,
        };
        if let Some(line) = lines.get(next) {
            let id = line.id.clone();
            self.select([id]);
            cx.notify();
        }
        true
    }

    /// Selects the first body that was found, and flies there.
    pub(crate) fn go_to_found(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(line) = self.outline.lines.first() {
            let id = line.id.clone();
            self.select([id]);
            self.run(crate::pointer::Command::FlyToSelected, cx);
            window.focus(&self.outline.focus, cx);
        }
    }
}
