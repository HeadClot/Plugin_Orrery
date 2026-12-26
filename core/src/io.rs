//! Reading and writing the `.starsystem` file. Text in, text out: the caller
//! owns the disk.

use crate::model::{System, FORMAT};
use crate::BodyId;

/// Why a file could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error("this is not a solar system file: {0}")]
    Unreadable(#[source] serde_json::Error),
    /// Text cannot hold "infinity" or "not a number", and writing it anyway
    /// would make a file that no longer opens.
    #[error("{place} has a value that is not a number")]
    NotANumber { place: String },
    #[error("the system could not be written: {0}")]
    Unwritable(#[source] serde_json::Error),
}

/// Something the designer should know about a file that did open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileNote {
    /// Made by a newer version. What this version does not know is kept.
    Newer { format: u32 },
    /// The body goes round one that is not in the file.
    MissingParent { body: BodyId, parent: BodyId },
    /// The body goes round itself, through its own children.
    Loop { body: BodyId },
}

/// A file that was read.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub system: System,
    pub notes: Vec<FileNote>,
}

/// Reads a system from the text of its file.
pub fn from_text(text: &str) -> Result<Loaded, FileError> {
    // When the format number goes up, older files are brought forward here, one
    // step at a time, before they are read.
    let system: System = serde_json::from_str(text).map_err(FileError::Unreadable)?;
    let notes = notes_on(&system);
    Ok(Loaded { system, notes })
}

fn notes_on(system: &System) -> Vec<FileNote> {
    let mut notes = Vec::new();
    if system.format > FORMAT {
        notes.push(FileNote::Newer {
            format: system.format,
        });
    }
    for body in system.bodies.values() {
        let Some(parent) = &body.parent else { continue };
        if system.body(parent).is_none() {
            notes.push(FileNote::MissingParent {
                body: body.id.clone(),
                parent: parent.clone(),
            });
        }
        // A loop never reaches the body again, but its last parent points at it.
        let last = system.ancestors(&body.id);
        if last.last().unwrap_or(&body).parent.as_ref() == Some(&body.id) {
            notes.push(FileNote::Loop {
                body: body.id.clone(),
            });
        }
    }
    notes
}

/// The text of the file that holds `system`. The same system always gives the
/// same text.
pub fn to_text(system: &System) -> Result<String, FileError> {
    if let Some(place) = first_bad_number(system) {
        return Err(FileError::NotANumber { place });
    }
    let mut text = serde_json::to_string_pretty(system).map_err(FileError::Unwritable)?;
    text.push('\n');
    Ok(text)
}

/// Where the first number is that text cannot hold.
fn first_bad_number(system: &System) -> Option<String> {
    let settings = [
        system.size_scale,
        system.distance_scale,
        system.cruise_speed_km_s,
    ];
    if settings.iter().any(|value| !value.is_finite()) {
        return Some("the system".to_owned());
    }
    system
        .bodies
        .values()
        .find(|body| !numbers_of(body).iter().all(|value| value.is_finite()))
        .map(|body| format!("\"{}\"", body.name))
}

/// Every number a body holds.
fn numbers_of(body: &crate::Body) -> Vec<f64> {
    let mut all = vec![body.order];
    all.extend(body.radius_km);
    if let Some(look) = &body.look {
        all.extend(look.turn_deg);
        all.extend(look.move_m);
    }
    all.extend(body.mass_kg);
    if let Some(orbit) = &body.orbit {
        all.extend([
            orbit.average_distance_km,
            orbit.roundness,
            orbit.tilt_deg,
            orbit.tilt_direction_deg,
            orbit.orbit_direction_deg,
            orbit.phase_deg,
        ]);
        all.extend(orbit.orbit_time_days);
        all.extend(orbit.fixed_position_km.into_iter().flatten());
    }
    if let Some(spin) = &body.spin {
        all.extend([spin.day_hours, spin.axial_tilt_deg, spin.start_deg]);
    }
    if let Some(star) = &body.star {
        all.extend([star.temperature_k, star.brightness_suns]);
    }
    if let Some(surface) = &body.surface {
        all.extend([
            surface.pressure_bar,
            surface.reflectivity,
            surface.cloud_cover,
            surface.ocean_cover,
        ]);
    }
    if let Some(rock) = &body.rock {
        all.extend([rock.stretch, rock.wobble_deg]);
    }
    if let Some(field) = &body.field {
        all.extend([
            field.inner_km,
            field.outer_km,
            field.thickness_km,
            field.tilt_deg,
            field.tilt_direction_deg,
            field.smallest_rock_m,
            field.largest_rock_m,
        ]);
        all.extend(field.gaps_km.iter().flatten());
        all.extend(field.materials.values());
    }
    all.extend(body.marker.as_ref().map(|marker| marker.capture_radius_km));
    if let Some(jump) = &body.jump {
        all.extend([jump.mouth_m, jump.tunnel_seconds, jump.exit_speed_m_s]);
        all.extend([jump.exit_turn_deg, jump.exit_tilt_deg]);
        all.extend([jump.cloud_scale, jump.instability, jump.hit_damage]);
        all.extend([jump.open_seconds, jump.shut_seconds]);
    }
    if let Some(cloud) = &body.cloud {
        all.extend([cloud.size_km, cloud.density]);
    }
    if let Some(structure) = &body.structure {
        all.extend(structure.turn_seconds);
        all.extend(structure.longest_side_m);
        all.extend(structure.height_radii);
        all.extend(structure.seen_within_km);
        if let Some(ground) = &structure.ground {
            all.extend([ground.latitude_deg, ground.longitude_deg]);
            all.extend([ground.height_m, ground.heading_deg]);
            all.extend(ground.above_m);
        }
    }
    all
}
