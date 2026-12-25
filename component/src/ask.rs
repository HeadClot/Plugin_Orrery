//! What game code can ask about a solar system in the level. The editor's map
//! works out places with the same functions of `orrery_core`.

use std::sync::Arc;

use glam::DVec3;
use orrery_core::constants::SECONDS_PER_DAY;
use orrery_core::{Body, OwnValue, System};
use pulsar_scene_model::attachments::enabled_components_of;
use pulsar_scene_model::hierarchy_transform::world_matrix_of;
use pulsar_scenedb::{Entity, World};

use crate::{library, sync, wanted, StarSystemComponent};

/// A solar system in the level, ready to be asked.
pub struct StarSystem {
    system: Arc<System>,
    origin_body: String,
    /// The object it is on.
    owner: Entity,
    component: Entity,
    /// How the level was turned when this was asked for.
    turn: wanted::Choices,
}

impl StarSystem {
    /// The solar system on `object`. `None` when it has none, or the file cannot
    /// be read. The first question may read the file on the spot.
    pub fn on(world: &World, object: Entity) -> Option<Self> {
        let (component, chosen) = enabled_components_of::<StarSystemComponent>(world, object)
            .into_iter()
            .find(|(_, chosen)| !chosen.system_asset.is_empty())?;
        let turn = sync::turning(world, component, chosen);
        Some(Self {
            turn,
            system: library::now(&chosen.system_asset)?,
            origin_body: chosen.origin_body.clone(),
            owner: object,
            component,
        })
    }

    /// The solar system of one component, without looking for it on an object.
    pub(crate) fn of(world: &World, owner: Entity, component: Entity) -> Option<Self> {
        let chosen = world.get::<StarSystemComponent>(component)?;
        Some(Self {
            turn: sync::turning(world, component, chosen),
            system: library::now(&chosen.system_asset)?,
            origin_body: chosen.origin_body.clone(),
            owner,
            component,
        })
    }

    pub(crate) fn component(&self) -> Entity {
        self.component
    }

    /// Everything in the file.
    pub fn system(&self) -> &System {
        &self.system
    }

    /// A body by its id or its name. Names can change and need not be unique;
    /// ids never change.
    pub fn body(&self, name: &str) -> Option<&Body> {
        wanted::find(&self.system, name)
    }

    /// The body in the middle, with everything else placed around it.
    pub fn origin(&self) -> Option<&Body> {
        wanted::origin(&self.system, &self.origin_body)
    }

    /// Metres from the body in the middle to `body`, `days` after time zero.
    pub fn position_m(&self, body: &Body, days: f64) -> Option<DVec3> {
        let origin = self.origin()?;
        let place = self.system.game_position_m(&body.id, &origin.id, days)?;
        let turn = wanted::Choices {
            days,
            ..self.turn.clone()
        };
        let carried = |body| wanted::carried_m(&self.system, &turn, None, body);
        Some(place + carried(body) - carried(origin))
    }

    /// How many days after time zero it is in the level now.
    pub fn days(&self, world: &World) -> f64 {
        sync::days(world, self.component)
    }

    /// How many seconds the game has run. Structures that turn by themselves go by
    /// this.
    pub fn seconds(&self, world: &World) -> f64 {
        sync::seconds(world, self.component)
    }

    /// Which way the front of a structure points in the level now, one long.
    pub fn front(&self, world: &World, body: &Body) -> Option<DVec3> {
        let mut turn = self
            .system
            .facing(body, self.days(world), self.seconds(world));
        if let Some(planet) = self.system.stands_on(body) {
            turn = wanted::planet_turn(&self.system, &self.turn, planet) * turn;
        }
        let front = world_matrix_of(world, self.owner)?.transform_vector3(turn * DVec3::NEG_Z);
        front.try_normalize()
    }

    /// The same as a place in the level, wherever the solar system stands.
    pub fn world_position_m(&self, world: &World, body: &Body, days: f64) -> Option<DVec3> {
        let place = self.position_m(body, days)?;
        Some(world_matrix_of(world, self.owner)?.transform_point3(place))
    }

    /// How fast `body` moves past the body in the middle, in metres per second
    /// of the system's own time, in the game's distances.
    pub fn velocity_m_s(&self, body: &Body, days: f64) -> Option<DVec3> {
        let origin = &self.origin()?.id;
        let seen = self.system.state_seen_from(&body.id, origin, days)?;
        Some(seen.velocity_km_s * (self.system.distance_scale * 1000.0))
    }

    /// The body that `body` goes round.
    pub fn parent(&self, body: &Body) -> Option<&Body> {
        self.system.body(body.parent.as_ref()?)
    }

    /// The object of `body` in the level, once it is there.
    pub fn object(&self, world: &World, body: &Body) -> Option<Entity> {
        sync::objects_of(world, self.component).remove(&body.id)
    }

    /// A number of `body` by name, or `None` if it has no such number. Sizes
    /// are the real ones; those starting with `game_` are as in the level.
    pub fn number(&self, body: &Body, name: &str) -> Option<f64> {
        let has_orbit = body.orbit.is_some();
        match name.trim() {
            "radius_km" => body.radius_km,
            "game_radius_m" => self.system.game_radius_km(body).map(|km| km * 1000.0),
            "mass_kg" => Some(self.system.mass_kg(body)),
            "gravity_g" => body.surface_gravity_g(),
            "orbit_days" => has_orbit.then(|| self.system.orbit_time_days(body)),
            "distance_km" => body.orbit.as_ref().map(|orbit| orbit.average_distance_km),
            "day_seconds" => {
                let spin = body.spin.as_ref()?;
                let orbit = || self.system.orbit_time_days(body) * SECONDS_PER_DAY;
                Some(if spin.tidally_locked {
                    orbit()
                } else {
                    spin.day_hours * 3600.0
                })
            }
            "axial_tilt_deg" => body.spin.as_ref().map(|spin| spin.axial_tilt_deg),
            "longest_side_m" => body.structure.as_ref()?.longest_side_m,
            "pressure_bar" => body.surface.as_ref().map(|surface| surface.pressure_bar),
            "temperature_k" => body.star.as_ref().map(|star| star.temperature_k),
            "brightness_suns" => body.star.as_ref().map(|star| star.brightness_suns),
            _ => None,
        }
    }

    /// A value of the designer's own, or `None` if the body does not have it.
    pub fn own<'a>(&self, body: &'a Body, name: &str) -> Option<&'a OwnValue> {
        body.values.get(name.trim())
    }

    /// Puts `body` of the solar system on `object` in the middle, and everything
    /// else around it. The level follows in the next frame. Returns whether there
    /// is such a body.
    pub fn center_on(world: &mut World, object: Entity, body: &str) -> bool {
        let Some((component, id)) = Self::on(world, object).and_then(|star_system| {
            let id = star_system.body(body)?.id.as_str().to_owned();
            Some((star_system.component, id))
        }) else {
            return false;
        };
        match world.get_mut::<StarSystemComponent>(component) {
            Some(mut chosen) => {
                chosen.origin_body = id;
                true
            }
            None => false,
        }
    }
}
