//! "My own look": the model, material or object of the project that a body wears.
//! The files are picked from the engine's own searchable list, with pictures.

use crate::StarSystemEditor;
use editor_task_queue::{TaskDescription, TaskDuration};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use orrery_core::{BodyId, System};
use orrery_design::edits::What;
use orrery_design::fields::{self, Asset, Group, Row, Shown, Value};
use rust_i18n::t;
use std::collections::BTreeMap;
use std::path::PathBuf;
use ui::button::{Button, ButtonVariants as _};
use ui::popover::Popover;
use ui::{h_flex, ActiveTheme as _, IconName, Sizable as _};
use ui_common::asset_picker::{AssetPickedEvent, AssetPicker, AssetQuery};
use ui_common::in_task::InTask as _;

impl StarSystemEditor {
    /// Always in sight, for choosing a model needs none of the numbers.
    pub(super) fn own_page(&mut self, rows: &[Row], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let own: Vec<&Row> = rows
            .iter()
            .filter(|row| row.field.group == Group::Own)
            .collect();
        if own.is_empty() {
            return Vec::new();
        }
        let mut page = vec![self.group(Group::Own, cx).into_any_element()];
        if self.inspector.folded.contains(&Group::Own) {
            return page;
        }
        let has = |key: &str| own.iter().any(|row| row.field.key == key && !row.idle);
        let can_centre = has("move_x");
        let is_built = rows.iter().any(|row| row.field.key == "facing");
        if has("model") {
            let note = div()
                .text_color(cx.theme().muted_foreground)
                .child(if is_built {
                    t!("Orrery.Own.SizeBuilt").to_string()
                } else {
                    t!("Orrery.Own.Size").to_string()
                });
            page.push(note.into_any_element());
        }
        for row in own {
            page.push(self.row(row, cx).into_any_element());
            if row.field.key == "planet" {
                page.extend(self.planet_part(cx));
            }
        }
        if can_centre {
            let centre = Button::new("orrery-own-centre")
                .label(t!("Orrery.Own.Centre").to_string())
                .tooltip(t!("Orrery.Own.CentreTip").to_string())
                .xsmall()
                .on_click(cx.listener(|this, _, _, cx| this.centre_models(cx)));
            page.push(h_flex().child(centre).into_any_element());
        }
        page
    }

    /// Moves the models of the selected bodies so that their middle is the body's.
    fn centre_models(&mut self, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        let ids = self.selected();
        if self.refuse_locked(&ids, cx) {
            return;
        }
        let Some(map) = self.map() else {
            return;
        };
        let models: BTreeMap<BodyId, String> = {
            let map = map.borrow();
            let model = |id: &BodyId| {
                let look = map.system().body(id)?.look.as_ref()?;
                Some((id.clone(), look.mesh_asset.clone()?))
            };
            ids.iter().filter_map(model).collect()
        };
        let task = TaskDescription::new("Read the size of a model", "orrery", TaskDuration::Short);
        // The file is read in the background: a model can be large.
        self.inspector.centring = Some(cx.in_task(
            task,
            move |_| {
                profiling::profile_scope!("Orrery::centre_models");
                let middle = |(id, model): (BodyId, String)| {
                    let middle = orrery_component::models::middle(&model)?;
                    Some((id, (model, middle)))
                };
                let found: BTreeMap<_, _> = models.into_iter().filter_map(middle).collect();
                found
            },
            |this, found, cx| {
                this.inspector.centring = None;
                this.centred(&found, cx);
            },
        ));
    }

    fn centred(&mut self, found: &BTreeMap<BodyId, (String, [f64; 3])>, cx: &mut Context<Self>) {
        let ids: Vec<BodyId> = found.keys().cloned().collect();
        if ids.is_empty() {
            return;
        }
        let name = self.name_for(&ids);
        let centre = |system: &mut System, _: &mut _| {
            for (id, (model, middle)) in found {
                fields::centre(system, id, model, *middle);
            }
        };
        self.edit(What::Centre, name, centre, cx);
        cx.notify();
    }
}

/// The files that fit, wherever in the project they are.
pub(crate) fn queries(kind: Asset) -> Vec<AssetQuery> {
    match kind {
        Asset::Planet => vec![AssetQuery::extension("planet")],
        Asset::Model => vec![AssetQuery::extension("mesh")],
        Asset::Sound => ["wav", "ogg", "mp3", "flac", "sound"]
            .into_iter()
            .map(AssetQuery::extension)
            .collect(),
        Asset::Material => vec![
            AssetQuery::extension("mat"),
            AssetQuery::folder_marker("shader_graph_save.json"),
        ],
        Asset::Object => vec![
            AssetQuery::extension("level"),
            // A class without a graph has only the second.
            AssetQuery::folder_marker("graph_save.json"),
            AssetQuery::folder_marker("class.json"),
        ],
    }
}

/// The names of the files, without their folders.
fn names(paths: &str) -> String {
    let name = |path: &str| {
        let path = path.trim_end_matches(['/', '\\']);
        path.rsplit(['/', '\\']).next().unwrap_or(path).to_owned()
    };
    let paths = paths.lines().map(str::trim).filter(|path| !path.is_empty());
    paths.map(name).collect::<Vec<_>>().join(", ")
}

pub(super) fn picker(
    row: &Row,
    kind: Asset,
    cx: &mut Context<StarSystemEditor>,
) -> impl IntoElement {
    let field = row.field;
    let paths = row.text();
    let label = match row.shown {
        Shown::Mixed => t!("Orrery.Inspector.Mixed").to_string(),
        _ if paths.trim().is_empty() => t!("Orrery.Inspector.Nothing").to_string(),
        _ => names(&paths),
    };
    let has_any = matches!(row.shown, Shown::Mixed) || !paths.trim().is_empty();
    let view = cx.weak_entity();
    let trigger = Button::new(ElementId::Name(format!("orrery-{}", field.key).into()))
        .label(label)
        .small()
        .dropdown_caret(true);
    let list = Popover::<AssetPicker>::new(ElementId::Name(
        format!("orrery-files-{}", field.key).into(),
    ))
    .anchor(Corner::TopRight)
    .trigger(trigger)
    // Only runs when it is opened, so the list is as new as the project.
    .content(move |window, cx| {
        let chosen = paths.lines().next().unwrap_or_default().to_owned();
        let project = engine_state::get_project_path().map(PathBuf::from);
        let picker =
            cx.new(|cx| AssetPicker::new(chosen, Vec::new(), project, queries(kind), window, cx));
        let view = view.clone();
        cx.subscribe(&picker, move |picker, _: &AssetPickedEvent, cx| {
            let path = picker.read(cx).selected_path().to_owned();
            // The tab may be closed by now.
            let _ = view.update(cx, |this, cx| this.choose(field, Value::Text(path), cx));
        })
        .detach();
        picker
    });
    h_flex()
        .gap_1()
        .child(div().min_w_0().child(list))
        .when(has_any, |line| {
            let id = format!("orrery-clear-{}", field.key);
            let clear = Button::new(ElementId::Name(id.into()))
                .icon(IconName::Close)
                .tooltip(t!("Orrery.Own.Clear").to_string())
                .xsmall()
                .ghost()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.choose(field, Value::Text(String::new()), cx);
                }));
            line.child(clear)
        })
}
