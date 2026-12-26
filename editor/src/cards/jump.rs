//! "Leads to": the other end of a jump point. Both ends are changed by
//! `crate::linking`, which also serves the *Connections* view.

use super::{answers, frame, problem, row, Card};
use crate::{linking, StarSystemEditor};
use editor_task_queue::{TaskDescription, TaskDuration};
use gpui::*;
use orrery_component::library;
use orrery_core::{BodyId, Random, System};
use orrery_design::edits::jump::{can_link, set};
use orrery_design::edits::What;
use orrery_design::linking::{End, Request};
use rust_i18n::t;
use std::path::Path;
use ui::button::{Button, ButtonVariants as _};
use ui::menu::PopupMenuItem;
use ui::{h_flex, v_flex, ActiveTheme as _, Sizable as _};
use ui_common::in_task::InTask as _;

pub(crate) struct JumpCard {
    id: BodyId,
    /// The systems of the project, once they have been read.
    systems: Option<Vec<Far>>,
    system: usize,
    /// `None` makes a new point over there.
    point: Option<BodyId>,
    two_way: bool,
    problem: Option<String>,
    _reading: Task<()>,
}

/// A system that can be led to.
#[derive(Clone)]
pub(crate) struct Far {
    asset: String,
    name: String,
    points: Vec<(BodyId, String)>,
}

impl JumpCard {
    pub(super) fn body(&self) -> &BodyId {
        &self.id
    }

    pub fn is_ready(&self) -> bool {
        self.systems
            .as_ref()
            .is_some_and(|all| self.system < all.len())
    }
}

fn points(system: &System) -> Vec<(BodyId, String)> {
    let linkable = system.bodies.values().filter(|body| can_link(body));
    linkable
        .map(|body| (body.id.clone(), body.name.clone()))
        .collect()
}

/// Every system file of the project, by name.
fn by_name(project: &Path) -> Vec<Far> {
    let mut found: Vec<Far> = linking::all_systems(project)
        .into_iter()
        .map(|(asset, system)| Far {
            points: points(&system),
            name: system.name,
            asset,
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.asset.cmp(&b.asset)));
    found
}

impl StarSystemEditor {
    pub(crate) fn open_jump(&mut self, cx: &mut Context<Self>) {
        self.close_card(cx);
        let ids = self.selected();
        let (Some(project), [id]) = (self.project.clone(), ids.as_slice()) else {
            return;
        };
        if self.refuse_locked(&ids, cx) {
            return;
        }
        // The system it led to is offered first.
        let old = self.map().and_then(|map| {
            let map = map.borrow();
            let jump = map.system().body(id)?.jump.as_ref()?;
            Some(jump.to_system_asset.clone())
        });
        let about = TaskDescription::new("Find star systems", "orrery", TaskDuration::Short);
        let reading = cx.in_task(
            about,
            move |_| by_name(&project),
            move |this, systems, cx| {
                if let Some(Card::Jump(card)) = &mut this.card {
                    let at = systems
                        .iter()
                        .position(|far| Some(&far.asset) == old.as_ref());
                    card.system = at.unwrap_or(0);
                    card.systems = Some(systems);
                    cx.notify();
                }
            },
        );
        self.card = Some(Card::Jump(JumpCard {
            id: id.clone(),
            systems: None,
            system: 0,
            point: None,
            two_way: true,
            problem: None,
            _reading: reading,
        }));
        cx.notify();
    }

    pub(super) fn accept_jump(&mut self, cx: &mut Context<Self>) {
        let Some(Card::Jump(card)) = &self.card else {
            return;
        };
        let Some(far) = card.systems.as_ref().and_then(|all| all.get(card.system)) else {
            return;
        };
        let (id, asset, point, two_way) = (
            card.id.clone(),
            far.asset.clone(),
            card.point.clone(),
            card.two_way,
        );
        let Some(project) = self.project.clone() else {
            return;
        };
        let Some(own) = linking::asset_of(&project, self.path()) else {
            return;
        };
        let request = Request::Link {
            from: End {
                asset: own,
                body: Some(id),
            },
            to: End { asset, body: point },
            two_way,
        };
        self.change_links(
            vec![request],
            |this, outcome, cx| match outcome {
                Ok(others) => {
                    this.close_card(cx);
                    if others > 0 {
                        this.say(t!("Orrery.Jump.OtherUnsaved").to_string(), cx);
                    }
                }
                Err(why) => {
                    if let Some(Card::Jump(card)) = &mut this.card {
                        card.problem = Some(why);
                        cx.notify();
                    }
                }
            },
            cx,
        );
    }

    /// Takes the link away at this end. The problem list of the other system
    /// then offers to clear the end that is left.
    pub(crate) fn unlink_jump(&mut self, id: BodyId, cx: &mut Context<Self>) {
        if self.refuse_locked(std::slice::from_ref(&id), cx) {
            return;
        }
        let name = self.name_of(std::slice::from_ref(&id));
        let unlink = |system: &mut System, _: &mut Random| set(system, &id, None);
        self.edit(What::Jump, name, unlink, cx);
    }

    /// The part of the inspector about where a point leads.
    pub(crate) fn jump_rows(&self, id: &BodyId, cx: &mut Context<Self>) -> Option<Div> {
        let map = self.map()?.borrow();
        let system = map.system();
        let body = system.body(id).filter(|body| can_link(body))?;
        let faint = cx.theme().muted_foreground;
        let heading = div()
            .font_weight(FontWeight::SEMIBOLD)
            .child(t!("Orrery.Jump.Heading").to_string());
        let choose = |label: String, cx: &mut Context<Self>| {
            Button::new("orrery-jump-choose")
                .label(label)
                .small()
                .outline()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.finish_typing(cx);
                    this.open_jump(cx);
                }))
        };
        let section = v_flex().gap_1().mt_2().child(heading);
        let Some(jump) = &body.jump else {
            let note = div()
                .text_color(faint)
                .child(t!("Orrery.Jump.Nowhere").to_string());
            let button = choose(t!("Orrery.Jump.Choose").to_string(), cx);
            return Some(section.child(note).child(h_flex().child(button)));
        };
        let far = library::peek(&jump.to_system_asset);
        // The other file is read on a thread of its own: look again shortly.
        if far.is_none() && library::is_waiting(&jump.to_system_asset) {
            cx.spawn(async move |this, cx| {
                let pause = std::time::Duration::from_millis(100);
                cx.background_executor().timer(pause).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        let file = Path::new(&jump.to_system_asset).file_stem();
        let file = file.map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        let far_system = far.as_ref().map_or(file, |far| far.name.clone());
        let far_point = far
            .as_ref()
            .and_then(|far| far.body(&jump.to_body))
            .map_or_else(String::new, |body| body.name.clone());
        let to = t!("Orrery.Jump.To", point = far_point, system = far_system).to_string();
        let (asset, to_body) = (jump.to_system_asset.clone(), jump.to_body.clone());
        let go = Button::new("orrery-jump-go")
            .label(t!("Orrery.Jump.Go").to_string())
            .small()
            .outline()
            .on_click(cx.listener(move |_, _, _, _| {
                crate::open::open_map(asset.clone(), Some(to_body.clone()));
            }));
        let body_id = id.clone();
        let unlink = Button::new("orrery-jump-unlink")
            .label(t!("Orrery.Jump.Unlink").to_string())
            .small()
            .ghost()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.unlink_jump(body_id.clone(), cx);
            }));
        let change = choose(t!("Orrery.Jump.Change").to_string(), cx);
        let point = id.clone();
        let play = Button::new("orrery-jump-play")
            .label(t!("Orrery.Jump.Play").to_string())
            .small()
            .outline()
            .tooltip(t!("Orrery.Jump.PlayTip").to_string())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.finish_typing(cx);
                this.play_look(point.clone());
            }));
        Some(
            section
                .child(div().child(to))
                .child(h_flex().gap_1().child(go).child(change).child(unlink))
                .child(h_flex().child(play)),
        )
    }
}

/// A button that opens a menu; `pick` is told which entry was chosen.
fn menu(
    key: &'static str,
    chosen: String,
    entries: Vec<String>,
    pick: fn(&mut JumpCard, usize),
    cx: &mut Context<StarSystemEditor>,
) -> impl IntoElement {
    let view = cx.weak_entity();
    Button::new(key)
        .label(chosen)
        .small()
        .dropdown_caret(true)
        .dropdown_menu_with_anchor(Corner::TopLeft, move |menu, _, _| {
            entries
                .iter()
                .enumerate()
                .fold(menu, |menu, (index, entry)| {
                    let view = view.clone();
                    let item = PopupMenuItem::new(entry.clone());
                    menu.item(item.on_click(move |_, _, cx| {
                        // The tab may be closed by now.
                        let _ = view.update(cx, |this, cx| {
                            if let Some(Card::Jump(card)) = &mut this.card {
                                pick(card, index);
                                card.problem = None;
                            }
                            cx.notify();
                        });
                    }))
                })
        })
}

pub(super) fn card(
    card: &JumpCard,
    system: &System,
    cx: &mut Context<StarSystemEditor>,
) -> AnyElement {
    let name = system.body(&card.id).map_or("", |body| body.name.as_str());
    let heading = t!("Orrery.Jump.CardHeading", name = name).to_string();
    let mut shown = frame(heading, cx);
    match &card.systems {
        None => shown = shown.child(t!("Orrery.Jump.Looking").to_string()),
        Some(systems) => {
            let far = systems.get(card.system);
            let names = systems.iter().map(|far| far.name.clone()).collect();
            let chosen = far.map_or_else(String::new, |far| far.name.clone());
            let pick_system = menu(
                "orrery-jump-system",
                chosen,
                names,
                |card, index| {
                    card.system = index;
                    card.point = None;
                },
                cx,
            );
            let new = t!("Orrery.Jump.MakeOne").to_string();
            let mut points = vec![new.clone()];
            let far_points = far.map(|far| far.points.as_slice()).unwrap_or_default();
            points.extend(far_points.iter().map(|(_, name)| name.clone()));
            let chosen = far_points
                .iter()
                .find(|(id, _)| Some(id) == card.point.as_ref())
                .map_or(new, |(_, name)| name.clone());
            let pick_point = menu(
                "orrery-jump-point",
                chosen,
                points,
                |card, index| {
                    let all = card.systems.as_ref();
                    let far = all.and_then(|all| all.get(card.system));
                    card.point = index
                        .checked_sub(1)
                        .and_then(|i| far?.points.get(i))
                        .map(|(id, _)| id.clone());
                },
                cx,
            );
            let two_way = Button::new("orrery-jump-two-way")
                .label(if card.two_way {
                    t!("Orrery.Jump.Yes").to_string()
                } else {
                    t!("Orrery.Jump.No").to_string()
                })
                .small()
                .outline()
                .on_click(cx.listener(|this, _, _, cx| {
                    if let Some(Card::Jump(card)) = &mut this.card {
                        card.two_way = !card.two_way;
                    }
                    cx.notify();
                }));
            shown = shown
                .child(row(t!("Orrery.Jump.System").to_string(), pick_system, cx))
                .child(row(t!("Orrery.Jump.Point").to_string(), pick_point, cx))
                .child(row(t!("Orrery.Jump.TwoWay").to_string(), two_way, cx));
        }
    }
    if let Some(text) = &card.problem {
        shown = shown.child(problem(text, cx));
    }
    shown
        .child(answers(
            t!("Orrery.Jump.Link").to_string(),
            card.is_ready(),
            StarSystemEditor::accept_jump,
            cx,
        ))
        .into_any_element()
}
