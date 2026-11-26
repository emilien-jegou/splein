// Responsibility: Dev-time watchdog for long user callbacks on the UI thread.

use std::sync::{Mutex, OnceLock};
use std::time::Instant;

const DEFAULT_BUDGET_MS: f64 = 4.0;

fn budget_ms() -> f64 {
    static BUDGET: OnceLock<f64> = OnceLock::new();
    *BUDGET.get_or_init(|| {
        std::env::var("RIODE_CALLBACK_BUDGET_MS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(DEFAULT_BUDGET_MS)
    })
}

fn warn_once(label: &'static str, elapsed_ms: f64, budget: f64) {
    static WARNED: OnceLock<Mutex<Vec<&'static str>>> = OnceLock::new();
    let warned = WARNED.get_or_init(|| Mutex::new(Vec::new()));
    let mut warned = warned.lock().unwrap_or_else(|error| error.into_inner());
    if warned.contains(&label) {
        return;
    }
    warned.push(label);
    tracing::warn!(
        callback = label,
        elapsed_ms = elapsed_ms,
        budget_ms = budget,
        "riode: user callback exceeded the UI-thread budget; move heavy work to spawn_task/use_async"
    );
}

/// Runs a user callback under the UI-thread watchdog.
///
/// Timing only happens in debug builds or when frame profiling is enabled, so
/// release frames pay nothing. The first over-budget callback of each kind logs
/// a warning; it cannot preempt the callback, but it makes the violation
/// visible in development and benchmarks.
pub(crate) fn measure<R>(label: &'static str, run: impl FnOnce() -> R) -> R {
    if !cfg!(debug_assertions) && !crate::runtime::frame_profile::enabled() {
        return run();
    }
    let started = Instant::now();
    let value = run();
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    let budget = budget_ms();
    if elapsed_ms > budget {
        warn_once(label, elapsed_ms, budget);
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_callback_runs_normally() {
        assert_eq!(measure("test:short", || 1 + 1), 2);
    }

    #[test]
    fn budget_is_configurable() {
        assert!(budget_ms() > 0.0);
    }
}
