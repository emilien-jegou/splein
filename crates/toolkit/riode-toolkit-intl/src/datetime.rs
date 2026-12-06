// Responsibility: Date and time styles, and the bucketing that relative time and durations need.

// The calendar and zone arithmetic is `jiff`'s and the localized patterns are
// ICU4X's (`icu_datetime`): "Nov 30, 2026" against "30 nov. 2026" is CLDR data,
// not a format string a shell should carry. What lives here is the small amount
// of arithmetic that decides *which* pattern and *which* bucket.

/// How much of a date to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DateStyle {
    /// `30/11/26`, `11/30/26`.
    Short,
    /// `Nov 30, 2026`.
    Medium,
    /// `November 30, 2026`.
    Long,
}

/// How much of a time to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TimeStyle {
    /// `14:05`, `2:05 PM`.
    Short,
    /// `14:05:09`.
    Medium,
}

/// Which formatter a cached renderer is: the field set, as a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Stamp {
    /// A date alone.
    Date(DateStyle),
    /// A time alone.
    Time(TimeStyle),
    /// Both, for a timestamp a user must be able to place.
    DateAndTime(DateStyle, TimeStyle),
}

/// Now, in Unix seconds.
///
/// Deliberately not the injected [`riode_toolkit_common::Clock`]: that clock
/// measures `Instant`s for TTLs and retries, while relative time compares a Unix
/// timestamp. Mixing the two would silently shift every "3 minutes ago" by the
/// difference between the process epoch and 1970.
pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// The unit a span of time is reported in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AgeUnit {
    /// Seconds.
    Second,
    /// Minutes.
    Minute,
    /// Hours.
    Hour,
    /// Days.
    Day,
    /// Months, counted as 30 days.
    Month,
    /// Years, counted as 365 days.
    Year,
}

impl AgeUnit {
    /// The catalog key for `"<n> unit ago"`.
    pub fn ago_key(self) -> &'static str {
        match self {
            Self::Second => "time.second-ago",
            Self::Minute => "time.minute-ago",
            Self::Hour => "time.hour-ago",
            Self::Day => "time.day-ago",
            Self::Month => "time.month-ago",
            Self::Year => "time.year-ago",
        }
    }

    /// The catalog key for `"in <n> unit"`.
    pub fn ahead_key(self) -> &'static str {
        match self {
            Self::Second => "time.in-second",
            Self::Minute => "time.in-minute",
            Self::Hour => "time.in-hour",
            Self::Day => "time.in-day",
            Self::Month => "time.in-month",
            Self::Year => "time.in-year",
        }
    }

    /// The catalog key for a bare quantity: "3 hours".
    pub fn unit_key(self) -> &'static str {
        match self {
            Self::Second => "unit.second",
            Self::Minute => "unit.minute",
            Self::Hour => "unit.hour",
            Self::Day => "unit.day",
            Self::Month => "unit.month",
            Self::Year => "unit.year",
        }
    }

    /// How many seconds one of these is, for the ladder.
    fn seconds(self) -> i64 {
        match self {
            Self::Second => 1,
            Self::Minute => 60,
            Self::Hour => 3_600,
            Self::Day => 86_400,
            Self::Month => 2_592_000,
            Self::Year => 31_536_000,
        }
    }
}

/// A relative time, ready to be worded by the catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Age {
    /// The unit to count in.
    pub unit: Option<AgeUnit>,
    /// How many of them, rounded down.
    ///
    /// Unsigned because an age has no negative count: the direction is `ahead`,
    /// and "-3 minutes ago" is a spelling nobody can render. The magnitude is
    /// computed once, at [`age_of`], so a sign-wrapped count has no type to live
    /// in.
    pub count: u64,
    /// Whether the timestamp is in the future.
    pub ahead: bool,
}

impl Age {
    /// Whether this is "just now" — under five seconds either way, where any
    /// unit would read as noise.
    pub fn is_now(&self) -> bool {
        self.unit.is_none()
    }

    /// The catalog key for this age.
    pub fn key(&self) -> &'static str {
        match self.unit {
            None => "time.now",
            Some(unit) if self.ahead => unit.ahead_key(),
            Some(unit) => unit.ago_key(),
        }
    }
}

/// A relative age between two Unix timestamps.
///
/// The subtraction is the clamped one, so a timestamp at `i64::MIN` — or a clock
/// that jumped — renders as a very long while instead of panicking in a text
/// formatter. This is the only door [`crate::I18n::relative_at`] can use: the
/// difference is computed once, here, where the writer of a `- ` expression is
/// not invited to get it wrong.
pub fn age_between(now: i64, at: i64) -> Age {
    age_of(riode_toolkit_common::saturating_between(now, at))
}

/// Buckets `seconds` (now minus the timestamp; negative means the future) into
/// the unit a person would use.
///
/// The thresholds are the ones every mail client settled on: coarse enough that
/// a value does not flicker between two spellings, fine enough that "2 minutes
/// ago" does not read as "1 minute ago" for half a minute.
pub fn age_of(seconds: i64) -> Age {
    age_from_magnitude(u128::from(seconds.unsigned_abs()), seconds < 0)
}

/// Buckets an always-positive magnitude into the unit a person would use.
///
/// The one place a count is computed, so both [`age_of`] and [`age_between`] land
/// here and the ladder cannot be re-implemented with a signed count. `u128`
/// because the magnitude comes from an `i64`'s absolute value, and the division
/// result is clamped into `u64` rather than cast — a cast would be the wrap this
/// type exists to prevent.
fn age_from_magnitude(magnitude: u128, ahead: bool) -> Age {
    const LADDER: [AgeUnit; 6] = [
        AgeUnit::Year,
        AgeUnit::Month,
        AgeUnit::Day,
        AgeUnit::Hour,
        AgeUnit::Minute,
        AgeUnit::Second,
    ];
    if magnitude < 5 {
        return Age {
            unit: None,
            count: 0,
            ahead,
        };
    }
    let count = |size: u128| u64::try_from(magnitude / size).unwrap_or(u64::MAX);
    for unit in LADDER {
        let size = u128::from(unit.seconds().unsigned_abs());
        if magnitude >= size {
            return Age {
                unit: Some(unit),
                count: count(size),
                ahead,
            };
        }
    }
    Age {
        unit: Some(AgeUnit::Second),
        count: u64::try_from(magnitude).unwrap_or(u64::MAX),
        ahead,
    }
}

/// A duration, split into its two largest units — "1 h 2 min", not
/// "1:02:05.000".
///
/// Two units is the readable depth: a file transfer that took 3 days, 4 hours
/// and 19 minutes is "3 d 4 h", and the seconds column is never the answer.
pub fn duration_parts(seconds: i64) -> Vec<(i64, AgeUnit)> {
    let mut remaining = seconds.max(0);
    let mut parts = Vec::new();
    for unit in [AgeUnit::Day, AgeUnit::Hour, AgeUnit::Minute, AgeUnit::Second] {
        let size = unit.seconds();
        if remaining >= size {
            parts.push((remaining / size, unit));
            remaining %= size;
        }
        if parts.len() == 2 {
            break;
        }
    }
    if parts.is_empty() {
        parts.push((0, AgeUnit::Second));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_extremes_bucket_without_wrapping() {
        // `age_of` takes "now minus the timestamp", so the largest positive count
        // is the far past and the most negative is the far future. Both bucket,
        // both keep their direction, and neither count is a sign-wrapped number.
        let past = age_of(i64::MAX);
        assert_eq!(past.unit, Some(AgeUnit::Year));
        assert!(!past.ahead, "a huge positive difference is in the past");
        assert!(past.count > 0);

        let future = age_of(i64::MIN);
        assert_eq!(future.unit, Some(AgeUnit::Year));
        assert!(future.ahead, "the most negative difference is in the future");
        assert!(future.count > 0, "a magnitude, never a wrapped count");
    }

    #[test]
    fn ages_use_the_coarse_unit() {
        assert!(age_of(2).is_now());
        assert_eq!(age_of(30).unit, Some(AgeUnit::Second));
        assert_eq!(age_of(90).count, 1);
        assert_eq!(age_of(90).unit, Some(AgeUnit::Minute));
        assert!(age_of(-90).ahead);
        assert_eq!(age_of(400 * 86_400).unit, Some(AgeUnit::Year));
    }

    #[test]
    fn durations_keep_two_units() {
        assert_eq!(
            duration_parts(3_725),
            vec![(1, AgeUnit::Hour), (2, AgeUnit::Minute)]
        );
    }
}
