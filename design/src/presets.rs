//! Ready-made bodies to drag onto the map. They are data, not code: the ones that
//! come with the tool are in `presets/built_in.json`.

use crate::edits::room;
use orrery_core::orbit::wrap_degrees;
use orrery_core::{Body, BodyId, System};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::sync::OnceLock;

/// Where a preset is in the list, most used first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Planet,
    Moon,
    Field,
    Small,
    Star,
}

impl Group {
    pub const ALL: [Self; 5] = [
        Self::Planet,
        Self::Moon,
        Self::Field,
        Self::Small,
        Self::Star,
    ];
}

#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    /// One line for the tooltip.
    pub description: String,
    pub group: Group,
    /// The body with everything filled in but its place, id and name.
    pub body: Body,
}

/// A preset as the file has it: its body has no id and no name of its own.
#[derive(Deserialize)]
struct Written {
    name: String,
    description: String,
    group: Group,
    body: Map<String, Value>,
}

/// Reads a list of presets.
pub fn read(text: &str) -> Result<Vec<Preset>, serde_json::Error> {
    let written: Vec<Written> = serde_json::from_str(text)?;
    written
        .into_iter()
        .map(|mut one| {
            one.body.insert("id".to_owned(), Value::from("preset"));
            one.body
                .insert("name".to_owned(), Value::from(one.name.as_str()));
            Ok(Preset {
                name: one.name,
                description: one.description,
                group: one.group,
                body: serde_json::from_value(Value::Object(one.body))?,
            })
        })
        .collect()
}

/// The presets that come with the tool. A test reads the file, so a mistake in it
/// is found before it ships.
pub fn built_in() -> &'static [Preset] {
    static PRESETS: OnceLock<Vec<Preset>> = OnceLock::new();
    PRESETS.get_or_init(|| read(include_str!("../presets/built_in.json")).unwrap_or_default())
}

pub fn named(name: &str) -> Option<&'static Preset> {
    built_in().iter().find(|preset| preset.name == name)
}

impl Preset {
    /// The body round `parent`, at a distance and an angle (radians, from above)
    /// at the moment `days`. It has no id and no free name yet.
    ///
    /// The body is always exactly there. A stretched or tilted orbit is turned so
    /// that it crosses the flat plane at that point, at its average distance.
    pub fn body_at(
        &self,
        system: &System,
        parent: &BodyId,
        km: f64,
        angle: f64,
        days: f64,
    ) -> Body {
        let mut body = self.body.clone();
        body.parent = Some(parent.clone());
        room::set_average_km(&mut body, km);
        let angle = angle.to_degrees();
        let Some(orbit) = &mut body.orbit else {
            return body;
        };
        let round = orbit.roundness;
        // A quarter of the way round, an oval orbit is at its average distance.
        let from_closest = (1.0 - round * round).sqrt().atan2(-round);
        let turned = -from_closest.to_degrees();
        if orbit.tilt_deg == 0.0 {
            orbit.orbit_direction_deg = if round == 0.0 {
                0.0
            } else {
                wrap_degrees(angle + turned)
            };
        } else {
            orbit.tilt_direction_deg = wrap_degrees(angle);
            orbit.orbit_direction_deg = wrap_degrees(turned);
        }
        let along = if round == 0.0 && orbit.tilt_deg == 0.0 {
            angle
        } else {
            room::angle_from_direction(from_closest, round)
        };
        let phase = room::phase_deg(system, &body, along, days);
        if let Some(orbit) = &mut body.orbit {
            orbit.phase_deg = phase;
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::map_axes;
    use glam::DVec3;

    #[test]
    fn the_file_reads_and_every_group_has_some() {
        let presets = read(include_str!("../presets/built_in.json")).unwrap();
        for group in Group::ALL {
            assert!(presets.iter().any(|preset| preset.group == group));
        }
        for name in [
            "Lava",
            "Desert",
            "Earthlike",
            "Rocky",
            "Gas giant",
            "Ice giant",
        ] {
            assert!(named(name).is_some());
        }
    }

    #[test]
    fn every_preset_lands_where_it_is_dropped() {
        let star = BodyId::new("star0000");
        let system = System::with_one_star("One", star.clone());
        for preset in built_in()
            .iter()
            .filter(|preset| preset.body.orbit.is_some())
        {
            for days in [0.0, 3000.0] {
                let body = preset.body_at(&system, &star, 2e8, 2.5, days);
                let place = map_axes(system.state_beside_parent(&body, days).position_km);
                let wanted = 2e8 * DVec3::new(2.5f64.cos(), 2.5f64.sin(), 0.0);
                assert!((place - wanted).length() < 200.0, "{} {place}", preset.name);
            }
        }
    }
}
