//! Smooth lines cut into straight pieces: only the part on the map, and only as
//! finely as the eye can see.

use glam::DVec2;

/// The most a piece may be off the true line, in pixels.
const TOLERANCE: f64 = 0.25;
/// Halving this often turns a line of a light year into pieces under a pixel.
const MOST_HALVINGS: u32 = 48;
/// Shorter pieces have no direction to speak of, and would be drawn as dots.
const SHORTEST: f64 = 1e-3;
/// Lines go on this far past the edge of the map, in pixels.
const MARGIN: f64 = 4.0;

/// Cuts the line `at` and hands every piece on the map to `emit`, in order.
///
/// `stops` are the places to cut first, in order. Between two of them the line
/// must bend one way and by less than about a sixth of a turn.
pub fn cut(
    stops: &[f64],
    size: DVec2,
    at: &dyn Fn(f64) -> DVec2,
    emit: &mut dyn FnMut(DVec2, DVec2),
) {
    let mut from = match stops.first() {
        Some(first) => (*first, at(*first)),
        None => return,
    };
    for stop in &stops[1..] {
        let to = (*stop, at(*stop));
        halve(from, to, size, at, emit, MOST_HALVINGS);
        from = to;
    }
}

fn halve(
    from: (f64, DVec2),
    to: (f64, DVec2),
    size: DVec2,
    at: &dyn Fn(f64) -> DVec2,
    emit: &mut dyn FnMut(DVec2, DVec2),
    left: u32,
) {
    let middle = 0.5 * (from.0 + to.0);
    let middle = (middle, at(middle));
    let (start, half, end) = (from.1, middle.1, to.1);
    if !(start.is_finite() && half.is_finite() && end.is_finite()) {
        return;
    }
    // The line stays near its three points: a box with room to spare holds it.
    let room = DVec2::splat(0.5 * (start.distance(half) + half.distance(end)) + MARGIN);
    let low = start.min(half).min(end) - room;
    let high = start.max(half).max(end) + room;
    if high.x < 0.0 || high.y < 0.0 || low.x > size.x || low.y > size.y {
        return;
    }
    if left == 0 || off_line(half, start, end) <= TOLERANCE {
        if let Some((start, end)) = clip(start, end, size) {
            if start.distance(end) > SHORTEST {
                emit(start, end);
            }
        }
        return;
    }
    halve(from, middle, size, at, emit, left - 1);
    halve(middle, to, size, at, emit, left - 1);
}

/// How far `point` is from the piece between `start` and `end`.
fn off_line(point: DVec2, start: DVec2, end: DVec2) -> f64 {
    let along = end - start;
    let length = along.length_squared();
    if length <= 0.0 {
        return point.distance(start);
    }
    let part = ((point - start).dot(along) / length).clamp(0.0, 1.0);
    point.distance(start + along * part)
}

/// The part of a piece that is on the map. Without this the graphics card would
/// get numbers too big for its short digits.
pub fn clip(start: DVec2, end: DVec2, size: DVec2) -> Option<(DVec2, DVec2)> {
    let along = end - start;
    let (mut first, mut last) = (0.0f64, 1.0f64);
    let edges = [
        (-along.x, start.x + MARGIN),
        (along.x, size.x + MARGIN - start.x),
        (-along.y, start.y + MARGIN),
        (along.y, size.y + MARGIN - start.y),
    ];
    for (speed, room) in edges {
        if speed == 0.0 {
            if room < 0.0 {
                return None;
            }
        } else if speed < 0.0 {
            first = first.max(room / speed);
        } else {
            last = last.min(room / speed);
        }
    }
    (first <= last).then(|| (start + along * first, start + along * last))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const SIZE: DVec2 = DVec2::new(1000.0, 700.0);

    fn circle(middle: DVec2, radius: f64) -> Vec<(DVec2, DVec2)> {
        let stops: Vec<f64> = (0..=48).map(|k| f64::from(k) / 48.0 * TAU).collect();
        let mut pieces = Vec::new();
        let at = |angle: f64| middle + DVec2::from_angle(angle) * radius;
        cut(&stops, SIZE, &at, &mut |a, b| pieces.push((a, b)));
        pieces
    }

    #[test]
    fn no_piece_is_off_by_more_than_the_tolerance() {
        for radius in [5.0, 300.0, 1e5, 1e9] {
            // The line passes through the middle of the map.
            let middle = SIZE * 0.5 - DVec2::new(radius, 0.0);
            let pieces = circle(middle, radius);
            assert!(!pieces.is_empty() && pieces.len() < 400, "{}", pieces.len());
            for (a, b) in pieces {
                for point in [a, b, (a + b) * 0.5] {
                    let off = (point.distance(middle) - radius).abs();
                    assert!(off <= TOLERANCE + radius * 1e-14, "{radius}: {off}");
                }
            }
        }
    }

    #[test]
    fn the_same_stop_twice_draws_no_dot() {
        let mut pieces = 0;
        let at = |x: f64| DVec2::new(x * 100.0, 50.0);
        cut(
            &[0.0, 1.0, 1.0, 1.0 + 1e-15, 2.0],
            SIZE,
            &at,
            &mut |_, _| pieces += 1,
        );
        assert_eq!(pieces, 2);
    }

    #[test]
    fn a_line_off_the_map_costs_nothing() {
        assert!(circle(DVec2::new(5000.0, 0.0), 300.0).is_empty());
        // The whole map is inside the circle.
        assert!(circle(SIZE * 0.5, 1e6).is_empty());
    }
}
