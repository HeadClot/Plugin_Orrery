//! How problems are drawn: the list in the panel, the sign beside a body in the
//! outliner, and the notes in the inspector.

use super::{text, Asking};
use crate::{linking, StarSystemEditor};
use gpui::*;
use orrery_core::{BodyId, System};
use orrery_design::checks::{accepted, Check, Finding, Level};
use orrery_design::linking::Request;
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::input::TextInput;
use ui::tooltip::Tooltip;
use ui::{h_flex, v_flex, ActiveTheme as _, Icon, IconName, Sizable as _};

/// More rows than anybody reads. The worst come first.
const MOST_ROWS: usize = 100;

fn sign(level: Level, cx: &App) -> Icon {
    let theme = cx.theme();
    let (icon, color) = match level {
        Level::Error => (IconName::CircleX, theme.danger),
        Level::Warning => (IconName::TriangleAlert, theme.warning),
        Level::Info => (IconName::Info, theme.muted_foreground),
    };
    Icon::new(icon).xsmall().flex_none().text_color(color)
}

/// An id for a part of the row of a finding.
fn id(part: &str, finding: &Finding) -> ElementId {
    let (check, body) = (finding.check.key(), &finding.body);
    ElementId::Name(format!("orrery-{part}-{check}-{body}").into())
}

impl StarSystemEditor {
    pub(crate) fn problems_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(map) = self.map().cloned() else {
            return div().into_any_element();
        };
        let map = map.borrow();
        let problems = &self.problems;
        let shown = problems.found.iter();
        let shown = shown.filter(|f| f.intended.is_none() || problems.show_intended);
        let more = shown.clone().count().saturating_sub(MOST_ROWS);
        let rows: Vec<_> = shown
            .take(MOST_ROWS)
            .map(|finding| {
                self.problem_row(map.system(), finding, cx)
                    .into_any_element()
            })
            .collect();
        let faint = cx.theme().muted_foreground;
        let more = (more > 0).then(|| {
            let text = t!("Orrery.Problem.More", count = more).to_string();
            div().px_2().text_color(faint).child(text)
        });
        v_flex()
            .size_full()
            .text_xs()
            .child(self.problems_head(cx))
            .child(
                v_flex()
                    .id("orrery-problems")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows)
                    .children(more),
            )
            .into_any_element()
    }

    /// How many there are, and what became of the accepted ones.
    fn problems_head(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let levels = [Level::Error, Level::Warning, Level::Info];
        let [errors, warnings, notes] = levels.map(|level| self.count_problems(level));
        let counts = if errors + warnings + notes == 0 {
            t!("Orrery.Problem.None").to_string()
        } else {
            t!(
                "Orrery.Problem.Counts",
                errors = errors,
                warnings = warnings,
                notes = notes
            )
            .to_string()
        };
        let head = h_flex()
            .flex_none()
            .px_2()
            .py_1()
            .gap_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(counts);
        let intended = accepted(&self.problems.found);
        if intended == 0 {
            return head;
        }
        let label = if self.problems.show_intended {
            t!("Orrery.Problem.HideIntended", count = intended)
        } else {
            t!("Orrery.Problem.ShowIntended", count = intended)
        };
        head.child(
            Button::new("orrery-show-intended")
                .label(label.to_string())
                .tooltip(t!("Orrery.Problem.IntendedAbout").to_string())
                .xsmall()
                .ghost()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.problems.show_intended = !this.problems.show_intended;
                    cx.notify();
                })),
        )
    }

    fn problem_row(
        &self,
        system: &System,
        finding: &Finding,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let (hover, faint) = (theme.list_hover, theme.muted_foreground);
        let to = finding.body.clone();
        let mut words = v_flex()
            .flex_1()
            .min_w_0()
            .child(text::text(system, finding));
        if let Some(reason) = &finding.intended {
            let line = if reason.is_empty() {
                t!("Orrery.Problem.Intended")
            } else {
                t!("Orrery.Problem.IntendedBecause", reason = reason)
            };
            words = words.child(div().text_color(faint).child(line.to_string()));
        }
        let line = h_flex()
            .id(id("problem", finding))
            .items_start()
            .px_2()
            .py_1()
            .gap_2()
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(div().pt_0p5().child(sign(finding.level(), cx)))
            .child(words)
            .child(self.problem_buttons(finding, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.go_to_problem(&to, cx)));
        let asking = self.problems.asking.as_ref();
        let asking = asking.filter(|a| a.check == finding.check && a.body == finding.body);
        v_flex()
            .child(line)
            .children(asking.map(|asking| reason_line(asking, cx)))
    }

    /// Puts it right, or keeps it as it is.
    fn problem_buttons(&self, finding: &Finding, cx: &mut Context<Self>) -> Div {
        let mut buttons = h_flex().flex_none().gap_1();
        if finding.intended.is_some() {
            let taken = finding.clone();
            let button = Button::new(id("take-back", finding))
                .label(t!("Orrery.Problem.TakeBack").to_string())
                .tooltip(t!("Orrery.Problem.TakeBackTip").to_string())
                .xsmall()
                .ghost()
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.take_back_problem(&taken, cx);
                }));
            return buttons.child(button);
        }
        if let Some(fix) = finding.fix {
            let (label, tip) = text::fix(fix);
            let fixed = finding.clone();
            buttons = buttons.child(
                Button::new(id("fix", finding))
                    .label(label)
                    .tooltip(tip)
                    .xsmall()
                    .outline()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.fix(&fixed, cx);
                    })),
            );
        }
        if finding.check == Check::JumpGone {
            let body = finding.body.clone();
            buttons = buttons.child(
                Button::new(id("pick-again", finding))
                    .label(t!("Orrery.Jump.PickAgain").to_string())
                    .tooltip(t!("Orrery.Jump.PickAgainTip").to_string())
                    .xsmall()
                    .outline()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.finish_typing(cx);
                        this.pick_again(body.clone(), cx);
                    })),
            );
        }
        if finding.check == Check::JumpOneWay {
            let body = finding.body.clone();
            buttons = buttons.child(
                Button::new(id("write-end", finding))
                    .label(t!("Orrery.Jump.WriteEnd").to_string())
                    .tooltip(t!("Orrery.Jump.WriteEndTip").to_string())
                    .xsmall()
                    .outline()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.write_other_end(body.clone(), cx);
                    })),
            );
        }
        if finding.level() != Level::Error {
            let kept = finding.clone();
            buttons = buttons.child(
                Button::new(id("intend", finding))
                    .label(t!("Orrery.Problem.Intend").to_string())
                    .tooltip(t!("Orrery.Problem.IntendTip").to_string())
                    .xsmall()
                    .ghost()
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.ask_reason(&kept, window, cx);
                    })),
            );
        }
        buttons
    }

    /// Gives the far end of a link its way back.
    fn write_other_end(&mut self, body: BodyId, cx: &mut Context<Self>) {
        let project = self.project.clone();
        let asset = project.and_then(|project| linking::asset_of(&project, self.path()));
        let Some(asset) = asset else {
            return;
        };
        let request = Request::WriteOtherEnd { asset, body };
        self.change_links(
            vec![request],
            |this, outcome, cx| {
                let text = match outcome {
                    Ok(0) => return,
                    Ok(_) => t!("Orrery.Jump.OtherUnsaved").to_string(),
                    Err(why) => why,
                };
                this.say(text, cx);
            },
            cx,
        );
    }

    /// The sign beside a body in the outliner.
    pub(crate) fn problem_sign(
        &self,
        system: &System,
        id: &BodyId,
        cx: &App,
    ) -> Option<impl IntoElement> {
        let finding = self.worst_of(id)?;
        let tip: SharedString = text::text(system, finding).into();
        let name = ElementId::Name(format!("orrery-sign-{id}").into());
        let sign = div().id(name).flex_none().child(sign(finding.level(), cx));
        Some(sign.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx)))
    }

    /// What is wrong with a body, for the inspector.
    pub(crate) fn problem_notes(
        &self,
        system: &System,
        id: &BodyId,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let found = self.problems.found.iter();
        let own = found.filter(|f| f.body == *id && f.intended.is_none());
        own.map(|finding| {
            let more = text::text(system, finding);
            let words = div()
                .id(self::id("why", finding))
                .flex_1()
                .min_w_0()
                .child(text::short(system, finding))
                .tooltip(move |window, cx| Tooltip::new(more.clone()).build(window, cx));
            let line = h_flex().items_start().gap_1();
            let line = line.child(div().pt_0p5().child(sign(finding.level(), cx)));
            let mut note = v_flex().py_1().gap_1().child(line.child(words));
            if let Some(fix) = finding.fix {
                let (label, tip) = text::fix(fix);
                let fixed = finding.clone();
                let button = Button::new(self::id("note", finding))
                    .label(label)
                    .tooltip(tip)
                    .xsmall()
                    .outline()
                    .on_click(cx.listener(move |this, _, _, cx| this.fix(&fixed, cx)));
                note = note.child(h_flex().pl_4().child(button));
            }
            note
        })
        .collect()
    }
}

/// Where the reason for keeping a warning is typed.
fn reason_line(asking: &Asking, cx: &mut Context<StarSystemEditor>) -> impl IntoElement {
    h_flex()
        .pl_8()
        .pr_2()
        .pb_1()
        .gap_1()
        .child(div().flex_1().child(TextInput::new(&asking.reason).small()))
        .child(
            Button::new("orrery-reason-keep")
                .label(t!("Orrery.Problem.Keep").to_string())
                .tooltip(t!("Orrery.Problem.IntendTip").to_string())
                .small()
                .primary()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.accept_problem(cx);
                    window.focus(&this.focus, cx);
                })),
        )
        .child(
            Button::new("orrery-reason-cancel")
                .label(t!("Orrery.Card.Cancel").to_string())
                .small()
                .ghost()
                .on_click(cx.listener(|this, _, window, cx| {
                    this.problems.asking = None;
                    window.focus(&this.focus, cx);
                    cx.notify();
                })),
        )
}
