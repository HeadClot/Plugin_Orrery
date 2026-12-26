//! Changes to links that can touch two system files. They are worked out here from
//! the systems as plain data, as a list of [`Step`]s; whoever asked writes them
//! into open tabs or files.

use crate::edits::jump::{can_link, make_point};
use orrery_core::model::Jump;
use orrery_core::{Body, BodyId, Random, System};
use std::collections::{BTreeMap, BTreeSet};

/// The systems a change is worked out on, by the path of their file as the
/// project writes it.
pub type Systems = BTreeMap<String, System>;

/// One end of a new link. Without a body, a new point is made.
#[derive(Clone, Debug, PartialEq)]
pub struct End {
    pub asset: String,
    pub body: Option<BodyId>,
}

/// What can be switched on a point on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    Hidden,
    Unstable,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Link {
        from: End,
        to: End,
        two_way: bool,
    },
    /// Takes the link away from both ends. The points stay.
    Unlink {
        asset: String,
        body: BodyId,
    },
    /// Gives the far end its way back.
    WriteOtherEnd {
        asset: String,
        body: BodyId,
    },
    /// Makes a two-way link one-way, or back.
    TwoWay {
        asset: String,
        body: BodyId,
        on: bool,
    },
    /// Moves a one-way link to its other end.
    TurnRound {
        asset: String,
        body: BodyId,
    },
    Set {
        asset: String,
        body: BodyId,
        flag: Flag,
        on: bool,
    },
    /// The far file was renamed or moved: `to` is where it is now.
    Repath {
        asset: String,
        body: BodyId,
        to: String,
    },
    /// The file is a copy of another one and takes an id of its own. `linked`
    /// are the files with links that name its path.
    NewId {
        asset: String,
        linked: Vec<String>,
    },
}

/// Why a change cannot be made. Nothing is changed then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A system file could not be read.
    Unreadable(String),
    /// A point or its link is not there.
    Gone,
    /// The far point leads elsewhere. The name of that point.
    Taken(String),
    /// A point cannot lead to itself.
    Itself,
    /// A locked body is not changed. Its name.
    Locked(String),
}

/// One thing to change in one file: the link of a body, and the body itself when
/// it is new; or else the id of the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub asset: String,
    pub body: BodyId,
    pub added: Option<Body>,
    pub jump: Option<Jump>,
    /// The id the file takes. The body and the link are not looked at then.
    pub new_id: Option<String>,
}

/// Files that share an id, which happens when one was copied: each but one is to
/// get its own. The one that other files link to, or that has a place in the
/// galaxy (`placed`), keeps it; else the one with the shortest path, as copies
/// get longer names.
pub fn copies(systems: &Systems, placed: &BTreeSet<String>) -> Vec<Request> {
    let mut same: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (asset, system) in systems {
        if !system.id.is_empty() {
            same.entry(&system.id).or_default().push(asset);
        }
    }
    let linked = |to: &str, id: &str| -> Vec<String> {
        let names = |system: &System| {
            system.bodies.values().any(|body| {
                body.jump
                    .as_ref()
                    .is_some_and(|jump| jump.to_system_asset == to && jump.to_system_id == id)
            })
        };
        systems
            .iter()
            .filter(|(asset, system)| *asset != to && names(system))
            .map(|(asset, _)| asset.clone())
            .collect()
    };
    let mut requests = Vec::new();
    for (id, mut files) in same {
        if files.len() < 2 {
            continue;
        }
        files.sort_by_key(|asset| {
            let links = linked(asset, id).len();
            let unplaced = !placed.contains(*asset);
            (std::cmp::Reverse(links), unplaced, asset.len(), *asset)
        });
        requests.extend(files[1..].iter().map(|asset| Request::NewId {
            asset: (*asset).to_owned(),
            linked: linked(asset, id),
        }));
    }
    requests
}

/// Makes the steps of one file happen.
pub fn apply(system: &mut System, steps: &[Step]) {
    for step in steps {
        if let Some(id) = &step.new_id {
            system.id.clone_from(id);
            continue;
        }
        if let Some(body) = &step.added {
            system.insert(body.clone());
        }
        if let Some(body) = system.bodies.get_mut(&step.body) {
            body.jump.clone_from(&step.jump);
        }
    }
}

/// The files that must be read for `request`: those it names, and the far end of
/// the link it is about.
pub fn files_of(request: &Request, mut read: impl FnMut(&str) -> Option<System>) -> Systems {
    let mut systems = Systems::new();
    let mut add = |asset: &str, systems: &mut Systems| {
        if !systems.contains_key(asset) {
            if let Some(system) = read(asset) {
                systems.insert(asset.to_owned(), system);
            }
        }
    };
    match request {
        Request::NewId { asset, linked } => {
            add(asset, &mut systems);
            for other in linked {
                add(other, &mut systems);
            }
        }
        Request::Link { from, to, .. } => {
            add(&from.asset, &mut systems);
            add(&to.asset, &mut systems);
        }
        Request::Unlink { asset, body }
        | Request::WriteOtherEnd { asset, body }
        | Request::TwoWay { asset, body, .. }
        | Request::TurnRound { asset, body }
        | Request::Set { asset, body, .. }
        | Request::Repath { asset, body, .. } => {
            add(asset, &mut systems);
            let far = systems
                .get(asset)
                .and_then(|system| system.body(body))
                .and_then(|body| body.jump.as_ref())
                .map(|jump| jump.to_system_asset.clone());
            if let Some(far) = far {
                add(&far, &mut systems);
            }
        }
    }
    systems
}

fn system<'a>(systems: &'a Systems, asset: &str) -> Result<&'a System, Refusal> {
    systems
        .get(asset)
        .ok_or_else(|| Refusal::Unreadable(asset.to_owned()))
}

/// A body that may be changed.
fn body<'a>(systems: &'a Systems, asset: &str, id: &BodyId) -> Result<&'a Body, Refusal> {
    let body = system(systems, asset)?.body(id).ok_or(Refusal::Gone)?;
    if body.locked {
        return Err(Refusal::Locked(body.name.clone()));
    }
    Ok(body)
}

fn jump_of<'a>(systems: &'a Systems, asset: &str, id: &BodyId) -> Result<&'a Jump, Refusal> {
    body(systems, asset, id)?.jump.as_ref().ok_or(Refusal::Gone)
}

/// A link that leads to `body` of the file `asset`.
fn toward(systems: &Systems, asset: &str, body: &BodyId, two_way: bool) -> Result<Jump, Refusal> {
    Ok(Jump {
        to_system_id: system(systems, asset)?.id.clone(),
        to_system_asset: asset.to_owned(),
        to_body: body.clone(),
        two_way,
        ..Default::default()
    })
}

/// Whether `jump` leads to `body` of the file `asset`, by path or else by id.
fn leads_to(systems: &Systems, jump: &Jump, asset: &str, body: &BodyId) -> bool {
    let same_file = jump.to_system_asset == asset
        || systems
            .get(asset)
            .is_some_and(|system| !system.id.is_empty() && system.id == jump.to_system_id);
    same_file && jump.to_body == *body
}

/// Where a changed link leads keeps everything else that was set on the point.
fn repoint(old: Option<&Jump>, new: Jump) -> Jump {
    match old {
        None => new,
        Some(old) => Jump {
            to_system_id: new.to_system_id,
            to_system_asset: new.to_system_asset,
            to_body: new.to_body,
            two_way: new.two_way,
            ..old.clone()
        },
    }
}

fn step(asset: &str, body: &BodyId, jump: Option<Jump>) -> Step {
    Step {
        asset: asset.to_owned(),
        body: body.clone(),
        added: None,
        jump,
        new_id: None,
    }
}

/// A new id for the file `asset`, and the links that name it told about it.
fn new_id(
    systems: &Systems,
    asset: &str,
    linked: &[String],
    random: &mut Random,
) -> Result<Vec<Step>, Refusal> {
    let old = system(systems, asset)?.id.clone();
    let id = format!("{:016x}{:016x}", random.next(), random.next());
    let mut steps = vec![Step {
        new_id: Some(id.clone()),
        ..step(asset, &BodyId::new(""), None)
    }];
    for file in std::iter::once(asset).chain(linked.iter().map(String::as_str)) {
        for body in system(systems, file)?.bodies.values() {
            let Some(jump) = &body.jump else { continue };
            if jump.to_system_asset == asset && jump.to_system_id == old {
                let jump = Jump {
                    to_system_id: id.clone(),
                    ..jump.clone()
                };
                steps.push(step(file, &body.id, Some(jump)));
            }
        }
    }
    Ok(steps)
}

/// The steps of `request`. Every check is made before the first step, so a
/// refusal changes nothing.
pub fn plan(
    request: &Request,
    systems: &Systems,
    random: &mut Random,
) -> Result<Vec<Step>, Refusal> {
    match request {
        Request::NewId { asset, linked } => new_id(systems, asset, linked, random),
        Request::Link { from, to, two_way } => link(systems, from, to, *two_way, random),
        Request::Unlink { asset, body: id } => {
            let jump = jump_of(systems, asset, id)?;
            let mut steps = vec![step(asset, id, None)];
            let far = systems
                .get(&jump.to_system_asset)
                .and_then(|far| far.body(&jump.to_body));
            let back = far.and_then(|far| far.jump.as_ref());
            if back.is_some_and(|back| leads_to(systems, back, asset, id)) {
                body(systems, &jump.to_system_asset, &jump.to_body)?;
                steps.push(step(&jump.to_system_asset, &jump.to_body, None));
            }
            Ok(steps)
        }
        Request::WriteOtherEnd { asset, body: id } => {
            let jump = jump_of(systems, asset, id)?;
            let far = body(systems, &jump.to_system_asset, &jump.to_body)?;
            if let Some(back) = &far.jump {
                if !leads_to(systems, back, asset, id) {
                    return Err(Refusal::Taken(far.name.clone()));
                }
            }
            let back = repoint(far.jump.as_ref(), toward(systems, asset, id, true)?);
            let near = Jump {
                two_way: true,
                ..jump.clone()
            };
            Ok(vec![
                step(asset, id, Some(near)),
                step(&jump.to_system_asset, &jump.to_body, Some(back)),
            ])
        }
        Request::TwoWay {
            asset,
            body: id,
            on: true,
        } => plan(
            &Request::WriteOtherEnd {
                asset: asset.clone(),
                body: id.clone(),
            },
            systems,
            random,
        ),
        Request::TwoWay {
            asset,
            body: id,
            on: false,
        } => {
            let jump = jump_of(systems, asset, id)?;
            let near = Jump {
                two_way: false,
                ..jump.clone()
            };
            let mut steps = vec![step(asset, id, Some(near))];
            let far = systems
                .get(&jump.to_system_asset)
                .and_then(|far| far.body(&jump.to_body));
            let back = far.and_then(|far| far.jump.as_ref());
            if back.is_some_and(|back| leads_to(systems, back, asset, id)) {
                body(systems, &jump.to_system_asset, &jump.to_body)?;
                steps.push(step(&jump.to_system_asset, &jump.to_body, None));
            }
            Ok(steps)
        }
        Request::TurnRound { asset, body: id } => {
            let jump = jump_of(systems, asset, id)?;
            let far = body(systems, &jump.to_system_asset, &jump.to_body)?;
            if far
                .jump
                .as_ref()
                .is_some_and(|back| !leads_to(systems, back, asset, id))
            {
                return Err(Refusal::Taken(far.name.clone()));
            }
            let mut back = repoint(far.jump.as_ref(), toward(systems, asset, id, false)?);
            back.two_way = false;
            Ok(vec![
                step(asset, id, None),
                step(&jump.to_system_asset, &jump.to_body, Some(back)),
            ])
        }
        Request::Set {
            asset,
            body: id,
            flag,
            on,
        } => {
            let mut jump = jump_of(systems, asset, id)?.clone();
            match flag {
                Flag::Hidden => jump.hidden_at_first = *on,
                Flag::Unstable => jump.unstable = *on,
            }
            Ok(vec![step(asset, id, Some(jump))])
        }
        Request::Repath {
            asset,
            body: id,
            to,
        } => {
            let mut jump = jump_of(systems, asset, id)?.clone();
            jump.to_system_asset.clone_from(to);
            Ok(vec![step(asset, id, Some(jump))])
        }
    }
}

fn link(
    systems: &Systems,
    from: &End,
    to: &End,
    two_way: bool,
    random: &mut Random,
) -> Result<Vec<Step>, Refusal> {
    let names = |asset: &str| system(systems, asset).map(|system| system.name.clone());
    let (from_name, to_name) = (names(&from.asset)?, names(&to.asset)?);
    // Both ends may be in one file, so new points are made in a copy that has
    // the first when the second is made.
    let mut copies = Systems::new();
    let mut end = |end: &End, other: &str| -> Result<(BodyId, Option<Body>), Refusal> {
        if let Some(id) = &end.body {
            let found = body(systems, &end.asset, id)?;
            if !can_link(found) {
                return Err(Refusal::Gone);
            }
            return Ok((id.clone(), None));
        }
        if !copies.contains_key(&end.asset) {
            let original = system(systems, &end.asset)?.clone();
            copies.insert(end.asset.clone(), original);
        }
        let copy = copies
            .get_mut(&end.asset)
            .ok_or_else(|| Refusal::Unreadable(end.asset.clone()))?;
        let id = make_point(copy, other, random)
            .ok_or_else(|| Refusal::Unreadable(end.asset.clone()))?;
        let made = copy.body(&id).cloned();
        Ok((id, made))
    };
    let (near_id, near_added) = end(from, &to_name)?;
    let (far_id, far_added) = end(to, &from_name)?;
    if from.asset == to.asset && near_id == far_id {
        return Err(Refusal::Itself);
    }

    let jump_at = |asset: &str, id: &BodyId| {
        let old = systems.get(asset).and_then(|system| system.body(id));
        old.and_then(|body| body.jump.clone())
    };
    let old_near = jump_at(&from.asset, &near_id);
    let old_far = jump_at(&to.asset, &far_id);
    // A point that leads somewhere else is not taken over.
    let taken = |old: &Option<Jump>, asset: &str, id: &BodyId, other: &str, other_id: &BodyId| {
        let elsewhere = old
            .as_ref()
            .is_some_and(|jump| !leads_to(systems, jump, other, other_id));
        if elsewhere {
            let name = systems.get(asset).and_then(|system| system.body(id));
            return Err(Refusal::Taken(
                name.map_or_else(String::new, |body| body.name.clone()),
            ));
        }
        Ok(())
    };
    taken(&old_near, &from.asset, &near_id, &to.asset, &far_id)?;
    if two_way {
        taken(&old_far, &to.asset, &far_id, &from.asset, &near_id)?;
    }

    let toward = |asset: &str, id: &BodyId| toward(systems, asset, id, two_way);
    let near = repoint(old_near.as_ref(), toward(&to.asset, &far_id)?);
    let mut steps = vec![Step {
        asset: from.asset.clone(),
        body: near_id.clone(),
        added: near_added,
        jump: Some(near),
        new_id: None,
    }];
    if two_way {
        let far = repoint(old_far.as_ref(), toward(&from.asset, &near_id)?);
        steps.push(Step {
            asset: to.asset.clone(),
            body: far_id,
            added: far_added,
            jump: Some(far),
            new_id: None,
        });
    } else if far_added.is_some() {
        // A one-way link's new far end is only where ships arrive.
        steps.push(Step {
            asset: to.asset.clone(),
            body: far_id,
            added: far_added,
            jump: None,
            new_id: None,
        });
    }
    Ok(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn systems(names: &[&str]) -> Systems {
        names
            .iter()
            .map(|name| {
                let mut system = System::with_one_star(*name, BodyId::new("star0000"));
                system.id = (*name).to_owned();
                (name.to_string(), system)
            })
            .collect()
    }

    fn run(request: Request, systems: &mut Systems) -> Result<(), Refusal> {
        let steps = plan(&request, systems, &mut Random::new(7))?;
        for (asset, system) in systems.iter_mut() {
            let own: Vec<Step> = steps
                .iter()
                .filter(|s| s.asset == *asset)
                .cloned()
                .collect();
            apply(system, &own);
        }
        Ok(())
    }

    #[test]
    fn a_copy_takes_an_id_of_its_own() {
        let mut all = systems(&["sol", "other"]);
        let copy = all["sol"].clone();
        all.insert("sol - Copy".to_owned(), copy);
        // The shorter path keeps the id when nothing leads to either.
        let renewed = copies(&all, &BTreeSet::new());
        let wanted = Request::NewId {
            asset: "sol - Copy".to_owned(),
            linked: Vec::new(),
        };
        assert_eq!(renewed, std::slice::from_ref(&wanted));
        // A place in the galaxy counts for more than the name.
        let placed = BTreeSet::from(["sol - Copy".to_owned()]);
        let other_way = copies(&all, &placed);
        assert!(matches!(&other_way[..], [Request::NewId { asset, .. }] if asset == "sol"));
        run(wanted, &mut all).unwrap();
        assert_ne!(all["sol - Copy"].id, all["sol"].id);
        assert!(copies(&all, &BTreeSet::new()).is_empty());
    }

    fn new_link(a: &str, b: &str, two_way: bool) -> Request {
        let end = |asset: &str| End {
            asset: asset.to_owned(),
            body: None,
        };
        Request::Link {
            from: end(a),
            to: end(b),
            two_way,
        }
    }

    fn links(systems: &Systems, asset: &str) -> Vec<(BodyId, Jump)> {
        let bodies = systems[asset].bodies.values();
        bodies
            .filter_map(|b| Some((b.id.clone(), b.jump.clone()?)))
            .collect()
    }

    #[test]
    fn a_two_way_link_writes_both_ends() {
        let mut all = systems(&["a", "b"]);
        run(new_link("a", "b", true), &mut all).unwrap();
        let (a, b) = (links(&all, "a"), links(&all, "b"));
        assert_eq!(a[0].1.to_body, b[0].0);
        assert_eq!(b[0].1.to_body, a[0].0);
        assert_eq!(b[0].1.to_system_asset, "a");
    }

    #[test]
    fn unlinking_one_end_takes_both_and_keeps_the_points() {
        let mut all = systems(&["a", "b"]);
        run(new_link("a", "b", true), &mut all).unwrap();
        let bodies = all["a"].bodies.len() + all["b"].bodies.len();
        let body = links(&all, "b")[0].0.clone();
        let asset = "b".to_owned();
        run(Request::Unlink { asset, body }, &mut all).unwrap();
        assert!(links(&all, "a").is_empty() && links(&all, "b").is_empty());
        assert_eq!(all["a"].bodies.len() + all["b"].bodies.len(), bodies);
    }

    #[test]
    fn a_shortcut_makes_two_points_in_one_system() {
        let mut all = systems(&["a"]);
        run(new_link("a", "a", true), &mut all).unwrap();
        let found = links(&all, "a");
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].1.to_body, found[1].0);
    }

    #[test]
    fn one_way_can_be_turned_round_and_made_two_way() {
        let mut all = systems(&["a", "b"]);
        run(new_link("a", "b", false), &mut all).unwrap();
        assert!(links(&all, "b").is_empty());
        let body = links(&all, "a")[0].0.clone();
        let asset = "a".to_owned();
        run(Request::TurnRound { asset, body }, &mut all).unwrap();
        assert!(links(&all, "a").is_empty());
        let body = links(&all, "b")[0].0.clone();
        let asset = "b".to_owned();
        run(
            Request::TwoWay {
                asset,
                body,
                on: true,
            },
            &mut all,
        )
        .unwrap();
        assert_eq!(links(&all, "a").len(), 1);
    }

    #[test]
    fn a_point_that_leads_elsewhere_is_not_taken() {
        let mut all = systems(&["a", "b", "c"]);
        run(new_link("a", "b", true), &mut all).unwrap();
        let taken = links(&all, "b")[0].0.clone();
        let request = Request::Link {
            from: End {
                asset: "c".to_owned(),
                body: None,
            },
            to: End {
                asset: "b".to_owned(),
                body: Some(taken),
            },
            two_way: true,
        };
        let before = all.clone();
        assert!(matches!(run(request, &mut all), Err(Refusal::Taken(_))));
        assert_eq!(all, before);
    }
}
