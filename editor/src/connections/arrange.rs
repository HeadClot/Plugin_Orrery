//! Where the systems are. Every move is written to the galaxy file at once, as no
//! tab is that file and nothing would ask before its changes were lost. *Undo* in
//! *Connections* takes moves back.

use crate::galaxy::{self, Change};
use crate::StarSystemEditor;
use editor_task_queue::{TaskDescription, TaskDuration};
use gpui::*;
use orrery_design::galaxy as galaxy_of;
use orrery_design::network;
use std::collections::BTreeMap;
use ui_common::in_task::InTask as _;

/// How many moves can be taken back.
const MOST_MOVES: usize = 100;

#[derive(Default)]
pub(crate) struct Moves {
    done: Vec<Vec<Change>>,
    undone: Vec<Vec<Change>>,
}

impl Moves {
    fn made(&mut self, changes: Vec<Change>) {
        self.undone.clear();
        self.done.push(changes);
        if self.done.len() > MOST_MOVES {
            self.done.remove(0);
        }
    }
}

impl StarSystemEditor {
    pub(crate) fn can_undo_move(&self) -> bool {
        !self.connections.moves.done.is_empty()
    }

    pub(crate) fn can_redo_move(&self) -> bool {
        !self.connections.moves.undone.is_empty()
    }

    /// Where the node of `asset` is, in light years.
    pub(super) fn place_of(&self, asset: &str) -> [f64; 3] {
        let view = &self.connections;
        let at = view.places.get(asset).copied().unwrap_or_default();
        let node = view.network.node_of(asset);
        let entry = node.and_then(|node| galaxy_of::matched(&view.galaxy, &view.network)[node]);
        let z = entry.map_or(0.0, |entry| view.galaxy.systems[entry].place[2]);
        galaxy_of::to_place(at, z)
    }

    /// Keeps the places of the systems in `moved`, which are on screen already;
    /// each comes with where it was. While there is no galaxy file, every system
    /// is put in it, so that the others stay where they are seen.
    pub(super) fn keep_places(&mut self, moved: Vec<(String, [f64; 2])>, cx: &mut Context<Self>) {
        let was: BTreeMap<String, [f64; 2]> = moved.into_iter().collect();
        let view = &self.connections;
        let matched = galaxy_of::matched(&view.galaxy, &view.network);
        let first = view.galaxy.is_empty();
        let changes: Vec<Change> = view
            .network
            .nodes
            .iter()
            .zip(matched)
            .filter(|(node, _)| first || was.contains_key(&node.asset))
            .map(|(node, entry)| {
                let now = view.places.get(&node.asset).copied().unwrap_or_default();
                let before = entry.map(|entry| view.galaxy.systems[entry].place);
                let after = galaxy_of::to_place(now, before.map_or(0.0, |place| place[2]));
                Change {
                    asset: node.asset.clone(),
                    id: node.id.clone(),
                    before,
                    after: Some(after),
                    was: Some(was.get(&node.asset).copied().unwrap_or(now)),
                    now: Some(now),
                }
            })
            .filter(|change| change.before != change.after)
            .collect();
        self.make_move(changes, cx);
    }

    /// Makes a change of places that can be taken back.
    pub(super) fn make_move(&mut self, changes: Vec<Change>, cx: &mut Context<Self>) {
        if changes.is_empty() || self.connections.galaxy_problem.is_some() {
            return;
        }
        self.connections.moves.made(changes.clone());
        self.apply_move(changes, cx);
    }

    pub(crate) fn undo_move(&mut self, back: bool, cx: &mut Context<Self>) {
        let moves = &mut self.connections.moves;
        let (from, to) = if back {
            (&mut moves.done, &mut moves.undone)
        } else {
            (&mut moves.undone, &mut moves.done)
        };
        let Some(changes) = from.pop() else {
            return;
        };
        to.push(changes.clone());
        let changes = if back {
            changes.iter().map(Change::turned_round).collect()
        } else {
            changes
        };
        self.apply_move(changes, cx);
    }

    /// Shows the change and writes it.
    fn apply_move(&mut self, changes: Vec<Change>, cx: &mut Context<Self>) {
        let view = &mut self.connections;
        view.asks_arrange = false;
        for change in &changes {
            let network = &view.network;
            let gone = |asset: &str| network.node_of(asset).is_none();
            view.galaxy
                .set(&change.asset, &change.id, change.after, gone);
            if let Some(now) = change.now {
                view.places.insert(change.asset.clone(), now);
            }
        }
        cx.notify();
        let Some(project) = self.project.clone() else {
            return;
        };
        galaxy::queue(project, changes);
        let about = TaskDescription::new("Save the galaxy", "orrery", TaskDuration::Short);
        cx.in_task(
            about,
            |_| galaxy::flush(),
            |this, written, cx| {
                if let Err(why) = written {
                    this.connections.galaxy_problem = Some(why);
                    cx.notify();
                }
            },
        )
        .detach();
    }

    /// The galaxy file was changed from outside the view.
    pub(crate) fn fresh_places(&mut self, cx: &mut Context<Self>) {
        if self.connections.on {
            // What is on screen counts no more than the file.
            self.read_network(cx);
        }
    }

    /// Lays the whole network out again. When there is a galaxy file this changes
    /// every distance, so it asks first.
    pub(crate) fn arrange_network(&mut self, cx: &mut Context<Self>) {
        if !self.connections.galaxy.is_empty() && !self.connections.asks_arrange {
            self.connections.asks_arrange = true;
            cx.notify();
            return;
        }
        let view = &mut self.connections;
        view.asks_arrange = false;
        let places = network::places(&view.network, &BTreeMap::new());
        let mut moved = Vec::new();
        for (node, place) in view.network.nodes.iter().zip(places) {
            let was = view.places.insert(node.asset.clone(), place);
            moved.push((node.asset.clone(), was.unwrap_or(place)));
        }
        self.keep_places(moved, cx);
        self.fit_network(cx);
    }

    /// Puts into the place fields what is chosen, when it is another system or
    /// it has moved.
    pub(crate) fn fresh_place_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = &self.connections;
        let Some(super::Picked::System(asset)) = view.picked.clone().filter(|_| view.on) else {
            self.connections.fields_show = None;
            return;
        };
        let at = view.places.get(&asset).copied().unwrap_or_default();
        let shown = Some((asset.clone(), at));
        if view.fields_show == shown {
            return;
        }
        let place = self.place_of(&asset);
        let fields = [
            self.connections.x_field.clone(),
            self.connections.y_field.clone(),
        ];
        for (field, value) in fields.iter().zip(place) {
            field.update(cx, |input, cx| {
                input.set_value(format!("{value}"), window, cx);
            });
        }
        self.connections.fields_show = shown;
    }

    /// A place was typed into the fields.
    pub(crate) fn place_typed(&mut self, cx: &mut Context<Self>) {
        let view = &self.connections;
        let Some((asset, _)) = view.fields_show.clone() else {
            return;
        };
        let mut place = self.place_of(&asset);
        let fields = [&view.x_field, &view.y_field];
        for (value, field) in place.iter_mut().zip(fields) {
            let typed = field.read(cx).value().trim().replace(',', ".");
            if let Some(typed) = typed.parse::<f64>().ok().filter(|v| v.is_finite()) {
                *value = typed;
            }
        }
        let now = galaxy_of::to_graph(place);
        let was = self.connections.places.insert(asset.clone(), now);
        // What was not a number is put back.
        self.connections.fields_show = None;
        self.keep_places(vec![(asset, was.unwrap_or(now))], cx);
        cx.notify();
    }
}
