// Responsibility: Retry middleware: verdicts on non-2xx responses, Retry-After
// parsing, and the exchange loop that decides when retries are exhausted.
//
// `Exhausted` is a local error type on purpose: exhaustion is a policy
// outcome, not a transport failure, so `NetError` stays untouched.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use riode_toolkit_common::{Cancel, HookError};

use crate::error::NetError;
use crate::transport::{Limits, Transport};
use crate::wire::{WireRequest, WireResponse};

/// What the policy says to do with a non-2xx response.
pub enum Retry {
    /// Give up: a non-2xx response is a value, so it goes back to the caller
    /// as `Ok`; only the caller decides a status is an error.
    None,
    /// Wait this long, then try again.
    After(Duration),
}

/// A retry condition failing, or a transport error passed through.
#[derive(Debug, thiserror::Error)]
pub enum MiddlewareError {
    /// The server demanded one retry verdict too many.
    #[error("retries exhausted after {demanded} retry demands")]
    Exhausted {
        /// How many retry verdicts were demanded in total.
        demanded: u32,
    },
    /// The transport itself failed.
    #[error(transparent)]
    Net(#[from] NetError),
    /// The work was abandoned before the exchange ran.
    #[error(transparent)]
    Hook(#[from] HookError),
}

/// When a non-2xx response may be retried, and how long to wait.
///
/// `now` and `wait` are injected so tests can fix the clock and observe the
/// demanded delay without ever sleeping.
pub struct RetryPolicy {
    /// How many `Retry::After` verdicts one exchange may demand before
    /// [`exchange_with_retry`] gives up with [`MiddlewareError::Exhausted`].
    pub max_retry_demands: u32,
    now: Arc<dyn Fn() -> SystemTime + Send + Sync>,
    wait: Arc<dyn Fn(Duration) + Send + Sync>,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_retry_demands: 1,
            now: Arc::new(SystemTime::now),
            wait: Arc::new(std::thread::sleep),
        }
    }
}

impl RetryPolicy {
    /// A policy with the default verdict rules and wall-clock timing.
    pub fn new() -> Self {
        Self::default()
    }

    /// Overrides the clock reading (tests fix it so dates are deterministic).
    pub fn with_now(mut self, now: Arc<dyn Fn() -> SystemTime + Send + Sync>) -> Self {
        self.now = now;
        self
    }

    /// Overrides how a demanded delay is waited out (tests count, not sleep).
    pub fn with_wait(mut self, wait: Arc<dyn Fn(Duration) + Send + Sync>) -> Self {
        self.wait = wait;
        self
    }

    /// The verdict for a response. Only statuses worth another attempt
    /// (5xx and 429) demand one; every other non-2xx is a plain value.
    pub fn verdict(&self, response: &WireResponse) -> Retry {
        let retryable = response.status >= 500 || response.status == 429;
        if !retryable {
            return Retry::None;
        }
        Retry::After(retry_after(response, &*self.now).unwrap_or(Duration::ZERO))
    }
}

/// The delay the `Retry-After` header asks for, measured from `now`.
///
/// Accepts the delay-seconds and IMF-fixdate forms. A past date means
/// retry-now (zero); a future date yields the remaining time, never the
/// absolute epoch. Absent or malformed means no information.
pub fn retry_after(response: &WireResponse, now: &dyn Fn() -> SystemTime) -> Option<Duration> {
    let raw = response.header("retry-after")?.trim().to_string();
    if let Ok(secs) = raw.parse::<u64>() {
        return Some(Duration::from_secs(secs));
    }
    let at = parse_http_date(&raw)?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let now = now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(Duration::from_secs(at.saturating_sub(now)))
}

/// Parses an IMF-fixdate (`Sun, 06 Nov 1994 08:49:37 GMT`) — the date spelling
/// servers actually send for `Retry-After` — into an epoch instant.
pub fn parse_http_date(text: &str) -> Option<SystemTime> {
    let rest = text.trim().strip_suffix(" GMT")?;
    let (_weekday, rest) = rest.split_once(", ")?;
    let mut fields = rest.split(' ');
    let day: i64 = fields.next()?.parse().ok()?;
    let month = month_index(fields.next()?)?;
    let year: i64 = fields.next()?.parse().ok()?;
    let mut clock = fields.next()?.split(':');
    let hour: u64 = clock.next()?.parse().ok()?;
    let minute: u64 = clock.next()?.parse().ok()?;
    let second: u64 = clock.next().unwrap_or("0").parse().ok()?;
    let secs = days_from_civil(year, month, day)? as u64 * 86_400
        + hour * 3_600
        + minute * 60
        + second;
    UNIX_EPOCH.checked_add(Duration::from_secs(secs))
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn month_index(name: &str) -> Option<i64> {
    MONTHS.iter().position(|month| *month == name).map(|index| index as i64 + 1)
}

/// Days from 1970-01-01 to the civil date (Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> Option<i64> {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Runs one exchange under the retry contract:
///
/// - a 2xx (or any response the policy passes on) is `Ok` — a non-2xx
///   response is a value, not an error;
/// - the first `Retry::After` verdict waits and tries again;
/// - a *second* `Retry::After` demand is exhaustion: `Err(Exhausted)`.
pub fn exchange_with_retry<T: Transport>(
    policy: &RetryPolicy,
    transport: &T,
    request: &WireRequest,
    cancel: &Cancel,
    limits: Limits,
) -> Result<WireResponse, MiddlewareError> {
    let mut demanded = 0u32;
    loop {
        cancel.check()?;
        let response = transport.exchange(request, cancel, limits)?;
        match policy.verdict(&response) {
            Retry::None => return Ok(response),
            Retry::After(delay) => {
                if demanded >= policy.max_retry_demands {
                    return Err(MiddlewareError::Exhausted {
                        demanded: demanded + 1,
                    });
                }
                demanded += 1;
                (policy.wait)(delay);
            }
        }
    }
}

#[cfg(test)]
#[path = "middleware_tests.rs"]
mod tests;
