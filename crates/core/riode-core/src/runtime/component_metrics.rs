// Optional, per-frame attribution for named component body construction.

use super::imports::narrow;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

static ENABLED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static FRAME: RefCell<BTreeMap<&'static str, Accumulator>> =
        const { RefCell::new(BTreeMap::new()) };
}

#[derive(Clone, Copy, Debug, Default)]
struct Accumulator {
    calls: u64,
    total_ns: u64,
    max_ns: u64,
}

/// Aggregate CPU time spent building named component element trees in a frame.
///
/// Timings are inclusive: a parent body includes time in nested component
/// bodies. Do not sum component totals as though they were disjoint phases.
/// This excludes later layout, scene compilation, rasterization, and GPU work.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ComponentBuildMetric {
    pub name: &'static str,
    pub calls: u64,
    pub total_ns: u64,
    pub max_ns: u64,
}

/// Enable or disable component-build timing. Disabled by default.
///
/// Timing is collected only while enabled; collection is thread-local and
/// drained once per engine frame.
#[doc(hidden)]
pub fn set_component_build_metrics_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
    if !enabled {
        FRAME.with(|frame| frame.borrow_mut().clear());
    }
}

pub(crate) fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub(crate) fn begin_frame() {
    if enabled() {
        FRAME.with(|frame| frame.borrow_mut().clear());
    }
}

pub(crate) fn record(name: &'static str, duration: Duration) {
    if !enabled() {
        return;
    }
    let ns = narrow::nanos(duration.as_nanos());
    FRAME.with(|frame| {
        let mut frame = frame.borrow_mut();
        let entry = frame.entry(name).or_default();
        entry.calls = entry.calls.saturating_add(1);
        entry.total_ns = entry.total_ns.saturating_add(ns);
        entry.max_ns = entry.max_ns.max(ns);
    });
}

pub(crate) fn finish_frame() -> Vec<ComponentBuildMetric> {
    if !enabled() {
        return Vec::new();
    }
    FRAME.with(|frame| {
        std::mem::take(&mut *frame.borrow_mut())
            .into_iter()
            .map(|(name, values)| ComponentBuildMetric {
                name,
                calls: values.calls,
                total_ns: values.total_ns,
                max_ns: values.max_ns,
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_component_builds_aggregate_once_per_frame() {
        set_component_build_metrics_enabled(true);
        begin_frame();
        record("demo::Row", Duration::from_nanos(12));
        record("demo::Row", Duration::from_nanos(30));
        record("demo::Label", Duration::from_nanos(8));

        let metrics = finish_frame();
        assert_eq!(
            metrics,
            [
                ComponentBuildMetric {
                    name: "demo::Label",
                    calls: 1,
                    total_ns: 8,
                    max_ns: 8,
                },
                ComponentBuildMetric {
                    name: "demo::Row",
                    calls: 2,
                    total_ns: 42,
                    max_ns: 30,
                },
            ]
        );
        set_component_build_metrics_enabled(false);
    }
}
