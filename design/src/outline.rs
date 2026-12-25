//! The bodies as a tree, for the outliner.

use crate::chart::Reach;
use orrery_core::{Body, BodyId, System};
use std::collections::BTreeSet;

/// One line of the outliner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub id: BodyId,
    /// How far it is moved to the right.
    pub depth: usize,
    /// Something goes round it.
    pub parent: bool,
    /// What goes round it is not shown.
    pub folded: bool,
}

/// The tree, nearest first below each parent. With words to search for, only the
/// bodies whose name or tags have them, as a plain list.
pub fn lines(system: &System, folded: &BTreeSet<BodyId>, search: &str) -> Vec<Line> {
    let search = search.trim().to_lowercase();
    let mut lines = Vec::new();
    let mut seen = BTreeSet::new();
    let mut next = sorted(system, None);
    // Bodies whose parent is missing, or that go round themselves, come last. They
    // must be reachable, or nobody could repair them.
    let mut lost: Vec<&Body> = system.bodies.values().rev().collect();
    let mut depth_of_next: Vec<usize> = vec![0; next.len()];
    loop {
        let (body, depth) = match (next.pop(), depth_of_next.pop()) {
            (Some(body), Some(depth)) => (body, depth),
            _ => match lost.pop() {
                Some(body) if seen.contains(&body.id) => continue,
                Some(body) => (body, 0),
                None => break,
            },
        };
        if !seen.insert(body.id.clone()) {
            continue;
        }
        let children = sorted(system, Some(&body.id));
        let is_folded = search.is_empty() && !children.is_empty() && folded.contains(&body.id);
        if search.is_empty() || matches(body, &search) {
            lines.push(Line {
                id: body.id.clone(),
                depth: if search.is_empty() { depth } else { 0 },
                parent: !children.is_empty(),
                folded: is_folded,
            });
        }
        if is_folded {
            hide_below(system, &body.id, &mut seen);
        } else {
            depth_of_next.extend(children.iter().map(|_| depth + 1));
            next.extend(children);
        }
    }
    lines
}

fn matches(body: &Body, search: &str) -> bool {
    let has = |text: &String| text.to_lowercase().contains(search);
    has(&body.name) || body.type_name.as_ref().is_some_and(has) || body.tags.iter().any(has)
}

/// The children of a body, farthest first: the last one is taken first.
fn sorted<'a>(system: &'a System, parent: Option<&BodyId>) -> Vec<&'a Body> {
    let mut children = system.children(parent);
    // Stable, so bodies equally far out keep the order of the file.
    children.sort_by(|a, b| {
        let far = |body: &Body| Reach::of(body).average_km;
        far(a).total_cmp(&far(b))
    });
    children.reverse();
    children
}

fn hide_below(system: &System, id: &BodyId, seen: &mut BTreeSet<BodyId>) {
    for below in crate::edits::room::with_everything_below(system, id) {
        seen.insert(below);
    }
}

/// The parents that must be unfolded to show a body.
pub fn unfold_to(system: &System, id: &BodyId, folded: &mut BTreeSet<BodyId>) {
    for parent in system.ancestors(id) {
        folded.remove(&parent.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn halcyon() -> System {
        let text = include_str!("../../samples/halcyon.starsystem");
        orrery_core::from_text(text).unwrap().system
    }

    fn names(system: &System, folded: &BTreeSet<BodyId>, search: &str) -> Vec<String> {
        let lines = lines(system, folded, search);
        let names = lines
            .iter()
            .map(|line| system.body(&line.id).unwrap().name.clone());
        names.collect()
    }

    #[test]
    fn every_body_is_there_once_and_folding_hides_what_is_below() {
        let system = halcyon();
        let open = BTreeSet::new();
        assert_eq!(names(&system, &open, "").len(), system.bodies.len());
        let planet = system.bodies.values().find(|b| b.name == "Osmund").unwrap();
        let below = crate::edits::room::with_everything_below(&system, &planet.id).len() - 1;
        assert!(below > 0);
        let folded = BTreeSet::from([planet.id.clone()]);
        let left = names(&system, &folded, "");
        assert_eq!(left.len(), system.bodies.len() - below);
        // Searching looks inside folded bodies too.
        assert!(names(&system, &folded, "osmund").len() > 1);
    }

    #[test]
    fn lost_bodies_and_loops_are_still_listed() {
        let mut system = halcyon();
        let osmund = system.bodies.values().find(|b| b.name == "Osmund").unwrap();
        let (id, moon) = (
            osmund.id.clone(),
            system.children(Some(&osmund.id))[0].id.clone(),
        );
        // It goes round its own moon now.
        system.bodies.get_mut(&id).unwrap().parent = Some(moon);
        assert_eq!(
            names(&system, &BTreeSet::new(), "").len(),
            system.bodies.len()
        );
    }
}
