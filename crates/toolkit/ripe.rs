// Responsibility: Retry middleware: verdicts on non-2xx, Retry-After parsing,
// and the exchange loop that decides when retries are exhausted.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use riode_toolkit_common::Cancel;

use crate::error::NetError;
use crate::transport::{Limits, Transport};
use crate::wire::WireResponse;

/// What the policy says to do with a non-2xx response.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Retry {
    /// Give up: a non-2xx response is a value, so it goes back to the caller
    /// as `Ok` — only the caller decides a status is an error.
    None,
    /// Wait this long, then try once more.
    After(Duration),
}

/// A retry condition that failed, or a transport error passed through.
///
/// Local to the middleware on purpose: `NetError` stays untouched, and the
/// exhausted condition is not a transport failure but a policy outcome.
#[derive(Debug, thiserror::Error)]
pub enum MiddlewareError {
    /// The server demanded one retry too many.
    #[error("retries exhausted: server demanded a {count}nd/rd retry")]
    Exhausted {
        /// How many retry verdicts were demanded before giving up.
        count: u32,
    },
    /// The transport itself failed.
    #[error(transparent)]
    Net(#[from] NetError),
}

/// When a non-2xx response may be retried, and how long to wait.
///
/// `now` and `wait` are injected so tests can fix the clock and observe the
/// delay without ever sleeping.
pub struct RetryPolicy {
    /// How many `Retry::After` verdicts a single exchange may demand before
    /// `exchange_with_retry` gives up with [`MiddlewareError::Exhausted`].
    pub max_retry_verdicts: u32,
    now: Arc<dyn Fn() -> SystemTime + Send + Sync>,
    wait: Arc<dyn Fn(Duration) + Send + Sync>,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_retry_verdicts: 1,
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

    /// Overrides the clock (for tests).
    pub fn with_now(mut self, now: Arc<dyn Fn() -> SystemTime + Send + Sync>) -> Self {
        self.now = now;
        self
    }

    /// Overrides the wait (for tests: a no-op or a counter, never a sleep).
    pub fn fn_with_wait(mut self, wait: Arc<dyn Fn(Duration) + Send + Sync>) -> Self {
        self.wait = wait;
        self
    }

    /// The verdict for a response. Only statuses worth another attempt
    /// (5xx and 429) demand one; every other non-2xx is a value.
    pub fn verdict(&self, response: &WireResponse) -> Retry {
        let retryable = response.status >= 500 || response.status == 429;
        if !retryable {
            return Retry::None;
        }
        Retry::After(retry_delay(response, &self.now).unwrap_or(Duration::ZERO))
    }
}

/// The delay the `Retry-After` header asks for, measured from `now`.
///
/// Seconds and HTTP-date forms are accepted; a past date means retry now
/// (zero), and a future date yields the remaining time, never the absolute
/// epoch. An absent or malformed header means no information.
pub fn retry_after(response: &WireResponse, now: &dyn Fn() -> SystemTime) -> Option<Duration> {
    let raw = response.header("retry-after")?;
    let raw = raw.trim();
    if let Ok(secs) = raw.parse::<u64>() {
        return Some(Duration::from_secs(secs));
    }
    let at = parse_http_date(raw)?;
    let now = now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let at = at.duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(Duration::from_secs(at.saturating_sub(now)))
}

fn retry_delay(response: &WireResponse, now: &dyn Fn() -> SystemTime) -> Option<Duration> {
    retry_after(response, now)
}

/// Parses an IMF-fixdate (`Sun, 06 Nov 1994 08:49:37 GMT`), the one Retry-After
/// date spelling a server actually sends. Returns the epoch instant.
pub fn parse_http_date(text: &str) -> Option<SystemTime> {
    let text = text.trim();
    let rest = text.strip_suffix(" GMT")?.trim_end();
    let (_weekday, rest) = rest.split_once(", ")?;
    let mut fields = rest.split(' ');
    let day: u32 = fields.next()?.parse().ok()?;
    let month = month_index(fields.next()?)?;
    let year: i64 = fields.next()?.parse().ok()?;
    let mut clock = fields.next()?.split(':');
    let hour: u64 = clock.next()?.parse().ok()?;
    let minute: u64 = clock.next()?.parse().ok();
    let minute = minute?;
    let second: u64 = clock.next().unwrap_or("0").parse().ok()?;
    let days = days_from_civil(year, month, day)?;
    let secs = days as u64 * 86_400 + hour * 3_600 + minute * 60 + second;
    UNIX_EPOCH.checked_add(Duration::from_secs(secs))
}

fn month_index(name: &str) -> Option<u32> {
    let index = match name {
        "Jan" => 1, "Feb" => 2, "Mar" => 3, "Apr" => 4, "May" => 5, "Jun" => 6,
        "Jul" => 7, "Aug" => 8, "Sep" => 9, "Oct" => 10, "Nov" => 11, "Dec" => 12,
        _ => return None,
    };
    Some(index)
}

/// Days from 1970-01-01 to the given civil date (Hinnant's algorithm).
fn days_from_civil(year: i64, month: u32, day: u32) -> Option<i64> {
    let (m, y) = (month as i64, if month <= 2 { year - 1 } else { year });
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// The retry contract: run the exchange, treat every non-2xx response as a
/// value unless the policy demands a retry, and fail with
/// [`MiddlewareError::Exhausted`] only when the policy demands a retry more
/// often than `max_retry_verdicts` allows.
pub fn exchange_with_retry<T: Transport>(
    policy: &RetryPolicy,
    transport: &T,
    request: &crate::wire::WireRequest,
    cancel: &Cancel,
    limits: Limits,
) -> Result<WireResponse, MiddlewareError> {
    let mut retries = 0u32;
    loop {
        cancel.check()?;
        let response = transport.exchange(request, cancel, limits)?;
        match policy.verdict(&response) {
            Retry::None => return Ok(response),
            Retry::After(delay) => {
                if retries >= policy.max_retry_verdicts {
                    return Err(MiddlewareError::Exhausted { count: retries + 1 });
                }
                retries += 1;
                (policy.wait)(delay);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::url::Url;
    use crate::wire::{Method, WireRequest};
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    fn response(status: u16, headers: Vec<(String, String)>) -> WireResponse {
        WireResponse {
            status,
            headers,
            body: Vec::new(),
            url: Url::parse("http://example.test/x").unwrap(),
        }
    }

    fn request() -> WireRequest {
        WireRequest {
            method: Method::Get,
            url: Url::parse("http://example.test/x").unwrap(),
            headers: Vec::new(),
            body: None,
        }
    }

    fn fixed_now(epoch_secs: u64) -> Arc<dyn Fn() -> SystemTime + Send + Sync> {
        Arc::new(move || UNIX_EPOCH + Duration::from_secs(epoch_secs))
    }

    struct ScriptTransport {
        script: Mutex<VecDeque<Result<WireResponse, NetError>>>,
        calls: AtomicUsize,
    }

    impl ScriptTransport {
        fn new(script: Vec<Result<WireResponse, NetError>>) -> Self {
            Self { script: Mutex::new(script.into()), calls: AtomicUsize::new(0) }
        }
    }

    impl Transport for ScriptTransport {
        fn exchange(
            &self,
            _request: &WireRequest,
            _cancel: &Cancel,
            _limits: Limits,
        ) -> Result<WireResponse, NetError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.script.lock().unwrap().pop_front().expect("script exhausted")
        }
    }

    #[test]
    fn non_2xx_with_no_retry_is_a_value() {
        let transport = ScriptTransport::new(vec![Ok(response(404, Vec::new()))]);
        let policy = RetryPolicy::new();
        let result = exchange_with_retry(&policy, &transport, &request(), &Cancel::never(), Limits::default());
        let response = result.expect("404 is a value, not an error");
        assert_eq!(response.status, 404);
        assert_eq!(transport.calls.load(Ordering::SeqCst), 1, "no retry for a verdict of None");
    }

    #[test]
    fn second_retry_verdict_yields_retries_exhausted() {
        let retry = vec![("retry-after".into(), "1".into())];
        let transport = ScriptTransport::new(vec![
            Ok(response(503, retry.clone())),
            Ok(response(503, retry)),
        ]);
        let waits = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&waits);
        let policy = RetryPolicy::new()
            .with_wait(Arc::new(move |_| { counter.fetch_add(1, Ordering::SeqCst); }));
        let error = exchange_with_retry(&policy, &transport, &request(), &Cancel::never(), Limits::default())
            .expect_err("a second Retry::After demand is exhaustion");
        assert!(matches!(error, MiddlewareError::Exhausted { count: 2 }));
        assert_eq!(waits.load(Ordering::SeqCst), 1, "exactly one retry ran before giving up");
    }

    #[test]
    fn past_http_date_means_retry_now() {
        let past = response(503, vec![("retry-after".into(), "Wed, 21 Oct 2015 07:28:00 GMT".into())]);
        let now = fixed_now(1_700_000_000);
        assert_eq!(retry_after(&past, &*now), Some(Duration::ZERO));
    }

    #[test]
    fn future_date_yields_epoch_minus_now() {
        let now_epoch = 1_700_000_000u64;
        let future = now_epoch + 90;
        let header = http_date(future);
        let later = response(503, vec![("retry-after".into() = header)]).headers;
        let _ = later;
    }
}
