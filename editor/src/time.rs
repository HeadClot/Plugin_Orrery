//! The time bar below the map: play, how fast, a slider, and the day as a number or
//! a date.

use crate::actions::{self, ReverseTime, ToEpoch, CONTEXT};
use crate::StarSystemEditor;
use gpui::*;
use orrery_core::constants::{DAYS_PER_YEAR, SECONDS_PER_DAY};
use orrery_design::{calendar, words};
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::input::{InputEvent, InputState, TextInput};
use ui::menu::PopupMenuItem;
use ui::slider::{Slider, SliderEvent, SliderState};
use ui::tooltip::Tooltip;
use ui::{h_flex, ActiveTheme as _, Disableable as _, IconName, Selectable as _, Sizable as _};

/// The slider goes this far, both ways. Farther days can be typed.
const SLIDER_DAYS: f32 = 3652.5;
const SLIDER_STEP: f32 = 0.25;

/// The names of the speeds, and the days that go by in a second.
const SPEEDS: [(&str, f64); 8] = [
    ("Orrery.Time.Real", 1.0 / SECONDS_PER_DAY),
    ("Orrery.Time.Hour", 1.0 / 24.0),
    ("Orrery.Time.Day", 1.0),
    ("Orrery.Time.Days10", 10.0),
    ("Orrery.Time.Days50", 50.0),
    ("Orrery.Time.Year", DAYS_PER_YEAR),
    ("Orrery.Time.Years10", 10.0 * DAYS_PER_YEAR),
    ("Orrery.Time.Years100", 100.0 * DAYS_PER_YEAR),
];

pub(crate) struct TimeBar {
    day: Entity<InputState>,
    slider: Entity<SliderState>,
    /// What the text field was last given. Anything else was typed.
    shown: String,
    _events: [Subscription; 2],
}

impl TimeBar {
    pub fn new(window: &mut Window, cx: &mut Context<StarSystemEditor>) -> Self {
        let day = cx.new(|cx| InputState::new(window, cx));
        let slider = SliderState::new()
            .min(-SLIDER_DAYS)
            .max(SLIDER_DAYS)
            .step(SLIDER_STEP)
            .default_value(0.0);
        let slider = cx.new(|_| slider);
        let events = [
            cx.subscribe_in(
                &day,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    // Leaving the field reads it, once.
                    InputEvent::PressEnter { .. } => window.focus(&this.focus, cx),
                    InputEvent::Blur => this.read_day(window, cx),
                    _ => {}
                },
            ),
            cx.subscribe(&slider, |this, _, event: &SliderEvent, cx| {
                let SliderEvent::Change(value) = event;
                this.play(0, cx);
                this.go_to_day(value.end().into(), cx);
            }),
        ];
        Self {
            day,
            slider,
            shown: String::new(),
            _events: events,
        }
    }
}

impl StarSystemEditor {
    /// Lets time run on, back, or not at all.
    pub(crate) fn play(&mut self, way: i8, cx: &mut Context<Self>) {
        if let Some(map) = self.map() {
            map.borrow_mut().play(way);
            cx.notify();
        }
    }

    /// Plays that way, or stops when it does already.
    pub(crate) fn play_or_stop(&mut self, way: i8, cx: &mut Context<Self>) {
        let now = self.map().map_or(0, |map| map.borrow().clock.way());
        // The key for "play" also stops time that runs back.
        let stop = now == way || (way > 0 && now != 0);
        self.play(if stop { 0 } else { way }, cx);
    }

    pub(crate) fn go_to_day(&mut self, days: f64, cx: &mut Context<Self>) {
        if let Some(map) = self.map() {
            map.borrow_mut().set_days(days);
            // Something else is under the pointer now.
            self.tip = None;
            cx.notify();
        }
    }

    pub(crate) fn go_to_epoch(&mut self, cx: &mut Context<Self>) {
        self.play(0, cx);
        self.go_to_day(0.0, cx);
    }

    /// Goes to the day that was typed.
    fn read_day(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.time.day.read(cx).value().to_string();
        let Some(map) = self.map().filter(|_| text != self.time.shown) else {
            return;
        };
        let read = {
            let map = map.borrow();
            calendar::read_moment(&text, &map.system().epoch, map.days())
        };
        match read {
            Ok(days) => {
                self.play(0, cx);
                self.go_to_day(days, cx);
            }
            Err(why) => self.say(why.to_string(), cx),
        }
        self.forget_typed_day(window, cx);
    }

    /// Whether a day is being typed, which Escape gives up.
    pub(crate) fn is_typing_day(&self, window: &Window, cx: &App) -> bool {
        self.time.day.focus_handle(cx).is_focused(window)
    }

    pub(crate) fn forget_typed_day(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.time.shown.clone();
        self.time
            .day
            .update(cx, |day, cx| day.set_value_silent(shown, window, cx));
        cx.notify();
    }

    /// Brings the field and the slider to the moment on the map, unless the field is
    /// being typed in.
    pub(crate) fn follow_time(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(map) = self.map() else {
            return;
        };
        let days = map.borrow().days();
        let slider = days as f32;
        let slider = slider.clamp(-SLIDER_DAYS, SLIDER_DAYS);
        if self.time.slider.read(cx).value().end() != slider {
            self.time
                .slider
                .update(cx, |state, cx| state.set_value(slider, window, cx));
        }
        let text = t!("Orrery.Time.DayText", day = day_number(days)).to_string();
        if text != self.time.shown && !self.is_typing_day(window, cx) {
            self.time.shown = text;
            self.forget_typed_day(window, cx);
        }
    }

    pub(crate) fn time_bar(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let map = self.map()?.borrow();
        let (days, way, speed) = (map.days(), map.clock.way(), map.clock.speed);
        let date = calendar::date_at(&map.system().epoch, days);
        let away = days != 0.0;
        let text = |key: &str| t!(key).to_string();
        let plain = |id: &'static str, tip: String, action: &dyn Action| {
            let button = Button::new(id).small().ghost();
            button.tooltip_with_action(tip, action, Some(CONTEXT))
        };
        let button = |id: &'static str, label: String, tip: String, action: &dyn Action| {
            plain(id, tip, action).label(label)
        };
        let back = plain(
            "orrery-time-back",
            text("Orrery.Time.BackTip"),
            &ReverseTime,
        )
        .icon(IconName::ArrowLeft)
        .selected(way < 0)
        .on_click(cx.listener(|this, _, _, cx| this.play_or_stop(-1, cx)));
        let play = if way == 0 {
            "Orrery.Time.Play"
        } else {
            "Orrery.Time.Pause"
        };
        let play = button(
            "orrery-time-play",
            text(play),
            text("Orrery.Time.PlayTip"),
            &actions::PlayTime,
        )
        .selected(way > 0)
        .on_click(cx.listener(|this, _, _, cx| this.play_or_stop(1, cx)));
        let epoch = button(
            "orrery-time-epoch",
            text("Orrery.Time.Epoch"),
            text("Orrery.Time.EpochTip"),
            &ToEpoch,
        )
        .disabled(!away)
        .on_click(cx.listener(|this, _, _, cx| this.go_to_epoch(cx)));
        // Stands out while the map does not show how the bodies start.
        let edge = if away {
            rgb(0xfbbf24).into()
        } else {
            gpui::transparent_black()
        };
        let tip = text("Orrery.Time.DayTip");
        let day = div()
            .id("orrery-time-day")
            .w(px(130.0))
            .rounded_md()
            .border_1()
            .border_color(edge)
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .child(TextInput::new(&self.time.day).small());
        let date = date.map(|date| {
            div()
                .flex_none()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(date)
        });
        let bar = h_flex()
            .flex_none()
            .px_2()
            .py_1()
            .gap_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(back)
            .child(play)
            .child(speeds(speed, cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(60.0))
                    .child(Slider::new(&self.time.slider)),
            )
            .child(day)
            .children(date)
            .child(epoch);
        Some(bar)
    }
}

/// The day as it is shown: no more digits than can be told apart.
fn day_number(days: f64) -> String {
    // Without this, a moment just before day 0 would be "-0".
    let days = (days * 100.0).round() / 100.0;
    words::digits(days, if days.abs() < 1000.0 { 5 } else { 8 })
}

/// The list of speeds.
fn speeds(chosen: f64, cx: &mut Context<StarSystemEditor>) -> impl IntoElement {
    let view = cx.weak_entity();
    let label = SPEEDS.iter().find(|(_, speed)| *speed == chosen);
    let label = label.map_or_else(String::new, |(key, _)| t!(*key).to_string());
    Button::new("orrery-time-speed")
        .label(label)
        .tooltip(t!("Orrery.Time.SpeedTip").to_string())
        .small()
        .dropdown_caret(true)
        .dropdown_menu_with_anchor(Corner::BottomLeft, move |menu, _, _| {
            SPEEDS.iter().fold(menu, |menu, (key, speed)| {
                let view = view.clone();
                let item = PopupMenuItem::new(t!(*key).to_string()).checked(*speed == chosen);
                menu.item(item.on_click(move |_, _, cx| {
                    // The tab may be closed by now.
                    let _ = view.update(cx, |this, cx| {
                        if let Some(map) = this.map() {
                            map.borrow_mut().clock.speed = *speed;
                            cx.notify();
                        }
                    });
                }))
            })
        })
}
