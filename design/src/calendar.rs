//! Dates on the map, counted from the date a system gives for time zero.
//!
//! They use the calendar of today, also for the far future and past. A date is only
//! another way to say how many days after time zero it is.

use crate::fields::{read_date, Problem};
use orrery_core::constants::DAYS_PER_YEAR;
use orrery_core::units::{self, Quantity};

/// The farthest the time may be moved, either way. Later than that, small errors in
/// the orbit times would show.
pub const MOST_DAYS: f64 = 10_000.0 * DAYS_PER_YEAR;

/// Days from 1970-01-01 to a date. (After Howard Hinnant's `days_from_civil`.)
fn count(year: i64, month: i64, day: i64) -> i64 {
    // The year starts in March, so that the leap day is its last.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// The other way: year, month and day.
fn date(count: i64) -> (i64, i64, i64) {
    let count = count + 719_468;
    let era = count.div_euclid(146_097);
    let of_era = count.rem_euclid(146_097);
    let year = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = year + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn read(text: &str) -> Option<i64> {
    let text = read_date(text).ok()?;
    let mut parts = text.split('-').map(|part| part.parse::<i64>().ok());
    Some(count(parts.next()??, parts.next()??, parts.next()??))
}

/// The date so many days after time zero. `None` when time zero has no date, and
/// for years that a date cannot be typed for.
pub fn date_at(epoch: &str, days: f64) -> Option<String> {
    let (year, month, day) = date(read(epoch)? + days.floor() as i64);
    (1..=9999)
        .contains(&year)
        .then(|| format!("{year:04}-{month:02}-{day:02}"))
}

/// Reads a moment: a date, or a time after time zero such as `400`, `-3 years` or
/// `+12 h`, which goes on from `old`.
pub fn read_moment(text: &str, epoch: &str, old: f64) -> Result<f64, Problem> {
    let text = text.trim();
    let text = text
        .strip_prefix("Day")
        .or(text.strip_prefix("day"))
        .unwrap_or(text);
    let days = match (read(text), read(epoch)) {
        (Some(date), Some(epoch)) => (date - epoch) as f64,
        _ => units::read(text, Quantity::Time, old, 1.0)?,
    };
    Ok(days.clamp(-MOST_DAYS, MOST_DAYS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_count_there_and_back() {
        assert_eq!(count(1970, 1, 1), 0);
        assert_eq!(count(2000, 3, 1), 11_017);
        for day in (-800_000..3_000_000).step_by(997) {
            let (year, month, of_month) = date(day);
            assert_eq!(count(year, month, of_month), day);
        }
    }

    #[test]
    fn the_date_follows_the_days() {
        let at = |days| date_at("2950-01-01", days);
        assert_eq!(at(0.0).as_deref(), Some("2950-01-01"));
        assert_eq!(at(31.9).as_deref(), Some("2950-02-01"));
        assert_eq!(at(-0.1).as_deref(), Some("2949-12-31"));
        assert_eq!(at(365.0 * 10_000.0), None);
        assert_eq!(date_at("", 5.0), None);
    }

    #[test]
    fn moments_are_dates_or_times() {
        let read = |text| read_moment(text, "2950-01-01", 10.0).ok();
        assert_eq!(read("2950-01-31"), Some(30.0));
        assert_eq!(read("Day 400"), Some(400.0));
        assert_eq!(read("-3"), Some(-3.0));
        assert_eq!(read("+12 h"), Some(10.5));
        assert_eq!(read("2 years"), Some(2.0 * DAYS_PER_YEAR));
        assert_eq!(read("soon"), None);
        assert_eq!(read("1e12"), Some(MOST_DAYS));
    }
}
