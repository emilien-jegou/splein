// Responsibility: The time zone a shell displays in, from TZ then the system, as a signal.

// `riode-toolkit-io`'s wall clock reads UTC and says so: a display clock at that
// precision is fine in UTC. A *date* is not — "14:05" is wrong by an hour twice
// a year, and "Nov 30" is wrong by a day for a third of the world. So the zone
// read lives here, and `jiff` owns the tz database: a POSIX `TZ` string, an IANA
// name, and `/usr/share/zoneinfo` all parse through one implementation.

use riode_core::reactive::signal::Signal;
use riode_toolkit_common::{use_runtime, Runtime, Shared};
use tracing::instrument;

/// A named time zone with its offset rules.
///
/// Deliberately not a `Temporal` port: what a shell needs is "what wall time and
/// what offset applies to this instant", and `jiff` answers both.
#[derive(Clone, Debug)]
pub struct TimeZone {
    /// The IANA name, when this zone has one.
    ///
    /// `None` is a real answer: `TZ=UTC-3` and a host with no tz database both give a zone whose offset is
    /// correct and whose name does not exist. Filling that with `Etc/UTC` would be a lie that reaches the
    /// screen — "UTC" over a date that is +02:00 — and would also hide a missing tz database.
    name: Option<String>,
    rules: jiff::tz::TimeZone,
}

impl TimeZone {
    /// The system's zone: `TZ` when set, then `/etc/localtime`, then the bundled
    /// database.
    ///
    /// A zone that cannot be read falls back to UTC and reports; a wrong hour is
    /// worse than an unlocalized one.
    #[instrument(skip_all)]
    pub fn system() -> Self {
        let rules = jiff::tz::TimeZone::system();
        let name = rules.iana_name().map(str::to_string);
        tracing::debug!(
            target: "riode::toolkit",
            zone = name.as_deref().unwrap_or("local"),
            named = name.is_some(),
            "intl: resolved zone"
        );
        Self { name, rules }
    }

    /// A zone with a fixed offset and no name: what a bare `TZ` offset and a host without a tz database
    /// produce.
    ///
    /// The offset is exact and the name is honestly absent — [`TimeZone::label`] says `local`, which is what it
    /// is. `None` for an offset outside what a zone may hold (more than a day either way), which is a
    /// programming error rather than a platform condition.
    pub fn fixed(offset_seconds: i32) -> Option<Self> {
        let offset = jiff::tz::Offset::from_seconds(offset_seconds).ok()?;
        Some(Self {
            name: None,
            rules: jiff::tz::TimeZone::fixed(offset),
        })
    }

    /// A zone by IANA name (`Europe/Paris`).
    pub fn named(name: &str) -> Option<Self> {
        jiff::tz::TimeZone::get(name)
            .ok()
            .map(|rules| Self {
                name: Some(name.to_string()),
                rules,
            })
    }

    /// UTC.
    pub fn utc() -> Self {
        Self {
            name: Some("Etc/UTC".to_string()),
            rules: jiff::tz::TimeZone::UTC,
        }
    }

    /// The IANA name, when this zone has one.
    ///
    /// `None` means "read as a bare offset": the offset is right and there is no name to show. Prefer
    /// [`TimeZone::label`] wherever the answer goes on screen.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// What to call this zone in front of a person: its IANA name, or `local`.
    ///
    /// `local` is not a placeholder for a missing name — it is the correct label for a zone defined by an
    /// offset only, which is what the host gave us.
    pub fn label(&self) -> &str {
        self.name.as_deref().unwrap_or("local")
    }

    /// The offset in seconds east of UTC at `unix_seconds`, DST-correct for that
    /// instant rather than for today.
    pub fn offset_at(&self, unix_seconds: i64) -> i32 {
        match jiff::Timestamp::from_second(unix_seconds) {
            Ok(timestamp) => self.rules.to_offset(timestamp).seconds(),
            Err(_) => 0,
        }
    }

    /// Whether DST is in effect at `unix_seconds`.
    pub fn is_dst_at(&self, unix_seconds: i64) -> bool {
        match jiff::Timestamp::from_second(unix_seconds) {
            Ok(timestamp) => self.rules.to_offset_info(timestamp).dst().is_dst(),
            Err(_) => false,
        }
    }

    /// The instant as a civil date and time in this zone.
    pub fn zoned(&self, unix_seconds: i64) -> Option<jiff::Zoned> {
        let timestamp = jiff::Timestamp::from_second(unix_seconds).ok()?;
        Some(timestamp.to_zoned(self.rules.clone()))
    }
}

/// The zone to display in.
///
/// One value per runtime, so fifty clock faces read one signal and one zone read.
/// Created outside the hook slots on purpose: a zone is a process fact, not a
/// component's state, and a component that unmounts must not take the zone with
/// it.
pub fn use_time_zone() -> Signal<TimeZone> {
    time_zone_signal(&use_runtime())
}

/// The same per-runtime zone signal without a component scope, for a daemon or a
/// test. `use_time_zone` panics outside a build; this does not.
pub fn time_zone_signal(runtime: &Runtime) -> Signal<TimeZone> {
    let seed = runtime.clone();
    let shared = Shared::with(runtime, move || Signal::new(seed, TimeZone::system()));
    let signal = shared.rc();
    *signal
}

#[cfg(test)]
#[path = "zone_tests.rs"]
mod zone_tests;
