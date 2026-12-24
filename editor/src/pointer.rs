//! What the mouse and the keys do to the map.

use crate::map::Map;
use crate::StarSystemEditor;
use glam::DVec2;
use gpui::*;

/// The pointer may move this far during a click, in pixels.
const CLICK_PX: f64 = 4.0;
/// How far the map turns for one pixel, in radians.
const TURN: f64 = 0.006;
/// How much one pixel of the wheel zooms, and the most one event may count.
const ZOOM: f64 = 0.0016;
const MOST_WHEEL_PX: f64 = 240.0;
/// Pixels one notch of the wheel counts as. A touchpad sends pixels.
const NOTCH_PX: f32 = 100.0;

/// A mouse button held down on the map.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Drag {
    /// Turns the map instead of moving it.
    turns: bool,
    start: DVec2,
    last: DVec2,
    /// Moved too far for a click.
    moved: bool,
    /// Pressed on nothing: a click there selects nothing.
    on_nothing: bool,
}

/// What a button or a key can ask for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Command {
    /// Spread out, or true scale.
    Spread(bool),
    /// From the side, or straight down.
    Tilt(bool),
    FitAll,
    /// To the selected body.
    FlyToSelected,
}

impl StarSystemEditor {
    pub(crate) fn run(&mut self, command: Command, cx: &mut Context<Self>) {
        let Some(map) = self.map() else {
            return;
        };
        let mut map = map.borrow_mut();
        let selected = map.selected.clone();
        map.steer(|motion, system, chart, size| match command {
            Command::Spread(on) => motion.set_spread(system, chart, on),
            Command::Tilt(on) => motion.set_tilted(on),
            Command::FitAll => motion.show_all(system, chart, size),
            Command::FlyToSelected => {
                if let Some(id) = &selected {
                    motion.fly_to(system, chart, id, size);
                }
            }
        });
        cx.notify();
    }

    pub(crate) fn key_down(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }
        let tilted = |map: &Map| map.goal().is_some_and(|camera| camera.tilt > 0.05);
        let command = match event.keystroke.key.as_str() {
            "1" => Command::Spread(false),
            "2" => Command::Spread(true),
            "t" => Command::Tilt(!self.map().is_some_and(|map| tilted(&map.borrow()))),
            "f" => Command::FlyToSelected,
            "home" => Command::FitAll,
            _ => return,
        };
        self.run(command, cx);
        cx.stop_propagation();
    }

    /// Lets the mouse work on `area`, which holds the map.
    pub(crate) fn with_pointer(
        &self,
        area: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let mut area = area
            .on_mouse_move(cx.listener(|this, event, _, cx| this.mouse_move(event, cx)))
            .on_scroll_wheel(cx.listener(|this, event, _, cx| this.wheel(event, cx)))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over {
                    this.point_at(None, cx);
                }
            }));
        for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
            area = area
                .on_mouse_down(
                    button,
                    cx.listener(|this, event, window, cx| this.mouse_down(event, window, cx)),
                )
                .on_mouse_up(button, cx.listener(|this, _, _, cx| this.mouse_up(cx)))
                .on_mouse_up_out(button, cx.listener(|this, _, _, cx| this.mouse_up(cx)));
        }
        area
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let Some(map) = self.map().cloned() else {
            return;
        };
        let mut map = map.borrow_mut();
        let at = map.local(event.position);
        map.steer(|motion, _, _, _| motion.stop());
        let left = event.button == MouseButton::Left;
        let hit = map.pick(at).map(|hit| hit.id().clone());
        self.drag = Some(Drag {
            turns: !left,
            start: at,
            last: at,
            moved: false,
            on_nothing: hit.is_none(),
        });
        if let (true, Some(id)) = (left, hit) {
            if event.click_count >= 2 {
                // The body flies away from under the pointer.
                self.pointer = None;
                map.hovered = None;
                map.steer(|motion, system, chart, size| motion.fly_to(system, chart, &id, size));
            }
            map.selected = Some(id);
        }
        cx.notify();
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(map) = self.map().cloned() else {
            return;
        };
        let at = map.borrow().local(event.position);
        if event.pressed_button.is_none() {
            // The button was let go where the map could not see it.
            self.drag = None;
        }
        let Some(drag) = &mut self.drag else {
            self.point_at(Some(event.position), cx);
            return;
        };
        if !drag.moved && at.distance(drag.start) < CLICK_PX {
            return;
        }
        drag.moved = true;
        let (from, turns) = (drag.last, drag.turns);
        drag.last = at;
        map.borrow_mut().steer(|motion, system, chart, size| {
            if turns {
                let by = (at - from) * TURN;
                motion.look(by.x, -by.y);
            } else {
                motion.pan(system, chart, size, from, at);
            }
        });
        self.point_at(None, cx);
        cx.notify();
    }

    fn mouse_up(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        if !drag.moved && !drag.turns && drag.on_nothing {
            if let Some(map) = self.map() {
                map.borrow_mut().selected = None;
            }
            cx.notify();
        }
    }

    fn wheel(&mut self, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let Some(map) = self.map().cloned() else {
            return;
        };
        let turned = f64::from(f32::from(event.delta.pixel_delta(px(NOTCH_PX)).y));
        if turned == 0.0 {
            return;
        }
        let factor = (turned.clamp(-MOST_WHEEL_PX, MOST_WHEEL_PX) * ZOOM).exp();
        let mut borrowed = map.borrow_mut();
        let at = borrowed.local(event.position);
        borrowed.steer(|motion, system, chart, size| motion.zoom(system, chart, size, at, factor));
        drop(borrowed);
        self.point_at(None, cx);
        cx.stop_propagation();
        cx.notify();
    }

    /// Lights up what is under the pointer. `None` when nothing should be.
    fn point_at(&mut self, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let Some(map) = self.map().cloned() else {
            return;
        };
        let mut map = map.borrow_mut();
        let hit = at.and_then(|at| map.pick(map.local(at)));
        let hovered = hit.map(|hit| hit.id().clone());
        let was = self.pointer;
        self.pointer = at.filter(|_| hovered.is_some());
        // The tip follows the pointer.
        if hovered != map.hovered || self.pointer != was {
            map.hovered = hovered;
            cx.notify();
        }
    }
}
