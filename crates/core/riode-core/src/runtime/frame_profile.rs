//! Opt-in, per-frame aggregation of entered `tracing` spans.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};
use tracing::{
    field::{Field, Visit},
    span::Id,
    Subscriber,
};
use tracing_subscriber::{layer::Context, registry::LookupSpan, Layer};

static ENABLED: AtomicBool = AtomicBool::new(false);
static SIGNAL_DETAIL_ENABLED: AtomicBool = AtomicBool::new(false);

thread_local! {
    static ACTIVE_FRAME: Cell<Option<ActiveFrame>> = const { Cell::new(None) };
    static NEXT_SCOPE: Cell<u64> = const { Cell::new(1) };
    static STACK: RefCell<Vec<ActiveSpan>> = const { RefCell::new(Vec::new()) };
    static SAMPLES: RefCell<BTreeMap<String, SpanSample>> = const { RefCell::new(BTreeMap::new()) };
}

#[derive(Clone, Copy)]
struct ActiveFrame {
    frame: u64,
    scope: u64,
}

struct ActiveSpan {
    id: Id,
    frame: u64,
    scope: u64,
    path: String,
    started: Instant,
    child_ns: u64,
}

/// Aggregated timings for one tracing-span path in a frame.
#[derive(Clone, Debug)]
pub struct SpanSample {
    pub path: String,
    pub inclusive_ns: u64,
    pub self_ns: u64,
    pub calls: u64,
}

/// RAII association of tracing spans on this thread with a frame.
pub struct FrameGuard {
    previous: Option<ActiveFrame>,
    scope: u64,
}

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

pub fn set_signal_detail_enabled(enabled: bool) {
    SIGNAL_DETAIL_ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn signal_detail_enabled() -> bool {
    SIGNAL_DETAIL_ENABLED.load(Ordering::Relaxed)
}

/// Opens a frame-correlated work span at a retained component boundary.
/// Component type aggregation is intentional; instance identities remain on
/// the retained tree for follow-up drill-down without exploding trace labels.
pub fn component_work_span(
    owner: Option<&crate::tree::node::ComponentOwner>,
    phase: &'static str,
) -> Option<tracing::span::EnteredSpan> {
    if !enabled() {
        return None;
    }
    let owner = owner?;
    let label = format!("component::{}/{phase}", owner.type_name);
    Some(tracing::info_span!("component_work", bench_label = label.as_str()).entered())
}

pub fn signal_span(
    signal: crate::reactive::SignalId,
    operation: &'static str,
) -> Option<tracing::span::EnteredSpan> {
    if !enabled() || !signal_detail_enabled() {
        return None;
    }
    let label = format!("signal:{}:{}::{operation}", signal.index, signal.generation);
    Some(tracing::info_span!("signal", bench_label = label.as_str()).entered())
}

pub fn enter(frame: u64) -> FrameGuard {
    let scope = NEXT_SCOPE.with(|next| {
        let scope = next.get();
        next.set(scope.wrapping_add(1).max(1));
        scope
    });
    FrameGuard {
        previous: ACTIVE_FRAME.with(|active| active.replace(Some(ActiveFrame { frame, scope }))),
        scope,
    }
}

impl Drop for FrameGuard {
    fn drop(&mut self) {
        finish_open_spans(self.scope);
        ACTIVE_FRAME.with(|active| active.set(self.previous));
    }
}

/// Drain completed span timings for the current thread.
pub fn take_frame_samples() -> Vec<SpanSample> {
    SAMPLES.with(|samples| {
        std::mem::take(&mut *samples.borrow_mut())
            .into_values()
            .collect()
    })
}

pub fn layer<S>() -> impl Layer<S>
where
    S: Subscriber + for<'lookup> LookupSpan<'lookup>,
{
    SpanProfilerLayer
}

struct SpanProfilerLayer;

impl<S> Layer<S> for SpanProfilerLayer
where
    S: Subscriber + for<'lookup> LookupSpan<'lookup>,
{
    fn enabled(&self, _metadata: &tracing::Metadata<'_>, _ctx: Context<'_, S>) -> bool {
        ENABLED.load(Ordering::Relaxed)
    }

    fn on_new_span(&self, attrs: &tracing::span::Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let mut visitor = LabelVisitor::default();
        attrs.record(&mut visitor);
        if let Some(label) = visitor.0 {
            if let Some(span) = ctx.span(id) {
                span.extensions_mut().insert(SpanLabel(label));
            }
        }
    }

    fn on_enter(&self, id: &Id, ctx: Context<'_, S>) {
        let Some(active) = ACTIVE_FRAME.with(Cell::get) else {
            return;
        };
        if !ENABLED.load(Ordering::Relaxed) {
            return;
        }
        let Some(span) = ctx.span(id) else {
            return;
        };
        let name = span
            .extensions()
            .get::<SpanLabel>()
            .map(|label| label.0.as_str())
            .unwrap_or_else(|| span.metadata().name())
            .to_owned();
        STACK.with(|stack| {
            let mut stack = stack.borrow_mut();
            let path = stack
                .last()
                .map(|parent| format!("{}/{name}", parent.path))
                .unwrap_or_else(|| name.to_owned());
            stack.push(ActiveSpan {
                id: id.clone(),
                frame: active.frame,
                scope: active.scope,
                path,
                started: Instant::now(),
                child_ns: 0,
            });
        });
    }

    fn on_exit(&self, id: &Id, _ctx: Context<'_, S>) {
        if !ENABLED.load(Ordering::Relaxed) {
            return;
        }
        STACK.with(|stack| {
            let mut stack = stack.borrow_mut();
            let Some(position) = stack.iter().rposition(|span| span.id == *id) else {
                return;
            };
            let active = stack.remove(position);
            let elapsed = active.started.elapsed().as_nanos().min(u64::MAX as u128) as u64;
            record_span(active, elapsed, &mut stack);
        });
    }
}

fn finish_open_spans(scope: u64) {
    STACK.with(|stack| {
        let mut stack = stack.borrow_mut();
        while let Some(position) = stack.iter().rposition(|span| span.scope == scope) {
            let active = stack.remove(position);
            let elapsed = active.started.elapsed().as_nanos().min(u64::MAX as u128) as u64;
            record_span(active, elapsed, &mut stack);
        }
    });
}

struct SpanLabel(String);

#[derive(Default)]
struct LabelVisitor(Option<String>);

impl Visit for LabelVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "bench_label" {
            self.0 = Some(format!("{value:?}").trim_matches('"').to_owned());
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "bench_label" {
            self.0 = Some(value.to_owned());
        }
    }
}

fn record_span(active: ActiveSpan, elapsed: u64, stack: &mut Vec<ActiveSpan>) {
    if let Some(parent) = stack
        .iter_mut()
        .rev()
        .find(|parent| parent.frame == active.frame)
    {
        parent.child_ns = parent.child_ns.saturating_add(elapsed);
    }
    let self_ns = elapsed.saturating_sub(active.child_ns);
    SAMPLES.with(|samples| {
        let mut samples = samples.borrow_mut();
        let sample = samples
            .entry(active.path.clone())
            .or_insert_with(|| SpanSample {
                path: active.path,
                inclusive_ns: 0,
                self_ns: 0,
                calls: 0,
            });
        sample.inclusive_ns = sample.inclusive_ns.saturating_add(elapsed);
        sample.self_ns = sample.self_ns.saturating_add(self_ns);
        sample.calls = sample.calls.saturating_add(1);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracing_subscriber::prelude::*;

    #[test]
    fn nested_frame_scopes_keep_dynamic_parent_paths_and_close_independently() {
        set_enabled(true);
        let subscriber = tracing_subscriber::registry().with(layer());
        tracing::subscriber::with_default(subscriber, || {
            let frame = enter(7);
            let root = tracing::info_span!("frame", bench_label = "frame").entered();
            {
                let engine_scope = enter(7);
                let engine = tracing::info_span!("engine", bench_label = "Engine::frame").entered();
                let phase = tracing::info_span!("react", bench_label = "Pass::React").entered();
                drop(phase);
                drop(engine);
                drop(engine_scope);
            }
            let present = tracing::info_span!("present", bench_label = "present").entered();
            drop(present);
            drop(root);
            drop(frame);
        });
        let samples = take_frame_samples();
        set_enabled(false);
        assert!(samples.iter().any(|sample| sample.path == "frame"));
        assert!(samples
            .iter()
            .any(|sample| sample.path == "frame/Engine::frame/Pass::React"));
        assert!(samples.iter().any(|sample| sample.path == "frame/present"));
    }
}
