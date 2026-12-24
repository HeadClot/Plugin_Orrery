//! Bars above the map: what is unusual about the file, and what to do about it.

use crate::StarSystemEditor;
use gpui::*;
use rust_i18n::t;
use ui::button::Button;
use ui::{h_flex, v_flex, ActiveTheme as _, Icon, IconName, Sizable as _};

type Does = fn(&mut StarSystemEditor, &mut Context<StarSystemEditor>);

/// A button of a bar: its id, label and tooltip, and what it does.
struct Answer(&'static str, String, String, Does);

impl StarSystemEditor {
    pub(crate) fn notices(&self, notes: &[String], cx: &mut Context<Self>) -> impl IntoElement {
        let mut bars = v_flex().flex_none();
        if self.file.outside.is_some() {
            let answers = [
                Answer(
                    "orrery-keep-mine",
                    t!("Orrery.File.KeepMine").to_string(),
                    t!("Orrery.File.KeepMineTip").to_string(),
                    Self::keep_mine,
                ),
                Answer(
                    "orrery-load-theirs",
                    t!("Orrery.File.LoadTheirs").to_string(),
                    t!("Orrery.File.LoadTheirsTip").to_string(),
                    Self::load_theirs,
                ),
            ];
            bars = bars.child(bar(t!("Orrery.File.Outside").to_string(), answers, cx));
        }
        if self.file.offer.is_some() {
            let answers = [
                Answer(
                    "orrery-restore",
                    t!("Orrery.File.Restore").to_string(),
                    t!("Orrery.File.RestoreTip").to_string(),
                    Self::restore_copy,
                ),
                Answer(
                    "orrery-drop-copy",
                    t!("Orrery.File.DropCopy").to_string(),
                    t!("Orrery.File.DropCopyTip").to_string(),
                    Self::drop_copy,
                ),
            ];
            bars = bars.child(bar(t!("Orrery.File.Kept").to_string(), answers, cx));
        }
        if let Some(problem) = &self.file.problem {
            let answers = [Answer(
                "orrery-problem-seen",
                t!("Orrery.File.Seen").to_string(),
                t!("Orrery.File.SeenTip").to_string(),
                |this, cx| {
                    this.file.problem = None;
                    cx.notify();
                },
            )];
            bars = bars.child(bar(problem.clone(), answers, cx));
        }
        for note in notes {
            bars = bars.child(bar(note.clone(), [], cx));
        }
        bars
    }
}

/// Something the designer should know. Only the sign has a colour: text in the
/// warning colour is hard to read on a dark theme.
pub(crate) fn warning(text: String, cx: &App) -> Div {
    let sign = Icon::new(IconName::TriangleAlert).xsmall();
    h_flex()
        .gap_1()
        .text_color(cx.theme().foreground)
        .child(sign.flex_none().text_color(cx.theme().warning))
        .child(div().flex_1().min_w_0().child(text))
}

fn bar<const N: usize>(
    text: String,
    answers: [Answer; N],
    cx: &mut Context<StarSystemEditor>,
) -> impl IntoElement {
    h_flex()
        .px_3()
        .py_1()
        .gap_2()
        .border_b_1()
        .border_color(cx.theme().border)
        .text_xs()
        .child(warning(text, cx).flex_1().min_w_0())
        .children(answers.map(|Answer(id, label, tip, does)| {
            Button::new(id)
                .label(label)
                .tooltip(tip)
                .small()
                .outline()
                .on_click(cx.listener(move |this, _, _, cx| does(this, cx)))
        }))
}
