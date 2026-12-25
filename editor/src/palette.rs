//! The presets panel: bodies to drag onto the map. The project's own presets are
//! among the shipped ones, first in their group and marked. A right click on one
//! changes or deletes it.

use crate::file::notices::warning;
use crate::library::{self, Own};
use crate::{pictures, StarSystemEditor};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use orrery_core::BodyId;
use orrery_design::presets::{built_in, Group, Preset};
use rust_i18n::t;
use std::sync::Arc;
use ui::button::Button;
use ui::input::TextInput;
use ui::menu::popup_menu::PopupMenu;
use ui::tooltip::Tooltip;
use ui::{h_flex, v_flex, ActiveTheme as _, Sizable as _};

/// How large the picture of a preset is.
const PICTURE: u32 = 26;

fn heading(group: Group) -> String {
    match group {
        Group::Planet => t!("Orrery.Preset.Planets"),
        Group::Moon => t!("Orrery.Preset.Moons"),
        Group::Field => t!("Orrery.Preset.Fields"),
        Group::ManMade => t!("Orrery.Preset.ManMade"),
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
        // Each heading with the project's presets under it and the shipped ones.
        let mut sections: Vec<(String, Vec<&Own>, Vec<&Arc<Preset>>)> = Group::ALL
            .into_iter()
            .map(|group| {
                let presets = built_in().iter().filter(|preset| preset.group == group);
                (heading(group), Vec::new(), presets.collect())
            })
            .collect();
        for own in &self.library.presets {
            let name = own.preset.palette_group.clone();
            let name = name.unwrap_or_else(|| heading(own.preset.group));
            let at = sections
                .iter()
                .position(|(heading, ..)| heading.eq_ignore_ascii_case(name.trim()));
            // A group the project made up.
            let at = at.unwrap_or_else(|| {
                sections.push((name.trim().to_owned(), Vec::new(), Vec::new()));
                sections.len() - 1
            });
            sections[at].1.push(own);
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
        for (heading, ours, shipped) in sections {
            let mut tiles = Vec::new();
            for own in ours.iter().filter(|own| own.preset.matches(&words)) {
                tiles.push(tile(&own.preset, Some(own), cx).into_any_element());
            }
            for preset in shipped.iter().filter(|preset| preset.matches(&words)) {
                tiles.push(tile(preset, None, cx).into_any_element());
            }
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
        let new = Button::new("orrery-new-body")
            .label(t!("Orrery.Preset.New").to_string())
            .small()
            .w_full()
            .on_click(cx.listener(|this, _, window, cx| this.open_new_body(None, window, cx)));
        v_flex()
            .size_full()
            .child(search(&self.preset_search))
            .child(div().flex_none().px_2().pb_1().child(new))
            .child(list)
    }
}

impl StarSystemEditor {
    /// The menu of one of the project's presets.
    fn open_preset_menu(
        &mut self,
        at: Point<Pixels>,
        file: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(own) = self.library.file(&file) else {
            return;
        };
        let preset = own.preset.clone();
        // Only a body of the same kind can take its place.
        let replacement = self.map().and_then(|map| {
            let map = map.borrow();
            let id = map.marks.only_selected()?.clone();
            let body = map.system().body(&id)?;
            (body.kind == preset.body.kind).then(|| (id, body.name.clone()))
        });
        let editor = cx.entity();
        let menu = PopupMenu::build(window, cx, move |mut menu, _, _| {
            let handle = |run: fn(
                &mut StarSystemEditor,
                &str,
                &mut Window,
                &mut Context<StarSystemEditor>,
            )| {
                let (editor, file) = (editor.clone(), file.clone());
                move |window: &mut Window, cx: &mut App| {
                    editor.update(cx, |this, cx| run(this, &file, window, cx));
                }
            };
            menu = menu.menu_handler(
                t!("Orrery.Preset.Change").to_string(),
                handle(|this, file, window, cx| this.open_change_preset(file, window, cx)),
            );
            if let Some((id, name)) = replacement.clone() {
                let (editor, file) = (editor.clone(), file.clone());
                menu = menu.menu_handler(
                    t!("Orrery.Preset.Replace", name = name).to_string(),
                    move |_, cx| {
                        editor.update(cx, |this, cx| this.replace_preset(&file, &id, cx));
                    },
                );
            }
            menu.menu_handler(
                t!("Orrery.Preset.Duplicate").to_string(),
                handle(|this, file, _, cx| {
                    let Some(preset) = this.library.file(file).map(|own| own.preset.clone()) else {
                        return;
                    };
                    this.change_library(
                        String::new(),
                        move |project| library::duplicate(project, &preset),
                        cx,
                    );
                }),
            )
            .separator()
            .menu_handler(
                t!("Orrery.Preset.Delete").to_string(),
                handle(|this, file, window, cx| this.open_delete_preset(file, window, cx)),
            )
        });
        self.show_menu(at, menu, window, cx);
    }

    /// The menu of a preset that comes with Orrery.
    fn open_shipped_menu(
        &mut self,
        at: Point<Pixels>,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = cx.entity();
        let menu = PopupMenu::build(window, cx, move |menu, _, _| {
            let (editor, name) = (editor.clone(), name.clone());
            menu.menu_handler(
                t!("Orrery.Preset.MakeOwn").to_string(),
                move |window, cx| {
                    editor.update(cx, |this, cx| this.open_new_body(Some(&name), window, cx));
                },
            )
        });
        self.show_menu(at, menu, window, cx);
    }

    /// Makes the preset in `file` like the body `id`, under its old name.
    fn replace_preset(&mut self, file: &str, id: &BodyId, cx: &mut Context<Self>) {
        let (Some(own), Some(map)) = (self.library.file(file), self.map()) else {
            return;
        };
        let old = &own.preset;
        // A family stays one, and a single body does not become one unasked.
        let family = !old.others.is_empty();
        let map = map.borrow();
        let Some(mut preset) = Preset::of(map.system(), id, &old.name, &old.description, family)
        else {
            return;
        };
        preset.palette_group.clone_from(&old.palette_group);
        drop(map);
        let done = t!("Orrery.Preset.Replaced", name = preset.name).to_string();
        let file = file.to_owned();
        self.change_library(
            done,
            move |project| library::write(project, &preset, Some(&file)).map(|_| ()),
            cx,
        );
    }
}

fn tile(
    preset: &Arc<Preset>,
    own: Option<&Own>,
    cx: &mut Context<StarSystemEditor>,
) -> impl IntoElement {
    let picture = pictures::of_body(&preset.name, &preset.body, PICTURE);
    let about = if preset.description.is_empty() {
        &preset.name
    } else {
        &preset.description
    };
    let mut tip = t!("Orrery.Preset.Tip", about = about).to_string();
    let others = preset.others.len();
    if others > 0 {
        tip = format!("{tip}\n{}", t!("Orrery.Preset.With", count = others));
    }
    let missing = own
        .map(|own| own.missing.join(", "))
        .filter(|list| !list.is_empty());
    if let Some(missing) = &missing {
        tip = format!("{tip}\n{}", t!("Orrery.Preset.Missing", files = missing));
    }
    if own.is_some() {
        tip = format!("{tip}\n{}", t!("Orrery.Preset.Menu"));
    }
    let name = if others > 0 {
        format!("{} +{others}", preset.name)
    } else {
        preset.name.clone()
    };
    let (mark, warn) = (cx.theme().primary, cx.theme().warning);
    let file = own.map(|own| own.file.clone());
    let id = match &file {
        Some(file) => ElementId::Name(format!("orrery-own-{file}").into()),
        None => ElementId::Name(preset.name.clone().into()),
    };
    let hover = cx.theme().accent;
    let taken = preset.clone();
    h_flex()
        .id(id)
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
        .when(file.is_none(), |tile| {
            // A shipped one can be the start of an own one.
            let name = preset.name.clone();
            tile.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_shipped_menu(event.position, name.clone(), window, cx);
                }),
            )
        })
        .when_some(file, |tile, file| {
            tile.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_preset_menu(event.position, file.clone(), window, cx);
                }),
            )
        })
        .children(picture)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .truncate()
                .when(missing.is_some(), |name| name.text_color(warn))
                .child(name),
        )
        // The project's own.
        .when(own.is_some(), |tile| {
            tile.child(div().flex_none().size_1p5().rounded_full().bg(mark))
        })
}
