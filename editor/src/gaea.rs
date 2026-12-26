//! What Gaea, the plugin that makes the ground of planets, does for a system.
//!
//! It offers tools by name, and is asked through them. Without it none of them is
//! there: then nothing is asked, and the inspector leaves its buttons out.
//!
//! No call may run on the thread that draws.

use crate::open::use_tool;
use orrery_core::BodyId;
use orrery_design::checks::Grounds;
use orrery_design::planets::Ask;
use serde_json::{json, Value};
use std::collections::BTreeMap;

const DESCRIBE: &str = "planet_describe";
const CREATE: &str = "planet_create";
const SET_CLIMATE: &str = "planet_set_climate";
/// Where new planet files go, from the project's folder.
const FOLDER: &str = "assets/planets";

/// Whether it is there and turned on. Cheap enough to ask for every frame.
pub(crate) fn is_there() -> bool {
    let mut tools = pulsar_plugins::registered::<pulsar_mcp::McpToolRegistration>();
    tools.any(|tool| tool.name == CREATE)
}

fn call(tool: &str, wanted: &Value) -> Result<Value, String> {
    let answer = use_tool(tool, wanted)?;
    let answer = answer.structured.as_deref().map(serde_json::from_str);
    match answer {
        Some(Ok(answer)) => Ok(answer),
        _ => Err(format!("{tool} gave no answer.")),
    }
}

/// What a new planet file begins with.
pub(crate) struct New {
    /// Of the file, without its ending.
    pub file: String,
    pub name: String,
    pub start: &'static str,
    pub seed: u32,
    pub radius_km: f64,
}

/// Makes a planet file, never over another one. Gives its path from the project's
/// folder.
pub(crate) fn create(new: &New) -> Result<String, String> {
    let made = call(
        CREATE,
        &json!({
            "path": format!("{FOLDER}/{}.planet", new.file),
            "name": new.name,
            "start": new.start,
            "seed": new.seed,
            "radius_km": new.radius_km,
        }),
    )?;
    let asset = made["asset"].as_str().map(str::to_owned);
    asset.ok_or_else(|| format!("{CREATE} gave no file."))
}

/// Makes a planet as warm as that on average, in its own tab.
pub(crate) fn set_mean_c(asset: &str, mean_c: f64) -> Result<(), String> {
    call(SET_CLIMATE, &json!({ "path": asset, "mean_c": mean_c })).map(|_| ())
}

/// Asks about the ground of these planets. One that gives no answer, such as one
/// whose file is missing, is left out: other checks are about that.
pub(crate) fn grounds(asks: &BTreeMap<BodyId, Ask>) -> Grounds {
    profiling::profile_scope!("Orrery::grounds");
    let mut grounds = Grounds::default();
    for (planet, ask) in asks {
        let ways: Vec<_> = ask.places.iter().map(|(_, way)| way).collect();
        let wanted = json!({
            "path": ask.asset,
            "seed": ask.seed,
            "radius_km": ask.radius_km,
            "directions": ways,
        });
        match call(DESCRIBE, &wanted) {
            Ok(said) => read(planet, ask, &said, &mut grounds),
            Err(why) => tracing::debug!("orrery: nothing known of {}: {why}", ask.asset),
        }
    }
    grounds
}

fn read(planet: &BodyId, ask: &Ask, said: &Value, grounds: &mut Grounds) {
    let heights = said["heights_m"].as_array().into_iter().flatten();
    let heights = ask.places.iter().zip(heights);
    let heights = heights.filter_map(|((id, _), height)| Some((id.clone(), height.as_f64()?)));
    grounds.heights_m.extend(heights);
    let is_painted = said["is_painted"].as_bool() == Some(true);
    let is_other = ask.seed != 0 && said["seed"].as_u64() != Some(u64::from(ask.seed));
    if is_painted && is_other {
        grounds.painted_elsewhere.insert(planet.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_read_and_a_bad_one_does_no_harm() {
        let planet = BodyId::new("planet01");
        let base = BodyId::new("base0001");
        let ask = Ask {
            asset: "a.planet".to_owned(),
            seed: 7,
            radius_km: 100.0,
            places: vec![(base.clone(), [0.0, 1.0, 0.0])],
        };
        let read = |said: Value| {
            let mut grounds = Grounds::default();
            read(&planet, &ask, &said, &mut grounds);
            grounds
        };
        let said = read(json!({ "seed": 3, "is_painted": true, "heights_m": [12.5] }));
        assert_eq!(said.heights_m.get(&base), Some(&12.5));
        assert!(said.painted_elsewhere.contains(&planet));
        // Painted for exactly this land.
        let said = read(json!({ "seed": 7, "is_painted": true, "heights_m": ["high"] }));
        assert_eq!(said, Grounds::default());
        assert_eq!(read(json!(null)), Grounds::default());
    }
}
