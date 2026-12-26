//! What an assistant can ask and change, as JSON. It reads and writes the same
//! table of fields as the inspector, with the same limits.
//!
//! Every change works on a copy first, so that a request with one mistake in it
//! changes nothing.

use crate::edits;
use crate::edits::delete;
use crate::edits::parent::{reparent, Keep, Refusal};
use crate::edits::room::with_everything_below;
use crate::fields::{self, Control, Note, Shown, Typed, Value as Held};
use crate::grab;
use crate::network::{Network, State};
use crate::presets::Preset;
use orrery_core::{BodyId, Random, System};
use serde_json::{json, Map, Value};

/// The fields that a list of all bodies shows. The rest is there for one body.
const IN_LISTS: [&str; 3] = ["average_distance", "radius", "mass"];

/// Finds a system of the project by the path of its file or by its name.
pub fn find_system(
    systems: &std::collections::BTreeMap<String, System>,
    wanted: &str,
) -> Result<String, String> {
    let wanted = wanted.trim();
    if systems.contains_key(wanted) {
        return Ok(wanted.to_owned());
    }
    let mut named = systems
        .iter()
        .filter(|(_, system)| system.name.to_lowercase() == wanted.to_lowercase());
    match (named.next(), named.next()) {
        (Some((asset, _)), None) => Ok(asset.clone()),
        (Some(_), Some(_)) => Err(format!(
            "Several systems are called \"{wanted}\". Give the file's path."
        )),
        (None, _) => Err(format!("There is no system \"{wanted}\".")),
    }
}

/// The network as an assistant reads it. `own` is the open system.
pub fn connections(network: &Network, own: &str) -> Value {
    let lines = network.lines();
    let name = |at: usize| network.nodes[at].name.as_str();
    let point = |at: usize, id: &BodyId| {
        network.nodes[at]
            .point(id)
            .map_or("", |point| point.name.as_str())
    };
    let systems: Vec<Value> = network
        .nodes
        .iter()
        .map(|node| {
            let points: Vec<Value> = node
                .points
                .iter()
                .map(|p| json!({ "id": p.id.as_str(), "name": p.name, "linked": p.jump.is_some() }))
                .collect();
            json!({ "name": node.name, "path": node.asset, "open": node.asset == own, "points": points })
        })
        .collect();
    let links: Vec<Value> = lines
        .iter()
        .map(|line| {
            let to = line.to.as_ref();
            json!({
                "from_system": name(line.from.node),
                "from_point": point(line.from.node, &line.from.point),
                "to_system": to.map(|to| name(to.node)),
                "to_point": to.map(|to| point(to.node, &to.point)),
                "two_way": line.two_way,
                "hidden_at_first": line.hidden,
                "unstable": line.unstable,
                "problem": match line.state {
                    State::Fine => Value::Null,
                    State::Half => json!("the far end does not lead back"),
                    State::Gone => json!("the far end is not there"),
                },
            })
        })
        .collect();
    json!({ "systems": systems, "links": links })
}

/// Finds a body by its id or its name.
pub fn find(system: &System, wanted: &str) -> Result<BodyId, String> {
    let wanted = wanted.trim();
    let id = BodyId::new(wanted);
    if system.body(&id).is_some() {
        return Ok(id);
    }
    let named = system.bodies.values();
    let named: Vec<_> = named
        .filter(|body| body.name.to_lowercase() == wanted.to_lowercase())
        .collect();
    match named.as_slice() {
        [body] => Ok(body.id.clone()),
        [] => Err(format!(
            "There is no body with the id or name \"{wanted}\"."
        )),
        several => {
            let ids: Vec<&str> = several.iter().map(|body| body.id.as_str()).collect();
            Err(format!(
                "{} bodies are called \"{wanted}\". Use one of these ids: {}.",
                ids.len(),
                ids.join(", ")
            ))
        }
    }
}

/// The values of a body, or of the system: as people read them.
fn values(system: &System, id: Option<&BodyId>, only: Option<&[&str]>) -> Map<String, Value> {
    let ids: Vec<BodyId> = id.into_iter().cloned().collect();
    let rows = fields::rows(system, &ids).into_iter();
    rows.filter(|row| only.is_none_or(|only| only.contains(&row.field.key)))
        .filter_map(|row| {
            let value = match &row.shown {
                Shown::Is(Held::Flag(on)) => json!(on),
                Shown::Is(_) => json!(row.text()),
                Shown::Mixed | Shown::Nothing => return None,
            };
            Some((row.field.key.to_owned(), value))
        })
        .collect()
}

fn head(system: &System, id: &BodyId) -> Map<String, Value> {
    let mut shown = Map::new();
    let Some(body) = system.body(id) else {
        return shown;
    };
    shown.insert("id".into(), json!(body.id.as_str()));
    shown.insert("name".into(), json!(body.name));
    shown.insert("kind".into(), json!(body.kind.as_str()));
    let parent = body.parent.as_ref().map(BodyId::as_str);
    shown.insert("parent".into(), json!(parent));
    if body.locked {
        shown.insert("locked".into(), json!(true));
    }
    shown
}

/// Everything about one body.
pub fn describe(system: &System, id: &BodyId) -> Value {
    let mut shown = head(system, id);
    let worked_out: Vec<&str> = fields::rows(system, std::slice::from_ref(id))
        .iter()
        .filter(|row| row.worked_out)
        .map(|row| row.field.key)
        .collect();
    shown.insert("values".into(), values(system, Some(id), None).into());
    shown.insert("worked_out".into(), json!(worked_out));
    shown.into()
}

/// The settings of the system and all its bodies, in short.
pub fn list(system: &System) -> Value {
    let bodies = system.bodies.keys().map(|id| {
        let mut shown = head(system, id);
        shown.extend(values(system, Some(id), Some(&IN_LISTS)));
        Value::from(shown)
    });
    let bodies: Vec<Value> = bodies.collect();
    json!({ "system": values(system, None, None), "bodies": bodies })
}

/// Reads one value the way its field wants it, and writes it.
fn set_one(
    system: &mut System,
    ids: &[BodyId],
    key: &str,
    value: &Value,
) -> Result<Vec<Note>, String> {
    let rows = fields::rows(system, ids);
    let Some(row) = rows.iter().find(|row| row.field.key == key) else {
        let known: Vec<&str> = rows.iter().map(|row| row.field.key).collect();
        let known = known.join(", ");
        return Err(format!(
            "There is no value \"{key}\" here. There are: {known}."
        ));
    };
    let wrong = |wanted: &str| Err(format!("\"{key}\" must be {wanted}."));
    let typed = match (&row.field.control, value) {
        (_, Value::Null) if row.resets => Typed::Reset,
        // Nothing to go back to.
        (_, Value::Null) if row.worked_out => return Ok(Vec::new()),
        (Control::Flag, Value::Bool(on)) => Typed::Value(Held::Flag(*on)),
        (Control::Flag, _) => return wrong("true or false"),
        (Control::Choice(choices), Value::String(choice)) => {
            if !choices.contains(&choice.as_str()) {
                return wrong(&format!("one of {}", choices.join(", ")));
            }
            Typed::Text(choice)
        }
        (Control::Number(_), Value::Number(number)) => {
            // In the unit of the file, so that it does not depend on what is shown.
            Typed::Value(Held::Number(number.as_f64().unwrap_or(f64::NAN)))
        }
        (_, Value::String(text)) => Typed::Text(text),
        _ => return wrong("text"),
    };
    fields::write(system, ids, row.field, &typed).map_err(|why| format!("{key}: {why}"))
}

/// Changes values of a body, or of the system: all of them, or none.
pub fn set(
    system: &mut System,
    id: Option<&BodyId>,
    values: &Map<String, Value>,
) -> Result<Vec<Note>, String> {
    let ids: Vec<BodyId> = id.into_iter().cloned().collect();
    let mut next = system.clone();
    let mut notes = Vec::new();
    // In the order of the inspector, whatever order they came in.
    let place = |key: &str| fields::all().position(|field| field.key == key);
    let mut values: Vec<_> = values.iter().collect();
    values.sort_by_key(|(key, _)| place(key));
    for (key, value) in values {
        notes.extend(set_one(&mut next, &ids, key, value)?);
    }
    *system = next;
    Ok(notes)
}

/// A new body, as it was asked for.
pub struct Wanted<'a> {
    pub preset: &'a Preset,
    /// The body it goes round. The middle of the system when it is not said.
    pub around: Option<&'a str>,
    pub values: &'a Map<String, Value>,
}

/// Adds a body on the next free orbit, then gives it its values.
pub fn add(
    system: &mut System,
    wanted: &Wanted,
    days: f64,
    random: &mut Random,
) -> Result<BodyId, String> {
    let mut next = system.clone();
    let around = match wanted.around {
        Some(around) => Some(find(system, around)?),
        None => {
            let mut middle = system.bodies.values().filter(|body| body.parent.is_none());
            middle.next().map(|body| body.id.clone())
        }
    };
    let body = match &around {
        Some(around) => grab::around(system, wanted.preset, around, days)
            .ok_or("Nothing can go round that body.".to_owned())?,
        None if wanted.preset.body.field.is_some() => {
            return Err("The first body cannot be a belt or a ring.".to_owned());
        }
        None => {
            // The first body of all is the middle.
            let mut body = wanted.preset.body.clone();
            body.orbit = None;
            body
        }
    };
    let id = edits::add(&mut next, body, random);
    crate::edits::copies::add_family(&mut next, &id, wanted.preset, random);
    set(&mut next, Some(&id), wanted.values)?;
    *system = next;
    Ok(id)
}

/// Gives a body another parent and values, in one go.
pub fn edit(
    system: &mut System,
    id: Option<&BodyId>,
    parent: Option<&str>,
    values: &Map<String, Value>,
    days: f64,
) -> Result<Vec<Note>, String> {
    let mut next = system.clone();
    if let Some(parent) = parent {
        let id = id.ok_or("Say which body gets the new parent.".to_owned())?;
        if let Some(body) = system.body(id).filter(|body| body.locked) {
            return Err(format!("{} is locked.", body.name));
        }
        let to = find(system, parent)?;
        reparent(&mut next, id, &to, Keep::Numbers, days).map_err(refused)?;
    }
    let notes = set(&mut next, id, values)?;
    *system = next;
    Ok(notes)
}

/// Deletes a body with everything round it, or with `keep_children` lets that go
/// round its parent. Says which bodies went and which got another parent.
pub fn remove(system: &mut System, id: &BodyId, keep_children: bool) -> Result<Value, String> {
    // Locked things may not disappear along with something else either.
    let gone = if keep_children {
        vec![id.clone()]
    } else {
        with_everything_below(system, id)
    };
    let mut gone = gone.iter().filter_map(|id| system.body(id));
    if let Some(body) = gone.find(|body| body.locked) {
        return Err(format!("{} is locked.", body.name));
    }
    let mut next = system.clone();
    if delete::delete(&mut next, std::slice::from_ref(id), keep_children) {
        return Err("Everything goes round this body, so it has to stay.".to_owned());
    }
    let gone = system.bodies.keys().filter(|id| next.body(id).is_none());
    let gone: Vec<Value> = gone.map(|id| head(system, id).into()).collect();
    let moved = next.bodies.values().filter(|body| {
        let before = system.body(&body.id);
        before.is_some_and(|before| before.parent != body.parent)
    });
    let moved: Vec<Value> = moved.map(|body| head(&next, &body.id).into()).collect();
    *system = next;
    Ok(json!({ "deleted": gone, "new_parent": moved }))
}

fn refused(why: Refusal) -> String {
    match why {
        Refusal::Itself => "A body cannot go round itself.",
        Refusal::Loop => "That body goes round this one.",
        Refusal::HalfOfPair => "It is half of a pair. Move the balance point instead.",
        Refusal::Middle => "Everything goes round this body.",
        Refusal::HoldsNothing => "Nothing can go round that body.",
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;

    fn values(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    fn with_planet() -> (System, BodyId) {
        let mut system = System::with_one_star("Test", BodyId::new("sun"));
        let values = values(json!({ "name": "Home", "average_distance": "1.2 AU" }));
        let wanted = Wanted {
            preset: presets::named("Earthlike").expect("a preset"),
            around: None,
            values: &values,
        };
        let id = add(&mut system, &wanted, 0.0, &mut Random::new(1)).expect("a planet");
        (system, id)
    }

    #[test]
    fn a_new_body_has_the_values_that_were_asked_for() {
        let (system, id) = with_planet();
        assert_eq!(find(&system, "home"), Ok(id.clone()));
        let shown = describe(&system, &id);
        assert_eq!(shown["parent"], "sun");
        assert_eq!(shown["values"]["average_distance"], "1.2 AU");
    }

    #[test]
    fn one_mistake_changes_nothing() {
        let (mut system, id) = with_planet();
        let before = system.clone();
        for wrong in [
            json!({ "average_distance": "2 AU", "radius": "blue" }),
            json!({ "average_distance": "2 AU", "no_such_value": 1 }),
        ] {
            assert!(set(&mut system, Some(&id), &values(wrong)).is_err());
            assert_eq!(system, before);
        }
    }

    #[test]
    fn a_plain_number_is_in_the_unit_of_the_file() {
        let (mut system, id) = with_planet();
        let number = values(json!({ "average_distance": 200_000_000.0 }));
        set(&mut system, Some(&id), &number).expect("it fits");
        let orbit = system.body(&id).and_then(|body| body.orbit.clone());
        let km = orbit.map(|orbit| orbit.average_distance_km);
        assert_eq!(km, Some(200_000_000.0));
    }

    /// Home with a moon called Pebble.
    fn with_moon() -> (System, BodyId, BodyId) {
        let (mut system, home) = with_planet();
        let values = values(json!({ "name": "Pebble" }));
        let wanted = Wanted {
            preset: presets::named("Rocky moon").expect("a preset"),
            around: Some("Home"),
            values: &values,
        };
        let moon = add(&mut system, &wanted, 0.0, &mut Random::new(2)).expect("a moon");
        (system, home, moon)
    }

    #[test]
    fn a_deleted_planet_takes_its_moon_along_or_leaves_it_behind() {
        let (system, home, moon) = with_moon();
        let mut all = system.clone();
        let told = remove(&mut all, &home, false).expect("it can go");
        assert_eq!(told["deleted"].as_array().map(Vec::len), Some(2));
        assert!(all.body(&moon).is_none());

        let mut kept = system;
        let told = remove(&mut kept, &home, true).expect("it can go");
        assert_eq!(told["deleted"].as_array().map(Vec::len), Some(1));
        assert_eq!(told["new_parent"][0]["parent"], "sun");
        assert!(kept.body(&home).is_none() && kept.body(&moon).is_some());
    }

    #[test]
    fn the_middle_and_locked_bodies_stay() {
        let (mut system, home, moon) = with_moon();
        let before = system.clone();
        assert!(remove(&mut system, &BodyId::new("sun"), false).is_err());
        assert_eq!(system, before);

        system.bodies.get_mut(&moon).expect("the moon").locked = true;
        let before = system.clone();
        assert!(remove(&mut system, &moon, false).is_err());
        assert!(remove(&mut system, &home, false).is_err());
        assert_eq!(system, before);
    }

    #[test]
    fn a_planet_can_go_round_another_and_not_round_itself() {
        let (mut system, id) = with_planet();
        let none = Map::new();
        let round = |system: &mut System, to: &str| edit(system, Some(&id), Some(to), &none, 0.0);
        assert!(round(&mut system, "Home").is_err());
        assert!(round(&mut system, "sun").is_ok());
    }
}
