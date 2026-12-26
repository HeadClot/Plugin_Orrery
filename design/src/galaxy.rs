//! The galaxy file beside the network of the *Connections* view: which system has
//! which entry, how places turn into the graph, and what is amiss.
//!
//! The graph has its own units, with `y` downwards. A place in the file is in
//! light years with `y` upwards.

use orrery_core::galaxy::{rounded, Galaxy};

use crate::network::Network;

/// Units of the graph to one light year.
pub const UNITS_PER_LY: f64 = 40.0;

pub fn to_graph(place: [f64; 3]) -> [f64; 2] {
    [place[0] * UNITS_PER_LY, -place[1] * UNITS_PER_LY]
}

/// The place for a spot in the graph, at the height `z`.
pub fn to_place(at: [f64; 2], z: f64) -> [f64; 3] {
    rounded([at[0] / UNITS_PER_LY, -at[1] / UNITS_PER_LY, z])
}

/// The entry of each node, in the order of the nodes.
pub fn matched(galaxy: &Galaxy, network: &Network) -> Vec<Option<usize>> {
    let gone = |asset: &str| network.node_of(asset).is_none();
    network
        .nodes
        .iter()
        .map(|node| {
            // Copied files share an id: then only the file tells them apart.
            let same = network.nodes.iter().filter(|other| other.id == node.id);
            let id = if same.count() == 1 { &node.id } else { "" };
            galaxy.find(&node.asset, id, gone)
        })
        .collect()
}

/// The entries that belong to no system.
pub fn lost(galaxy: &Galaxy, matched: &[Option<usize>]) -> Vec<usize> {
    (0..galaxy.systems.len())
        .filter(|at| !matched.contains(&Some(*at)))
        .collect()
}

/// The systems that have no entry. None while there is no galaxy file: then
/// nothing is amiss.
pub fn unplaced(galaxy: &Galaxy, matched: &[Option<usize>]) -> Vec<usize> {
    if galaxy.is_empty() {
        return Vec::new();
    }
    (0..matched.len())
        .filter(|node| matched[*node].is_none())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::Node;

    fn node(asset: &str, id: &str) -> Node {
        Node {
            asset: asset.to_owned(),
            id: id.to_owned(),
            name: asset.to_owned(),
            colour: [1.0; 3],
            unsaved: false,
            points: Vec::new(),
        }
    }

    #[test]
    fn places_go_to_the_graph_and_back() {
        let place = [1.5, -2.0, 3.0];
        assert_eq!(to_graph(place), [60.0, 80.0]);
        assert_eq!(to_place(to_graph(place), 3.0), place);
    }

    #[test]
    fn entries_without_a_system_and_systems_without_an_entry_are_told() {
        let network = Network::new(vec![node("a", "1"), node("b", "2")]);
        let mut galaxy = Galaxy::default();
        assert_eq!(
            unplaced(&galaxy, &matched(&galaxy, &network)),
            Vec::<usize>::new()
        );
        galaxy.set("a", "1", Some([0.0; 3]), |_| false);
        galaxy.set("gone", "9", Some([0.0; 3]), |_| false);
        let matched = matched(&galaxy, &network);
        assert_eq!(matched, [Some(0), None]);
        assert_eq!(lost(&galaxy, &matched), [1]);
        assert_eq!(unplaced(&galaxy, &matched), [1]);
    }

    #[test]
    fn copies_of_a_renamed_system_are_not_guessed_at() {
        let network = Network::new(vec![node("a", "1"), node("b", "1")]);
        let mut galaxy = Galaxy::default();
        galaxy.set("old", "1", Some([0.0; 3]), |_| false);
        assert_eq!(matched(&galaxy, &network), [None, None]);
    }
}
