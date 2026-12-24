//! Changing a number by dragging its label to the left or right.

use crate::map::Map;
use crate::pointer::Held;
use crate::StarSystemEditor;
use gpui::*;
use orrery_core::{BodyId, System};
use orrery_design::edits::What;
use orrery_design::fields::{self, Field, Problem, Typed};
use std::cell::RefCell;
use std::rc::Rc;
use ui::input::SelectAll;

/// The pointer may move this far during a click, in pixels.
const CLICK_PX: f64 = 3.0;
/// How much slower a drag is with Shift held.
const FINE: f64 = 0.1;

pub(crate) struct ValueDrag {
    field: &'static Field,
    ids: Vec<BodyId>,
    last_x: f64,
    /// How far it was dragged, in pixels. Slow ones count less.
    pixels: f64,
    /// The system before the drag, once it has really begun.
    pub before: Option<System>,
}

impl ValueDrag {
    /// The pointer moved. Returns why the value cannot be changed.
    pub fn go(&mut self, map: &mut Map, at: Point<Pixels>, fine: bool) -> Option<Problem> {
        let x = f64::from(f32::from(at.x));
        if self.before.is_none() {
            if (x - self.last_x).abs() < CLICK_PX {
                return None;
            }
            // The value starts to move from here, without a jump.
            self.last_x = x;
            self.before = Some(map.system().clone());
        }
        let moved = x - std::mem::replace(&mut self.last_x, x);
        self.pixels += if fine { moved * FINE } else { moved };
        // Every step starts from the value as it was.
        let mut system = self.before.clone()?;
        let typed = Typed::Pull(self.pixels);
        match fields::write(&mut system, &self.ids, self.field, &typed) {
            Ok(_) => {
                map.show_step(system, &self.ids);
                None
            }
            Err(why) => Some(why),
        }
    }
}

impl StarSystemEditor {
    pub(super) fn take_label(
        &mut self,
        field: &'static Field,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if self.held.is_some() {
            return;
        }
        self.finish_typing(cx);
        self.leave_typing();
        self.last_place = at;
        self.held = Some(Held::Value(Box::new(ValueDrag {
            field,
            ids: self.selected(),
            last_x: f32::from(at.x).into(),
            pixels: 0.0,
            before: None,
        })));
        cx.notify();
    }

    /// The label was let go. A click on it goes to its text field.
    pub(crate) fn let_value_go(
        &mut self,
        drag: ValueDrag,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(map): Option<Rc<RefCell<Map>>> = self.map().cloned() else {
            return;
        };
        if let Some(before) = drag.before {
            let name = self.name_for(&drag.ids);
            let what = What::Value(drag.field.key);
            let change = map.borrow_mut().end_drag(&before, what, &name);
            self.record(change, cx);
        } else if let Some(input) = self.inspector.texts.get(drag.field.key) {
            input.state.update(cx, |state, cx| state.focus(window, cx));
            // Ready to be typed over.
            window.dispatch_action(Box::new(SelectAll), cx);
        }
    }
}
