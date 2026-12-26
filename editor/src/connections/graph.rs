//! The graph: how it is drawn, what the mouse does to it, and the card that
//! makes a link. Places in the graph are turned into pixels only when drawing,
//! and a click uses the same numbers.

use super::{LinkCard, Picked, Pull};
use crate::StarSystemEditor;
use glam::DVec2;
use gpui::*;
use orrery_core::galaxy::distance;
use orrery_core::BodyId;
use orrery_design::galaxy as galaxy_of;
use orrery_design::linking::{End, Request};
use orrery_design::network::{Line, Node, State};
use rust_i18n::t;
use ui::button::{Button, ButtonVariants as _};
use ui::menu::PopupMenuItem;
use ui::{h_flex, v_flex, ActiveTheme as _, Selectable as _, Sizable as _};

pub(super) const LEAST_ZOOM: f64 = 0.25;
const MOST_ZOOM: f64 = 2.5;
/// How much one pixel of the wheel zooms.
const ZOOM: f64 = 0.0016;
/// The radius of a system, of its *+*, and how near a click must be to a line.
const RADIUS: f64 = 12.0;
const PLUS: f64 = 8.0;
const PLUS_AT: DVec2 = DVec2::new(19.0, -19.0);
const NEAR_LINE: f64 = 7.0;
/// A link dropped this near a system, in the graph, links to it.
const DROP: f64 = 30.0;
/// Where a broken link ends, from its system.
const GHOST: DVec2 = DVec2::new(150.0, -30.0);
/// How far two links between the same systems are curved apart.
const APART: f64 = 60.0;
/// The steps of the grid, in light years, and the fewest pixels between lines.
const STEPS: [f64; 6] = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0];
const GRID_APART: f64 = 55.0;
/// Below this zoom only the chosen system is named.
const NAMES: f64 = 0.3;

const BACKGROUND: u32 = 0x070a11;
const GREY: u32 = 0x64748b;
const BLUE: u32 = 0x60a5fa;
const RED: u32 = 0xf87171;
const YELLOW: u32 = 0xfbbf24;

/// One line as it is drawn: the points of its curve, in the graph.
struct Drawn {
    line: Line,
    points: Vec<DVec2>,
}

impl Drawn {
    fn middle(&self) -> (DVec2, DVec2) {
        let at = self.points.len() / 2;
        let (a, b) = (self.points[at - 1], self.points[at]);
        ((a + b) * 0.5, (b - a).normalize_or(DVec2::X))
    }
}

/// How large the signs of a system are drawn: never tiny.
fn size(zoom: f64) -> f64 {
    zoom.max(0.75)
}

fn colour(rgb: [f32; 3], alpha: f32) -> Rgba {
    Rgba {
        r: rgb[0],
        g: rgb[1],
        b: rgb[2],
        a: alpha,
    }
}

fn curve(a: DVec2, b: DVec2, bend: f64) -> Vec<DVec2> {
    let side = (b - a).perp().normalize_or(DVec2::Y);
    let control = (a + b) * 0.5 + side * bend * 2.0;
    (0..=16)
        .map(|i| {
            let t = f64::from(i) / 16.0;
            a.lerp(control, t).lerp(control.lerp(b, t), t)
        })
        .collect()
}

/// A shortcut has both ends in one system: a loop on the node.
fn loop_at(a: DVec2, grow: f64) -> Vec<DVec2> {
    let centre = a + DVec2::new(0.0, -34.0 * grow);
    (0..=24)
        .map(|i| {
            let angle = std::f64::consts::TAU * f64::from(i) / 24.0 + std::f64::consts::FRAC_PI_2;
            centre + DVec2::new(angle.cos(), angle.sin()) * 30.0 * grow
        })
        .collect()
}

impl StarSystemEditor {
    fn place(&self, asset: &str) -> DVec2 {
        let place = self.connections.places.get(asset);
        place.map_or(DVec2::ZERO, |place| DVec2::from_array(*place))
    }

    fn drawn_lines(&self) -> Vec<Drawn> {
        let network = &self.connections.network;
        let lines = network.lines();
        // How many lines each pair of systems has, to curve them apart.
        let pair = |line: &Line| {
            let to = line.to.as_ref().map_or(usize::MAX, |to| to.node);
            (line.from.node.min(to), line.from.node.max(to))
        };
        let mut seen = std::collections::BTreeMap::new();
        let totals = lines
            .iter()
            .fold(std::collections::BTreeMap::new(), |mut all, line| {
                *all.entry(pair(line)).or_insert(0_usize) += 1;
                all
            });
        let mut drawn = Vec::new();
        for line in lines {
            let key = pair(&line);
            let nth = seen.entry(key).or_insert(0_usize);
            let index = *nth;
            *nth += 1;
            let a = self.place(&network.nodes[line.from.node].asset);
            let points = match &line.to {
                None => {
                    let ghost = a + GHOST + DVec2::new(0.0, 45.0 * index as f64);
                    curve(a, ghost, 0.0)
                }
                Some(to) if to.node == line.from.node => loop_at(a, 1.0 + 0.5 * index as f64),
                Some(to) => {
                    let b = self.place(&network.nodes[to.node].asset);
                    let total = totals[&key] as f64;
                    let bend = (index as f64 - (total - 1.0) * 0.5) * APART;
                    // Curved the same way whichever end it starts at.
                    let turned = if line.from.node > to.node { -1.0 } else { 1.0 };
                    curve(a, b, bend * turned)
                }
            };
            drawn.push(Drawn { line, points });
        }
        drawn
    }

    fn screen(&self, at: DVec2) -> DVec2 {
        let view = &self.connections;
        let size = view.area.get().size;
        let middle = DVec2::new(
            f64::from(f32::from(size.width)),
            f64::from(f32::from(size.height)),
        ) * 0.5;
        middle + view.pan + at * view.zoom
    }

    /// The pointer, from the corner of the graph.
    fn local(&self, at: Point<Pixels>) -> DVec2 {
        let origin = self.connections.area.get().origin;
        DVec2::new(
            f64::from(f32::from(at.x - origin.x)),
            f64::from(f32::from(at.y - origin.y)),
        )
    }

    fn world(&self, at: Point<Pixels>) -> DVec2 {
        let view = &self.connections;
        (self.local(at) - (self.screen(DVec2::ZERO) - view.pan) - view.pan) / view.zoom
    }

    fn node_under(&self, local: DVec2, at: DVec2, reach: f64) -> Option<String> {
        let size = size(self.connections.zoom);
        let nodes = self.connections.network.nodes.iter().rev();
        nodes.map(|node| node.asset.clone()).find(|asset| {
            (self.screen(self.place(asset)) + at * size).distance(local) <= reach * size
        })
    }

    fn line_under(&self, local: DVec2) -> Option<Picked> {
        let near = |drawn: &Drawn| {
            drawn.points.windows(2).any(|part| {
                let (a, b) = (self.screen(part[0]), self.screen(part[1]));
                let along = (local - a).dot(b - a) / (b - a).length_squared().max(1e-9);
                a.lerp(b, along.clamp(0.0, 1.0)).distance(local) <= NEAR_LINE
            })
        };
        let drawn = self.drawn_lines().into_iter().find(near)?;
        let asset = &self.connections.network.nodes[drawn.line.from.node].asset;
        Some(Picked::Line(asset.clone(), drawn.line.from.point))
    }

    fn graph_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.connections.card = None;
        let local = self.local(event.position);
        let world = self.world(event.position);
        if let Some(from) = self.node_under(local, PLUS_AT, PLUS + 2.0) {
            self.connections.pull = Some(Pull::Link { from, to: world });
        } else if let Some(asset) = self.node_under(local, DVec2::ZERO, RADIUS + 6.0) {
            // With Shift, a second system is measured to.
            let chosen =
                matches!(&self.connections.picked, Some(Picked::System(one)) if *one != asset);
            if event.modifiers.shift && chosen {
                self.connections.other = Some(asset);
                cx.notify();
                return;
            }
            self.connections.other = None;
            self.connections.picked = Some(Picked::System(asset.clone()));
            if event.click_count >= 2 {
                self.open_system(asset, None, cx);
                return;
            }
            let offset = self.place(&asset) - world;
            let was = self.place(&asset).to_array();
            self.connections.pull = Some(Pull::Node {
                asset,
                offset,
                was,
                moved: false,
            });
        } else if let Some(line) = self.line_under(local) {
            self.connections.other = None;
            self.connections.picked = Some(line);
        } else {
            self.connections.other = None;
            self.connections.picked = None;
            self.connections.pull = Some(Pull::Pan(local));
        }
        cx.notify();
    }

    fn graph_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let local = self.local(event.position);
        let world = self.world(event.position);
        let view = &mut self.connections;
        // The button was let go where nothing was heard of it.
        if view.pull.is_some() && event.pressed_button.is_none() {
            self.graph_up(event.position, cx);
            return;
        }
        match &mut view.pull {
            Some(Pull::Pan(last)) => {
                view.pan += local - *last;
                *last = local;
            }
            Some(Pull::Node {
                asset,
                offset,
                moved,
                ..
            }) => {
                *moved = true;
                view.places
                    .insert(asset.clone(), (world + *offset).to_array());
            }
            Some(Pull::Link { to, .. }) => *to = world,
            None => return,
        }
        cx.notify();
    }

    fn graph_up(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let at = self.local(position);
        let world = self.world(position);
        match self.connections.pull.take() {
            Some(Pull::Node {
                asset,
                was,
                moved: true,
                ..
            }) => self.keep_places(vec![(asset, was)], cx),
            Some(Pull::Link { from, .. }) => {
                let nodes = self.connections.network.nodes.iter();
                let to = nodes
                    .map(|node| node.asset.clone())
                    .find(|asset| self.place(asset).distance(world) < DROP);
                if let Some(to) = to {
                    self.connections.card = Some(LinkCard {
                        from,
                        to,
                        from_point: None,
                        to_point: None,
                        two_way: true,
                        at,
                    });
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn graph_wheel(&mut self, event: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let turned = f64::from(f32::from(event.delta.pixel_delta(px(100.0)).y));
        let before = self.world(event.position);
        let view = &mut self.connections;
        view.zoom =
            (view.zoom * (turned.clamp(-240.0, 240.0) * ZOOM).exp()).clamp(LEAST_ZOOM, MOST_ZOOM);
        let zoom = view.zoom;
        let after = self.world(event.position);
        self.connections.pan += (after - before) * zoom;
        cx.notify();
    }

    /// The middle panel while the connections are shown.
    pub(crate) fn graph(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.connections.loaded && !self.connections.fitted {
            if self.connections.area.get().size.width > px(0.0) {
                self.fit_network(cx);
            } else {
                // Its size is known after it has been drawn once.
                window.request_animation_frame();
            }
        }
        let faint = rgb(0x7c8594);
        let words = || div().absolute().left_3().text_xs().text_color(faint);
        let note = if !self.connections.loaded {
            t!("Orrery.Net.Reading")
        } else if self.connections.network.nodes.is_empty() {
            t!("Orrery.Net.Empty")
        } else {
            t!("Orrery.Net.About")
        };
        let galaxy_problem = self.connections.galaxy_problem.as_ref();
        let problem = self.connections.problem.clone().or_else(|| {
            galaxy_problem.map(|why| t!("Orrery.Net.GalaxyProblem", why = why).to_string())
        });
        let hint = problem
            .or_else(|| self.message.as_ref().map(|message| message.text.clone()))
            .unwrap_or_else(|| t!("Orrery.Net.Hint").to_string());
        div()
            .id("orrery-connections")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(BACKGROUND))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event, window, cx| this.graph_down(event, window, cx)),
            )
            .on_mouse_move(cx.listener(|this, event, _, cx| this.graph_move(event, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| this.graph_up(event.position, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| this.graph_up(event.position, cx)),
            )
            .on_scroll_wheel(cx.listener(|this, event, _, cx| this.graph_wheel(event, cx)))
            .child(self.painted(cx))
            .children(self.labels(cx))
            .child(words().top_2().child(note.to_string()))
            .child(words().bottom_2().child(hint))
            .children(self.link_card(cx))
            .children(self.arrange_question(cx))
            .into_any_element()
    }

    /// Lines and circles.
    fn painted(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let area = self.connections.area.clone();
        let zoom = self.connections.zoom;
        let drawn = self.drawn_lines();
        let picked = self.connections.picked.clone();
        let search = self.connections.search.read(cx).value().to_lowercase();
        let nodes: Vec<(Node, DVec2)> = self
            .connections
            .network
            .nodes
            .iter()
            .map(|node| (node.clone(), self.place(&node.asset)))
            .collect();
        let pulled = match &self.connections.pull {
            Some(Pull::Link { from, to }) => Some((self.place(from), *to)),
            _ => None,
        };
        let pan = self.connections.pan;
        let grid = self.connections.grid;
        let measured = self
            .measured()
            .map(|(a, b, _)| (self.place(&a), self.place(&b)));
        // Systems that are placed automatically though there is a galaxy file.
        let view = &self.connections;
        let matched = galaxy_of::matched(&view.galaxy, &view.network);
        let unplaced = galaxy_of::unplaced(&view.galaxy, &matched);
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                area.set(bounds);
                let middle = DVec2::new(
                    f64::from(f32::from(bounds.size.width)),
                    f64::from(f32::from(bounds.size.height)),
                ) * 0.5;
                let on_screen = |at: DVec2| {
                    let at = middle + pan + at * zoom;
                    bounds.origin + point(px(at.x as f32), px(at.y as f32))
                };
                let stroke = |window: &mut Window,
                              points: &[Point<Pixels>],
                              width: f32,
                              dashes: Option<[f32; 2]>,
                              colour: Rgba| {
                    let mut path = PathBuilder::stroke(px(width));
                    if let Some(dashes) = dashes {
                        path = path.dash_array(&dashes.map(px));
                    }
                    let mut points = points.iter();
                    let Some(first) = points.next() else { return };
                    path.move_to(*first);
                    for next in points {
                        path.line_to(*next);
                    }
                    if let Ok(path) = path.build() {
                        window.paint_path(path, colour);
                    }
                };
                let circle = |window: &mut Window,
                              centre: Point<Pixels>,
                              radius: f64,
                              inside: Rgba,
                              border: Option<Rgba>| {
                    let radius = px(radius as f32);
                    let square = Bounds::new(
                        centre - point(radius, radius),
                        gpui::size(radius * 2.0, radius * 2.0),
                    );
                    let mut quad = fill(square, inside).corner_radii(radius);
                    if let Some(border) = border {
                        quad = quad.border_widths(px(1.5)).border_color(border);
                    }
                    window.paint_quad(quad);
                };

                if grid {
                    let apart = galaxy_of::UNITS_PER_LY * zoom;
                    let step = STEPS
                        .into_iter()
                        .find(|step| step * apart >= GRID_APART)
                        .unwrap_or(100.0)
                        * apart;
                    let origin = middle + pan;
                    let size = middle * 2.0;
                    for (axis, length) in [(0, size.x), (1, size.y)] {
                        let mut at = origin[axis].rem_euclid(step);
                        while at < length {
                            let zero = (at - origin[axis]).abs() < 0.5;
                            let (from, wide, high) = if axis == 0 {
                                (point(px(at as f32), px(0.0)), 1.0, size.y as f32)
                            } else {
                                (point(px(0.0), px(at as f32)), size.x as f32, 1.0)
                            };
                            let line = Bounds::new(bounds.origin + from, gpui::size(px(wide), px(high)));
                            window.paint_quad(fill(line, rgb(if zero { 0x263149 } else { 0x141b2b })));
                            at += step;
                        }
                    }
                }

                for drawn in &drawn {
                    let line = &drawn.line;
                    let from = &nodes[line.from.node].0.asset;
                    let chosen = matches!(&picked, Some(Picked::Line(asset, body))
                        if (asset == from && *body == line.from.point));
                    let beside = matches!(&picked, Some(Picked::System(asset))
                        if (asset == from
                            || line.to.as_ref().is_some_and(|to| nodes[to.node].0.asset == *asset)));
                    let tone = match line.state {
                        State::Gone => rgb(RED),
                        _ if chosen || beside => rgb(BLUE),
                        State::Half => rgb(YELLOW),
                        State::Fine => rgb(GREY),
                    };
                    let dashes = match line.state {
                        State::Gone => Some([7.0, 5.0]),
                        _ if line.hidden => Some([2.0, 6.0]),
                        _ => None,
                    };
                    let points: Vec<_> = drawn.points.iter().map(|p| on_screen(*p)).collect();
                    stroke(window, &points, if chosen { 3.5 } else { 2.0 }, dashes, tone);
                    if !line.two_way && line.to.is_some() {
                        let (middle, way) = drawn.middle();
                        let side = way.perp() * 7.0;
                        let tip = on_screen(middle) + point(px((way.x * 9.0) as f32), px((way.y * 9.0) as f32));
                        let back = on_screen(middle) - point(px((way.x * 6.0) as f32), px((way.y * 6.0) as f32));
                        let side = point(px(side.x as f32), px(side.y as f32));
                        let mut arrow = PathBuilder::fill();
                        arrow.move_to(tip);
                        arrow.line_to(back + side);
                        arrow.line_to(back - side);
                        arrow.line_to(tip);
                        if let Ok(arrow) = arrow.build() {
                            window.paint_path(arrow, rgb(YELLOW));
                        }
                    }
                    if line.to.is_none() {
                        if let Some(end) = points.last() {
                            circle(window, *end, 11.0 * zoom.max(0.5), rgba(0), Some(rgb(RED)));
                        }
                    }
                }

                if let Some((from, to)) = measured {
                    stroke(window, &[on_screen(from), on_screen(to)], 1.5, Some([6.0, 4.0]), rgb(YELLOW));
                }

                let size = size(zoom);
                for (index, (node, at)) in nodes.iter().enumerate() {
                    let centre = on_screen(*at);
                    let faded = !search.is_empty() && !node.name.to_lowercase().contains(&search);
                    let alpha = if faded { 0.2 } else { 1.0 };
                    circle(window, centre, 26.0 * size, colour(node.colour, 0.14 * alpha), None);
                    let automatic = unplaced.contains(&index);
                    let shade = if automatic { 0.45 * alpha } else { alpha };
                    circle(window, centre, RADIUS * size, colour(node.colour, shade), None);
                    if automatic {
                        let ring: Vec<_> = (0..=24)
                            .map(|i| {
                                let turn = std::f64::consts::TAU * f64::from(i) / 24.0;
                                let out = DVec2::new(turn.cos(), turn.sin()) * 16.0 * size;
                                centre + point(px(out.x as f32), px(out.y as f32))
                            })
                            .collect();
                        stroke(window, &ring, 1.0, Some([3.0, 3.0]), rgb(0x94a3b8));
                    }
                    if picked == Some(Picked::System(node.asset.clone())) {
                        circle(window, centre, 20.0 * size, rgba(0), Some(rgb(BLUE)));
                    }
                    let plus = centre
                        + point(px((PLUS_AT.x * size) as f32), px((PLUS_AT.y * size) as f32));
                    circle(window, plus, PLUS * size, rgb(0x1d3a63), Some(rgb(BLUE)));
                    let arm = px((4.0 * size) as f32);
                    stroke(window, &[plus - point(arm, px(0.0)), plus + point(arm, px(0.0))], 1.5, None, rgb(0xfafafa));
                    stroke(window, &[plus - point(px(0.0), arm), plus + point(px(0.0), arm)], 1.5, None, rgb(0xfafafa));
                }
                if let Some((from, to)) = pulled {
                    stroke(window, &[on_screen(from), on_screen(to)], 2.0, Some([6.0, 4.0]), rgb(BLUE));
                }
            },
        )
        .absolute()
        .size_full()
    }

    /// Names of systems, and what is special about a line.
    fn labels(&self, cx: &App) -> Vec<Div> {
        let view = &self.connections;
        let zoom = view.zoom;
        let label = |at: DVec2, text: String, tone: Rgba| {
            div()
                .absolute()
                .left(px((at.x - 90.0) as f32))
                .top(px(at.y as f32))
                .w(px(180.0))
                .flex()
                .justify_center()
                .text_xs()
                .text_color(tone)
                .child(text)
        };
        // A distance sits on its line, so it covers what is behind it.
        let tag = |at: DVec2, text: String, tone: Rgba| {
            div()
                .absolute()
                .left(px((at.x - 90.0) as f32))
                .top(px(at.y as f32))
                .w(px(180.0))
                .flex()
                .justify_center()
                .text_xs()
                .text_color(tone)
                .child(div().px_1().rounded_sm().bg(rgb(BACKGROUND)).child(text))
        };
        let search = view.search.read(cx).value().to_lowercase();
        let mut labels = Vec::new();
        if let Some((from, to, far)) = self.measured() {
            let middle = (self.place(&from) + self.place(&to)) * 0.5;
            let at = self.screen(middle) - DVec2::new(0.0, 8.0);
            let text = t!("Orrery.Net.Ly", far = format!("{far:.2}")).to_string();
            labels.push(tag(at, text, rgb(YELLOW)));
        }
        for node in &view.network.nodes {
            let chosen = view.picked == Some(Picked::System(node.asset.clone()));
            let found = !search.is_empty() && node.name.to_lowercase().contains(&search);
            if zoom < NAMES && !chosen && !found {
                continue;
            }
            let mut name = node.name.clone();
            if node.unsaved {
                name.push_str(" •");
            }
            let at = self.screen(self.place(&node.asset)) + DVec2::new(0.0, 27.0 * size(zoom));
            labels.push(label(at, name, rgb(0xfafafa)));
        }
        if zoom < NAMES {
            return labels;
        }
        for drawn in self.drawn_lines() {
            if drawn.line.to.is_none() {
                if let Some(end) = drawn.points.last() {
                    let at = self.screen(*end) + DVec2::new(0.0, 14.0);
                    labels.push(label(at, t!("Orrery.Net.Missing").to_string(), rgb(RED)));
                }
                continue;
            }
            let mut marks = Vec::new();
            let from = &view.network.nodes[drawn.line.from.node].asset;
            let near = match &view.picked {
                Some(Picked::Line(asset, body)) => asset == from && *body == drawn.line.from.point,
                _ => false,
            };
            if let Some(to) = drawn
                .line
                .to
                .as_ref()
                .filter(|to| to.node != drawn.line.from.node)
            {
                if view.distances || near {
                    let to = &view.network.nodes[to.node].asset;
                    let far = distance(self.place_of(from), self.place_of(to));
                    // The arrow of a one-way link has the middle.
                    let spot = if drawn.line.two_way {
                        drawn.middle().0
                    } else {
                        drawn.points[drawn.points.len() / 4]
                    };
                    let at = self.screen(spot) - DVec2::new(0.0, 8.0);
                    let text = t!("Orrery.Net.Ly", far = format!("{far:.2}")).to_string();
                    labels.push(tag(at, text, rgb(if near { 0x93c5fd } else { 0x94a3b8 })));
                }
            }
            if drawn.line.hidden {
                marks.push(t!("Orrery.Net.MarkHidden").to_string());
            }
            if drawn.line.unstable {
                marks.push(t!("Orrery.Net.MarkUnstable").to_string());
            }
            if !marks.is_empty() {
                let at = self.screen(drawn.middle().0) - DVec2::new(0.0, 24.0);
                labels.push(label(at, marks.join("  "), rgb(0xa1a1aa)));
            }
        }
        labels
    }

    /// The two systems being measured, and the light years between them.
    pub(super) fn measured(&self) -> Option<(String, String, f64)> {
        let Some(Picked::System(from)) = &self.connections.picked else {
            return None;
        };
        let to = self.connections.other.as_ref()?;
        self.connections.network.node_of(to)?;
        let far = distance(self.place_of(from), self.place_of(to));
        Some((from.clone(), to.clone(), far))
    }

    /// *Arrange* changes every distance, so it asks when they are kept.
    fn arrange_question(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.connections.asks_arrange {
            return None;
        }
        let theme = cx.theme();
        let shown = h_flex()
            .id("orrery-arrange-question")
            .absolute()
            .top(px(32.0))
            .left(px(12.0))
            .p_2()
            .gap_2()
            .text_xs()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(t!("Orrery.Net.ArrangeAsk").to_string())
            .child(
                Button::new("orrery-arrange-yes")
                    .label(t!("Orrery.Net.Arrange").to_string())
                    .xsmall()
                    .primary()
                    .on_click(cx.listener(|this, _, _, cx| this.arrange_network(cx))),
            )
            .child(
                Button::new("orrery-arrange-no")
                    .label(t!("Orrery.Card.Cancel").to_string())
                    .xsmall()
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.connections.asks_arrange = false;
                        cx.notify();
                    })),
            );
        Some(shown.into_any_element())
    }

    /// The card after a drag: everything is filled in, so one click is enough.
    fn link_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let view = &self.connections;
        let card = view.card.as_ref()?;
        let (from, to) = (view.name_of(&card.from), view.name_of(&card.to));
        let title = if card.from == card.to {
            t!("Orrery.Net.Shortcut", name = from)
        } else {
            t!("Orrery.Net.LinkTitle", from = from, to = to)
        };
        let size = view.area.get().size;
        let left = (card.at.x + 12.0).min(f64::from(f32::from(size.width)) - 285.0);
        let top = card.at.y.min(f64::from(f32::from(size.height)) - 240.0);
        let theme = cx.theme();
        let faint = theme.muted_foreground;
        let shown = v_flex()
            .id("orrery-link-card")
            .absolute()
            .left(px(left.max(8.0) as f32))
            .top(px(top.max(8.0) as f32))
            .w(px(270.0))
            .p_2()
            .gap_1()
            .text_xs()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            // A click on the card is not a click on the graph under it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.to_string()),
            )
            .child(
                div()
                    .text_color(faint)
                    .child(t!("Orrery.Net.PointIn", name = from).to_string()),
            )
            .child(self.point_menu("orrery-net-from", &card.from, &card.from_point, false, cx))
            .child(
                div()
                    .text_color(faint)
                    .child(t!("Orrery.Net.PointIn", name = to).to_string()),
            )
            .child(self.point_menu("orrery-net-to", &card.to, &card.to_point, true, cx))
            .child(
                Button::new("orrery-net-two-way")
                    .label(t!("Orrery.Jump.TwoWay").to_string())
                    .xsmall()
                    .outline()
                    .selected(card.two_way)
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(card) = &mut this.connections.card {
                            card.two_way = !card.two_way;
                        }
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .text_color(faint)
                    .child(t!("Orrery.Net.BothWritten").to_string()),
            )
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        Button::new("orrery-net-link")
                            .label(t!("Orrery.Jump.Link").to_string())
                            .small()
                            .primary()
                            .on_click(cx.listener(|this, _, _, cx| this.accept_link(cx))),
                    )
                    .child(
                        Button::new("orrery-net-cancel")
                            .label(t!("Orrery.Card.Cancel").to_string())
                            .small()
                            .ghost()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.connections.card = None;
                                cx.notify();
                            })),
                    ),
            );
        Some(shown.into_any_element())
    }

    /// Which point of a system: a new one, or one that leads nowhere yet.
    fn point_menu(
        &self,
        key: &'static str,
        asset: &str,
        chosen: &Option<BodyId>,
        far: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let new = t!("Orrery.Jump.MakeOne").to_string();
        let network = &self.connections.network;
        let free: Vec<(Option<BodyId>, String)> = std::iter::once((None, new.clone()))
            .chain(
                network
                    .node_of(asset)
                    .into_iter()
                    .flat_map(|at| network.nodes[at].free())
                    .map(|point| (Some(point.id.clone()), point.name.clone())),
            )
            .collect();
        let label = free
            .iter()
            .find(|(id, _)| id == chosen)
            .map_or(new, |(_, name)| name.clone());
        let view = cx.weak_entity();
        Button::new(key)
            .label(label)
            .small()
            .dropdown_caret(true)
            .dropdown_menu_with_anchor(Corner::TopLeft, move |menu, _, _| {
                free.iter().fold(menu, |menu, (id, name)| {
                    let (view, id) = (view.clone(), id.clone());
                    let item = PopupMenuItem::new(name.clone());
                    menu.item(item.on_click(move |_, _, cx| {
                        // The tab may be closed by now.
                        let _ = view.update(cx, |this, cx| {
                            if let Some(card) = &mut this.connections.card {
                                if far {
                                    card.to_point.clone_from(&id);
                                } else {
                                    card.from_point.clone_from(&id);
                                }
                            }
                            cx.notify();
                        });
                    }))
                })
            })
    }

    fn accept_link(&mut self, cx: &mut Context<Self>) {
        let Some(card) = self.connections.card.take() else {
            return;
        };
        let request = Request::Link {
            from: End {
                asset: card.from,
                body: card.from_point,
            },
            to: End {
                asset: card.to,
                body: card.to_point,
            },
            two_way: card.two_way,
        };
        self.network_change(vec![request], cx);
    }
}
