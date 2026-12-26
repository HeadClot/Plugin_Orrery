//! The planet file of a body: its picture, and the ways to make one, change it and
//! let the stars decide how warm it is. All of it needs the plugin that makes
//! planets, and is left out without it.

use crate::gaea::{self, New};
use crate::{open, StarSystemEditor};
use editor_task_queue::{TaskDescription, TaskDuration};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use orrery_component::library;
use orrery_core::{BodyId, System};
use orrery_design::fields::{self, Typed, Value};
use orrery_design::planets;
use rust_i18n::t;
use std::path::PathBuf;
use std::sync::Arc;
use ui::button::Button;
use ui::{h_flex, v_flex, ActiveTheme as _, Disableable as _, Sizable as _};
use ui_common::in_task::InTask as _;

const SIDE: Pixels = px(88.0);

/// What is remembered about the planet file of the selected body.
#[derive(Default)]
pub(super) struct Planet {
    /// The file whose picture was asked for last.
    asset: String,
    /// It may have changed since.
    is_old: bool,
    /// The file that `picture` shows.
    pictured: String,
    picture: Option<Arc<RenderImage>>,
    drawing: Option<Task<()>>,
    making: Option<Task<()>>,
}

/// The selected body and its planet file, if it can have one.
struct Chosen {
    id: BodyId,
    asset: Option<String>,
    mean_c: Option<f64>,
}

impl StarSystemEditor {
    fn chosen_planet(&self) -> Option<Chosen> {
        let [id] = &self.selected()[..] else {
            return None;
        };
        let map = self.map()?.borrow();
        let body = map.system().body(id)?;
        let can_have_one = body.kind.can_have_ground() && !body.has_content();
        can_have_one.then(|| Chosen {
            id: id.clone(),
            asset: planets::planet_of(body).map(str::to_owned),
            mean_c: planets::mean_c(map.system(), id),
        })
    }

    pub(super) fn planet_part(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let chosen = self.chosen_planet().filter(|_| gaea::is_there())?;
        let is_making = self.inspector.planet.making.is_some();
        let new = Button::new("orrery-planet-new")
            .label(t!("Orrery.Planet.New").to_string())
            .tooltip(t!("Orrery.Planet.NewTip").to_string())
            .xsmall()
            .disabled(is_making)
            .on_click(cx.listener(|this, _, _, cx| this.make_planet(cx)));
        let Some(asset) = chosen.asset else {
            return Some(h_flex().child(new).into_any_element());
        };
        self.draw_planet(&asset, cx);
        let file = asset.clone();
        let edit = Button::new("orrery-planet-edit")
            .label(t!("Orrery.Planet.Edit").to_string())
            .tooltip(t!("Orrery.Planet.EditTip").to_string())
            .xsmall()
            .on_click(move |_, _, _| {
                let file = file.clone();
                open::on_a_thread(move || open::show_tab(&library::path_of(&file)));
            });
        let climate = chosen.mean_c.map(|mean| {
            let mean = mean.round();
            let tip = t!("Orrery.Planet.ClimateTip", warm = format!("{mean} °C"));
            Button::new("orrery-planet-climate")
                .label(t!("Orrery.Planet.Climate").to_string())
                .tooltip(tip.to_string())
                .xsmall()
                .on_click(move |_, _, _| take_climate(asset.clone(), mean))
        });
        // Another planet's picture is not shown while this one's is made.
        let planet = &self.inspector.planet;
        let picture = planet.picture.clone();
        let picture = picture.filter(|_| planet.pictured == planet.asset);
        let picture = div()
            .size(SIDE)
            .flex_none()
            .rounded(cx.theme().radius)
            .bg(cx.theme().muted)
            .when_some(picture, |frame, picture| {
                frame.child(img(picture).size_full())
            });
        let buttons = v_flex()
            .gap_1()
            .items_start()
            .child(edit)
            .children(climate)
            .child(new);
        let part = h_flex().gap_2().py_1().child(picture).child(buttons);
        Some(part.into_any_element())
    }

    /// The file may have changed since its picture was made.
    pub(crate) fn forget_planet_picture(&mut self) {
        self.inspector.planet.is_old = true;
    }

    /// Gets the picture the content browser shows, unless it is there.
    fn draw_planet(&mut self, asset: &str, cx: &mut Context<Self>) {
        let planet = &mut self.inspector.planet;
        if planet.asset == asset && !planet.is_old {
            return;
        }
        planet.is_old = false;
        asset.clone_into(&mut planet.asset);
        let (asset, project) = (asset.to_owned(), self.project.clone());
        planet.drawing = Some(cx.spawn(async move |this, cx| {
            // Finding the file looks on the disk.
            let path = smol::unblock(move || library::path_of(&asset)).await;
            let picture = picture_of(path, project.unwrap_or_default()).await;
            // The tab may be closed by now.
            let _ = this.update(cx, |this, cx| {
                this.show_planet_picture(picture, cx);
                let planet = &mut this.inspector.planet;
                planet.pictured.clone_from(&planet.asset);
                this.inspector.planet.drawing = None;
                cx.notify();
            });
        }));
    }

    fn show_planet_picture(&mut self, new: Option<Arc<RenderImage>>, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.inspector.planet.picture, new);
        // The window keeps a picture until it is told.
        if let Some(old) = old {
            cx.drop_image(old, None);
        }
    }

    /// Makes a planet file that suits the selected body, and dresses it in that.
    fn make_planet(&mut self, cx: &mut Context<Self>) {
        self.finish_typing(cx);
        let Some(Chosen { id, asset: old, .. }) = self.chosen_planet() else {
            return;
        };
        if self.refuse_locked(std::slice::from_ref(&id), cx) {
            return;
        }
        let new = self.map().and_then(|map| {
            let map = map.borrow();
            let body = map.system().body(&id)?;
            Some(New {
                file: planets::file_name(body),
                name: body.name.clone(),
                start: planets::start_for(body),
                seed: planets::seed_for(map.system(), body),
                radius_km: map.system().game_radius_km(body)?,
            })
        });
        let Some(new) = new else { return };
        let task = TaskDescription::new("Make a planet", "orrery", TaskDuration::Short);
        self.inspector.planet.making = Some(cx.in_task(
            task,
            move |_| gaea::create(&new),
            move |this, made, cx| {
                this.inspector.planet.making = None;
                match made {
                    Ok(asset) => this.wear_planet(&id, old.as_deref(), asset, cx),
                    Err(why) => this.say(why, cx),
                }
                cx.notify();
            },
        ));
    }

    /// Dresses a body in a new planet, unless somebody did something else with it
    /// while the file was made.
    fn wear_planet(
        &mut self,
        id: &BodyId,
        old: Option<&str>,
        asset: String,
        cx: &mut Context<Self>,
    ) {
        let is_as_before = self.held.is_none()
            && self.map().is_some_and(|map| {
                let map = map.borrow();
                let body = map.system().body(id);
                body.is_some_and(|body| !body.locked && planets::planet_of(body) == old)
            });
        if !is_as_before {
            self.say(t!("Orrery.Planet.OnlyMade", file = asset).to_string(), cx);
            return;
        }
        let ids = std::slice::from_ref(id);
        let name = self.name_for(ids);
        let said = t!("Orrery.Planet.Made", file = asset, name = name).to_string();
        let write = |system: &mut System, _: &mut _| {
            // The file has land of its own already.
            for (key, value) in [
                ("planet", Value::Text(asset)),
                ("planet_seed", Value::Number(0.0)),
            ] {
                let Some(field) = fields::named(key) else {
                    continue;
                };
                fields::write(system, ids, field, &Typed::Value(value))?;
            }
            Ok::<(), fields::Problem>(())
        };
        let what = orrery_design::edits::What::Value("planet");
        if let Some(Ok(())) = self.edit(what, name, write, cx) {
            self.say(said, cx);
        }
    }
}

fn take_climate(asset: String, mean_c: f64) {
    open::on_a_thread(move || {
        gaea::set_mean_c(&asset, mean_c)?;
        let warm = format!("{mean_c} °C");
        open::tell(t!("Orrery.Planet.ClimateTaken", warm = warm).to_string());
        Ok(())
    });
}

async fn picture_of(path: PathBuf, project: PathBuf) -> Option<Arc<RenderImage>> {
    let (send, wait) = smol::channel::bounded(1);
    ui_common::asset_thumbnails::register_thumbnail_renderers();
    ui_common::thumbnails::service().request(path, project, move |picture| {
        // Nobody waits any more when the tab was closed.
        let _ = send.try_send(picture);
    });
    let picture = wait.recv().await.ok()??;
    let frame = image::Frame::new((*picture).clone());
    Some(Arc::new(RenderImage::new(vec![frame])))
}
