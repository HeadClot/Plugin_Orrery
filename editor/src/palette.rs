//! The list of presets, to drag onto the map.

use crate::StarSystemEditor;
use gpui::*;
use orrery_design::picture::body_color;
use orrery_design::presets::{built_in, Group, Preset};
use rust_i18n::t;
use ui::tooltip::Tooltip;
use ui::{h_flex, v_flex, ActiveTheme as _};

const WIDTH: Pixels = px(224.0);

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

pub(crate) fn palette(cx: &mut Context<StarSystemEditor>) -> impl IntoElement {
    let mut list = v_flex()
        .id("orrery-presets")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .px_2()
        .pb_2();
    for group in Group::ALL {
        let faint = cx.theme().muted_foreground;
        let title = div()
            .mt_2()
            .mb_1()
            .text_xs()
            .text_color(faint)
            .child(heading(group));
        let presets = built_in().iter().filter(|preset| preset.group == group);
        let tiles: Vec<_> = presets.map(|preset| tile(preset, cx)).collect();
        list = list
            .child(title)
            .child(h_flex().flex_wrap().children(tiles));
    }
    v_flex()
        .flex_none()
        .w(WIDTH)
        .h_full()
        .border_r_1()
        .border_color(cx.theme().border)
        .child(
            h_flex()
                .flex_none()
                .px_2()
                .pt_2()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .child(t!("Orrery.Preset.Heading").to_string()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(t!("Orrery.Preset.Drag").to_string()),
                ),
        )
        .child(list)
}

fn tile(preset: &'static Preset, cx: &mut Context<StarSystemEditor>) -> impl IntoElement {
    let [r, g, b] = body_color(&preset.body);
    let ball = Rgba { r, g, b, a: 1.0 };
    let tip = t!("Orrery.Preset.Tip", about = preset.description).to_string();
    let hover = cx.theme().accent;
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
                    this.add_preset(preset, cx);
                } else {
                    this.take_preset(preset, event.position, window, cx);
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
