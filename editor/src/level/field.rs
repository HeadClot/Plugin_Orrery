//! The system's file in the inspector: the usual file picker, with a button below
//! it that opens the map.

use crate::open;
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use orrery_component::component::StarSystemPath;
use orrery_component::{library, wanted, StarSystemComponent};
use pulsar_reflection::{
    erase_property_editor_fn_ptr, inventory, prims, BoundPropertyEditor, PropertyEditorArgs,
    PropertyEditorFactory, UiPropertyEditorHint,
};
use pulsar_scene_model::attachments::enabled_components;
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::{ActiveTheme as _, Sizable as _};
use ui_common::asset_path_editor::asset_path_editor;
use ui_level_editor::ai_sessions::open_editors;

/// Ground that moves faster than this, in metres a second, is hard to land on.
const HARD_TO_LAND: f64 = 1000.0;

/// How fast the ground moves where the level shows `file` with planets that turn:
/// of the body in the middle, or else of the fastest one.
fn ground_speed(file: &str) -> Option<(String, f64)> {
    for level in open_editors() {
        // Never wait here: this is asked while drawing.
        let Some(state) = level.try_read() else {
            continue;
        };
        let world = state.scene.world();
        let chosen = enabled_components::<StarSystemComponent>(&world)
            .map(|(_, _, chosen)| chosen)
            .find(|chosen| chosen.planets_turn && &*chosen.system_asset == file);
        let Some(chosen) = chosen else {
            continue;
        };
        let system = library::peek(file)?;
        let hours = f64::from(chosen.turn_hours_per_second);
        let speed = |body: &orrery_core::Body| {
            let speed = system.ground_speed_m_s(body, hours)?;
            Some((body.name.clone(), speed))
        };
        let middle = wanted::origin(&system, &chosen.origin_body).and_then(speed);
        return middle.or_else(|| {
            let grounds = system.bodies.values().filter(|body| body.kind.has_ground());
            grounds
                .filter_map(speed)
                .max_by(|one, other| one.1.total_cmp(&other.1))
        });
    }
    None
}

/// "465 m/s" or "17 km/s".
fn pace(metres: f64) -> String {
    if metres < 1000.0 {
        format!("{metres:.0} m/s")
    } else {
        format!("{:.1} km/s", metres / 1000.0)
    }
}

struct SystemField {
    id: SharedString,
    file: String,
    /// The file picker.
    picker: AnyView,
}

impl Render for SystemField {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let file = self.file.clone();
        let button = Button::new(self.id.clone())
            .label(t!("Orrery.Level.Open").to_string())
            .tooltip(t!("Orrery.Level.OpenTip").to_string())
            .small()
            .primary()
            .on_click(move |_, _, _| open::open_map(file.clone(), None));
        let moving = ground_speed(&self.file).map(|(name, speed)| {
            let theme = cx.theme();
            let color = if speed > HARD_TO_LAND {
                theme.warning
            } else {
                theme.muted_foreground
            };
            let text = t!("Orrery.Level.GroundSpeed", name = name, speed = pace(speed));
            div().text_color(color).child(text.to_string())
        });
        div()
            .flex()
            .flex_col()
            .gap_1()
            .pb_1()
            .w_full()
            .child(self.picker.clone())
            .when(!self.file.is_empty(), |field| {
                field.child(prims::style::property_row(
                    &t!("Orrery.Panel.Map"),
                    button,
                    cx,
                ))
            })
            .children(moving)
    }
}

fn system_field(
    args: &PropertyEditorArgs<'_>,
    window: &mut Window,
    cx: &mut App,
) -> BoundPropertyEditor {
    let empty = "No solar system";
    let picker =
        asset_path_editor::<StarSystemPath>(args, empty, StarSystemPath::EXTENSIONS, window, cx);
    let file = args.current_value.downcast_ref::<StarSystemPath>();
    let field = SystemField {
        id: format!("orrery-open-{}-{}", args.id_prefix, args.prop_name).into(),
        file: file.map(|file| file.to_string()).unwrap_or_default(),
        picker: picker.view.clone(),
    };
    let field = cx.new(|_| field);
    BoundPropertyEditor::new(
        field,
        move |field: &mut SystemField, file: &StarSystemPath, window, cx| {
            (picker.set_value)(file, window, cx);
            if field.file != **file {
                field.file = file.to_string();
                cx.notify();
            }
        },
    )
}

inventory::submit! {
    UiPropertyEditorHint {
        type_id: std::any::TypeId::of::<StarSystemPath>(),
        fn_ptr: erase_property_editor_fn_ptr(system_field as PropertyEditorFactory),
    }
}
