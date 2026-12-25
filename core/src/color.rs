//! What colour things have, the same on the map and in the game. Each part is 0
//! to 1, as on a screen.

use crate::model::Star;
use crate::{Body, Kind};

/// Reads `#rrggbb`.
pub fn from_hex(text: &str) -> Option<[f32; 3]> {
    let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6)?;
    let value = u32::from_str_radix(digits, 16).ok()?;
    Some([16, 8, 0].map(|shift| (value >> shift & 0xFF) as f32 / 255.0))
}

/// The colour in the file, `#rrggbb`, or one that suits the kind.
pub fn body_color(body: &Body) -> [f32; 3] {
    body.color
        .as_deref()
        .and_then(from_hex)
        .unwrap_or(match body.kind {
            Kind::Star => [1.0, 0.82, 0.48],
            Kind::Planet => [0.36, 0.62, 0.88],
            Kind::Structure => [0.78, 0.81, 0.86],
            _ => [0.66, 0.65, 0.63],
        })
}

/// Roughly how a glowing star of this temperature looks: red, orange, white, blue.
pub fn star_color(kelvin: f64) -> [f32; 3] {
    const STOPS: [(f64, [f32; 3]); 6] = [
        (1_000.0, [1.0, 0.22, 0.0]),
        (3_000.0, [1.0, 0.71, 0.42]),
        (4_500.0, [1.0, 0.86, 0.73]),
        (6_500.0, [1.0, 0.98, 0.99]),
        (10_000.0, [0.79, 0.86, 1.0]),
        (30_000.0, [0.63, 0.75, 1.0]),
    ];
    let above = STOPS.iter().position(|(stop, _)| kelvin < *stop);
    match above {
        Some(0) => STOPS[0].1,
        None => STOPS[STOPS.len() - 1].1,
        Some(next) => {
            let ((from, cool), (to, hot)) = (STOPS[next - 1], STOPS[next]);
            let part = ((kelvin - from) / (to - from)) as f32;
            std::array::from_fn(|k| cool[k] + (hot[k] - cool[k]) * part)
        }
    }
}

/// The colour of a star's light: the chosen one, or what its temperature gives.
pub fn starlight(star: &Star) -> [f32; 3] {
    star.color_override
        .as_deref()
        .and_then(from_hex)
        .unwrap_or_else(|| star_color(star.temperature_k))
}
