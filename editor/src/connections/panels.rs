//! What is beside the graph: the list of systems, the inspector and the
//! problems of the network.

use super::Picked;
use crate::galaxy::Change;
use crate::StarSystemEditor;
use gpui::*;
use orrery_core::galaxy::distance;
use orrery_core::BodyId;
use orrery_design::galaxy as galaxy_of;
use orrery_design::linking::{Flag, Request};
use orrery_design::network::{Line, Ref, State, Trouble};
use rust_i18n::t;
use ui::button::Button;
use ui::input::TextInput;
use ui::{h_flex, v_flex, ActiveTheme as _, Selectable as _, Sizable as _};

fn id(part: &str, what: &str) -> ElementId {
    ElementId::Name(format!("orrery-net-{part}-{what}").into())
}

fn button(key: impl Into<ElementId>, label: String) -> Button {
    Button::new(key).label(label).xsmall().outline()
}

impl StarSystemEditor {
    /// The systems of the project, in place of the outliner.
    pub(crate) fn network_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = &self.connections;
        let search = view.search.read(cx).value().to_lowercase();
        let theme = cx.theme();
        let (hover, active, faint) = (theme.list_hover, theme.list_active, theme.muted_foreground);
        let lines = view.network.lines();
        let rows: Vec<_> =
            view.network
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, node)| node.name.to_lowercase().contains(&search))
                .map(|(at, node)| {
                    let links = lines
                        .iter()
                        .filter(|line| {
                            line.from.node == at || line.to.as_ref().is_some_and(|to| to.node == at)
                        })
                        .count();
                    let asset = node.asset.clone();
                    let chosen = view.picked == Some(Picked::System(asset.clone()));
                    let [r, g, b] = node.colour;
                    h_flex()
                        .id(id("system", &node.asset))
                        .px_2()
                        .py_0p5()
                        .gap_2()
                        .cursor_pointer()
                        .hover(move |style| style.bg(hover))
                        .bg(if chosen { active } else { transparent_black() })
                        .child(div().flex_none().size_2().rounded_full().bg(Rgba {
                            r,
                            g,
                            b,
                            a: 1.0,
                        }))
                        .child(div().flex_1().min_w_0().child(node.name.clone()))
                        .child(div().text_color(faint).child(links.to_string()))
                        .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                            if event.click_count() >= 2 {
                                this.open_system(asset.clone(), None, cx);
                            } else {
                                this.go_to_system(&asset, cx);
                            }
                        }))
                })
                .collect();
        v_flex()
            .size_full()
            .text_xs()
            .child(div().p_1().child(TextInput::new(&view.search).small()))
            .child(
                v_flex()
                    .id("orrery-net-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows),
            )
            .into_any_element()
    }

    /// The line that starts or ends at this point.
    fn line_at(&self, asset: &str, point: &BodyId) -> Option<Line> {
        let node = self.connections.network.node_of(asset)?;
        let here = |end: &Ref| end.node == node && end.point == *point;
        let lines = self.connections.network.lines();
        lines
            .into_iter()
            .find(|line| here(&line.from) || line.to.as_ref().is_some_and(here))
    }

    pub(crate) fn network_inspector(&self, cx: &mut Context<Self>) -> AnyElement {
        let shown = match &self.connections.picked {
            Some(Picked::System(asset)) => self.system_notes(asset, cx),
            Some(Picked::Line(asset, point)) => match self.line_at(asset, point) {
                Some(line) => self.line_notes(&line, cx),
                None => self.overview(cx),
            },
            None => self.overview(cx),
        };
        div()
            .id("orrery-net-inspector")
            .size_full()
            .overflow_y_scroll()
            .child(shown)
            .into_any_element()
    }

    fn overview(&self, cx: &mut Context<Self>) -> Div {
        let network = &self.connections.network;
        let counts = t!(
            "Orrery.Net.Counts",
            systems = network.nodes.len(),
            links = network.lines().len()
        );
        let faint = cx.theme().muted_foreground;
        v_flex()
            .p_2()
            .gap_1()
            .text_xs()
            .text_color(faint)
            .child(t!("Orrery.Net.Choose").to_string())
            .child(counts.to_string())
            .child(t!("Orrery.Net.Legend").to_string())
    }

    fn system_notes(&self, asset: &str, cx: &mut Context<Self>) -> Div {
        let network = &self.connections.network;
        let Some(at) = network.node_of(asset) else {
            return self.overview(cx);
        };
        let node = &network.nodes[at];
        let faint = cx.theme().muted_foreground;
        let hover = cx.theme().list_hover;
        let open = asset.to_owned();
        let mut shown = v_flex()
            .p_2()
            .gap_1()
            .text_xs()
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(node.name.clone()),
            )
            .child(div().text_color(faint).child(asset.to_owned()));
        if node.unsaved {
            shown = shown.child(
                div()
                    .text_color(faint)
                    .child(t!("Orrery.Net.Unsaved").to_string()),
            );
        }
        shown = shown.child(h_flex().child(
            button("orrery-net-open", t!("Orrery.Net.Open").to_string()).on_click(
                cx.listener(move |this, _, _, cx| this.open_system(open.clone(), None, cx)),
            ),
        ));
        shown = shown.child(self.place_notes(asset, cx));
        shown = shown.child(
            div()
                .mt_2()
                .font_weight(FontWeight::SEMIBOLD)
                .child(t!("Orrery.Net.Points").to_string()),
        );
        let mut any = false;
        for line in network.lines() {
            let out = line.from.node == at;
            let back = line.to.as_ref().is_some_and(|to| to.node == at);
            if !out && !back {
                continue;
            }
            any = true;
            let here = if out {
                &line.from
            } else {
                line.to.as_ref().unwrap_or(&line.from)
            };
            let other = if out {
                line.to.as_ref()
            } else {
                Some(&line.from)
            };
            let other = other.map_or_else(
                || t!("Orrery.Net.Missing").to_string(),
                |end| network.nodes[end.node].name.clone(),
            );
            let name = node.point(&here.point).map_or("", |p| p.name.as_str());
            let way = if line.two_way {
                "↔"
            } else if out {
                "→"
            } else {
                "←"
            };
            let from = network.nodes[line.from.node].asset.clone();
            let away = line.to.as_ref().map(|to| {
                let to = &network.nodes[to.node].asset;
                distance(self.place_of(&from), self.place_of(to))
            });
            let point = line.from.point.clone();
            shown = shown.child(
                div()
                    .id(id("point", here.point.as_str()))
                    .px_1()
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .child(match away {
                        Some(away) => {
                            let far = t!("Orrery.Net.Ly", far = format!("{away:.2}"));
                            format!("{name} {way} {other}, {far}")
                        }
                        None => format!("{name} {way} {other}"),
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.connections.picked = Some(Picked::Line(from.clone(), point.clone()));
                        cx.notify();
                    })),
            );
        }
        if !any {
            shown = shown.child(
                div()
                    .text_color(faint)
                    .child(t!("Orrery.Net.NoPoints").to_string()),
            );
        }
        shown
    }

    /// Where a system is, and how far the others are.
    fn place_notes(&self, asset: &str, cx: &mut Context<Self>) -> Div {
        let view = &self.connections;
        let (faint, hover) = (cx.theme().muted_foreground, cx.theme().list_hover);
        let heading = |text: String| div().mt_2().font_weight(FontWeight::SEMIBOLD).child(text);
        let far = |far: f64| t!("Orrery.Net.Ly", far = format!("{far:.2}")).to_string();
        let mut shown = v_flex().gap_1();
        if let Some((_, to, away)) = self.measured() {
            let name = view.name_of(&to);
            shown = shown
                .child(heading(t!("Orrery.Net.To", name = name).to_string()))
                .child(far(away));
        }
        let [_, _, z] = self.place_of(asset);
        let field = |name: &'static str, input| {
            v_flex()
                .flex_1()
                .min_w_0()
                .child(div().text_color(faint).child(name))
                .child(TextInput::new(input).small())
        };
        shown = shown
            .child(heading(t!("Orrery.Net.Place").to_string()))
            .child(
                h_flex()
                    .gap_1()
                    .items_end()
                    .child(field("x", &view.x_field))
                    .child(field("y", &view.y_field))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_color(faint).child("z"))
                            .child(div().py_1().text_color(faint).child(format!("{z}"))),
                    ),
            );
        let node = view.network.node_of(asset);
        let matched = galaxy_of::matched(&view.galaxy, &view.network);
        if node.is_some_and(|node| galaxy_of::unplaced(&view.galaxy, &matched).contains(&node)) {
            shown = shown.child(
                div()
                    .text_color(faint)
                    .child(t!("Orrery.Net.Automatic").to_string()),
            );
        }
        let here = self.place_of(asset);
        let mut others: Vec<(f64, String, String)> = view
            .network
            .nodes
            .iter()
            .filter(|other| other.asset != asset)
            .map(|other| {
                let away = distance(here, self.place_of(&other.asset));
                (away, other.name.clone(), other.asset.clone())
            })
            .collect();
        others.sort_by(|a, b| a.0.total_cmp(&b.0));
        shown = shown.child(heading(t!("Orrery.Net.Nearest").to_string()));
        for (away, name, other) in others.into_iter().take(3) {
            shown = shown.child(
                h_flex()
                    .id(id("near", &other))
                    .px_1()
                    .gap_2()
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .child(div().flex_1().min_w_0().child(name))
                    .child(div().text_color(faint).child(far(away)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.connections.other = Some(other.clone());
                        cx.notify();
                    })),
            );
        }
        shown
    }

    /// The galaxy file against the systems: entries without a system, and systems
    /// that are placed automatically.
    fn place_troubles(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let view = &self.connections;
        let theme = cx.theme();
        let (warning, faint) = (theme.warning, theme.muted_foreground);
        let matched = galaxy_of::matched(&view.galaxy, &view.network);
        let lost = galaxy_of::lost(&view.galaxy, &matched)
            .into_iter()
            .map(|at| {
                let entry = &view.galaxy.systems[at];
                let change = Change {
                    asset: entry.system_asset.clone(),
                    id: entry.system_id.clone(),
                    before: Some(entry.place),
                    after: None,
                    was: None,
                    now: None,
                };
                (
                    warning,
                    t!("Orrery.Net.Warning"),
                    t!("Orrery.Net.LostPlace", file = entry.system_asset),
                    t!("Orrery.Net.Remove"),
                    change,
                )
            });
        let unplaced = galaxy_of::unplaced(&view.galaxy, &matched)
            .into_iter()
            .map(|at| {
                let node = &view.network.nodes[at];
                let now = view.places.get(&node.asset).copied().unwrap_or_default();
                let change = Change {
                    asset: node.asset.clone(),
                    id: node.id.clone(),
                    before: None,
                    after: Some(galaxy_of::to_place(now, 0.0)),
                    was: Some(now),
                    now: Some(now),
                };
                (
                    faint,
                    t!("Orrery.Net.Info"),
                    t!("Orrery.Net.Unplaced", name = node.name),
                    t!("Orrery.Net.Keep"),
                    change,
                )
            });
        lost.chain(unplaced)
            .enumerate()
            .map(|(row, (tone, level, text, fix, change))| {
                let row_id = row.to_string();
                h_flex()
                    .id(id("place", &row_id))
                    .px_2()
                    .py_0p5()
                    .gap_2()
                    .child(
                        div()
                            .w_16()
                            .flex_none()
                            .text_color(tone)
                            .child(level.to_string()),
                    )
                    .child(div().flex_1().min_w_0().child(text.to_string()))
                    .child(
                        button(id("place-fix", &row_id), fix.to_string()).on_click(cx.listener(
                            move |this, _, _, cx| {
                                this.make_move(vec![change.clone()], cx);
                            },
                        )),
                    )
                    .into_any_element()
            })
            .collect()
    }

    /// One end of a line: where it is, and what belongs to this end alone.
    fn end_notes(&self, end: &Ref, key: &str, cx: &mut Context<Self>) -> Div {
        let node = &self.connections.network.nodes[end.node];
        let Some(point) = node.point(&end.point) else {
            return div();
        };
        let title = t!("Orrery.Jump.To", point = point.name, system = node.name).to_string();
        let (asset, body) = (node.asset.clone(), end.point.clone());
        let flag = |label: String, on: bool, which: Flag, cx: &mut Context<Self>| {
            let (asset, body) = (asset.clone(), body.clone());
            button(id(&format!("{key}-{which:?}"), body.as_str()), label)
                .selected(on)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let request = Request::Set {
                        asset: asset.clone(),
                        body: body.clone(),
                        flag: which,
                        on: !on,
                    };
                    this.network_change(vec![request], cx);
                }))
        };
        let mut shown = v_flex().mt_2().gap_1().child(div().child(title));
        let mut buttons = h_flex().gap_1().flex_wrap();
        // A point that is only arrived at has nothing to set.
        if let Some(jump) = &point.jump {
            let hidden = flag(
                t!("Orrery.Field.jump_hidden").to_string(),
                jump.hidden_at_first,
                Flag::Hidden,
                cx,
            );
            let unstable = flag(
                t!("Orrery.Field.jump_unstable").to_string(),
                jump.unstable,
                Flag::Unstable,
                cx,
            );
            buttons = buttons.child(hidden).child(unstable);
        }
        let (open, pick) = (node.asset.clone(), end.point.clone());
        buttons = buttons.child(
            button(
                id(&format!("{key}-open"), end.point.as_str()),
                t!("Orrery.Net.Open").to_string(),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_system(open.clone(), Some(pick.clone()), cx);
            })),
        );
        shown = shown.child(buttons);
        shown
    }

    fn line_notes(&self, line: &Line, cx: &mut Context<Self>) -> Div {
        let network = &self.connections.network;
        let from = &network.nodes[line.from.node];
        let to = line.to.as_ref().map(|to| &network.nodes[to.node]);
        let to_name = to.map_or_else(
            || t!("Orrery.Net.Missing").to_string(),
            |node| node.name.clone(),
        );
        let way = if line.two_way { "↔" } else { "→" };
        let title = format!("{} {way} {to_name}", from.name);
        let away = to.map(|to| distance(self.place_of(&from.asset), self.place_of(&to.asset)));
        let faint = cx.theme().muted_foreground;
        let mut shown = v_flex()
            .p_2()
            .gap_1()
            .text_xs()
            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
            .children(away.map(|away| {
                div()
                    .text_color(faint)
                    .child(t!("Orrery.Net.Ly", far = format!("{away:.2}")).to_string())
            }))
            .child(self.end_notes(&line.from, "from", cx));
        if let Some(end) = &line.to {
            shown = shown.child(self.end_notes(end, "to", cx));
        }
        let (asset, body) = (from.asset.clone(), line.from.point.clone());
        let mut buttons = h_flex().mt_2().gap_1().flex_wrap();
        let act = |key: &'static str, label: String, request: Request, cx: &mut Context<Self>| {
            button(key, label).on_click(cx.listener(move |this, _, _, cx| {
                this.network_change(vec![request.clone()], cx);
            }))
        };
        if line.to.is_some() {
            let two_way = Request::TwoWay {
                asset: asset.clone(),
                body: body.clone(),
                on: !line.two_way,
            };
            let toggle = act(
                "orrery-net-ways",
                t!("Orrery.Jump.TwoWay").to_string(),
                two_way,
                cx,
            );
            buttons = buttons.child(toggle.selected(line.two_way));
            if !line.two_way {
                let turn = Request::TurnRound {
                    asset: asset.clone(),
                    body: body.clone(),
                };
                buttons = buttons.child(act(
                    "orrery-net-turn",
                    t!("Orrery.Net.TurnRound").to_string(),
                    turn,
                    cx,
                ));
            }
        }
        if line.state == State::Half {
            let write = Request::WriteOtherEnd {
                asset: asset.clone(),
                body: body.clone(),
            };
            buttons = buttons.child(act(
                "orrery-net-write",
                t!("Orrery.Jump.WriteEnd").to_string(),
                write,
                cx,
            ));
        }
        let unlink = Request::Unlink { asset, body };
        buttons = buttons.child(act(
            "orrery-net-unlink",
            t!("Orrery.Jump.Unlink").to_string(),
            unlink,
            cx,
        ));
        shown.child(buttons).child(
            div()
                .text_color(faint)
                .child(t!("Orrery.Net.UnlinkKeeps").to_string()),
        )
    }

    pub(crate) fn network_problems(&self, cx: &mut Context<Self>) -> AnyElement {
        let network = &self.connections.network;
        let lines = network.lines();
        let theme = cx.theme();
        let (hover, danger, warning, faint) = (
            theme.list_hover,
            theme.danger,
            theme.warning,
            theme.muted_foreground,
        );
        let name = |line: &Line| network.nodes[line.from.node].name.clone();
        let rows: Vec<_> = network
            .troubles(&lines)
            .into_iter()
            .enumerate()
            .map(|(row, trouble)| {
                let (tone, level, text, picked, fix) = match trouble {
                    Trouble::Gone { line } => {
                        let line = &lines[line];
                        let asset = network.nodes[line.from.node].asset.clone();
                        let body = line.from.point.clone();
                        (
                            danger,
                            t!("Orrery.Net.Error"),
                            t!("Orrery.Net.Gone", name = name(line)),
                            Picked::Line(asset.clone(), body.clone()),
                            Some((t!("Orrery.Jump.Unlink"), Request::Unlink { asset, body })),
                        )
                    }
                    Trouble::Half { line } => {
                        let line = &lines[line];
                        let asset = network.nodes[line.from.node].asset.clone();
                        let body = line.from.point.clone();
                        (
                            warning,
                            t!("Orrery.Net.Warning"),
                            t!("Orrery.Net.Half", name = name(line)),
                            Picked::Line(asset.clone(), body.clone()),
                            Some((
                                t!("Orrery.Jump.WriteEnd"),
                                Request::WriteOtherEnd { asset, body },
                            )),
                        )
                    }
                    Trouble::Alone { node } => (
                        faint,
                        t!("Orrery.Net.Info"),
                        t!("Orrery.Net.Alone", name = network.nodes[node].name),
                        Picked::System(network.nodes[node].asset.clone()),
                        None,
                    ),
                };
                let row_id = row.to_string();
                let mut shown = h_flex()
                    .id(id("trouble", &row_id))
                    .px_2()
                    .py_0p5()
                    .gap_2()
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover))
                    .child(
                        div()
                            .w_16()
                            .flex_none()
                            .text_color(tone)
                            .child(level.to_string()),
                    )
                    .child(div().flex_1().min_w_0().child(text.to_string()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.connections.picked = Some(picked.clone());
                        cx.notify();
                    }));
                if let Trouble::Gone { line } = trouble {
                    let line = &lines[line];
                    let asset = network.nodes[line.from.node].asset.clone();
                    let body = line.from.point.clone();
                    let label = t!("Orrery.Jump.PickAgain").to_string();
                    shown = shown.child(button(id("again", &row_id), label).on_click(cx.listener(
                        move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.pick_again_from(asset.clone(), body.clone(), cx);
                        },
                    )));
                }
                if let Some((label, request)) = fix {
                    shown = shown.child(button(id("fix", &row_id), label.to_string()).on_click(
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.network_change(vec![request.clone()], cx);
                        }),
                    ));
                }
                shown
            })
            .collect();
        let places = self.place_troubles(cx);
        let none = (rows.is_empty() && places.is_empty()).then(|| {
            div()
                .px_2()
                .text_color(faint)
                .child(t!("Orrery.Problem.None").to_string())
        });
        v_flex()
            .id("orrery-net-problems")
            .size_full()
            .overflow_y_scroll()
            .text_xs()
            .children(rows)
            .children(places)
            .children(none)
            .into_any_element()
    }

    /// There is nothing to drag onto the graph.
    pub(crate) fn network_presets(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .p_2()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(t!("Orrery.Net.NoPresets").to_string())
            .into_any_element()
    }
}
