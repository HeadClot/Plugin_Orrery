//! *Connections*: every system of the project as a node and every link as a line.
//! It takes the place of the map in the same panels, so saved layouts stay as
//! they are.
//!
//! - [`graph`]: the graph in the middle, and the card that makes a link.
//! - [`panels`]: the list, the inspector and the problems beside it.
//! - [`arrange`]: where the systems are, which is kept in the galaxy file.
//! - [`places`]: where the nodes were before there was a galaxy file.
//!
//! The network is plain data from `orrery_design::network`, read in a task from
//! every system file. Changes go through `crate::linking`.

mod arrange;
mod graph;
mod panels;
mod places;

use crate::{galaxy, linking, StarSystemEditor};
use editor_task_queue::{TaskDescription, TaskDuration};
use glam::DVec2;
use gpui::*;
use orrery_core::galaxy::Galaxy;
use orrery_core::BodyId;
use orrery_design::galaxy as galaxy_of;
use orrery_design::linking::Request;
use orrery_design::network::{self, Network};
use rust_i18n::t;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use ui::input::InputState;
use ui_common::in_task::InTask as _;

/// Where the nodes were before there was a galaxy file. It blocks.
pub(crate) fn old_places(project: &std::path::Path) -> BTreeMap<String, [f64; 2]> {
    places::read(project)
}

/// What is chosen in the view.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Picked {
    System(String),
    /// A line, by the file and point it starts at.
    Line(String, BodyId),
}

/// What the mouse is doing while a button is down.
enum Pull {
    Pan(DVec2),
    Node {
        asset: String,
        /// From the pointer to the node, in the graph.
        offset: DVec2,
        /// Where it was when it was taken.
        was: [f64; 2],
        moved: bool,
    },
    Link {
        from: String,
        /// Where the pointer is, in the graph.
        to: DVec2,
    },
}

/// The card that comes up when a link was dragged.
struct LinkCard {
    from: String,
    to: String,
    /// `None` makes a new point.
    from_point: Option<BodyId>,
    to_point: Option<BodyId>,
    two_way: bool,
    /// Where the drag ended, from the corner of the graph.
    at: DVec2,
}

pub(crate) struct Connections {
    pub(crate) on: bool,
    network: Network,
    /// The network has been read at least once.
    loaded: bool,
    places: BTreeMap<String, [f64; 2]>,
    /// The galaxy file, as it was read with the changes made since.
    galaxy: Galaxy,
    /// Why the galaxy file cannot be read or written.
    galaxy_problem: Option<String>,
    /// The moves that can be taken back and made again.
    moves: arrange::Moves,
    /// *Arrange* waits for a yes.
    asks_arrange: bool,
    /// A second system, to measure to.
    other: Option<String>,
    pub(crate) distances: bool,
    pub(crate) grid: bool,
    /// The fields of the chosen system's place, and what was typed into them.
    x_field: Entity<InputState>,
    y_field: Entity<InputState>,
    fields_show: Option<(String, [f64; 2])>,
    pan: DVec2,
    zoom: f64,
    /// All of it has been brought into view once.
    fitted: bool,
    picked: Option<Picked>,
    pull: Option<Pull>,
    card: Option<LinkCard>,
    pub(crate) search: Entity<InputState>,
    /// Where the graph was last drawn.
    area: Rc<Cell<Bounds<Pixels>>>,
    /// Why the last change could not be made.
    problem: Option<String>,
    /// The state of the open system the network was read with.
    seen: Option<u64>,
    /// Moved files that were already pointed at, so that a failure is not
    /// tried for ever.
    followed: BTreeSet<(String, BodyId)>,
    reading: Option<Task<()>>,
}

impl Connections {
    pub(crate) fn new(
        search: Entity<InputState>,
        x_field: Entity<InputState>,
        y_field: Entity<InputState>,
    ) -> Self {
        Self {
            on: false,
            network: Network::default(),
            loaded: false,
            places: BTreeMap::new(),
            galaxy: Galaxy::default(),
            galaxy_problem: None,
            moves: arrange::Moves::default(),
            asks_arrange: false,
            other: None,
            distances: true,
            grid: true,
            x_field,
            y_field,
            fields_show: None,
            pan: DVec2::ZERO,
            zoom: 1.0,
            fitted: false,
            picked: None,
            pull: None,
            card: None,
            search,
            area: Rc::default(),
            problem: None,
            seen: None,
            followed: BTreeSet::new(),
            reading: None,
        }
    }

    fn name_of(&self, asset: &str) -> String {
        let at = self.network.node_of(asset);
        at.map_or_else(
            || asset.to_owned(),
            |at| self.network.nodes[at].name.clone(),
        )
    }
}

impl StarSystemEditor {
    /// Shows the map or the connections.
    pub(crate) fn show_connections(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.connections.on == on {
            return;
        }
        self.finish_typing(cx);
        self.close_card(cx);
        self.connections.on = on;
        self.connections.card = None;
        self.connections.pull = None;
        if on {
            self.read_network(cx);
        }
        cx.notify();
    }

    /// Reads the network again when the open system changed, also by undo.
    pub(crate) fn fresh_network(&mut self, cx: &mut Context<Self>) {
        if !self.connections.on {
            return;
        }
        let edits = self.map().map(|map| map.borrow().edits());
        if edits != self.connections.seen {
            self.connections.seen = edits;
            self.read_network(cx);
        }
    }

    /// Reads every system of the project, in the background.
    pub(crate) fn read_network(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.project.clone() else {
            return;
        };
        let this = cx.entity();
        // Later: this tab is one of those that are read, and it is in use now.
        cx.defer(move |cx| {
            let open = linking::open_systems(&project, cx);
            this.update(cx, |this, cx| {
                let about =
                    TaskDescription::new("Read jump connections", "orrery", TaskDuration::Short);
                let open: Vec<_> = open
                    .into_iter()
                    .map(|(asset, (_, system, unsaved))| (asset, system, unsaved))
                    .collect();
                this.connections.reading = Some(cx.in_task(
                    about,
                    move |_| {
                        let mut all = linking::all_systems(&project);
                        let mut unsaved = BTreeSet::new();
                        // What is open counts, not what is in the file.
                        for (asset, system, changed) in open {
                            if changed {
                                unsaved.insert(asset.clone());
                            }
                            all.insert(asset, system);
                        }
                        let network = linking::network_of(&all, |asset| unsaved.contains(asset));
                        let copies = linking::copies(&project, &all);
                        (
                            network,
                            copies,
                            galaxy::read(&project),
                            places::read(&project),
                        )
                    },
                    |this, (network, copies, read, remembered), cx| {
                        this.take_network(network, copies, read, remembered, cx);
                    },
                ));
            });
        });
    }

    fn take_network(
        &mut self,
        network: Network,
        copies: Vec<Request>,
        read: Result<Galaxy, String>,
        mut remembered: BTreeMap<String, [f64; 2]>,
        cx: &mut Context<Self>,
    ) {
        let view = &mut self.connections;
        view.reading = None;
        // What is on screen stays where it is.
        remembered.extend(view.places.iter().map(|(a, p)| (a.clone(), *p)));
        match read {
            Ok(read) => {
                // What the galaxy file says counts, also over what is on screen.
                for (node, entry) in network
                    .nodes
                    .iter()
                    .zip(galaxy_of::matched(&read, &network))
                {
                    if let Some(entry) = entry {
                        let at = galaxy_of::to_graph(read.systems[entry].place);
                        remembered.insert(node.asset.clone(), at);
                    }
                }
                view.galaxy = read;
                view.galaxy_problem = None;
            }
            Err(why) => {
                view.galaxy = Galaxy::default();
                view.galaxy_problem = Some(why);
            }
        }
        let places = network::places(&network, &remembered);
        view.places = network
            .nodes
            .iter()
            .map(|node| node.asset.clone())
            .zip(places)
            .collect();
        let moved: Vec<Request> = network
            .moved()
            .into_iter()
            .filter(|(asset, body, _)| view.followed.insert((asset.clone(), body.clone())))
            .map(|(asset, body, to)| Request::Repath { asset, body, to })
            .collect();
        // Once each, so that a file that cannot be written is not tried for ever.
        let mut changes: Vec<Request> = copies
            .into_iter()
            .filter(|request| {
                matches!(request, Request::NewId { asset, .. }
                    if view.followed.insert((asset.clone(), BodyId::new(""))))
            })
            .collect();
        let copied = !changes.is_empty();
        changes.extend(moved);
        view.network = network;
        view.loaded = true;
        cx.notify();
        if copied {
            self.say(t!("Orrery.Jump.Copied").to_string(), cx);
        }
        if !changes.is_empty() {
            self.network_change(changes, cx);
        }
    }

    /// Makes a change of links that was asked for in the view.
    fn network_change(&mut self, requests: Vec<Request>, cx: &mut Context<Self>) {
        self.connections.problem = None;
        self.change_links(
            requests,
            |this, outcome, cx| {
                match outcome {
                    Ok(0) => {}
                    Ok(_) => this.say(t!("Orrery.Jump.OtherUnsaved").to_string(), cx),
                    Err(why) => this.connections.problem = Some(why),
                }
                this.read_network(cx);
                cx.notify();
            },
            cx,
        );
    }

    /// Opens a system in its map.
    fn open_system(&mut self, asset: String, body: Option<BodyId>, cx: &mut Context<Self>) {
        let own = self.project.as_ref();
        let own = own.and_then(|project| linking::asset_of(project, self.path()));
        if own.as_deref() == Some(asset.as_str()) {
            self.show_connections(false, cx);
            if let Some(body) = body {
                self.pick_when_open(body, cx);
            }
        } else {
            crate::open::open_map(asset, body);
        }
    }

    /// Chooses again where a broken link leads, on the map of its system.
    fn pick_again_from(&mut self, asset: String, body: BodyId, cx: &mut Context<Self>) {
        let own = self.project.as_ref();
        let own = own.and_then(|project| linking::asset_of(project, self.path()));
        if own.as_deref() == Some(asset.as_str()) {
            self.pick_again(body, cx);
        } else {
            crate::open::pick_again(asset, body);
        }
    }

    /// Chooses a system and brings it to the middle.
    fn go_to_system(&mut self, asset: &str, cx: &mut Context<Self>) {
        let view = &mut self.connections;
        if let Some(place) = view.places.get(asset) {
            view.pan = -DVec2::from_array(*place) * view.zoom;
        }
        view.picked = Some(Picked::System(asset.to_owned()));
        cx.notify();
    }

    /// Brings every system into view.
    pub(crate) fn fit_network(&mut self, cx: &mut Context<Self>) {
        let view = &mut self.connections;
        let size = view.area.get().size;
        let size = DVec2::new(
            f64::from(f32::from(size.width)),
            f64::from(f32::from(size.height)),
        );
        if view.places.is_empty() || size.x <= 0.0 {
            return;
        }
        let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        for place in view.places.values() {
            low = low.min(DVec2::from_array(*place));
            high = high.max(DVec2::from_array(*place));
        }
        // Room for the ghost of a broken link and for the names.
        high.x += 150.0;
        let wide = (high - low).max(DVec2::ONE);
        view.zoom = ((size.x - 90.0) / wide.x)
            .min((size.y - 110.0) / wide.y)
            .clamp(graph::LEAST_ZOOM, 1.4);
        view.pan = -(low + high) * 0.5 * view.zoom;
        view.fitted = true;
        cx.notify();
    }
}
