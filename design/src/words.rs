//! Distances and times as people read them.

use orrery_core::constants::{AU_KM, DAYS_PER_YEAR};

/// Four digits that matter, with commas: `1,234`, `0.8412`, `5.2`.
pub fn number(value: f64) -> String {
    digits(value, 4)
}

/// So many digits that matter, with commas.
pub fn digits(value: f64, count: usize) -> String {
    if value == 0.0 || !value.is_finite() {
        return if value == 0.0 { "0" } else { "-" }.to_owned();
    }
    let size = value.abs().log10().floor();
    if !(-4.0..15.0).contains(&size) {
        return format!("{value:.*e}", count.saturating_sub(1));
    }
    let decimals = (count as f64 - 1.0 - size).max(0.0) as usize;
    let text = format!("{:.*}", decimals, value.abs());
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let mut shown = String::new();
    for (place, digit) in whole.chars().enumerate() {
        if place > 0 && (whole.len() - place) % 3 == 0 {
            shown.push(',');
        }
        shown.push(digit);
    }
    let part = part.trim_end_matches('0');
    let sign = if value < 0.0 { "-" } else { "" };
    let dot = if part.is_empty() { "" } else { "." };
    format!("{sign}{shown}{dot}{part}")
}

pub fn distance(km: f64) -> String {
    if km.abs() >= 0.02 * AU_KM {
        format!("{} AU", number(km / AU_KM))
    } else {
        format!("{} km", number(km))
    }
}

/// How long an orbit takes. `None` for one that never ends.
pub fn days(days: f64) -> Option<String> {
    if !days.is_finite() {
        None
    } else if days < 2.0 {
        Some(format!("{} h", number(days * 24.0)))
    } else if days < 1000.0 {
        Some(format!("{} days", number(days)))
    } else {
        Some(format!("{} years", number(days / DAYS_PER_YEAR)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short_and_readable() {
        assert_eq!(number(1234.5678), "1,235");
        assert_eq!(number(0.84123), "0.8412");
        assert_eq!(number(5.2), "5.2");
        assert_eq!(number(-1_070_000.0), "-1,070,000");
        assert_eq!(distance(AU_KM), "1 AU");
        assert_eq!(distance(384_400.0), "384,400 km");
        assert_eq!(days(365.26), Some("365.3 days".into()));
        assert_eq!(days(f64::INFINITY), None);
    }
}
