//! Signs of man-made things for the map and for small pictures. They are drawn from
//! the same parts as the shapes in a level, seen from the side that shows them best.

use glam::{DMat3, DVec2, DVec3};
use orrery_core::color::body_color;
use orrery_core::craft::{self, Axis, Craft, Form, Part, Side};
use orrery_core::Body;

/// A piece of a sign. The whole sign goes from -1 to 1, with Y down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Bar { from: DVec2, to: DVec2, width: f64 },
    Disc { at: DVec2, radius: f64 },
    Hoop { at: DVec2, radius: f64, width: f64 },
}

/// The pieces of the sign of `body` with their colours, back to front.
pub fn sign(body: &Body) -> Vec<(Mark, [f32; 3])> {
    let shape = body.look.as_ref().and_then(|look| look.shape.as_deref());
    let craft = craft::named(shape.unwrap_or_default());
    let own = body_color(body);
    let mut parts: Vec<&Part> = craft.parts.iter().collect();
    parts.sort_by(|a, b| nearness(craft, a).total_cmp(&nearness(craft, b)));
    let mut marks = Vec::new();
    for part in parts {
        let color = part.paint.color(own);
        marks.extend(
            pieces(craft.side, part)
                .into_iter()
                .map(|mark| (mark, color)),
        );
    }
    fit(&mut marks);
    marks
}

fn unit(axis: Axis) -> DVec3 {
    match axis {
        Axis::X => DVec3::X,
        Axis::Y => DVec3::Y,
        Axis::Z => DVec3::Z,
    }
}

/// Where a place is on the sign.
fn flat(side: Side, place: DVec3) -> DVec2 {
    match side {
        Side::Left => DVec2::new(-place.z, -place.y),
        Side::Front => DVec2::new(place.x, -place.y),
        Side::Top => DVec2::new(place.x, place.z),
    }
}

/// The way towards the one who looks.
fn viewer(side: Side) -> DVec3 {
    match side {
        Side::Left => DVec3::NEG_X,
        Side::Front => DVec3::NEG_Z,
        Side::Top => DVec3::Y,
    }
}

/// How near the front of a part is to the one who looks.
fn nearness(craft: &Craft, part: &Part) -> f64 {
    let way = viewer(craft.side);
    let half = match part.form {
        Form::Block(size) => 0.5 * DVec3::from_array(size),
        Form::Tube {
            along,
            start,
            end,
            length,
        } => {
            let along = unit(along);
            along * 0.5 * length + (DVec3::ONE - along) * start.max(end)
        }
        Form::Hoop {
            round,
            radius,
            edge,
        } => {
            let round = unit(round);
            round * edge + (DVec3::ONE - round) * (radius + edge)
        }
    };
    DVec3::from_array(part.at).dot(way) + half.dot(way.abs())
}

fn pieces(side: Side, part: &Part) -> Vec<Mark> {
    let turn = DMat3::from_rotation_x(part.tilt_deg.to_radians());
    let at = flat(side, DVec3::from_array(part.at));
    let way = viewer(side).abs();
    // A bar along a direction, `length` long.
    let bar = |along: DVec3, length: f64, width: f64| {
        let half = flat(side, turn * along) * 0.5 * length;
        Mark::Bar {
            from: at - half,
            to: at + half,
            width,
        }
    };
    match part.form {
        Form::Block([wide, high, long]) => vec![match side {
            Side::Left => bar(DVec3::Z, long, high),
            Side::Front => bar(DVec3::X, wide, high),
            Side::Top => bar(DVec3::X, wide, long),
        }],
        Form::Tube {
            along,
            start,
            end,
            length,
        } => {
            let along = unit(along);
            if along == way {
                let radius = start.max(end);
                return vec![Mark::Disc { at, radius }];
            }
            if start == end {
                return vec![bar(along, length, 2.0 * start)];
            }
            // Cones in slices: small signs need no more.
            const SLICES: usize = 5;
            let ahead = flat(side, turn * along) * length;
            let slice = |k: usize| {
                let part = |k: usize| k as f64 / SLICES as f64;
                let middle = 0.5 * (part(k) + part(k + 1));
                Mark::Bar {
                    from: at + ahead * (part(k) - 0.5),
                    to: at + ahead * (part(k + 1) - 0.5),
                    width: 2.0 * (start + (end - start) * middle),
                }
            };
            (0..SLICES).map(slice).collect()
        }
        Form::Hoop {
            round,
            radius,
            edge,
        } => {
            let round = unit(round);
            if round == way {
                let width = 2.0 * edge;
                return vec![Mark::Hoop { at, radius, width }];
            }
            // From its edge it is a straight bar across.
            let across = (DVec3::ONE - round - way).abs();
            vec![bar(across, 2.0 * (radius + edge), 2.0 * edge)]
        }
    }
}

/// Puts the sign in the middle and makes its longest side 2.
fn fit(marks: &mut [(Mark, [f32; 3])]) {
    let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    let mut add = |at: DVec2, reach: DVec2| {
        low = low.min(at - reach);
        high = high.max(at + reach);
    };
    for (mark, _) in marks.iter() {
        match *mark {
            Mark::Bar { from, to, width } => {
                let side = (to - from).normalize_or_zero().perp().abs() * 0.5 * width;
                add(from, side);
                add(to, side);
            }
            Mark::Disc { at, radius } => add(at, DVec2::splat(radius)),
            Mark::Hoop { at, radius, width } => add(at, DVec2::splat(radius + 0.5 * width)),
        }
    }
    let middle = 0.5 * (low + high);
    let scale = 2.0 / (high - low).max_element().max(1e-9);
    let place = |at: DVec2| (at - middle) * scale;
    for (mark, _) in marks {
        *mark = match *mark {
            Mark::Bar { from, to, width } => Mark::Bar {
                from: place(from),
                to: place(to),
                width: width * scale,
            },
            Mark::Disc { at, radius } => Mark::Disc {
                at: place(at),
                radius: radius * scale,
            },
            Mark::Hoop { at, radius, width } => Mark::Hoop {
                at: place(at),
                radius: radius * scale,
                width: width * scale,
            },
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orrery_core::model::OwnLook;
    use orrery_core::{BodyId, Kind};

    #[test]
    fn every_sign_fills_its_square_and_no_two_are_the_same() {
        let mut seen: Vec<Vec<(Mark, [f32; 3])>> = Vec::new();
        for craft in craft::ALL {
            let mut body = Body::new(BodyId::new("a"), "A", Kind::Structure);
            body.look = Some(OwnLook {
                shape: Some(craft.key.to_owned()),
                ..Default::default()
            });
            let marks = sign(&body);
            let far = marks.iter().map(|(mark, _)| match mark {
                Mark::Bar { from, to, .. } => from.abs().max(to.abs()).max_element(),
                Mark::Disc { at, .. } | Mark::Hoop { at, .. } => at.abs().max_element(),
            });
            assert!(far.fold(0.0, f64::max) <= 1.0 + 1e-9, "{}", craft.key);
            assert!(!seen.contains(&marks), "{}", craft.key);
            seen.push(marks);
        }
    }
}
