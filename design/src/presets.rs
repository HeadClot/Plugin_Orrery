//! Ready-made bodies to drag onto the map. They are data, not code: the ones that
//! come with the tool are in `presets/built_in.json`. A project's own ones are
//! files with one preset each, written the same way.

use crate::edits::room;
use orrery_core::orbit::wrap_degrees;
use orrery_core::{Body, BodyId, Kind, Orbit, OrbitMode, System};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::{Arc, OnceLock};

/// The file extension of a project's own preset.
pub const EXTENSION: &str = "bodypreset";

/// Where a preset is in the list, most used first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

    fn of(kind: &Kind) -> Self {
        match kind {
            Kind::Star => Self::Star,
            Kind::Planet => Self::Planet,
            Kind::Moon => Self::Moon,
            Kind::Field => Self::Field,
            _ => Self::Small,
        }
    }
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
#[derive(Serialize, Deserialize)]
struct Written {
    name: String,
    description: String,
    group: Group,
    body: Map<String, Value>,
}

impl Written {
    fn read(mut self) -> Result<Preset, serde_json::Error> {
        self.body.insert("id".to_owned(), Value::from("preset"));
        self.body
            .insert("name".to_owned(), Value::from(self.name.as_str()));
        Ok(Preset {
            name: self.name,
            description: self.description,
            group: self.group,
            body: serde_json::from_value(Value::Object(self.body))?,
        })
    }
}

/// Reads a list of presets.
pub fn read(text: &str) -> Result<Vec<Preset>, serde_json::Error> {
    let written: Vec<Written> = serde_json::from_str(text)?;
    written.into_iter().map(Written::read).collect()
}

/// Reads the file of one preset.
pub fn read_one(text: &str) -> Result<Preset, serde_json::Error> {
    serde_json::from_str::<Written>(text)?.read()
}

/// The text of the file of one preset.
pub fn to_text(preset: &Preset) -> Result<String, serde_json::Error> {
    let Value::Object(mut body) = serde_json::to_value(&preset.body)? else {
        return Ok(String::new());
    };
    for part in ["id", "name", "order"] {
        body.remove(part);
    }
    let mut text = serde_json::to_string_pretty(&Written {
        name: preset.name.clone(),
        description: preset.description.clone(),
        group: preset.group,
        body,
    })?;
    text.push('\n');
    Ok(text)
}

/// A file name for a preset: only what every computer allows.
pub fn file_name(name: &str) -> String {
    let allowed = |letter: char| {
        if letter.is_alphanumeric() {
            letter.to_ascii_lowercase()
        } else {
            '_'
        }
    };
    let name: String = name.trim().chars().map(allowed).collect();
    format!("{name}.{EXTENSION}")
}

/// The presets that come with the tool. A test reads the file, so a mistake in it
/// is found before it ships.
pub fn built_in() -> &'static [Arc<Preset>] {
    static PRESETS: OnceLock<Vec<Arc<Preset>>> = OnceLock::new();
    PRESETS.get_or_init(|| {
        let presets = read(include_str!("../presets/built_in.json")).unwrap_or_default();
        presets.into_iter().map(Arc::new).collect()
    })
}

pub fn named(name: &str) -> Option<&'static Preset> {
    let mut presets = built_in().iter();
    presets
        .find(|preset| preset.name == name)
        .map(|preset| &**preset)
}

impl Preset {
    /// Whether these words are in its name or description. `words` is lower case.
    pub fn matches(&self, words: &str) -> bool {
        let has = |text: &str| text.to_lowercase().contains(words);
        has(&self.name) || has(&self.description)
    }

    /// A preset like `body`, without what belongs to one place in one system.
    /// `None` for a balance point: it is nothing without its pair.
    pub fn like(body: &Body, name: &str, description: &str) -> Option<Self> {
        if body.kind == Kind::Barycentre {
            return None;
        }
        let mut body = Body {
            parent: None,
            pair_with: None,
            order: 0.0,
            notes: String::new(),
            locked: false,
            hidden_in_editor: false,
            locked_values: Default::default(),
            intended: Default::default(),
            name: name.to_owned(),
            ..body.clone()
        };
        match &mut body.orbit {
            Some(orbit) if orbit.mode != OrbitMode::Fixed => orbit.orbit_time_days = None,
            // Belts lie round their parent. Everything else needs an orbit.
            None if body.field.is_some() => {}
            orbit => *orbit = Some(Orbit::circle(1.0, 0.0)),
        }
        Some(Self {
            name: name.to_owned(),
            description: description.to_owned(),
            group: Group::of(&body.kind),
            body,
        })
    }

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
    fn a_saved_preset_reads_back() {
        for preset in built_in() {
            let like = Preset::like(&preset.body, &preset.name, "Mine").unwrap();
            let read = read_one(&to_text(&like).unwrap()).unwrap();
            assert_eq!((read.name, read.group), (like.name, preset.group));
            assert_eq!(read.body.radius_km, preset.body.radius_km);
        }
        assert_eq!(file_name("Red / hot: moon"), "red___hot__moon.bodypreset");
        assert!(read_one("{}").is_err());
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
