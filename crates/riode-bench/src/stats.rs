//! Distribution and deterministic bootstrap calculations.

#[derive(Clone, Copy)]
pub(crate) struct Distribution {
    pub(super) mean: f64,
    pub(super) min: f64,
    pub(super) p50: f64,
    pub(super) p90: f64,
    pub(super) p95: f64,
    pub(super) p99: f64,
    pub(super) max: f64,
}

impl Default for Distribution {
    fn default() -> Self {
        Self {
            mean: f64::NAN,
            min: f64::NAN,
            p50: f64::NAN,
            p90: f64::NAN,
            p95: f64::NAN,
            p99: f64::NAN,
            max: f64::NAN,
        }
    }
}

pub(crate) fn distribution(values: &[f64]) -> Distribution {
    if values.is_empty() {
        return Distribution::default();
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let percentile = |p: f64| {
        let index = ((sorted.len() as f64 * p).ceil() as usize).clamp(1, sorted.len()) - 1;
        sorted[index]
    };
    Distribution {
        mean: sorted.iter().sum::<f64>() / sorted.len() as f64,
        min: sorted[0],
        p50: percentile(0.50),
        p90: percentile(0.90),
        p95: percentile(0.95),
        p99: percentile(0.99),
        max: sorted[sorted.len() - 1],
    }
}

/// Deterministic two-sample circular block bootstrap for the median delta.
///
/// The interval reflects within-run temporal variation, not machine-to-machine
/// or run-to-run variance. Callers should not treat it as a regression gate.
pub(crate) fn bootstrap_median_delta_ci(
    baseline: &[f64],
    candidate: &[f64],
    metric: &str,
) -> (f64, f64) {
    if baseline.is_empty() || candidate.is_empty() {
        return (f64::NAN, f64::NAN);
    }
    const RESAMPLES: usize = 1000;
    const BLOCK_LEN: usize = 20;
    let mut seed = 0xcbf29ce484222325_u64;
    for byte in metric.bytes() {
        seed ^= byte as u64;
        seed = seed.wrapping_mul(0x100000001b3);
    }
    let mut rng = BootstrapRng(seed);
    let mut deltas = Vec::with_capacity(RESAMPLES);
    let mut baseline_sample = Vec::with_capacity(baseline.len());
    let mut candidate_sample = Vec::with_capacity(candidate.len());
    for _ in 0..RESAMPLES {
        sample_blocks(baseline, BLOCK_LEN, &mut rng, &mut baseline_sample);
        sample_blocks(candidate, BLOCK_LEN, &mut rng, &mut candidate_sample);
        deltas.push(median(&mut baseline_sample) - median(&mut candidate_sample));
    }
    deltas.sort_by(f64::total_cmp);
    let lower = ((RESAMPLES as f64 * 0.025).floor() as usize).min(RESAMPLES - 1);
    let upper = ((RESAMPLES as f64 * 0.975).ceil() as usize - 1).min(RESAMPLES - 1);
    // Convert candidate-minus-baseline, matching the headline p50 delta.
    (-deltas[upper], -deltas[lower])
}

/// Paired bootstrap over independent run-level median deltas, not frame samples.
pub(crate) fn bootstrap_paired_run_median_ci(deltas: &[f64], metric: &str) -> (f64, f64) {
    if deltas.is_empty() {
        return (f64::NAN, f64::NAN);
    }
    const RESAMPLES: usize = 10_000;
    let mut seed = 0x517cc1b727220a95_u64;
    for byte in metric.bytes() {
        seed = (seed ^ byte as u64).wrapping_mul(0x100000001b3);
    }
    let mut rng = BootstrapRng(seed.max(1));
    let mut sample = Vec::with_capacity(deltas.len());
    let mut estimates = Vec::with_capacity(RESAMPLES);
    for _ in 0..RESAMPLES {
        sample.clear();
        for _ in 0..deltas.len() {
            sample.push(deltas[rng.index(deltas.len())]);
        }
        estimates.push(distribution(&sample).p50);
    }
    estimates.sort_by(f64::total_cmp);
    let percentile = |p: f64| {
        let index = ((estimates.len() as f64 * p).ceil() as usize).clamp(1, estimates.len()) - 1;
        estimates[index]
    };
    (percentile(0.025), percentile(0.975))
}

pub(crate) fn sample_blocks(
    values: &[f64],
    block_len: usize,
    rng: &mut BootstrapRng,
    output: &mut Vec<f64>,
) {
    output.clear();
    if values.is_empty() || block_len == 0 {
        return;
    }
    while output.len() < values.len() {
        let start = rng.index(values.len());
        for offset in 0..block_len {
            output.push(values[(start + offset) % values.len()]);
            if output.len() == values.len() {
                break;
            }
        }
    }
}

pub(crate) fn median(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    if values.len().is_multiple_of(2) {
        (values[middle - 1] + values[middle]) / 2.0
    } else {
        values[middle]
    }
}

pub(crate) struct BootstrapRng(pub(super) u64);

impl BootstrapRng {
    fn index(&mut self, len: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 as usize) % len.max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_samples_are_safe_and_even_median_averages_the_middle_pair() {
        assert!(distribution(&[]).p50.is_nan());
        assert!(median(&mut []).is_nan());
        let mut sample = [1.0, 3.0, 9.0, 11.0];
        assert_eq!(median(&mut sample), 6.0);
    }

    #[test]
    fn empty_block_samples_stay_empty_without_rng_modulo_by_zero() {
        let mut output = vec![1.0];
        sample_blocks(&[], 20, &mut BootstrapRng(1), &mut output);
        assert!(output.is_empty());
    }
}
