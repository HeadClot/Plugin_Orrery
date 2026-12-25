//! The system's file in the inspector: the usual file picker, with a button below
//! it that opens the map.

use crate::open;
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use orrery_component::component::StarSystemPath;
use pulsar_reflection::{
    erase_property_editor_fn_ptr, inventory, prims, BoundPropertyEditor, PropertyEditorArgs,
    PropertyEditorFactory, UiPropertyEditorHint,
};
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::Sizable as _;
use ui_common::asset_path_editor::asset_path_editor;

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
