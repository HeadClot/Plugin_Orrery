//! The simple page of something man-made: its shape, size, height and facing. The
//! exact values are the same rows as in the table of numbers.

use super::simple::{choices, heading, text, Choice};
use crate::{pictures, speak, StarSystemEditor};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use orrery_core::constants::SECONDS_PER_DAY;
use orrery_core::craft;
use orrery_core::model::OwnLook;
use orrery_core::{Body, Facing, Kind, OrbitMode, System};
use orrery_design::edits::What;
use orrery_design::fields::{rows, Value};
use rust_i18n::t;
use ui::button::Button;
use ui::tooltip::Tooltip;
use ui::{h_flex, v_flex, ActiveTheme as _, Sizable as _};

const SHAPE: u32 = 34;
/// A new level lets this many days pass in a second.
const DAYS_PER_SECOND: f64 = 1.0;
/// Faster round than this, nobody could reach it.
const HARD_TO_REACH: f64 = 30.0;

const FACINGS: [Facing; 4] = [
    Facing::Parent,
    Facing::Star,
    Facing::Forward,
    Facing::Itself,
];

/// The rows that this page shows, so that the table leaves them out.
pub(super) const ROWS: [&str; 10] = [
    "type_name",
    "longest_side",
    "where",
    "height",
    "latitude",
    "longitude",
    "ground_height",
    "heading",
    "turn_seconds",
    "seen_within",
];

impl StarSystemEditor {
    pub(super) fn structure_page(
        &self,
        system: &System,
        body: &Body,
        cx: &mut Context<Self>,
    ) -> Div {
        let all = rows(system, std::slice::from_ref(&body.id));
        let shown = |key: &str| all.iter().find(|row| row.field.key == key);
        let own = body.look.as_ref();
        let replaced = body.has_content() || own.is_some_and(|look| look.mesh_asset.is_some());
        let mut page = v_flex()
            .gap_1()
            .child(heading("Shape", None, cx))
            .child(if replaced {
                // Its own model or class is chosen just below this page.
                let faint = cx.theme().muted_foreground;
                let note = t!("Orrery.Simple.OwnShape").to_string();
                div().text_color(faint).child(note)
            } else {
                shapes(body, cx)
            });
        for key in [
            "type_name",
            "longest_side",
            "where",
            "height",
            "latitude",
            "longitude",
            "ground_height",
            "heading",
            "seen_within",
        ] {
            page = page.children(shown(key).map(|row| self.row(row, cx)));
        }
        // On the ground it stands upright, whatever it would face in orbit.
        if body.ground().is_some() {
            let turns = shown("turn_seconds").map(|row| self.row(row, cx));
            let faint = cx.theme().muted_foreground;
            let note = t!("Orrery.Simple.GroundNote").to_string();
            return page
                .children(turns)
                .child(div().text_color(faint).child(note));
        }
        let facing = body.facing();
        let sides = |range: std::ops::Range<usize>| -> [Choice; 2] {
            std::array::from_fn(|k| {
                let side = &FACINGS[range.start + k];
                Choice {
                    name: speak::choice(side.as_str()),
                    chosen: facing == *side,
                    choose: if range.start == 0 {
                        |this, k, cx| this.face(&FACINGS[k], cx)
                    } else {
                        |this, k, cx| this.face(&FACINGS[2 + k], cx)
                    },
                }
            })
        };
        page = page
            .child(heading("Facing", None, cx))
            .child(choices("facing", sides(0..2), cx))
            .child(choices("facing-more", sides(2..4), cx))
            .children(shown("turn_seconds").map(|row| self.row(row, cx)));
        page.children(self.goes_round(system, body, cx))
            .children(self.jump_rows(&body.id, cx))
    }

    /// Whether it keeps its place or goes round, and what that means for players.
    fn goes_round(&self, system: &System, body: &Body, cx: &mut Context<Self>) -> Option<Div> {
        let parent = system.body(body.parent.as_ref()?)?;
        let mode = body.orbit.as_ref()?.mode.clone();
        let ways = [("Held", OrbitMode::Held), ("Moving", OrbitMode::Moving)];
        let ways = ways.map(|(key, way)| Choice {
            name: text(&format!("Orrery.Simple.{key}")),
            chosen: mode == way,
            choose: |this, k, cx| {
                let way = if k == 0 { "held" } else { "moving" };
                this.set_by_key("movement", way, cx);
            },
        });
        let seconds = system.orbit_time_days(body) / DAYS_PER_SECOND;
        let too_fast = mode == OrbitMode::Moving && seconds < HARD_TO_REACH;
        let note = match mode {
            OrbitMode::Moving => {
                let time = speak::trip(seconds);
                let day = speak::trip(SECONDS_PER_DAY);
                let text = t!("Orrery.Simple.RoundTakes", time = time, day = day).to_string();
                if too_fast {
                    format!("{text} {}", t!("Orrery.Simple.TooFast"))
                } else {
                    text
                }
            }
            OrbitMode::Fixed => t!("Orrery.Simple.FixedNote", parent = parent.name).to_string(),
            _ => t!("Orrery.Simple.HeldNote", parent = parent.name).to_string(),
        };
        let theme = cx.theme();
        let color = if too_fast {
            theme.warning
        } else {
            theme.muted_foreground
        };
        Some(
            v_flex()
                .gap_1()
                .child(heading("GoesRound", None, cx))
                .child(choices("goes-round", ways, cx))
                .child(div().text_color(color).child(note)),
        )
    }

    fn face(&mut self, facing: &Facing, cx: &mut Context<Self>) {
        self.set_by_key("facing", facing.as_str(), cx);
    }

    /// Sets the field with this key, as its row in the table does.
    fn set_by_key(&mut self, key: &str, value: &str, cx: &mut Context<Self>) {
        if let Some(field) = orrery_design::fields::named(key) {
            self.choose(field, Value::Text(value.to_owned()), cx);
        }
    }

    /// Makes structures out of the selected markers.
    pub(crate) fn build_selected(&mut self, cx: &mut Context<Self>) {
        let ids = self.selected();
        if ids.is_empty() || self.refuse_locked(&ids, cx) {
            return;
        }
        let name = self.name_for(&ids);
        let build = |system: &mut System, _: &mut _| {
            orrery_design::edits::build::into_structures(system, &ids);
        };
        self.edit(What::Build, name, build, cx);
    }

    /// The button of a marker that something real could take the place of.
    pub(super) fn marker_page(&self, cx: &mut Context<Self>) -> Div {
        let button = Button::new("orrery-build")
            .label(t!("Orrery.Menu.Build").to_string())
            .tooltip(t!("Orrery.Simple.BuildTip").to_string())
            .small()
            .outline()
            .on_click(cx.listener(|this, _, _, cx| {
                this.finish_typing(cx);
                this.build_selected(cx);
            }));
        v_flex()
            .gap_1()
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(t!("Orrery.Simple.MarkerNote").to_string()),
            )
            .child(h_flex().child(button))
            .children(match self.selected().as_slice() {
                [id] => self.jump_rows(id, cx),
                _ => None,
            })
    }
}

/// The pictures to choose a shape from.
fn shapes(body: &Body, cx: &mut Context<StarSystemEditor>) -> Div {
    let look = body.look.as_ref();
    let now = craft::named(
        look.and_then(|look| look.shape.as_deref())
            .unwrap_or_default(),
    );
    let (hover, chosen) = (cx.theme().accent, cx.theme().primary);
    let tiles = craft::ALL.iter().map(|craft| {
        let mut sample = Body::new(body.id.clone(), craft.key, Kind::Structure);
        sample.color.clone_from(&body.color);
        sample.look = Some(OwnLook {
            shape: Some(craft.key.to_owned()),
            ..Default::default()
        });
        let name = speak::choice(craft.key);
        let tip = name.clone();
        v_flex()
            .id(craft.key)
            .w(relative(0.188))
            .py_1()
            .items_center()
            .gap_0p5()
            .rounded_md()
            .border_1()
            .border_color(transparent_black())
            .when(now.key == craft.key, |tile| tile.border_color(chosen))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .children(pictures::of_body("shape", &sample, SHAPE))
            .child(div().w_full().text_center().truncate().child(name))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .on_click(cx.listener(|this, _, _, cx| this.set_by_key("shape", craft.key, cx)))
    });
    h_flex().flex_wrap().gap_1().children(tiles)
}
