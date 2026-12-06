// Responsibility: The IMF-fixdate grammar a `Retry-After` header may carry — one type owning both
// directions, the field bounds and the month's own length.

use std::fmt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The month words, in order — the parse's vocabulary and the renderer's.
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// The weekday words, in order — Sunday first, as `days_from_civil` counts.
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

/// An instant an HTTP header spelled, in `IMF-fixdate` (`Sun, 06 Nov 1994 08:49:37 GMT`).
///
/// `FromStr` rather than `TryFrom<&str>`: the spelling is the type's grammar, and
/// `"…".parse::<HttpDate>()` is what a caller writes for one.
///
/// A type rather than a `SystemTime` from a free function because a header is
/// untrusted text and a date has rules: a day belongs to a month, a clock field
/// has a range, and the fields end where the format says. Parsing to a `SystemTime`
/// alone cannot say any of that — `31 Feb` is a number, and a trailing field is a
/// word nobody looked at — so a malformed header imposed an arbitrary delay on the
/// retry it was attached to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HttpDate {
    /// The instant the fields name.
    at: SystemTime,
}

/// Why a date was refused, as the sentence a caller can log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadDate {
    /// What the grammar expected where the parse stopped.
    expected: &'static str,
}

impl BadDate {
    /// The refusal naming what was expected.
    fn expected(expected: &'static str) -> Self {
        Self { expected }
    }
}

impl fmt::Display for BadDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not an IMF-fixdate: {}", self.expected)
    }
}

impl std::error::Error for BadDate {}

impl HttpDate {
    /// The instant this date names.
    pub fn at(self) -> SystemTime {
        self.at
    }

    /// The date as `IMF-fixdate` — the inverse of the parse, weekday included.
    ///
    /// Both directions live here because the parse is a round trip: the fields are
    /// rendered back and compared with what the header said, which is how `31 Feb`
    /// and `25:00` are caught without a calendar table.
    pub fn render(self) -> String {
        let secs = self
            .at
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs());
        let days = i64::try_from(secs / 86_400).unwrap_or(i64::MAX);
        let rem = secs % 86_400;
        let (year, month, day) = civil_from_days(days);
        format!(
            "{}, {:02} {} {:04} {:02}:{:02}:{:02} GMT",
            weekday_name(days),
            day,
            month_name(month),
            year,
            rem / 3_600,
            rem % 3_600 / 60,
            rem % 60
        )
    }
}

/// The date an instant is, for rendering one this crate did not parse.
///
/// Total in this direction: every `SystemTime` this platform can render has an
/// IMF-fixdate, and one before 1970 renders as the epoch — the parse refuses
/// what this cannot spell, which is why the round trip is a filter rather than a
/// coincidence.
impl From<SystemTime> for HttpDate {
    fn from(at: SystemTime) -> Self {
        Self { at }
    }
}

impl From<HttpDate> for SystemTime {
    fn from(date: HttpDate) -> Self {
        date.at
    }
}

impl fmt::Display for HttpDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.render())
    }
}

impl std::str::FromStr for HttpDate {
    type Err = BadDate;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let text = text.trim();
        let rest = text
            .strip_suffix(" GMT")
            .ok_or_else(|| BadDate::expected("`GMT` at the end"))?;
        let (weekday, rest) = rest
            .split_once(", ")
            .ok_or_else(|| BadDate::expected("a weekday and a comma"))?;
        if !WEEKDAYS.contains(&weekday) {
            return Err(BadDate::expected("a weekday name"));
        }
        let mut fields = rest.split(' ');
        let day = number(fields.next(), "a day of the month")?;
        // The word's position is the month, one-based; `try_from` narrows the
        // index the table already bounds instead of an `as` promising it.
        let month = fields
            .next()
            .and_then(|word| MONTHS.iter().position(|name| *name == word))
            .ok_or_else(|| BadDate::expected("a month name"))?;
        let month = i64::try_from(month.saturating_add(1)).unwrap_or_default();
        let year = number(fields.next(), "a year")?;
        let clock = fields.next().ok_or_else(|| BadDate::expected("a time"))?;
        // Exhausted fields: a date that keeps talking after `HH:MM:SS` is not this
        // format, and ignoring the tail is how a malformed header looked parsed.
        if fields.next().is_some() {
            return Err(BadDate::expected("nothing after the time"));
        }
        let (hour, minute, second) = clock_fields(clock)?;
        if !(1..=31).contains(&day) || !(0..=9999).contains(&year) {
            return Err(BadDate::expected("a real day and a four-digit year"));
        }
        if hour >= 24 || minute >= 60 || second >= 60 {
            return Err(BadDate::expected("a clock inside 00:00:00..23:59:59"));
        }
        let days = days_from_civil(year, month, day);
        // The month's own length: the same date asked back of the calendar. `31
        // Feb` walks into March, so it does not come back as itself.
        if civil_from_days(days) != (year, month, day) {
            return Err(BadDate::expected("a date that exists"));
        }
        // And the spelling: two-digit day and clock, four-digit year, the month's
        // own word. A date that is not padded is not this format.
        let spelled = format!(
            "{day:02} {} {year:04} {hour:02}:{minute:02}:{second:02}",
            month_name(month)
        );
        if spelled != rest {
            return Err(BadDate::expected("a date in the IMF-fixdate spelling"));
        }
        let secs = days * 86_400 + hour * 3_600 + minute * 60 + second;
        // The sign is the cast: `try_from` succeeds for an instant after 1970 and
        // fails for one before it, so there is no range left to promise.
        let at = match u64::try_from(secs) {
            Ok(after) => UNIX_EPOCH.checked_add(Duration::from_secs(after)),
            Err(_) => UNIX_EPOCH.checked_sub(Duration::from_secs(secs.unsigned_abs())),
        }
        .ok_or_else(|| BadDate::expected("an instant this platform can hold"))?;
        Ok(Self { at })
    }
}

/// A month number as its IMF word, empty for a number no month has.
///
/// `get` rather than an index: `month - 1` was a position the renderer asserted
/// with `as`, and a month outside 1..=12 gives no word rather than another
/// month's name.
fn month_name(month: i64) -> &'static str {
    let index = usize::try_from(month.saturating_sub(1)).unwrap_or(MONTHS.len());
    MONTHS.get(index).copied().unwrap_or("")
}

/// The weekday an epoch day falls on, as its IMF word.
///
/// 1970-01-01 was a Thursday, which is the `+ 4`; the remainder is the position
/// and `get` is what makes an arithmetic slip a missing word rather than a
/// different day.
fn weekday_name(days: i64) -> &'static str {
    let index = usize::try_from((days.rem_euclid(7) + 4) % 7).unwrap_or(WEEKDAYS.len());
    WEEKDAYS.get(index).copied().unwrap_or("")
}

/// One field's number, or the refusal naming it.
fn number(field: Option<&str>, expected: &'static str) -> Result<i64, BadDate> {
    field
        .ok_or_else(|| BadDate::expected(expected))?
        .parse()
        .map_err(|_| BadDate::expected(expected))
}

/// `HH:MM:SS` into its three fields.
fn clock_fields(clock: &str) -> Result<(i64, i64, i64), BadDate> {
    let mut parts = clock.split(':');
    let hour = number(parts.next(), "an hour")?;
    let minute = number(parts.next(), "a minute")?;
    let second = number(parts.next(), "a second")?;
    if parts.next().is_some() {
        return Err(BadDate::expected("`HH:MM:SS`"));
    }
    Ok((hour, minute, second))
}

/// Days from 1970-01-01 to the civil date (Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The civil date `days` after 1970-01-01 (Hinnant's algorithm, inverted).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month, day)
}

#[cfg(test)]
#[path = "http_date_tests.rs"]
mod tests;
