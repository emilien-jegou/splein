// Responsibility: How often a failed read is attempted again, and how long between.

use std::time::Duration;

use riode_toolkit_common::HookError;

/// The gap between attempts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backoff {
    /// The same gap every time.
    Fixed(Duration),
    /// Doubling from `base`, capped at `cap`.
    Exponential {
        /// The first gap.
        base: Duration,
        /// The largest gap.
        cap: Duration,
    },
}

impl Backoff {
    /// The gap before attempt `attempt` (zero-based).
    pub fn delay(&self, attempt: u32) -> Duration {
        match *self {
            Backoff::Fixed(period) => period,
            Backoff::Exponential { base, cap } => {
                let shift = attempt.min(16);
                let millis = base.as_millis().saturating_mul(1u128 << shift);
                let capped = millis.min(cap.as_millis());
                Duration::from_millis(u64::try_from(capped).unwrap_or(u64::MAX))
            }
        }
    }

    /// Exponential from 200 ms, capped at ten seconds.
    pub fn exponential_default() -> Self {
        Backoff::Exponential {
            base: Duration::from_millis(200),
            cap: Duration::from_secs(10),
        }
    }
}

/// A retry policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retry {
    attempts: u32,
    backoff: Backoff,
}

impl Default for Retry {
    fn default() -> Self {
        Self::never()
    }
}

impl Retry {
    /// No retry: one attempt, report what happened.
    pub fn never() -> Self {
        Self {
            attempts: 0,
            backoff: Backoff::Fixed(Duration::ZERO),
        }
    }

    /// Up to `attempts` extra attempts, with the default exponential backoff.
    pub fn times(attempts: u32) -> Self {
        Self {
            attempts,
            backoff: Backoff::exponential_default(),
        }
    }

    /// Replaces the backoff schedule.
    pub fn backoff(mut self, backoff: Backoff) -> Self {
        self.backoff = backoff;
        self
    }

    /// How many extra attempts are allowed.
    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// The delay before each extra attempt, in order.
    pub fn schedule(&self) -> Vec<Duration> {
        (0..self.attempts).map(|n| self.backoff.delay(n)).collect()
    }
}

/// Whether a failure is worth another attempt.
///
/// A cancellation is not a failure, and an unavailable backend will not become
/// available by asking again immediately — but a timeout or a transport error
/// might. A 4xx never retries: the caller constructed that status deliberately
/// with `error_for_status`, and repeating it just multiplies the error.
pub fn retryable(error: &HookError) -> bool {
    match error {
        HookError::Timeout | HookError::Disconnected => true,
        HookError::Backend(message) => !message.starts_with("http 4"),
        HookError::Cancelled | HookError::Unavailable => false,
    }
}
