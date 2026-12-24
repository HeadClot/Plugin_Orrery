//! The presets panel: bodies to drag onto the map.

use crate::file::notices::warning;
use crate::StarSystemEditor;
use gpui::*;
use orrery_design::picture::body_color;
use orrery_design::presets::{built_in, Group, Preset};
use rust_i18n::t;
use std::sync::Arc;
use ui::input::TextInput;
use ui::tooltip::Tooltip;
use ui::{h_flex, v_flex, ActiveTheme as _, Sizable as _};

fn heading(group: Group) -> String {
    match group {
        Group::Planet => t!("Orrery.Preset.Planets"),
        Group::Moon => t!("Orrery.Preset.Moons"),
        Group::Field => t!("Orrery.Preset.Fields"),
        Group::Small => t!("Orrery.Preset.Small"),
        Group::Star => t!("Orrery.Preset.Stars"),
    }
    .to_string()
}

/// A search field, as the presets and the outliner have at the top.
pub(crate) fn search(state: &Entity<ui::input::InputState>) -> Div {
    div()
        .flex_none()
        .p_2()
        .child(TextInput::new(state).small().cleanable())
}

impl StarSystemEditor {
    pub(crate) fn palette(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let words = self.preset_search.read(cx).value().trim().to_lowercase();
        let mut sections: Vec<(String, Vec<&Arc<Preset>>)> = Vec::new();
        let ours = self.library.presets.iter();
        sections.push((t!("Orrery.Preset.Project").to_string(), ours.collect()));
        for group in Group::ALL {
            let presets = built_in().iter().filter(|preset| preset.group == group);
            sections.push((heading(group), presets.collect()));
        }
        let faint = cx.theme().muted_foreground;
        let title = |text: String| div().mt_2().mb_1().text_xs().text_color(faint).child(text);
        let mut list = v_flex()
            .id("orrery-presets")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_2()
            .pb_2();
        let mut any = false;
        for (heading, presets) in sections {
            let found = presets.into_iter().filter(|preset| preset.matches(&words));
            let tiles: Vec<_> = found.map(|preset| tile(preset, cx)).collect();
            if !tiles.is_empty() {
                any = true;
                list = list
                    .child(title(heading))
                    .child(h_flex().flex_wrap().children(tiles));
            }
        }
        if !any {
            list = list.child(title(t!("Orrery.Preset.NothingFound").to_string()));
        }
        for (file, why) in &self.library.broken {
            let text = t!("Orrery.Preset.Broken", file = file, why = why).to_string();
            list = list.child(warning(text, cx).mt_2().text_xs());
        }
        v_flex()
            .size_full()
            .child(search(&self.preset_search))
            .child(list)
    }
}

fn tile(preset: &Arc<Preset>, cx: &mut Context<StarSystemEditor>) -> impl IntoElement {
    let [r, g, b] = body_color(&preset.body);
    let ball = Rgba { r, g, b, a: 1.0 };
    let about = if preset.description.is_empty() {
        &preset.name
    } else {
        &preset.description
    };
    let tip = t!("Orrery.Preset.Tip", about = about).to_string();
    let hover = cx.theme().accent;
    let taken = preset.clone();
    h_flex()
        .id(ElementId::Name(preset.name.clone().into()))
        .w(relative(0.5))
        .p_1()
        .gap_1p5()
        .rounded_md()
        .cursor(CursorStyle::OpenHand)
        .hover(move |style| style.bg(hover))
        .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                if event.click_count >= 2 {
                    this.add_preset(&taken, cx);
                } else {
                    this.take_preset(taken.clone(), event.position, window, cx);
                }
            }),
        )
        .child(div().flex_none().size_4().rounded_full().bg(ball))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .truncate()
                .child(preset.name.clone()),
        )
}
