//! For trying the plugin by hand: the tool `orrery_probe` sends clicks and keys
//! to the editor, so an assistant can press what it has no tool for. It reaches
//! anything in the window, not only Orrery's. Only the editor build has it.
use gpui::{App, MouseButton, MouseDownEvent, PlatformInput};
use serde_json::{json, Value};
use std::time::Duration;
use tool_registry::ToolContext;
use tool_registry_macros::tool;

pub(crate) fn build(p: &mut pulsar_plugins::PluginBuilder) {
    p.add(ui_level_editor::extend::AiToolNamespace {
        origin: p.origin(),
        namespace: module_path!(),
    });
}

fn send(event: PlatformInput) -> String {
    let done = ui_common::ui_call::call(Duration::from_secs(5), move |cx: &mut App| {
        let window = cx.windows().into_iter().max_by_key(|w| {
            w.update(cx, |_, w, _| f32::from(w.viewport_size().width) as i64)
                .unwrap_or(0)
        })?;
        window
            .update(cx, |_, window, cx| {
                window.dispatch_event(event, cx);
            })
            .ok()
    });
    std::thread::sleep(Duration::from_millis(60));
    format!("{done:?}")
}

/// Clicks in the editor, drags, scrolls or presses keys.
///
/// # Arguments
/// * `x` - Where to click.
/// * `y` - Where to click.
/// * `right` - With the right button.
/// * `hover` - Only moves there.
/// * `to_x` - Drags to there.
/// * `to_y` - Drags to there.
/// * `scroll` - Turns the wheel there by this many pixels.
/// * `keys` - Presses these keys instead, with spaces between them.
#[tool(category = "level_editor")]
pub fn orrery_probe(
    _ctx: &ToolContext,
    x: f64,
    y: f64,
    right: Option<bool>,
    hover: Option<bool>,
    to_x: Option<f64>,
    to_y: Option<f64>,
    scroll: Option<f64>,
    keys: Option<String>,
) -> anyhow::Result<Value> {
    let at = |x: f64, y: f64| gpui::point(gpui::px(x as f32), gpui::px(y as f32));
    let position = at(x, y);
    let button = if right == Some(true) {
        MouseButton::Right
    } else {
        MouseButton::Left
    };
    if let Some(keys) = keys {
        for key in keys.split(' ') {
            let mut keystroke = gpui::Keystroke::parse(key)?;
            if keystroke.key.chars().count() == 1 {
                keystroke.key_char = Some(keystroke.key.clone());
            }
            let _ = ui_common::ui_call::call(Duration::from_secs(5), move |cx: &mut App| {
                let window = cx.windows().into_iter().max_by_key(|w| {
                    w.update(cx, |_, w, _| f32::from(w.viewport_size().width) as i64)
                        .unwrap_or(0)
                })?;
                window
                    .update(cx, |_, window, cx| {
                        window.dispatch_keystroke(keystroke, cx);
                    })
                    .ok()
            });
            std::thread::sleep(Duration::from_millis(60));
        }
        return Ok(json!({}));
    }
    let moved = |position, pressed_button| {
        PlatformInput::MouseMove(gpui::MouseMoveEvent {
            position,
            pressed_button,
            modifiers: Default::default(),
        })
    };
    let mut said = vec![send(moved(position, None))];
    if let Some(by) = scroll {
        send(PlatformInput::ScrollWheel(gpui::ScrollWheelEvent {
            position,
            delta: gpui::ScrollDelta::Pixels(at(0.0, by)),
            modifiers: Default::default(),
            touch_phase: gpui::TouchPhase::Moved,
        }));
    } else if hover != Some(true) {
        said.push(send(PlatformInput::MouseDown(MouseDownEvent {
            button,
            position,
            modifiers: Default::default(),
            click_count: 1,
            first_mouse: false,
        })));
        let end = at(to_x.unwrap_or(x), to_y.unwrap_or(y));
        if to_x.is_some() {
            for step in 1..=8 {
                let k = step as f64 / 8.0;
                send(moved(
                    at(
                        x + (to_x.unwrap_or(x) - x) * k,
                        y + (to_y.unwrap_or(y) - y) * k,
                    ),
                    Some(button),
                ));
            }
        }
        said.push(send(PlatformInput::MouseUp(gpui::MouseUpEvent {
            button,
            position: end,
            modifiers: Default::default(),
            click_count: 1,
        })));
    }
    Ok(json!({ "did": said }))
}
