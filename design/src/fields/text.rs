//! Values that are lists, colours or dates, as text and back.

use super::Problem;
use crate::words;
use orrery_core::constants::AU_KM;
use orrery_core::units::{self, Quantity};
use std::collections::BTreeMap;

/// `rock, ice` as its parts.
pub fn list(text: &str) -> Vec<String> {
    let parts = text.split(',').map(str::trim);
    parts
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Bands without rocks, as `2.1 AU to 2.2 AU; 2.5 AU to 2.6 AU`.
pub(super) fn gaps(gaps_km: &[[f64; 2]]) -> String {
    let far = |km: f64| {
        if km >= 0.02 * AU_KM {
            format!("{} AU", words::digits(km / AU_KM, 6))
        } else {
            format!("{} km", words::digits(km, 6))
        }
    };
    let bands = gaps_km
        .iter()
        .map(|[from, to]| format!("{} to {}", far(*from), far(*to)));
    bands.collect::<Vec<_>>().join("; ")
}

pub(super) fn read_gaps(text: &str) -> Result<Vec<[f64; 2]>, Problem> {
    let bands = text.split(';').map(str::trim);
    bands
        .filter(|band| !band.is_empty())
        .map(|band| {
            let (from, to) = band
                .split_once(" to ")
                .ok_or_else(|| Problem::Gap(band.to_owned()))?;
            let read = |text: &str| units::read(text, Quantity::Length, 0.0, 1.0);
            let (from, to) = (read(from)?, read(to)?);
            if from >= 0.0 && from < to {
                Ok([from, to])
            } else {
                Err(Problem::Gap(band.to_owned()))
            }
        })
        .collect()
}

/// What rocks are made of, as `rock 80%, metal 20%`.
pub(super) fn materials(shares: &BTreeMap<String, f64>) -> String {
    let mut shares: Vec<_> = shares.iter().collect();
    // The most first.
    shares.sort_by(|a, b| b.1.total_cmp(a.1));
    let parts = shares
        .into_iter()
        .map(|(name, share)| format!("{name} {}%", words::digits(share * 100.0, 6)));
    parts.collect::<Vec<_>>().join(", ")
}

/// Reads shares and makes them add up to one.
pub(super) fn read_materials(text: &str) -> Result<BTreeMap<String, f64>, Problem> {
    let mut shares = BTreeMap::new();
    for part in list(text) {
        let bad = || Problem::Material(part.clone());
        let (name, share) = match part.rsplit_once(' ') {
            Some((name, share)) => {
                let number = share.trim_end_matches('%').parse::<f64>();
                (name.trim(), number.map_err(|_| bad())?)
            }
            None => return Err(bad()),
        };
        if name.is_empty() || !share.is_finite() || share <= 0.0 {
            return Err(bad());
        }
        *shares.entry(name.to_owned()).or_insert(0.0) += share;
    }
    let sum: f64 = shares.values().sum();
    for share in shares.values_mut() {
        *share = super::write::tidy(*share / sum);
    }
    Ok(shares)
}

/// A colour as `#rrggbb`.
pub fn color(color: [f32; 3]) -> String {
    let [r, g, b] = color.map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub(super) fn read_color(text: &str) -> Result<String, Problem> {
    let digits = text.trim().trim_start_matches('#').to_lowercase();
    if digits.len() == 6 && digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        Ok(format!("#{digits}"))
    } else {
        Err(Problem::Color)
    }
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

/// A date such as `2950-01-01`. Only for show, so every month has 31 days here.
pub(super) fn read_date(text: &str) -> Result<String, Problem> {
    let text = text.trim();
    let parts: Vec<&str> = text.split('-').collect();
    let number = |part: &str, most: u32| {
        let digits = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
        digits && part.parse().is_ok_and(|n: u32| (1..=most).contains(&n))
    };
    match parts.as_slice() {
        [year, month, day]
            if year.len() == 4
                && month.len() == 2
                && day.len() == 2
                && number(year, 9999)
                && number(month, 12)
                && number(day, 31) =>
        {
            Ok(text.to_owned())
        }
        _ => Err(Problem::Date),
    }
}
