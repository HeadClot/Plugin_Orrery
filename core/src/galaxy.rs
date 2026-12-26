//! The galaxy of a project: where each star system is, in one file.
//!
//! Places are in light years, `x` and `y` on the plane of the *Connections* view
//! (`y` upwards) and `z` out of it. Links between systems are not in here: they
//! are in the system files, so the two cannot disagree. Fields that are not known
//! are kept.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The one galaxy file of a project.
pub const PATH: &str = "assets/galaxy.galaxy";
pub const EXTENSION: &str = "galaxy";
pub const FORMAT: u32 = 1;

/// Where one system is.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(default)]
    pub system_id: String,
    pub system_asset: String,
    #[serde(default)]
    pub place: [f64; 3],
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Galaxy {
    pub format: u32,
    #[serde(default)]
    pub systems: Vec<Entry>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

impl Default for Galaxy {
    fn default() -> Self {
        Self {
            format: FORMAT,
            systems: Vec::new(),
            other: Map::new(),
        }
    }
}

/// A place as the file keeps it: to a thousandth of a light year.
pub fn rounded(place: [f64; 3]) -> [f64; 3] {
    place.map(|value| {
        if value.is_finite() {
            // Adding zero turns -0.0 into 0.0.
            libm::round(value * 1000.0) / 1000.0 + 0.0
        } else {
            0.0
        }
    })
}

/// Light years between two places.
pub fn distance(one: [f64; 3], other: [f64; 3]) -> f64 {
    let [x, y, z] = [one[0] - other[0], one[1] - other[1], one[2] - other[2]];
    libm::sqrt(x * x + y * y + z * z)
}

impl Galaxy {
    pub fn from_text(text: &str) -> Result<Self, String> {
        let galaxy: Self = serde_json::from_str(text).map_err(|error| error.to_string())?;
        if galaxy.format > FORMAT {
            return Err("it was made by a newer version of Orrery".to_owned());
        }
        Ok(galaxy)
    }

    pub fn to_text(&self) -> Result<String, String> {
        let mut text = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        text.push('\n');
        Ok(text)
    }

    /// Nothing in it, so that it need not be a file at all.
    pub fn is_empty(&self) -> bool {
        self.systems.is_empty() && self.other.is_empty()
    }

    /// The entry of the system in the file `asset`: by the file, or else by `id`
    /// when exactly one entry has it and that entry's file is `gone`, so it was
    /// renamed. Copied files share an id for a while, hence the file comes first.
    pub fn find(&self, asset: &str, id: &str, gone: impl Fn(&str) -> bool) -> Option<usize> {
        let by_file = self.systems.iter().position(|e| e.system_asset == asset);
        by_file.or_else(|| {
            let mut renamed = self.systems.iter().enumerate().filter(|(_, entry)| {
                !id.is_empty() && entry.system_id == id && gone(&entry.system_asset)
            });
            let first = renamed.next()?.0;
            renamed.next().is_none().then_some(first)
        })
    }

    /// Puts the system at `place`, or takes its entry away with `None`.
    pub fn set(
        &mut self,
        asset: &str,
        id: &str,
        place: Option<[f64; 3]>,
        gone: impl Fn(&str) -> bool,
    ) {
        let at = self.find(asset, id, gone);
        match (at, place) {
            (Some(at), Some(place)) => {
                let entry = &mut self.systems[at];
                entry.system_asset = asset.to_owned();
                if !id.is_empty() {
                    entry.system_id = id.to_owned();
                }
                entry.place = rounded(place);
            }
            (None, Some(place)) => {
                self.systems.push(Entry {
                    system_id: id.to_owned(),
                    system_asset: asset.to_owned(),
                    place: rounded(place),
                    other: Map::new(),
                });
                // One order, so that two designers' changes merge well.
                self.systems
                    .sort_by(|a, b| a.system_asset.cmp(&b.system_asset));
            }
            (Some(at), None) => {
                self.systems.remove(at);
            }
            (None, None) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there(_: &str) -> bool {
        false
    }

    #[test]
    fn a_file_keeps_what_is_not_known() {
        let text = r#"{"format":1,"made_by":"someone","systems":[
            {"system_id":"a","system_asset":"sol.starsystem","place":[1,2,3],"note":"home"}]}"#;
        let galaxy = Galaxy::from_text(text).expect("reads");
        let again = Galaxy::from_text(&galaxy.to_text().expect("writes")).expect("reads back");
        assert_eq!(again, galaxy);
        assert_eq!(again.other["made_by"], "someone");
        assert_eq!(again.systems[0].other["note"], "home");
    }

    #[test]
    fn a_newer_file_is_refused() {
        assert!(Galaxy::from_text(r#"{"format":2}"#).is_err());
    }

    #[test]
    fn a_renamed_system_is_found_by_its_id_and_a_copy_is_not() {
        let mut galaxy = Galaxy::default();
        galaxy.set("old.starsystem", "a", Some([1.0, 0.0, 0.0]), there);
        // A copy: the file of the entry is still there.
        assert_eq!(galaxy.find("copy.starsystem", "a", there), None);
        // A rename.
        let gone = |asset: &str| asset == "old.starsystem";
        galaxy.set("new.starsystem", "a", Some([2.0, 0.0, 0.0]), gone);
        assert_eq!(galaxy.systems.len(), 1);
        assert_eq!(galaxy.systems[0].system_asset, "new.starsystem");
    }

    #[test]
    fn places_are_rounded_and_measured() {
        assert_eq!(rounded([1.23456, -0.0001, f64::NAN]), [1.235, 0.0, 0.0]);
        assert_eq!(distance([0.0, 0.0, 0.0], [3.0, 4.0, 0.0]), 5.0);
    }
}
