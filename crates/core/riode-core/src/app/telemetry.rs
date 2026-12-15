// Single responsibility: Background telemetry worker for asynchronous diagnostics logging.

use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::runtime::FrameDiagnostics;

#[path = "telemetry/rolling.rs"]
mod rolling;
use rolling::RollingStats;

/// Asynchronous background worker dispatching frame metrics to Tracy and logging.
pub struct TelemetryWorker {
    sender: SyncSender<FrameDiagnostics>,
    _handle: Option<JoinHandle<()>>,
}

impl TelemetryWorker {
    /// Spawns background telemetry thread with bounded diagnostics channel.
    pub fn spawn() -> Self {
        let (sender, receiver): (SyncSender<FrameDiagnostics>, Receiver<FrameDiagnostics>) =
            sync_channel(32);

        let handle = thread::Builder::new()
            .name("riode-telemetry".into())
            .spawn(move || Self::worker_loop(receiver))
            .ok();

        Self {
            sender,
            _handle: handle,
        }
    }

    /// Dispatches diagnostics to worker queue without blocking main thread.
    #[inline(always)]
    pub fn send(&self, diag: FrameDiagnostics) {
        match self.sender.try_send(diag) {
            Ok(_) | Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {}
        }
    }

    fn worker_loop(receiver: Receiver<FrameDiagnostics>) {
        let mut last_activity = Instant::now();
        let mut is_idle = true;
        let mut stats = RollingStats::default();

        loop {
            match receiver.recv_timeout(Duration::from_millis(50)) {
                Ok(diag) => {
                    last_activity = Instant::now();
                    is_idle = false;
                    Self::record_diagnostics(&diag, &mut stats);
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    if last_activity.elapsed() >= Duration::from_millis(200) && !is_idle {
                        Self::record_idle(&mut stats);
                        is_idle = true;
                    }
                }
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    /// Instantaneous per-phase plots, emitted on the FRAME thread for exact
    /// Tracy timestamps.
    ///
    /// Called from `on_frame` (which runs in the present loop) before the
    /// diagnostics are queued to the worker. The worker keeps only trend plots
    /// (average / p95), where background-thread timestamp skew is harmless.
    /// Without the `tracy` feature this compiles to nothing.
    pub fn plot_frame(diag: &FrameDiagnostics) {
        #[cfg(feature = "tracy")]
        {
            let phases = phase_ms(diag);
            if tracy_client::Client::running().is_some() {
                tracy_client::plot!("Throughput (FPS)", fps_of(phases.total_ms));
                tracy_client::plot!("Frame Total (ms)", phases.total_ms);
                tracy_client::plot!("Layout (ms)", phases.layout_ms);
                tracy_client::plot!("Raster (ms)", phases.raster_ms);
                tracy_client::plot!("Compile (ms)", phases.compile_ms);
                tracy_client::plot!("Present (ms)", phases.present_ms);
                tracy_client::plot!("Reactivity (ms)", phases.reactivity_ms);
            }
        }
        #[cfg(not(feature = "tracy"))]
        {
            let _ = diag;
        }
    }

    fn record_diagnostics(diag: &FrameDiagnostics, stats: &mut RollingStats) {
        let phases = phase_ms(diag);
        let subtrees = layout_subtrees(diag);
        stats.push(
            phases.total_ms,
            phases.layout_ms,
            phases.raster_ms,
            diag.invalidation.nodes_dirtied,
        );

        #[cfg(feature = "tracy")]
        {
            if tracy_client::Client::running().is_some() {
                tracy_client::plot!("Frame Avg (ms)", stats.avg_total);
                tracy_client::plot!("Frame p95 (ms)", stats.p95_total());
                tracy_client::plot!("Layout Avg (ms)", stats.avg_layout);
                tracy_client::plot!("Raster Avg (ms)", stats.avg_raster);
                // The two a drag frame's verdict is read from: which boundary spent the layout
                // millisecond, and how big a frame's dirty set actually is.
                tracy_client::plot!("Layout Worst Subtree (ms)", subtrees.worst_ms);
                tracy_client::plot!("Dirty Nodes", stats.avg_dirty);
            }
        }

        tracing::trace!(
            target: "riode::telemetry",
            total_ms = phases.total_ms,
            layout_ms = phases.layout_ms,
            raster_ms = phases.raster_ms,
            compile_ms = phases.compile_ms,
            present_ms = phases.present_ms,
            reactivity_ms = phases.reactivity_ms,
            throughput_fps = fps_of(phases.total_ms),
            frame_avg_ms = stats.avg_total,
            frame_p95_ms = stats.p95_total(),
            // Where the layout millisecond went: the boundaries that recomputed, the largest of
            // them, and how many dispositions the pass evaluated. A planner is argued from these
            // and cannot be from `layout_ms` alone.
            layout_subtrees = subtrees.count,
            layout_subtree_ms = subtrees.total_ms,
            layout_worst_subtree_ms = subtrees.worst_ms,
            layout_decisions = diag.layout.decisions(),
            // The dirty-set distribution, which is what decides whether a planner would ever have
            // a small enough set to be worth consulting: `dirty_nodes` is this frame's, the two
            // beside it are the rolling window's, so one noisy frame cannot set the expectation.
            dirty_nodes = diag.invalidation.nodes_dirtied,
            dirty_avg = stats.avg_dirty,
            dirty_p95 = stats.p95_dirty(),
            "worker_frame"
        );
    }

    fn record_idle(stats: &mut RollingStats) {
        // An idle gap ends the rolling window: stale samples must not pollute
        // the average when frames resume.
        *stats = RollingStats::default();
        #[cfg(feature = "tracy")]
        {
            if tracy_client::Client::running().is_some() {
                tracy_client::plot!("Throughput (FPS)", 0.0);
                tracy_client::plot!("Frame Total (ms)", 0.0);
                tracy_client::plot!("Layout (ms)", 0.0);
                tracy_client::plot!("Raster (ms)", 0.0);
                tracy_client::plot!("Compile (ms)", 0.0);
                tracy_client::plot!("Present (ms)", 0.0);
                tracy_client::plot!("Reactivity (ms)", 0.0);
                tracy_client::plot!("Frame Avg (ms)", 0.0);
                tracy_client::plot!("Frame p95 (ms)", 0.0);
                tracy_client::plot!("Layout Avg (ms)", 0.0);
                tracy_client::plot!("Raster Avg (ms)", 0.0);
            }
        }
    }
}

/// Per-phase frame timings in milliseconds, on the calling thread.
struct PhaseMs {
    total_ms: f64,
    layout_ms: f64,
    raster_ms: f64,
    compile_ms: f64,
    present_ms: f64,
    reactivity_ms: f64,
}

fn phase_ms(diag: &FrameDiagnostics) -> PhaseMs {
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    PhaseMs {
        total_ms: ms(diag.timings.total),
        layout_ms: ms(diag.timings.layout),
        raster_ms: ms(diag.timings.raster),
        compile_ms: ms(diag.timings.compile),
        present_ms: ms(diag.timings.present),
        reactivity_ms: ms(diag.timings.reactivity),
    }
}

/// A frame's layout attribution, summed from the boundaries that recomputed.
struct SubtreeSummary {
    count: usize,
    total_ms: f64,
    worst_ms: f64,
}

fn layout_subtrees(diag: &FrameDiagnostics) -> SubtreeSummary {
    let mut summary = SubtreeSummary {
        count: 0,
        total_ms: 0.0,
        worst_ms: 0.0,
    };
    for subtree in &diag.layout.subtrees {
        let ms = subtree.elapsed.as_secs_f64() * 1000.0;
        summary.count += 1;
        summary.total_ms += ms;
        summary.worst_ms = summary.worst_ms.max(ms);
    }
    summary
}

fn fps_of(total_ms: f64) -> f64 {
    if total_ms > 0.0 {
        (1000.0 / total_ms).min(10000.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame's layout cost attributed to the boundaries that recomputed, with the worst named.
    #[test]
    fn a_frame_attributes_layout_to_its_boundary_subtrees() {
        let mut diag = FrameDiagnostics::default();
        assert_eq!(layout_subtrees(&diag).count, 0);
        diag.layout.subtrees = vec![
            crate::runtime::SubtreeTiming {
                rect: crate::foundation::ResolvedRect::builder()
                    .x(0.0)
                    .y(0.0)
                    .width(10.0)
                    .height(10.0)
                    .build(),
                elapsed: Duration::from_micros(200),
            },
            crate::runtime::SubtreeTiming {
                rect: crate::foundation::ResolvedRect::builder()
                    .x(0.0)
                    .y(0.0)
                    .width(4.0)
                    .height(4.0)
                    .build(),
                elapsed: Duration::from_micros(50),
            },
        ];
        let summary = layout_subtrees(&diag);
        assert_eq!(summary.count, 2);
        assert!((summary.total_ms - 0.25).abs() < 1e-9, "200 + 50 µs");
        assert!(
            (summary.worst_ms - 0.2).abs() < 1e-9,
            "the worst boundary, not the last"
        );
        diag.layout.recomputed_nodes = vec![crate::foundation::ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(1.0)
            .height(1.0)
            .build()];
        diag.layout.cached_nodes = diag.layout.recomputed_nodes.clone();
        diag.layout.boundary_nodes = diag.layout.recomputed_nodes.clone();
        assert_eq!(
            diag.layout.decisions(),
            3,
            "one decision per node evaluated"
        );
    }

    #[test]
    fn phase_ms_and_fps_math() {
        let diag = FrameDiagnostics {
            timings: crate::runtime::FrameTimings {
                total: Duration::from_millis(20),
                layout: Duration::from_millis(5),
                ..Default::default()
            },
            ..Default::default()
        };
        let phases = phase_ms(&diag);
        assert!((phases.total_ms - 20.0).abs() < 0.01);
        assert!((phases.layout_ms - 5.0).abs() < 0.01);
        assert!((fps_of(20.0) - 50.0).abs() < 0.01);
        assert_eq!(fps_of(0.0), 0.0);
    }
}
