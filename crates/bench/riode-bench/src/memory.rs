// Responsibility: Parses Linux /proc/self/smaps_rollup into the process-memory accounting the benchmark reports.

#![cfg(target_os = "linux")]

/// Memory accounting sampled once per benchmark tick.
///
/// `resident` is the RSS figure the suite has always reported; `proportional` is
/// PSS (shared pages split between mappers) and `unique` is USS (private pages
/// only) — the two numbers that make cross-process sharing measurable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ProcessMemorySample {
    pub resident_bytes: u64,
    pub proportional_bytes: u64,
    pub unique_bytes: u64,
    pub shared_bytes: u64,
}

/// Reads the current process memory accounting, preferring `smaps_rollup`.
///
/// Falls back to `status`'s `VmRSS` on kernels without the rollup file; PSS and
/// USS then mirror RSS, which is conservative rather than wrong (it overstates
/// private cost and never hides a saving).
#[must_use]
pub(crate) fn sample() -> Option<ProcessMemorySample> {
    if let Some(sample) = read_smaps_rollup() {
        return Some(sample);
    }
    let resident = read_status_resident()?;
    Some(ProcessMemorySample {
        resident_bytes: resident,
        proportional_bytes: resident,
        unique_bytes: resident,
        shared_bytes: 0,
    })
}

/// `Some(...)` when the rollup file exists, `None` when it is unavailable.
fn read_smaps_rollup() -> Option<ProcessMemorySample> {
    let contents = std::fs::read_to_string("/proc/self/smaps_rollup").ok()?;
    parse_smaps_rollup(&contents)
}

/// Parses the accounting lines we need out of a rollup body.
///
/// Kept separate from I/O so the arithmetic is testable without `/proc`.
#[must_use]
pub(crate) fn parse_smaps_rollup(contents: &str) -> Option<ProcessMemorySample> {
    let pss = field_kib(contents, "Pss:")?;
    let rss = field_kib(contents, "Rss:")?;
    let private = field_kib(contents, "Private_Clean:").unwrap_or(0)
        + field_kib(contents, "Private_Dirty:").unwrap_or(0);
    let shared = field_kib(contents, "Shared_Clean:").unwrap_or(0)
        + field_kib(contents, "Shared_Dirty:").unwrap_or(0);
    let to_bytes = |kib: u64| kib.saturating_mul(1024);
    Some(ProcessMemorySample {
        resident_bytes: to_bytes(rss),
        proportional_bytes: to_bytes(pss),
        unique_bytes: to_bytes(private),
        shared_bytes: to_bytes(shared),
    })
}

/// First field value in kibibytes; smaps lines read `Name:   <value> kB`.
fn field_kib(contents: &str, field: &str) -> Option<u64> {
    contents
        .lines()
        .find_map(|line| line.strip_prefix(field))
        .and_then(|rest| rest.split_whitespace().next())
        .and_then(|raw| raw.parse().ok())
}

/// `VmRSS` from `/proc/self/status`, the fallback when no rollup exists.
fn read_status_resident() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status
        .lines()
        .find(|line| line.starts_with("VmRSS:"))?
        .split_whitespace()
        .nth(1)?
        .parse::<u64>()
        .ok()?
        .checked_mul(1024)
}

#[cfg(test)]
#[path = "memory_tests.rs"]
mod tests;
