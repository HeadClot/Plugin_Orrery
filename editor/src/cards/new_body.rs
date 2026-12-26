//! "New custom body": a preset of the project's own from a few answers. Only the
//! name must be there. Everything else is changed in the inspector, once one of
//! them is on the map.

use super::{field, frame, problem, row, Card};
use crate::inspector::own::queries;
use crate::{library, pictures, StarSystemEditor};
use editor_task_queue::{TaskContext, TaskDescription, TaskDuration};
use engine_fs::virtual_fs;
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use orrery_core::{Kind, OwnLook};
use orrery_design::fields::Asset;
use orrery_design::presets::{built_in, Group, Preset};
use rust_i18n::t;
use std::path::PathBuf;
use std::sync::Arc;
use ui::button::{Button, ButtonVariants as _};
use ui::input::InputState;
use ui::popover::Popover;
use ui::{h_flex, v_flex, ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _};
use ui_common::asset_picker::{AssetPickedEvent, AssetPicker};
use ui_common::in_task::InTask as _;

/// How large the picture of a starting preset is.
const PICTURE: u32 = 22;

pub(crate) struct NewBodyCard {
    man_made: bool,
    name: Entity<InputState>,
    /// The shipped preset it starts from.
    from: String,
    /// A model, material, class or level of the project. Empty keeps the look.
    look: String,
    problem: Option<String>,
    saving: Option<Task<()>>,
}

impl NewBodyCard {
    pub fn is_ready(&self) -> bool {
        self.saving.is_none()
    }
}

/// Where a preset starts when nothing was said.
fn first(man_made: bool) -> &'static str {
    if man_made {
        "Orbital station"
    } else {
        "Rocky moon"
    }
}

/// The shipped presets one of the two sorts can start from.
fn starts(man_made: bool) -> impl Iterator<Item = &'static Arc<Preset>> {
    built_in().iter().filter(move |preset| {
        let natural = matches!(preset.group, Group::Planet | Group::Moon)
            || matches!(preset.body.kind, Kind::Asteroid | Kind::Comet);
        if man_made {
            preset.group == Group::ManMade
        } else {
            natural
        }
    })
}

/// `assets/yard/cargo_dock.mesh` as `Cargo dock`.
fn name_of(path: &str) -> String {
    let file = path.trim_end_matches(['/', '\\']);
    let file = file.rsplit(['/', '\\']).next().unwrap_or(file);
    let stem = file.split('.').next().unwrap_or(file);
    let mut words = stem.replace('_', " ").trim().to_owned();
    if let Some(first) = words.get(..1) {
        let first = first.to_uppercase();
        words.replace_range(..1, &first);
    }
    words.chars().take(40).collect()
}

/// The preset the card describes.
fn made(from: &str, name: &str, look: &str) -> Option<Preset> {
    let start = built_in().iter().find(|preset| preset.name == from)?;
    let mut preset = Preset::clone(start);
    preset.name = name.to_owned();
    preset.description = t!("Orrery.NewBody.From", name = from).to_string();
    preset.body.name = name.to_owned();
    preset.body.type_name = (preset.group == Group::ManMade).then(|| name.to_owned());
    if look.is_empty() {
        return Some(preset);
    }
    let lower = look.to_ascii_lowercase();
    let own = preset.body.look.get_or_insert_with(OwnLook::default);
    let folder_of = |marker: &str| {
        let project = engine_state::get_project_path().map(PathBuf::from);
        let file = project.map(|project| project.join(look).join(marker));
        file.is_some_and(|file| matches!(virtual_fs::exists(&file), Ok(true)))
    };
    if lower.ends_with(".mesh") {
        own.mesh_asset = Some(look.to_owned());
        // It is as long as it was made.
        if let Some(structure) = &mut preset.body.structure {
            structure.longest_side_m = None;
        }
    } else if lower.ends_with(".planet") {
        own.planet_asset = Some(look.to_owned());
    } else if lower.ends_with(".mat") || folder_of("shader_graph_save.json") {
        own.material_assets = vec![look.to_owned()];
    } else {
        preset.body.content = Some(look.to_owned());
    }
    Some(preset)
}

impl StarSystemEditor {
    /// The card for a new preset, started from the shipped one called `from`.
    pub(crate) fn open_new_body(
        &mut self,
        from: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_card(cx);
        if self.project.is_none() {
            self.say(t!("Orrery.SavePreset.NoProject").to_string(), cx);
            return;
        }
        let man_made = from.is_none_or(|from| starts(true).any(|preset| preset.name == from));
        let from = from.unwrap_or_else(|| first(man_made)).to_owned();
        let name = cx.new(|cx| InputState::new(window, cx));
        name.update(cx, |name, cx| name.focus(window, cx));
        self.card = Some(Card::NewBody(NewBodyCard {
            man_made,
            name,
            from,
            look: String::new(),
            problem: None,
            saving: None,
        }));
        cx.notify();
    }

    fn new_body(&mut self, change: impl FnOnce(&mut NewBodyCard), cx: &mut Context<Self>) {
        if let Some(Card::NewBody(card)) = &mut self.card {
            change(card);
            cx.notify();
        }
    }

    /// Takes a picked file. It names the body if nothing has yet.
    fn new_body_look(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Card::NewBody(card)) = &mut self.card else {
            return;
        };
        if card.name.read(cx).value().trim().is_empty() {
            let name = name_of(&path);
            card.name
                .update(cx, |input, cx| input.set_value(name, window, cx));
        }
        card.look = path;
        cx.notify();
    }

    /// Writes the preset, and with `place` puts one on the map too.
    pub(super) fn accept_new_body(&mut self, place: bool, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        let Some(Card::NewBody(card)) = &mut self.card else {
            return;
        };
        let name = card.name.read(cx).value().trim().to_owned();
        let preset = made(&card.from, &name, &card.look);
        let (false, Some(preset)) = (name.is_empty(), preset) else {
            card.problem = Some(t!("Orrery.SavePreset.NoName").to_string());
            cx.notify();
            return;
        };
        let written = preset.clone();
        let work = move |_: &TaskContext| {
            let done = library::write(&project, &written, None)?;
            Ok::<_, String>((done, library::read(Some(&project))))
        };
        let task = TaskDescription::new("Save preset", "orrery", TaskDuration::Short);
        card.saving = Some(cx.in_task(task, work, move |this, done, cx| {
            let problem = match done {
                Ok((true, library)) => {
                    this.library = library;
                    this.close_card(cx);
                    this.say(t!("Orrery.SavePreset.Done", name = name).to_string(), cx);
                    if place {
                        this.add_preset(&preset, cx);
                    }
                    return;
                }
                Ok((false, _)) => t!("Orrery.SavePreset.Exists").to_string(),
                Err(why) => t!("Orrery.SavePreset.Problem", why = why).to_string(),
            };
            if let Some(Card::NewBody(card)) = &mut this.card {
                card.problem = Some(problem);
                card.saving = None;
            }
            cx.notify();
        }));
        cx.notify();
    }
}

/// The button that opens the list of the project's files.
fn look_picker(card: &NewBodyCard, cx: &mut Context<StarSystemEditor>) -> Div {
    let label = if card.look.is_empty() {
        t!("Orrery.NewBody.BuiltIn").to_string()
    } else {
        name_of(&card.look)
    };
    let man_made = card.man_made;
    let chosen = card.look.clone();
    let view = cx.weak_entity();
    let trigger = Button::new("orrery-new-look")
        .label(label)
        .small()
        .dropdown_caret(true);
    let list = Popover::<AssetPicker>::new("orrery-new-look-files")
        .anchor(Corner::TopRight)
        .trigger(trigger)
        // Only runs when it is opened, so the list is as new as the project.
        .content(move |window, cx| {
            let project = engine_state::get_project_path().map(PathBuf::from);
            let mut kinds = queries(Asset::Model);
            kinds.extend(queries(Asset::Object));
            // A structure has materials of its own in its model.
            if !man_made {
                kinds.extend(queries(Asset::Planet));
                kinds.extend(queries(Asset::Material));
            }
            let chosen = chosen.clone();
            let picker =
                cx.new(|cx| AssetPicker::new(chosen, Vec::new(), project, kinds, window, cx));
            let view = view.clone();
            // The name field needs the window, which the event does not bring.
            let at = window.window_handle();
            cx.subscribe(&picker, move |picker, _: &AssetPickedEvent, cx| {
                let path = picker.read(cx).selected_path().to_owned();
                let view = view.clone();
                cx.defer(move |cx| {
                    let _ = at.update(cx, |_, window, cx| {
                        // The tab may be closed by now.
                        let _ = view.update(cx, |this, cx| this.new_body_look(path, window, cx));
                    });
                });
            })
            .detach();
            picker
        });
    let line = h_flex().gap_1().child(div().min_w_0().child(list));
    line.when(!card.look.is_empty(), |line| {
        line.child(
            Button::new("orrery-new-look-clear")
                .label(t!("Orrery.NewBody.Clear").to_string())
                .xsmall()
                .ghost()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.new_body(|card| card.look.clear(), cx);
                })),
        )
    })
}

pub(super) fn card(card: &NewBodyCard, cx: &mut Context<StarSystemEditor>) -> AnyElement {
    let sort = |man_made: bool, label: String, cx: &mut Context<StarSystemEditor>| {
        Button::new(("orrery-new-sort", usize::from(man_made)))
            .label(label)
            .small()
            .selected(card.man_made == man_made)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.new_body(
                    |card| {
                        if card.man_made != man_made {
                            card.man_made = man_made;
                            card.from = first(man_made).to_owned();
                        }
                    },
                    cx,
                );
            }))
    };
    let sorts = h_flex()
        .gap_1()
        .child(sort(true, t!("Orrery.NewBody.ManMade").to_string(), cx))
        .child(sort(false, t!("Orrery.NewBody.Natural").to_string(), cx));
    let (hover, chosen) = (cx.theme().accent, cx.theme().primary);
    let tiles: Vec<_> = starts(card.man_made)
        .map(|preset| {
            let name = preset.name.clone();
            h_flex()
                .id(ElementId::Name(format!("orrery-new-{name}").into()))
                .w(relative(0.49))
                .p_0p5()
                .gap_1()
                .rounded_md()
                .border_1()
                .border_color(transparent_black())
                .when(card.from == name, |tile| tile.border_color(chosen))
                .cursor_pointer()
                .hover(move |style| style.bg(hover))
                .children(pictures::of_body(&preset.name, &preset.body, PICTURE))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(preset.name.clone()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let name = name.clone();
                    this.new_body(|card| card.from = name, cx);
                }))
        })
        .collect();
    let faint = cx.theme().muted_foreground;
    let ready = card.is_ready();
    let mut content = frame(t!("Orrery.NewBody.Heading").to_string(), cx)
        .child(sorts)
        .child(row(
            t!("Orrery.SavePreset.Name").to_string(),
            field(&card.name),
            cx,
        ))
        .child(row(
            t!("Orrery.NewBody.Look").to_string(),
            look_picker(card, cx),
            cx,
        ))
        .child(
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_color(faint)
                        .child(t!("Orrery.NewBody.StartsAs").to_string()),
                )
                .child(h_flex().flex_wrap().gap_0p5().children(tiles)),
        )
        .child(
            div()
                .text_color(faint)
                .child(t!("Orrery.NewBody.Later").to_string()),
        );
    if let Some(text) = &card.problem {
        content = content.child(problem(text, cx));
    }
    let answer =
        |id: &'static str, label: String, place: bool, cx: &mut Context<StarSystemEditor>| {
            Button::new(id)
                .label(label)
                .small()
                .disabled(!ready)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.accept_new_body(place, cx);
                    window.focus(&this.focus, cx);
                }))
        };
    content
        .child(
            h_flex()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("orrery-new-cancel")
                        .label(t!("Orrery.Card.Cancel").to_string())
                        .small()
                        .ghost()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.close_card(cx);
                            window.focus(&this.focus, cx);
                        })),
                )
                .child(answer(
                    "orrery-new-create",
                    t!("Orrery.NewBody.Create").to_string(),
                    false,
                    cx,
                ))
                .child(
                    answer(
                        "orrery-new-place",
                        t!("Orrery.NewBody.CreatePlace").to_string(),
                        true,
                        cx,
                    )
                    .primary(),
                ),
        )
        .into_any_element()
}
