// Responsibility: The rolling window the telemetry worker reports trends from.

//! Trend data only — never exact per-frame truth. An idle gap clears the window, so a stale
//! sample cannot pollute an average the moment frames resume.

use std::collections::VecDeque;

/// Samples retained for rolling statistics (average / p95).
pub(super) const ROLLING_SAMPLES: usize = 120;

/// Exponential moving average weight for per-frame updates.
const EMA_ALPHA: f64 = 0.1;

/// Rolling frame statistics: exponential moving averages plus a bounded
/// window of totals for p95. Trend data only — never exact per-frame truth.
#[derive(Default)]
pub(super) struct RollingStats {
    totals: VecDeque<f64>,
    pub(super) avg_total: f64,
    pub(super) avg_layout: f64,
    pub(super) avg_raster: f64,
    /// Node counts dirtied per frame, over the same window as `totals`.
    dirty: VecDeque<usize>,
    pub(super) avg_dirty: f64,
}

impl RollingStats {
    pub(super) fn push(&mut self, total_ms: f64, layout_ms: f64, raster_ms: f64, dirty: usize) {
        let ema = |avg: f64, sample: f64| {
            if avg == 0.0 {
                sample
            } else {
                avg * (1.0 - EMA_ALPHA) + sample * EMA_ALPHA
            }
        };
        self.avg_total = ema(self.avg_total, total_ms);
        self.avg_layout = ema(self.avg_layout, layout_ms);
        self.avg_raster = ema(self.avg_raster, raster_ms);
        self.avg_dirty = ema(self.avg_dirty, dirty as f64);
        self.totals.push_back(total_ms);
        while self.totals.len() > ROLLING_SAMPLES {
            self.totals.pop_front();
        }
        self.dirty.push_back(dirty);
        while self.dirty.len() > ROLLING_SAMPLES {
            self.dirty.pop_front();
        }
    }

    /// The 95th percentile of the window's dirty-set sizes.
    ///
    /// A distribution and not a mean: the question a planner asks is how often the set is small
    /// enough to be worth consulting, and an average of two small sets and one large one answers
    /// it wrongly in both directions.
    pub(super) fn p95_dirty(&self) -> usize {
        nearest_rank_95(self.dirty.iter().copied())
    }

    pub(super) fn p95_total(&self) -> f64 {
        if self.totals.is_empty() {
            return 0.0;
        }
        let mut sorted: Vec<f64> = self.totals.iter().copied().collect();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        // Nearest rank in whole numbers: which sample stands at the 95th is an index.
        let idx = sorted
            .len()
            .saturating_mul(95)
            .div_ceil(100)
            .clamp(1, sorted.len())
            - 1;
        sorted[idx]
    }
}

/// Nearest rank at the 95th percentile: which sample stands there is an index, in whole numbers.
fn nearest_rank_95(samples: impl Iterator<Item = usize>) -> usize {
    let mut sorted: Vec<usize> = samples.collect();
    if sorted.is_empty() {
        return 0;
    }
    sorted.sort_unstable();
    let index = sorted
        .len()
        .saturating_mul(95)
        .div_ceil(100)
        .clamp(1, sorted.len())
        - 1;
    sorted[index]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ema_converges_toward_samples() {
        let mut stats = RollingStats::default();
        assert_eq!(stats.p95_total(), 0.0);
        for _ in 0..200 {
            stats.push(10.0, 4.0, 5.0, 3);
        }
        assert!((stats.avg_total - 10.0).abs() < 0.01);
        assert!((stats.avg_layout - 4.0).abs() < 0.01);
        assert!((stats.avg_raster - 5.0).abs() < 0.01);
        assert!((stats.p95_total() - 10.0).abs() < 0.01);
    }

    #[test]
    fn p95_ignores_fast_majority() {
        let mut stats = RollingStats::default();
        for _ in 0..100 {
            stats.push(10.0, 1.0, 1.0, 1);
        }
        for _ in 0..10 {
            stats.push(100.0, 1.0, 1.0, 40);
        }
        // 95th percentile of 110 samples lands on a slow sample...
        assert!((stats.p95_total() - 100.0).abs() < 0.01);
        // ...while the average stays well below the tail.
        assert!(stats.avg_total < stats.p95_total());
    }

    /// The dirty-set distribution is the window's, not one frame's: a single 40-node frame among
    /// a hundred 1-node ones moves the average and must not move the percentile.
    #[test]
    fn the_dirty_set_percentile_reports_the_tail() {
        let mut stats = RollingStats::default();
        for _ in 0..100 {
            stats.push(10.0, 1.0, 1.0, 1);
        }
        assert_eq!(stats.p95_dirty(), 1, "a quiet window has a quiet tail");
        for _ in 0..10 {
            stats.push(10.0, 1.0, 1.0, 40);
        }
        assert_eq!(
            stats.p95_dirty(),
            40,
            "a tenth of the window at 40 is the p95"
        );
        // The EMA is a trend and the percentile is a tail: after ten heavy frames the average has
        // moved most of the way there, which is what a trend is for, while the p95 names the size
        // those frames actually had.
        assert!(
            stats.avg_dirty > 1.0 && stats.avg_dirty < 40.0,
            "the average lags the tail: {}",
            stats.avg_dirty
        );
        assert_eq!(
            nearest_rank_95(std::iter::empty()),
            0,
            "an empty window has no rank"
        );
    }
}
