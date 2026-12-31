//! UTC stamps without a time crate.
//!
//! [`utc_stamp`] turns seconds since 1970 into `YYYYMMDDTHHMMSSZ`, such as `20261128T140501Z`.
//! `blocked` names its report by it. [`utc_time`] gives the RFC 3339 form, such as
//! `2026-11-28T14:05:01Z`, for a quality record. [`now`] reads the real clock. Only command
//! entry points call it, so every test passes its own seconds.

use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds in one day.
const DAY: u64 = 86_400;

/// The real clock, as whole seconds since 1970. A clock before 1970 reads as 0.
#[must_use]
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// `unix_seconds` as a UTC stamp of the form `20261128T140501Z`.
#[must_use]
pub fn utc_stamp(unix_seconds: u64) -> String {
    let (year, month, day) = civil_date(unix_seconds / DAY);
    let of_day = unix_seconds % DAY;
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",
        of_day / 3600,
        of_day % 3600 / 60,
        of_day % 60
    )
}

/// `unix_seconds` as an RFC 3339 UTC time of the form `2026-11-28T14:05:01Z`.
#[must_use]
pub fn utc_time(unix_seconds: u64) -> String {
    let (year, month, day) = civil_date(unix_seconds / DAY);
    let of_day = unix_seconds % DAY;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        of_day / 3600,
        of_day % 3600 / 60,
        of_day % 60
    )
}

/// The year, month and day of a count of days since 1970-01-01, by Howard Hinnant's
/// `civil_from_days`.
#[must_use]
pub fn civil_date(days: u64) -> (u64, u64, u64) {
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

/// The days from 1970-01-01 to a date of the proleptic Gregorian calendar (H. Hinnant's
/// `days_from_civil`).
pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month_index = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_zero() {
        assert_eq!(utc_stamp(0), "19700101T000000Z");
    }

    #[test]
    fn leap_day() {
        assert_eq!(utc_stamp(1_709_210_096), "20240229T123456Z");
    }

    #[test]
    fn last_second_of_year() {
        assert_eq!(utc_stamp(1_798_761_599), "20261231T235959Z");
    }

    #[test]
    fn rfc3339_form() {
        assert_eq!(utc_time(1_709_210_096), "2024-02-29T12:34:56Z");
    }
}
