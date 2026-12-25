//! Ready-made bodies to drag onto the map. They are data, not code: the ones that
//! come with the tool are in `presets/built_in.json`. A project's own ones are
//! files with one preset each, written the same way.

use crate::chart::Reach;
use crate::edits::room;
use orrery_core::orbit::wrap_degrees;
use orrery_core::{Body, BodyId, Kind, Orbit, OrbitMode, System};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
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
    /// Structures. Files say `small` for them: an older version cannot read a file
    /// with a group it does not know.
    #[serde(skip)]
    ManMade,
}

impl Group {
    pub const ALL: [Self; 6] = [
        Self::Planet,
        Self::Moon,
        Self::ManMade,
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
            Kind::Structure => Self::ManMade,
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
    /// A heading of its own in the palette, such as `Man-made` or one a project
    /// invents. Without one the group decides.
    pub palette_group: Option<String>,
    /// The body with everything filled in but its place, id and name.
    pub body: Body,
    /// What goes round it, if the preset keeps a whole family. Their ids and
    /// parents only count inside the preset, where the body itself is `preset`.
    /// Their names start with the preset's where they did with the body's.
    pub others: Vec<Body>,
}

/// The id the body of a preset has in its file.
pub const TOP: &str = "preset";

/// A preset as the file has it: its body has no id and no name of its own.
#[derive(Serialize, Deserialize)]
struct Written {
    name: String,
    description: String,
    group: Group,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    palette_group: Option<String>,
    body: Map<String, Value>,
    /// An older version does not know this and places the body alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    others: Vec<Map<String, Value>>,
}

impl Written {
    fn read(mut self) -> Result<Preset, serde_json::Error> {
        self.body.insert("id".to_owned(), Value::from(TOP));
        self.body
            .insert("name".to_owned(), Value::from(self.name.as_str()));
        let body: Body = serde_json::from_value(Value::Object(self.body))?;
        Ok(Preset {
            name: self.name,
            description: self.description,
            group: match Group::of(&body.kind) {
                Group::ManMade => Group::ManMade,
                _ => self.group,
            },
            palette_group: self.palette_group.filter(|group| !group.trim().is_empty()),
            body,
            others: self
                .others
                .into_iter()
                .map(|other| serde_json::from_value(Value::Object(other)))
                .collect::<Result<_, _>>()?,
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
    let mut others = Vec::new();
    for other in &preset.others {
        if let Value::Object(other) = serde_json::to_value(other)? {
            others.push(other);
        }
    }
    let mut text = serde_json::to_string_pretty(&Written {
        name: preset.name.clone(),
        description: preset.description.clone(),
        group: match preset.group {
            Group::ManMade => Group::Small,
            group => group,
        },
        palette_group: preset.palette_group.clone(),
        body,
        others,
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
            jump: None,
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
            palette_group: None,
            body,
            others: Vec::new(),
        })
    }
    /// A preset like the body `id` of `system`, with everything round it if
    /// `family` says so. A structure remembers how high above the ground it was,
    /// so that it fits a small moon as well as a giant.
    pub fn of(
        system: &System,
        id: &BodyId,
        name: &str,
        description: &str,
        family: bool,
    ) -> Option<Self> {
        let original = system.body(id)?;
        let mut preset = Self::like(original, name, description)?;
        let above = original.parent.as_ref().and_then(|id| system.body(id));
        let radius = above
            .and_then(|above| above.radius_km)
            .filter(|km| *km > 0.0);
        let stands = original.orbit.as_ref();
        let stands = stands.is_some_and(|orbit| orbit.mode == OrbitMode::Fixed);
        if let (Kind::Structure, Some(radius), false) = (&original.kind, radius, stands) {
            let structure = preset.body.structure.get_or_insert_with(Default::default);
            structure.height_radii = Some((Reach::of(original).average_km / radius - 1.0).max(0.0));
        }
        if !family {
            return Some(preset);
        }
        let below = room::with_everything_below(system, id);
        // Short ids of their own, so that the file says nothing about the system.
        let ids: BTreeMap<&BodyId, BodyId> = below
            .iter()
            .enumerate()
            .map(|(at, old)| {
                let new = if at == 0 {
                    TOP.to_owned()
                } else {
                    format!("other{at}")
                };
                (old, BodyId::new(new))
            })
            .collect();
        for old in below.iter().filter(|old| *old != id) {
            let Some(mut body) = system.body(old).cloned() else {
                continue;
            };
            if let Some(rest) = body.name.strip_prefix(&original.name) {
                body.name = format!("{name}{rest}");
            }
            body.id = ids.get(old)?.clone();
            body.parent = body.parent.as_ref().and_then(|old| ids.get(old).cloned());
            body.pair_with = body
                .pair_with
                .as_ref()
                .and_then(|old| ids.get(old).cloned());
            body.order = 0.0;
            body.locked = false;
            body.hidden_in_editor = false;
            preset.others.push(body);
        }
        Some(preset)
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
        body.jump = None;
        body.parent = Some(parent.clone());
        // It has a real height from now on.
        if let Some(structure) = &mut body.structure {
            structure.height_radii = None;
        }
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
