//! Every system of a project and the links between them, as plain data: what the
//! *Connections* view draws, lists and warns about.

use orrery_core::model::Jump;
use orrery_core::{color, BodyId, System};
use std::collections::BTreeMap;

use crate::edits::jump::can_link;

/// The colour of a system without a star.
const NO_STAR: [f32; 3] = [0.45, 0.6, 1.0];

/// A body that leads somewhere, or could.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub id: BodyId,
    pub name: String,
    pub jump: Option<Jump>,
}

/// One system file.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// The path of the file, as the project writes it. Nodes are told apart by
    /// this, never by the id: copied files share one for a while.
    pub asset: String,
    pub id: String,
    pub name: String,
    pub colour: [f32; 3],
    /// Open with changes that are not in the file.
    pub unsaved: bool,
    pub points: Vec<Point>,
}

impl Node {
    pub fn of(asset: &str, system: &System, unsaved: bool) -> Self {
        let colour = system
            .bodies
            .values()
            .find_map(|body| body.star.as_ref())
            .map_or(NO_STAR, color::starlight);
        let points = system
            .bodies
            .values()
            .filter(|body| body.jump.is_some() || can_link(body))
            .map(|body| Point {
                id: body.id.clone(),
                name: body.name.clone(),
                jump: body.jump.clone(),
            })
            .collect();
        Self {
            asset: asset.to_owned(),
            id: system.id.clone(),
            name: system.name.clone(),
            colour,
            unsaved,
            points,
        }
    }

    pub fn point(&self, id: &BodyId) -> Option<&Point> {
        self.points.iter().find(|point| point.id == *id)
    }

    /// The points that lead nowhere yet.
    pub fn free(&self) -> impl Iterator<Item = &Point> {
        self.points.iter().filter(|point| point.jump.is_none())
    }
}

/// One end of a line: a node by its place in the list, and a point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ref {
    pub node: usize,
    pub point: BodyId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Two ways, or one way on purpose.
    Fine,
    /// Meant to lead back, and the far end does not.
    Half,
    /// The far system or point is not there.
    Gone,
}

/// One connection: a link, or the two links of a two-way pair.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub from: Ref,
    /// `None` when the far end is gone.
    pub to: Option<Ref>,
    pub two_way: bool,
    pub state: State,
    /// Either end is hidden at first.
    pub hidden: bool,
    /// Either end is unstable.
    pub unstable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// A line with nothing at its far end.
    Gone { line: usize },
    /// A two-way line that does not lead back.
    Half { line: usize },
    /// A system with no way in or out.
    Alone { node: usize },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Network {
    pub nodes: Vec<Node>,
}

impl Network {
    pub fn new(mut nodes: Vec<Node>) -> Self {
        nodes.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.asset.cmp(&b.asset)));
        Self { nodes }
    }

    pub fn node_of(&self, asset: &str) -> Option<usize> {
        self.nodes.iter().position(|node| node.asset == asset)
    }

    /// The node a link leads to: the file it names, or else the only file with
    /// its id, which was renamed or moved.
    pub fn target(&self, jump: &Jump) -> Option<usize> {
        if let Some(at) = self.node_of(&jump.to_system_asset) {
            return Some(at);
        }
        if jump.to_system_id.is_empty() {
            return None;
        }
        let mut same = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(_, node)| node.id == jump.to_system_id);
        let (at, _) = same.next()?;
        same.next().is_none().then_some(at)
    }

    /// Links whose far file is elsewhere now, with where it is.
    pub fn moved(&self) -> Vec<(String, BodyId, String)> {
        let mut moved = Vec::new();
        for node in &self.nodes {
            for point in &node.points {
                let Some(jump) = &point.jump else { continue };
                if self.node_of(&jump.to_system_asset).is_some() {
                    continue;
                }
                if let Some(at) = self.target(jump) {
                    let to = self.nodes[at].asset.clone();
                    moved.push((node.asset.clone(), point.id.clone(), to));
                }
            }
        }
        moved
    }

    /// There are links elsewhere in the project, and none leads to `asset`.
    /// Whether it has a way out itself is for the caller, who has the system as
    /// it is now.
    pub fn no_way_in(&self, asset: &str) -> bool {
        let own = self.node_of(asset);
        let others = self.nodes.iter().enumerate();
        let mut jumps = others
            .filter(|(at, _)| Some(*at) != own)
            .flat_map(|(_, node)| node.points.iter())
            .filter_map(|point| point.jump.as_ref())
            .peekable();
        jumps.peek().is_some() && !jumps.any(|jump| own.is_some() && self.target(jump) == own)
    }

    /// The names of the systems with a link to one of the bodies of `asset` that
    /// are about to go, sorted. A link from a body that goes too does not count.
    pub fn leading_to(&self, asset: &str, gone: &[BodyId]) -> Vec<String> {
        let Some(own) = self.node_of(asset) else {
            return Vec::new();
        };
        let leads = |at: usize, point: &Point| {
            let goes = at == own && gone.contains(&point.id);
            let jump = point.jump.as_ref().filter(|_| !goes);
            jump.is_some_and(|jump| gone.contains(&jump.to_body) && self.target(jump) == Some(own))
        };
        let names = self
            .nodes
            .iter()
            .enumerate()
            .filter(|(at, node)| node.points.iter().any(|point| leads(*at, point)))
            .map(|(_, node)| node.name.clone());
        let names: std::collections::BTreeSet<String> = names.collect();
        names.into_iter().collect()
    }

    /// Every connection, each two-way pair once.
    pub fn lines(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        for (at, node) in self.nodes.iter().enumerate() {
            for point in &node.points {
                let Some(jump) = &point.jump else { continue };
                let from = Ref {
                    node: at,
                    point: point.id.clone(),
                };
                let far = self.target(jump).and_then(|far| {
                    let there = self.nodes[far].point(&jump.to_body)?;
                    Some((far, there))
                });
                let Some((far, there)) = far else {
                    lines.push(Line {
                        from,
                        to: None,
                        two_way: jump.two_way,
                        state: State::Gone,
                        hidden: jump.hidden_at_first,
                        unstable: jump.unstable,
                    });
                    continue;
                };
                let back = there
                    .jump
                    .as_ref()
                    .filter(|back| back.to_body == point.id && self.target(back) == Some(at));
                // The pair is taken at its first end.
                if back.is_some() && (far, &there.id) < (at, &point.id) {
                    continue;
                }
                let two_way = jump.two_way || back.is_some_and(|back| back.two_way);
                let state = if two_way && back.is_none() {
                    State::Half
                } else {
                    State::Fine
                };
                lines.push(Line {
                    from,
                    to: Some(Ref {
                        node: far,
                        point: there.id.clone(),
                    }),
                    two_way,
                    state,
                    hidden: jump.hidden_at_first || back.is_some_and(|b| b.hidden_at_first),
                    unstable: jump.unstable || back.is_some_and(|b| b.unstable),
                });
            }
        }
        lines
    }

    /// What is wrong, worst first.
    pub fn troubles(&self, lines: &[Line]) -> Vec<Trouble> {
        let of = |state: State| {
            lines
                .iter()
                .enumerate()
                .filter(move |(_, line)| line.state == state)
                .map(|(at, _)| at)
        };
        let mut found: Vec<Trouble> = of(State::Gone).map(|line| Trouble::Gone { line }).collect();
        found.extend(of(State::Half).map(|line| Trouble::Half { line }));
        let alone = (0..self.nodes.len()).filter(|&node| {
            !lines.iter().any(|line| {
                line.from.node == node || line.to.as_ref().is_some_and(|to| to.node == node)
            })
        });
        found.extend(alone.map(|node| Trouble::Alone { node }));
        found
    }
}

/// The distance linked systems settle at, in the units of the graph.
const REST: f64 = 190.0;
const ROUNDS: usize = 300;
const MOST_STEP: f64 = 12.0;

/// A simple spring layout: linked systems pull together and all systems push
/// apart. The same input gives the same places.
pub fn arrange(count: usize, edges: &[(usize, usize)]) -> Vec<[f64; 2]> {
    // Start on a spiral, so that no two begin in one place.
    let mut at: Vec<[f64; 2]> = (0..count)
        .map(|i| {
            let (angle, radius) = (i as f64 * 2.4, 110.0 * (i as f64).sqrt());
            [radius * angle.cos(), radius * angle.sin()]
        })
        .collect();
    for _ in 0..ROUNDS {
        let mut push = vec![[0.0_f64; 2]; count];
        for a in 0..count {
            for b in 0..count {
                if a == b {
                    continue;
                }
                let (dx, dy) = (at[a][0] - at[b][0], at[a][1] - at[b][1]);
                let square = (dx * dx + dy * dy).max(100.0);
                push[a][0] += dx / square * 900.0;
                push[a][1] += dy / square * 900.0;
            }
        }
        for &(a, b) in edges {
            if a == b {
                continue;
            }
            let (dx, dy) = (at[b][0] - at[a][0], at[b][1] - at[a][1]);
            let long = dx.hypot(dy).max(1.0);
            let pull = (long - REST) * 0.01 / long;
            push[a][0] += dx * pull;
            push[a][1] += dy * pull;
            push[b][0] -= dx * pull;
            push[b][1] -= dy * pull;
        }
        for (place, push) in at.iter_mut().zip(push) {
            for axis in 0..2 {
                let step = push[axis] - place[axis] * 0.002;
                place[axis] += step.clamp(-MOST_STEP, MOST_STEP);
            }
        }
    }
    at
}

/// Places for every node: those that are remembered, and the layout for the rest,
/// moved beside what is remembered.
pub fn places(network: &Network, remembered: &BTreeMap<String, [f64; 2]>) -> Vec<[f64; 2]> {
    let lines = network.lines();
    let edges: Vec<(usize, usize)> = lines
        .iter()
        .filter_map(|line| Some((line.from.node, line.to.as_ref()?.node)))
        .collect();
    let fresh = arrange(network.nodes.len(), &edges);
    let known: Vec<[f64; 2]> = network
        .nodes
        .iter()
        .filter_map(|node| remembered.get(&node.asset).copied())
        .collect();
    let right = known
        .iter()
        .map(|at| at[0])
        .fold(f64::NEG_INFINITY, f64::max);
    let left = fresh.iter().map(|at| at[0]).fold(f64::INFINITY, f64::min);
    let shift = if known.is_empty() {
        0.0
    } else {
        right - left + REST
    };
    network
        .nodes
        .iter()
        .zip(fresh)
        .map(|(node, fresh)| {
            remembered
                .get(&node.asset)
                .copied()
                .unwrap_or([fresh[0] + shift, fresh[1]])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(id: &str, to: Option<(&str, &str, bool)>) -> Point {
        Point {
            id: BodyId::new(id),
            name: id.to_owned(),
            jump: to.map(|(asset, body, two_way)| Jump {
                to_system_asset: asset.to_owned(),
                to_body: BodyId::new(body),
                two_way,
                ..Default::default()
            }),
        }
    }

    fn node(asset: &str, points: Vec<Point>) -> Node {
        Node {
            asset: asset.to_owned(),
            id: format!("id-{asset}"),
            name: asset.to_owned(),
            colour: NO_STAR,
            unsaved: false,
            points,
        }
    }

    #[test]
    fn links_into_a_system_are_known() {
        let network = Network::new(vec![
            node("a", vec![point("p", Some(("b", "q", false)))]),
            node(
                "b",
                vec![point("q", None), point("u", Some(("b", "q", false)))],
            ),
            node("c", vec![point("r", Some(("b", "q", true)))]),
        ]);
        let gone = [BodyId::new("q"), BodyId::new("u")];
        assert_eq!(network.leading_to("b", &gone), ["a", "c"]);
        assert_eq!(network.leading_to("b", &gone[..1]), ["a", "b", "c"]);
        assert!(network.no_way_in("a"));
        assert!(!network.no_way_in("b"));
        let alone = Network::new(vec![node("a", vec![]), node("b", vec![])]);
        assert!(!alone.no_way_in("a"));
    }

    #[test]
    fn a_pair_is_one_line_and_faults_are_found() {
        let network = Network::new(vec![
            node("a", vec![point("p", Some(("b", "q", true)))]),
            node("b", vec![point("q", Some(("a", "p", true)))]),
            node("c", vec![point("r", Some(("a", "nothing", true)))]),
            node("d", vec![point("s", Some(("b", "t", true)))]),
            node("e", vec![]),
        ]);
        let lines = network.lines();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].two_way && lines[0].state == State::Fine);
        let troubles = network.troubles(&lines);
        assert!(troubles.contains(&Trouble::Gone { line: 1 }));
        assert!(troubles.contains(&Trouble::Alone { node: 4 }));
    }

    #[test]
    fn a_renamed_file_is_found_by_a_single_id() {
        let mut link = point("p", Some(("old", "q", true)));
        link.jump.as_mut().unwrap().to_system_id = "id-new".to_owned();
        let network = Network::new(vec![
            node("a", vec![link]),
            node("new", vec![point("q", None)]),
        ]);
        assert_eq!(network.moved().len(), 1);
        assert_eq!(network.moved()[0].2, "new");
    }

    #[test]
    fn remembered_places_are_kept() {
        let network = Network::new(vec![node("a", vec![]), node("b", vec![])]);
        let remembered = BTreeMap::from([("b".to_owned(), [5.0, 6.0])]);
        let places = places(&network, &remembered);
        assert_eq!(places[1], [5.0, 6.0]);
        assert_ne!(places[0], places[1]);
    }
}
