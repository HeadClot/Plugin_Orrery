//! What the mouse does to the map.

use crate::cards::Card;
use crate::inspector::drag::ValueDrag;
use crate::map::Map;
use crate::speak;
use crate::StarSystemEditor;
use glam::DVec2;
use gpui::*;
use orrery_core::System;
use orrery_design::grab::{self, Drag, Landing, Moved};
use orrery_design::presets::Preset;
use orrery_design::Hit;
use rust_i18n::t;
use std::sync::Arc;

/// The pointer may move this far during a click, in pixels.
const CLICK_PX: f64 = 4.0;
/// How far the map turns for one pixel, in radians.
const TURN: f64 = 0.006;
/// How much one pixel of the wheel zooms, and the most one event may count.
const ZOOM: f64 = 0.0016;
const MOST_WHEEL_PX: f64 = 240.0;
/// Pixels one notch of the wheel counts as. A touchpad sends pixels.
const NOTCH_PX: f32 = 100.0;

/// What a mouse button that is held down does.
pub(crate) enum Held {
    /// Moves or turns the map.
    Camera(CameraDrag),
    /// Changes a body.
    Edit(Box<EditDrag>),
    /// Changes a value by its label.
    Value(Box<ValueDrag>),
    /// Would change a body that is locked.
    Locked { name: String, start: DVec2 },
    /// Brings a preset onto the map.
    Preset {
        preset: Arc<Preset>,
        landing: Option<Box<Landing>>,
    },
}

pub(crate) struct CameraDrag {
    /// Turns the map instead of moving it.
    turns: bool,
    start: DVec2,
    last: DVec2,
    /// Moved too far for a click.
    moved: bool,
    /// What was pressed.
    hit: Option<Hit>,
}

pub(crate) struct EditDrag {
    drag: Drag,
    start: DVec2,
    /// The system before the drag, once it has really begun.
    before: Option<System>,
}

/// Text beside the pointer.
#[derive(Clone, PartialEq)]
pub(crate) struct Tip {
    pub at: Point<Pixels>,
    pub lines: Vec<String>,
    /// What the value snapped to.
    pub snapped: Option<String>,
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
        match command {
            Command::Spread(on) => {
                map.steer(|motion, system, chart, _| motion.set_spread(system, chart, on));
            }
            Command::Tilt(on) => map.steer(|motion, _, _, _| motion.set_tilted(on)),
            Command::FitAll => map.show_all(),
            Command::FlyToSelected => {
                if let Some(id) = map.marks.selected.first().cloned() {
                    map.fly_to(&id);
                }
            }
        }
        cx.notify();
    }

    /// Whether the map is seen from the side.
    pub(crate) fn is_tilted(&self) -> bool {
        let map = self.map().map(|map| map.borrow());
        map.is_some_and(|map| map.goal().is_some_and(|camera| camera.tilt > 0.05))
    }

    /// Escape gives up the last thing that was begun. All other keys are commands.
    pub(crate) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.keystroke.key != "escape" {
            return;
        }
        if self.held.is_some() {
            self.cancel_held(cx);
        } else if self.is_typing_day(window, cx) {
            self.forget_typed_day(window, cx);
        } else if self.is_typing() {
            self.leave_typing();
        } else if self.card.is_some() {
            self.close_card(cx);
        } else if self.focus.is_focused(window) {
            return;
        }
        // The map has the keys again.
        window.focus(&self.focus, cx);
        cx.stop_propagation();
        cx.notify();
    }

    /// Lets the mouse work on `area`, which holds the map.
    pub(crate) fn with_pointer(
        &self,
        area: Stateful<Div>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let mut area = area
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                if this.held.is_none() {
                    this.point_at(Some(event.position), cx);
                }
            }))
            .on_scroll_wheel(cx.listener(|this, event, _, cx| this.wheel(event, cx)))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !over && this.held.is_none() {
                    this.point_at(None, cx);
                }
            }));
        for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
            area = area.on_mouse_down(
                button,
                cx.listener(|this, event, window, cx| this.mouse_down(event, window, cx)),
            );
        }
        area.cursor(self.cursor())
    }

    /// Follows a drag over the whole tab: one that starts in the presets ends on
    /// the map, and one from the map may leave it.
    pub(crate) fn with_drags(&self, tab: Div, cx: &mut Context<Self>) -> Div {
        let mut tab = tab
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if this.held.is_none() {
                    return;
                }
                if event.pressed_button.is_none() {
                    // Let go where the tab could not see it.
                    this.let_go(event.position, window, cx);
                } else {
                    this.last_place = event.position;
                    this.move_held(event.modifiers, cx);
                }
            }))
            .on_modifiers_changed(cx.listener(|this, event: &ModifiersChangedEvent, _, cx| {
                if matches!(this.held, Some(Held::Edit(_) | Held::Preset { .. })) {
                    this.move_held(event.modifiers, cx);
                }
            }));
        for button in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
            let up = cx.listener(|this, event: &MouseUpEvent, window, cx| {
                this.let_go(event.position, window, cx);
            });
            let out = cx.listener(|this, event: &MouseUpEvent, window, cx| {
                this.let_go(event.position, window, cx);
            });
            tab = tab.on_mouse_up(button, up).on_mouse_up_out(button, out);
        }
        tab
    }

    fn cursor(&self) -> CursorStyle {
        match &self.held {
            Some(Held::Edit(_) | Held::Preset { .. }) => return CursorStyle::ClosedHand,
            Some(Held::Value(_)) => return CursorStyle::ResizeLeftRight,
            Some(Held::Locked { .. }) => return CursorStyle::OperationNotAllowed,
            Some(Held::Camera(_)) | None => {}
        }
        let hovered = self
            .map()
            .and_then(|map| map.borrow().marks.hovered.clone());
        match hovered {
            Some(Hit::Body(_) | Hit::Field(_)) => CursorStyle::PointingHand,
            Some(Hit::Orbit(_) | Hit::Handle(..)) => CursorStyle::OpenHand,
            None => CursorStyle::Arrow,
        }
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Before anything is taken hold of: it may be what was typed for.
        self.finish_typing(cx);
        window.focus(&self.focus, cx);
        if self.held.is_some() {
            return;
        }
        let Some(map) = self.map().cloned() else {
            return;
        };
        self.last_place = event.position;
        self.tip = None;
        let (at, hit) = {
            let mut map = map.borrow_mut();
            map.steer(|motion, _, _, _| motion.stop());
            let at = map.local(event.position);
            (at, map.pick(at))
        };
        let left = event.button == MouseButton::Left;
        let choosing = matches!(self.card, Some(Card::Parent(_)));
        if let (true, true, Some(hit)) = (choosing, left, &hit) {
            self.choose_parent(hit.id(), cx);
            return;
        }
        if let (true, true, Some(hit)) = (self.is_measuring(), left, &hit) {
            self.pick_measured(hit.id(), cx);
            return;
        }
        self.held = if left && !choosing {
            self.press(&map, event, at, hit)
        } else {
            Some(Held::Camera(CameraDrag::new(!left, at, hit)))
        };
        let holds = matches!(self.held, Some(Held::Edit(_)));
        map.borrow_mut().clock.held = holds;
        cx.notify();
    }

    /// The left button went down: selects what is there and takes hold of it.
    fn press(
        &mut self,
        map: &std::cell::RefCell<Map>,
        event: &MouseDownEvent,
        at: DVec2,
        hit: Option<Hit>,
    ) -> Option<Held> {
        let mut map = map.borrow_mut();
        let Some(hit) = hit else {
            return Some(Held::Camera(CameraDrag::new(false, at, None)));
        };
        let id = hit.id().clone();
        if event.modifiers.shift || event.modifiers.secondary() {
            drop(map);
            self.select_also(&id);
            return None;
        }
        map.marks.selected = [id.clone()].into();
        if event.click_count >= 2 && !matches!(hit, Hit::Handle(..)) {
            // The body flies away from under the pointer.
            map.marks.hovered = None;
            map.fly_to(&id);
            return None;
        }
        let body = map.system().body(&id)?;
        if body.locked {
            let name = body.name.clone();
            return Some(Held::Locked { name, start: at });
        }
        let drag = map.view().and_then(|view| Drag::new(&view, &hit, at));
        Some(match drag {
            Some(drag) => Held::Edit(Box::new(EditDrag {
                drag,
                start: at,
                before: None,
            })),
            // The middle of the system stays where it is, so the map moves.
            None => Held::Camera(CameraDrag::new(false, at, Some(hit))),
        })
    }

    /// Takes a preset in hand.
    pub(crate) fn take_preset(
        &mut self,
        preset: Arc<Preset>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_typing(cx);
        window.focus(&self.focus, cx);
        self.last_place = at;
        // It stays where it is dropped, so time stops.
        self.play(0, cx);
        self.held = Some(Held::Preset {
            preset,
            landing: None,
        });
        self.say(t!("Orrery.Preset.Hint").to_string(), cx);
    }

    /// The pointer, or a key that changes a drag, moved while a button is down.
    fn move_held(&mut self, modifiers: Modifiers, cx: &mut Context<Self>) {
        let Some(map) = self.map().cloned() else {
            return;
        };
        let place = self.last_place;
        let at = map.borrow().local(place);
        let snap = self.snap && !modifiers.alt;
        self.tip = match &mut self.held {
            None => return,
            Some(Held::Camera(camera)) => {
                camera.go(&mut map.borrow_mut(), at);
                None
            }
            Some(Held::Value(value)) => {
                let fine = modifiers.shift;
                let problem = value.go(&mut map.borrow_mut(), place, fine);
                problem.map(|why| Tip {
                    at: place,
                    lines: vec![why.to_string()],
                    snapped: None,
                })
            }
            Some(Held::Locked { name, start }) => (at.distance(*start) >= CLICK_PX).then(|| Tip {
                at: place,
                lines: vec![t!("Orrery.Say.Locked", name = name).to_string()],
                snapped: None,
            }),
            Some(Held::Edit(edit)) => {
                let moved = edit.go(&mut map.borrow_mut(), at, snap);
                match moved {
                    Some(moved) => Some(Tip {
                        at: place,
                        lines: moved.lines.iter().map(speak::line).collect(),
                        snapped: moved.snapped.as_ref().map(speak::snapped),
                    }),
                    // Seen from the edge: the last value still holds.
                    None => self.tip.take(),
                }
            }
            Some(Held::Preset { preset, landing }) => {
                let mut map = map.borrow_mut();
                *landing = if map.holds(place) {
                    map.view()
                        .and_then(|view| grab::land(&view, preset, at, modifiers.shift, snap))
                        .map(Box::new)
                } else {
                    None
                };
                show_landing(&mut map, landing.as_deref());
                match landing {
                    Some(landing) => Some(landing_tip(&map, landing, place)),
                    // The first body of all: there is no map to draw it on yet.
                    None if map.holds(place)
                        && map.system().bodies.is_empty()
                        && preset.body.field.is_none() =>
                    {
                        let line = t!("Orrery.Preset.Middle", name = preset.name);
                        Some(Tip {
                            at: place,
                            lines: vec![line.to_string()],
                            snapped: None,
                        })
                    }
                    None => None,
                }
            }
        };
        cx.notify();
    }

    /// A button was let go: a drag ends, or it was only a click.
    fn let_go(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(held) = self.held.take() else {
            return;
        };
        self.tip = None;
        let Some(map) = self.map().cloned() else {
            return;
        };
        map.borrow_mut().clock.held = false;
        match held {
            Held::Camera(camera) if camera.moved => {}
            Held::Camera(camera) if camera.turns => {
                if self.card.is_none() {
                    self.open_menu(at, camera.hit.as_ref().map(Hit::id), window, cx);
                }
            }
            Held::Camera(camera) => {
                if camera.hit.is_none() {
                    self.select([]);
                }
            }
            Held::Locked { .. } => {}
            Held::Edit(edit) => {
                if let Some(before) = edit.before {
                    let (what, name) = (edit.drag.what(), edit.drag.name());
                    let change = map.borrow_mut().end_drag(&before, what, name);
                    self.record(change, cx);
                }
            }
            Held::Value(value) => self.let_value_go(*value, window, cx),
            Held::Preset { preset, landing } => {
                // How to drop has been said.
                self.message = None;
                show_landing(&mut map.borrow_mut(), None);
                let first = map.borrow().system().bodies.is_empty();
                let over = map.borrow().holds(at);
                match landing {
                    Some(landing) if over => self.drop_preset(*landing, &preset, cx),
                    // The first body of all goes in the middle.
                    None if over && first => self.add_preset(&preset, cx),
                    _ => self.card_after_change(),
                }
            }
        }
        cx.notify();
    }

    /// Gives up a drag: everything is as it was when it began.
    pub(crate) fn cancel_held(&mut self, cx: &mut Context<Self>) {
        let (held, map) = (self.held.take(), self.map().cloned());
        let (Some(held), Some(map)) = (held, map) else {
            return;
        };
        self.tip = None;
        map.borrow_mut().clock.held = false;
        match held {
            Held::Edit(edit) => {
                if let Some(before) = edit.before {
                    map.borrow_mut().cancel_drag(before);
                }
            }
            Held::Value(value) => {
                if let Some(before) = value.before {
                    map.borrow_mut().cancel_drag(before);
                }
            }
            Held::Preset { .. } => {
                self.message = None;
                show_landing(&mut map.borrow_mut(), None);
            }
            Held::Camera(_) | Held::Locked { .. } => {}
        }
        self.card_after_change();
        cx.notify();
    }

    fn wheel(&mut self, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let Some(map) = self.map().cloned() else {
            return;
        };
        cx.stop_propagation();
        let turned = f64::from(f32::from(event.delta.pixel_delta(px(NOTCH_PX)).y));
        // What is held would be left behind.
        if turned == 0.0 || matches!(self.held, Some(Held::Edit(_))) {
            return;
        }
        let factor = (turned.clamp(-MOST_WHEEL_PX, MOST_WHEEL_PX) * ZOOM).exp();
        let mut borrowed = map.borrow_mut();
        let at = borrowed.local(event.position);
        borrowed.steer(|motion, system, chart, size| motion.zoom(system, chart, size, at, factor));
        drop(borrowed);
        if self.held.is_none() {
            self.point_at(None, cx);
        } else {
            self.move_held(event.modifiers, cx);
        }
        cx.notify();
    }

    /// Lights up what is under the pointer. `None` when nothing should be.
    fn point_at(&mut self, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let Some(map) = self.map().cloned() else {
            return;
        };
        let hit = at.and_then(|at| {
            let map = map.borrow();
            map.pick(map.local(at))
        });
        let mut lines = match &hit {
            Some(hit) => speak::under_pointer(map.borrow().system(), hit),
            None => Vec::new(),
        };
        // While a new parent is chosen, the pointer says whether this one can be.
        let mut zone = None;
        if let (Some(Card::Parent(card)), Some(hit)) = (&self.card, &hit) {
            let may = self.may_move_to(&card.ids, hit.id());
            zone = Some((hit.id().clone(), may.is_ok())).filter(|(id, _)| {
                map.borrow()
                    .system()
                    .body(id)
                    .is_some_and(|body| body.kind.holds_anything())
            });
            if let Err(why) = may {
                lines = vec![why];
            }
        }
        let tip = at.filter(|_| hit.is_some()).map(|at| Tip {
            at,
            lines,
            snapped: None,
        });
        let marks = &mut map.borrow_mut().marks;
        if hit != marks.hovered || tip != self.tip || zone != marks.zone {
            marks.hovered = hit;
            marks.zone = zone;
            self.tip = tip;
            cx.notify();
        }
    }
}

impl CameraDrag {
    fn new(turns: bool, at: DVec2, hit: Option<Hit>) -> Self {
        Self {
            turns,
            start: at,
            last: at,
            moved: false,
            hit,
        }
    }

    fn go(&mut self, map: &mut Map, at: DVec2) {
        if !self.moved && at.distance(self.start) < CLICK_PX {
            return;
        }
        self.moved = true;
        let from = std::mem::replace(&mut self.last, at);
        let turns = self.turns;
        map.steer(|motion, system, chart, size| {
            if turns {
                let by = (at - from) * TURN;
                motion.look(by.x, -by.y);
            } else {
                motion.pan(system, chart, size, from, at);
            }
        });
        map.marks.hovered = None;
    }
}

impl EditDrag {
    fn go(&mut self, map: &mut Map, at: DVec2, snap: bool) -> Option<Moved> {
        if self.before.is_none() {
            if at.distance(self.start) < CLICK_PX {
                return None;
            }
            self.before = Some(map.system().clone());
            // It stays where it is dropped: time does not carry it on.
            map.play(0);
        }
        map.marks.hovered = None;
        map.marks.held = self.drag.handle();
        map.drag(&self.drag, at, snap)
    }
}

/// Shows where a preset would go. `None` takes that away again.
fn show_landing(map: &mut Map, landing: Option<&Landing>) {
    let body = landing.map(|landing| landing.body.clone());
    map.marks.zone = body
        .as_ref()
        .and_then(|body| Some((body.parent.clone()?, true)));
    map.marks.ghosts = body.into_iter().collect();
}

fn landing_tip(map: &Map, landing: &Landing, at: Point<Pixels>) -> Tip {
    let system = map.system();
    let body = &landing.body;
    let parent = body.parent.as_ref().and_then(|id| system.body(id));
    let parent = parent.map_or("", |parent| parent.name.as_str());
    let mut lines = vec![t!("Orrery.Preset.Around", name = body.name, parent = parent).to_string()];
    lines.extend(speak::extent(system, body));
    Tip {
        at,
        lines,
        snapped: landing.snapped.as_ref().map(speak::snapped),
    }
}
