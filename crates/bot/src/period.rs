//! Stats periods in WIB (UTC+7, no DST), weeks start Monday (spec §7.7).

use chrono::{DateTime, Utc};

#[derive(Debug, Clone, Copy, PartialEq, Eq, poise::ChoiceParameter)]
pub enum Period {
    #[name = "minggu ini"]
    Week,
    #[name = "bulan ini"]
    Month,
    #[name = "sepanjang waktu"]
    All,
}

/// Start of the period containing `now`, in UTC. `None` = all time.
pub fn start_utc(_period: Period, _now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn week_starts_monday_wib() {
        // Monday 2026-11-30 23:59 WIB
        assert_eq!(
            start_utc(Period::Week, utc("2026-11-30T16:59:00Z")),
            Some(utc("2026-11-29T17:00:00Z"))
        );
        // Sunday 2026-11-29 23:59 WIB still belongs to the week of Monday 2026-11-23
        assert_eq!(
            start_utc(Period::Week, utc("2026-11-29T16:59:00Z")),
            Some(utc("2026-11-22T17:00:00Z"))
        );
    }

    #[test]
    fn month_starts_first_day_wib() {
        // 2026-12-01 00:30 WIB is already December
        assert_eq!(
            start_utc(Period::Month, utc("2026-11-30T17:30:00Z")),
            Some(utc("2026-11-30T17:00:00Z"))
        );
        assert_eq!(
            start_utc(Period::Month, utc("2026-11-15T03:00:00Z")),
            Some(utc("2026-10-31T17:00:00Z"))
        );
    }

    #[test]
    fn all_time_has_no_start() {
        assert_eq!(start_utc(Period::All, Utc::now()), None);
    }
}
