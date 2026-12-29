//! Dates and times as NeTEx writes them (`xsd:date`, `xsd:dateTime`, `xsd:time`).

use std::fmt;

use crate::{Error, limits};

const DAY: i64 = 86_400;

/// A calendar date.
///
/// ```
/// use netex::Date;
///
/// let day: Date = "2027-02-28".parse()?;
/// assert_eq!(day.next().to_string(), "2027-03-01");
/// assert_eq!((day.year(), day.month(), day.day(), day.weekday()), (2027, 2, 28, 7));
/// assert_eq!(Date::new(2027, 2, 29), None);
/// # Ok::<(), netex::Error>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    /// Days since 1970-01-01.
    pub(crate) days: i64,
}

impl Date {
    /// The day of a year, a month and a day, each from 1; `None` if there is none.
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        let (year, month, day) = (i64::from(year), i64::from(month), i64::from(day));
        let there = (1..=9999).contains(&year)
            && (1..=12).contains(&month)
            && (1..=month_days(year, month)).contains(&day);
        there.then(|| Self { days: days_since_epoch(year, month, day) })
    }

    /// The year.
    pub fn year(self) -> i32 {
        date(self.days).0 as i32
    }

    /// The month, from 1.
    pub fn month(self) -> u8 {
        date(self.days).1 as u8
    }

    /// The day of the month, from 1.
    pub fn day(self) -> u8 {
        date(self.days).2 as u8
    }

    /// The day of the week: Monday is 1, Sunday is 7.
    pub fn weekday(self) -> u8 {
        (self.days + 3).rem_euclid(7) as u8 + 1
    }

    /// The day after.
    #[must_use]
    pub fn next(self) -> Self {
        Self { days: self.days + 1 }
    }

    /// The day a bound of a period means; see [`Stamp::day_from`].
    pub(crate) fn bound(text: &str) -> Option<Self> {
        Stamp::parse(text).map(|stamp| Self { days: stamp.day_from() })
    }

    /// The days from `self` to `to`, both included, whose bit is 1 or that have no bit. `None` if there are more
    /// than a period may have.
    pub(crate) fn listed(self, to: Self, bits: impl Iterator<Item = bool>) -> Option<Vec<Self>> {
        if to.days - self.days >= limits::PERIOD_DAYS {
            return None;
        }
        let days = (self.days..=to.days).zip(bits.chain(std::iter::repeat(true)));
        Some(days.filter(|(_, runs)| *runs).map(|(days, _)| Self { days }).collect())
    }
}

/// `2027-02-28`, or an instant, of which the day as written counts.
impl std::str::FromStr for Date {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self, Error> {
        let stamp = Stamp::parse(text).ok_or_else(|| Error::invalid("Date", text, "a date"))?;
        Ok(Self { days: stamp.day })
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", Stamp { day: self.days, second: None, offset: None })
    }
}

/// A local time within a journey, counted from the start of its first day.
///
/// It continues past midnight: ten past one on the second day is `25:10:00`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    seconds: i64,
}

impl Time {
    /// From a time as written and the text of a day offset, which counts as 0 if there is none.
    pub(crate) fn new(time: &str, offset: Option<&str>) -> Option<Self> {
        let days = offset.map_or(Some(0), day_offset)?;
        Some(Self { seconds: time_of_day(time)? + days * DAY })
    }

    /// Seconds from the start of the first day. Negative on the day before.
    pub fn seconds(self) -> i64 {
        self.seconds
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.seconds < 0 { "-" } else { "" };
        let seconds = self.seconds.abs();
        write!(f, "{sign}{:02}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
    }
}

/// A bound of a period: a day, and where it is stated a time and an offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stamp {
    /// Days since 1970-01-01, as written.
    day: i64,
    /// Seconds of the day, as written.
    second: Option<i64>,
    /// Seconds east of UTC.
    offset: Option<i64>,
}

impl Stamp {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let (date, rest) = text.split_at_checked(10)?;
        let mut parts = date.split('-');
        let (year, month, day) =
            (digits(parts.next()?, 4)?, digits(parts.next()?, 2)?, digits(parts.next()?, 2)?);
        if parts.next().is_some() {
            return None;
        }
        let day = Date::new(year as i32, month as u8, day as u8)?.days;
        if let Some(time) = rest.strip_prefix('T') {
            let end = time.find(['Z', '+', '-']).unwrap_or(time.len());
            let (time, zone) = time.split_at_checked(end)?;
            return Some(Self { day, second: Some(time_of_day(time)?), offset: offset(zone)? });
        }
        Some(Self { day, second: None, offset: offset(rest)? })
    }

    /// The day meant. Some systems write the midnight that begins a day in UTC, which is the evening before
    /// (`2026-10-21T22:00:00Z` for 22 October in Brussels): from noon on, a full hour in UTC means the next day.
    pub(crate) fn day_from(self) -> i64 {
        match (self.second, self.offset) {
            (Some(second), Some(0)) if second >= DAY / 2 && second % 3600 == 0 => self.day + 1,
            _ => self.day,
        }
    }

    /// Whether `self` is certainly before `other`: compared as instants when both state an offset, else by
    /// what is written.
    pub(crate) fn before(self, other: Self) -> bool {
        match (self.second, other.second) {
            (Some(a), Some(b)) => {
                let shift = match (self.offset, other.offset) {
                    (Some(a), Some(b)) => a - b,
                    _ => 0,
                };
                self.day * DAY + a - shift < other.day * DAY + b
            }
            _ => self.day < other.day,
        }
    }
}

/// As written, without the offset.
impl fmt::Display for Stamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = date(self.day);
        write!(f, "{year:04}-{month:02}-{day:02}")?;
        match self.second {
            Some(second) if second != 0 => write!(f, " {}", show_time(second)),
            _ => Ok(()),
        }
    }
}

/// Seconds since the beginning of the day of `hh:mm:ss`. A fraction or an offset does not count, but must be one.
pub(crate) fn time_of_day(text: &str) -> Option<i64> {
    let (time, rest) = text.trim().split_at_checked(8)?;
    let zone =
        rest.strip_prefix('.').map_or(rest, |rest| rest.trim_start_matches(|c: char| c.is_ascii_digit()));
    offset(zone)?;
    let mut parts = time.split(':');
    let (hour, minute, second) =
        (digits(parts.next()?, 2)?, digits(parts.next()?, 2)?, digits(parts.next()?, 2)?);
    let seconds = hour * 3600 + minute * 60 + second;
    (parts.next().is_none() && minute < 60 && second < 60 && seconds <= DAY).then_some(seconds)
}

/// A number of days, as `DayOffset` has it.
pub(crate) fn day_offset(text: &str) -> Option<i64> {
    text.trim().parse::<i16>().ok().map(i64::from)
}

/// A number of degrees, or of metres where positions are projected.
pub(crate) fn degrees(text: &str) -> Option<f64> {
    text.trim().parse().ok().filter(|degrees: &f64| degrees.is_finite())
}

/// Day bits without the white space a line break leaves among them; `None` if there is anything but 0 and 1.
pub(crate) fn day_bits(text: &str) -> Option<impl Iterator<Item = bool>> {
    let bits = || text.bytes().filter(|byte| !byte.is_ascii_whitespace());
    bits().all(|bit| matches!(bit, b'0' | b'1')).then(|| bits().map(|bit| bit == b'1'))
}

/// `hh:mm:ss`, with the days after the first.
pub(crate) fn show_time(seconds: i64) -> String {
    let (day, second) = (seconds.div_euclid(DAY), seconds.rem_euclid(DAY));
    let time = format!("{:02}:{:02}:{:02}", second / 3600, second / 60 % 60, second % 60);
    if day == 0 { time } else { format!("{time} ({day:+} day)") }
}

fn digits(text: &str, length: usize) -> Option<i64> {
    (text.len() == length && text.bytes().all(|b| b.is_ascii_digit())).then(|| text.parse().ok()).flatten()
}

/// `None`: not an offset. `Some(None)`: none stated.
#[allow(clippy::option_option)]
fn offset(text: &str) -> Option<Option<i64>> {
    let (sign, rest) = match text.as_bytes().first() {
        None => return Some(None),
        Some(b'Z') if text.len() == 1 => return Some(Some(0)),
        Some(b'+') => (1, text.get(1..)?),
        Some(b'-') => (-1, text.get(1..)?),
        _ => return None,
    };
    let (hour, minute) = rest.split_once(':')?;
    Some(Some(sign * (digits(hour, 2)? * 3600 + digits(minute, 2)? * 60)))
}

fn month_days(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn days_since_epoch(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    year * 365 + year / 4 - year / 100 + year / 400 + of_year - 719_468
}

/// The inverse of [`days_since_epoch`].
fn date(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days.rem_euclid(146_097);
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let shifted = (5 * of_year + 2) / 153;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    (year + era * 400 + i64::from(month <= 2), month, of_year - (153 * shifted + 2) / 5 + 1)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn day(text: &str) -> i64 {
        Stamp::parse(text).unwrap().day_from()
    }

    #[test]
    fn days_are_counted_across_leap_years() {
        assert_eq!(day("1970-01-01"), 0);
        assert_eq!(day("2024-03-01") - day("2024-02-28"), 2);
        assert_eq!(day("2027-12-31") - day("2026-12-31"), 365);
        assert_eq!(day("2000-02-29"), 11_016);
        for text in
            ["1970-01-01", "2024-02-29", "2026-12-31", "0001-01-01", "9999-12-31", "2026-03-01 08:30:00"]
        {
            assert_eq!(Stamp::parse(&text.replace(' ', "T")).unwrap().to_string(), text);
        }
    }

    #[test]
    fn a_midnight_written_in_utc_means_the_next_day() {
        assert_eq!(day("2026-10-21T22:00:00Z"), day("2026-10-22"));
        assert_eq!(day("2026-12-31T23:59:59Z"), day("2026-12-31"));
        assert_eq!(day("2026-10-21T22:00:00"), day("2026-10-21"));
        assert_eq!(day("2026-10-21T23:00:00+01:00"), day("2026-10-21"), "a local evening is none");
    }

    #[test]
    fn what_is_no_date_is_none() {
        for text in [
            "",
            "2026",
            "2026-13-01",
            "2026-02-29",
            "2026-1-1",
            "2026-01-01X",
            "2026-01-01T25:00:00",
            "ä026-01-01",
        ] {
            assert_eq!(Stamp::parse(text), None, "{text}");
        }
        for text in [
            "",
            "8:00:00",
            "08:00",
            "24:00:01",
            "25:10:00",
            "08:00:60",
            "08:00:00:00",
            "ab:cd:ef",
            "08:00:00+x",
            "08:00:00.x",
        ] {
            assert_eq!(time_of_day(text), None, "{text}");
        }
    }

    #[test]
    fn instants_are_compared_with_their_offsets() {
        let stamp = |text| Stamp::parse(text).unwrap();
        assert!(!stamp("2026-01-01T00:30:00+01:00").before(stamp("2025-12-31T23:30:00Z")));
        assert!(stamp("2026-01-01").before(stamp("2026-01-02T00:00:00")));
        assert!(!stamp("2026-01-01T12:00:00").before(stamp("2026-01-01")));
        assert_eq!(show_time(90_000), "01:00:00 (+1 day)");
        assert_eq!(time_of_day("08:30:15.5+01:00"), Some(30_615));
        assert_eq!(time_of_day("24:00:00"), Some(DAY));
    }

    #[test]
    fn day_bits_are_zeros_and_ones() {
        let bits = |text| day_bits(text).map(|bits| bits.map(u8::from).collect::<Vec<_>>());
        assert_eq!(bits("10\n 1"), Some(vec![1, 0, 1]));
        assert_eq!(bits(""), Some(vec![]));
        assert_eq!(bits("102"), None);
    }
}
