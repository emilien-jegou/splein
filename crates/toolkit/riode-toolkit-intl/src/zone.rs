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
    name: String,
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
        let name = rules
            .iana_name()
            .map(str::to_string)
            .unwrap_or_else(|| "Etc/UTC".to_string());
        tracing::debug!(target: "riode::toolkit", zone = name.as_str(), "intl: resolved zone");
        Self { name, rules }
    }

    /// A zone by IANA name (`Europe/Paris`).
    pub fn named(name: &str) -> Option<Self> {
        jiff::tz::TimeZone::get(name)
            .ok()
            .map(|rules| Self {
                name: name.to_string(),
                rules,
            })
    }

    /// UTC.
    pub fn utc() -> Self {
        Self {
            name: "Etc/UTC".to_string(),
            rules: jiff::tz::TimeZone::UTC,
        }
    }

    /// The IANA name, or `Etc/UTC` for a zone read as a bare offset.
    pub fn name(&self) -> &str {
        &self.name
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

    pub(crate) fn rules(&self) -> &jiff::tz::TimeZone {
        &self.rules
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
    (*signal).clone()
}
