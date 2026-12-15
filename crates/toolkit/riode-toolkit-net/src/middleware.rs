// Responsibility: Retry middleware: verdicts on non-2xx responses, Retry-After
// parsing, and the exchange loop that spends a policy's budget.
//
// Exhaustion is not an error: the last response the server sent *is* the answer, and a non-2xx is
// a value in this crate. So `NetError` keeps its meaning — nothing about the transport failed —
// and `MiddlewareError` only carries failures that happen before a response exists.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use riode_toolkit_common::{Cancel, HookError};

use crate::error::NetError;
use crate::http_date::HttpDate;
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

/// An exchange that failed before it produced a response.
#[derive(Debug, thiserror::Error)]
pub enum MiddlewareError {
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
#[derive(Clone)]
pub struct RetryPolicy {
    /// How many `Retry::After` verdicts one exchange may spend. The demand after the last one is
    /// not waited out: [`exchange_with_retry`] hands that response back.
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
    let at = raw
        .parse::<HttpDate>()
        .ok()?
        .at()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    let now = now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(Duration::from_secs(at.saturating_sub(now)))
}

/// Runs one exchange under the retry contract:
///
/// - a 2xx (or any response the policy passes on) is `Ok` — a non-2xx
///   response is a value, not an error;
/// - a `Retry::After` verdict within the budget waits the demanded delay and tries again;
/// - a verdict the budget cannot pay for ends the loop with that response as `Ok`, because the
///   last thing the server said is the answer. Only a transport failure, or a cancellation before
///   an attempt runs, is an error.
#[bon::builder]
pub fn exchange_with_retry<T: Transport + ?Sized>(
    policy: &RetryPolicy,
    transport: &T,
    request: &WireRequest,
    cancel: &Cancel,
    limits: Limits,
) -> Result<WireResponse, MiddlewareError> {
    let mut spent = 0u32;
    loop {
        cancel.check()?;
        let response = transport.exchange(request, cancel, limits)?;
        match policy.verdict(&response) {
            Retry::None => return Ok(response),
            // The budget is a number of waits, not a number of attempts: a demand it cannot pay
            // for is where the retrying stops, and the response that asked for it is the answer.
            Retry::After(delay) if spent < policy.max_retry_demands => {
                spent += 1;
                (policy.wait)(delay);
            }
            Retry::After(_) => return Ok(response),
        }
    }
}

#[cfg(test)]
#[path = "middleware_tests.rs"]
mod tests;
