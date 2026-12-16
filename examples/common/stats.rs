// Responsibility: opt-in rolling frame-cost readout for demos, one line per second.

//! Why not "fps": the runner paces presentation, and an idle UI presents reused frames at
//! whatever the pacer allows, so a bare `fps` reads 60 on a machine with 400x headroom and reads
//! 60 again when the budget is nearly gone. Worse, a demo that settled reads as a very fast app:
//! the mean cost of a stream of no-op frames is ~0, and `1 / cost` then reports thousands of frames
//! per second that no real frame could reach.
//!
//! So the readout splits the two populations, and every cost number is taken over **frames that
//! rebuilt something**, measured over the last second:
//!
//! - `presented` — frames per second the window actually put on screen, reused or not. This is the
//!   smoothness the user sees.
//! - `rebuilding` — how many of those frames compiled and rasterized new content. When it reads 0
//!   the app is settled and the line says so instead of quoting stale costs.
//! - `frame` / `p95` / `max` — cost of a rebuilding frame, the number a change has to move.
//! - `ceiling` — `1 / mean rebuilding cost`: what the frame build would allow if presentation were
//!   not paced. CPU-side only (GPU execution is asynchronous; `passes max` is the GPU's number), so
//!   it is an upper bound, never a promise. With `--uncapped`, `presented` becomes the measured
//!   throughput and that is the honest "potential fps", GPU included.
//! - `budget` — rebuilding cost as a share of the presented period: how much of each display
//!   interval the engine spends building a frame.
//! - `late` — frames that overran 1.5 presented periods. The only counter that sees a hitch: one
//!   200 ms frame vanishes into any mean.
//! - `repaint` — damaged area over the viewport. A partial frame is the point of this engine, so a
//!   scene that changes everywhere should not read 100 %; when it does for a static frame, the
//!   damage plan is not doing its job (`RIODE_SHOW_DAMAGE=1` shows where it went).
//! - `passes max` — the largest total GPU time of any frame's render passes in the window, from the
//!   timestamp queries (`RIODE_GPU_TIME`). The only number here that is the GPU's rather than the
//!   CPU's, and it is sampled on frames that never present as well: a frame held by the compile
//!   thread is exactly one of those.
//! - `compiled` — material compositions built in the window, i.e. pipelines created mid-frame
//!   because a group of that signature had never been drawn. A UI that stutters once on first
//!   mount and never again reads as a compile here.
//! - `gpu` — live GPU bytes, not time: it says what the process holds, not what a frame cost.
//!
//! Set `RIODE_STATS=1` to turn it on. Nothing here draws, so a demo's pixels are untouched.

use riode::prelude::*;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Presented frames kept for the period median: two seconds at 60 Hz.
const WINDOW: usize = 120;
/// Presented time that has to accumulate before a line is printed.
const PRINT_MS: f64 = 1000.0;
/// A frame that rasterized less than this is not charged as work.
const WORK_RASTER_MS: f64 = 0.2;

/// Summed per-phase cost of the rebuilding frames in the current window, in milliseconds.
#[derive(Default)]
struct Phases {
    raster: f64,
    encode: f64,
    scene: f64,
    compile: f64,
    layout: f64,
    spatial: f64,
    /// The raster stage's interior. `raster` on its own cannot say whether a slow frame was our
    /// encoding or a wait on the driver and the compositor — and the one frame that reported a
    /// second spent all of it here with `encode` and `scene` at zero.
    acquire: f64,
    view: f64,
    pre_encode: f64,
    plan: f64,
    submit: f64,
    present_call: f64,
}

/// Content shape of the most recent rebuilding frame.
#[derive(Default)]
struct Counts {
    chunks: usize,
    cached: usize,
    layers: usize,
    draws: usize,
    gpu_bytes: Option<u64>,
}

pub(crate) struct Stats {
    interval_ms: Vec<f64>,
    work_ms: Vec<f64>,
    presented_frames: usize,
    late: usize,
    window_ms: f64,
    repaint: f64,
    repaint_rects: usize,
    /// The longest an input waited for a frame in this window, in ms.
    ///
    /// The one number `frame`/`p95` cannot show: an event queued while nothing asked for a frame
    /// costs *no* frame time and still makes the app feel late. `None` when nothing waited.
    input_wait: Option<f64>,
    /// The largest total GPU time any frame's passes reported in this window, in ns.
    ///
    /// The number that separates our work from the display's: `acquire` covers the driver's wait
    /// for the *previous* submission to finish (`vkAcquireNextImageKHR` is preceded by a fence
    /// wait), so a second in `acquire` is either a second of our GPU work or a second of a
    /// presentation engine sitting on the image, and only this tells the two apart.
    gpu_ns_max: Option<u64>,
    /// Material compositions built in this window — pipelines created mid-frame.
    compiled: u64,
    phases: Phases,
    last: Counts,
    /// When the previous presented frame reached this hook, for backends that do not report a
    /// present interval themselves.
    last_frame_at: Option<Instant>,
    /// The first window is discarded: it holds startup (shader compilation, first layout) and
    /// would poison `max` and `p95` for as long as it stayed in the window.
    warmed_up: bool,
}

impl Stats {
    pub(crate) fn new() -> Self {
        Self {
            interval_ms: Vec::with_capacity(WINDOW),
            work_ms: Vec::with_capacity(WINDOW),
            presented_frames: 0,
            late: 0,
            window_ms: 0.0,
            repaint: 0.0,
            repaint_rects: 0,
            input_wait: None,
            gpu_ns_max: None,
            compiled: 0,
            phases: Phases::default(),
            last: Counts::default(),
            last_frame_at: None,
            warmed_up: false,
        }
    }
}

impl Default for Stats {
    fn default() -> Self {
        Self::new()
    }
}

fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("RIODE_STATS").is_some())
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

fn ns(value: Option<u64>) -> f64 {
    value.unwrap_or(0) as f64 / 1_000_000.0
}

/// Whether this frame compiled or rasterized content, rather than replaying the last scene.
fn rebuilt(diagnostics: &FrameDiagnostics) -> bool {
    let compile = &diagnostics.compile;
    !diagnostics.spatial.damaged_rects.is_empty()
        || compile.chunks_emitted > compile.cached_chunks
        || ms(diagnostics.timings.raster) > WORK_RASTER_MS
}

/// The sample a quantile `q` names out of `last + 1`.
///
/// The rank is a position, so the product is clamped to the window before the narrowing and
/// the cast says it is the whole sample.
fn rank(q: f64, last: usize) -> usize {
    if !q.is_finite() || last == 0 {
        return 0;
    }
    let span = last as f64;
    let clamped = (q.clamp(0.0, 1.0) * span).round().clamp(0.0, span);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped to 0..=last one line up, so the cast is the rounded rank"
    )]
    let index = clamped as usize;
    index
}

/// Nearest-rank percentile of an unsorted window; `0.0` for an empty one.
fn percentile(samples: &[f64], q: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    // Nearest rank, in whole numbers: the sample a quantile names is an index.
    sorted[rank(q, sorted.len() - 1)]
}

impl AppExtension for Stats {
    fn render_overlay(
        &mut self,
        _paint: &mut OverlayPainter<'_>,
        caps: &OverlayCaps,
        diagnostics: &FrameDiagnostics,
    ) {
        // Draws nothing: this hook only observes, because it is the one place a per-frame extension
        // is handed the viewport, and without it the damaged area has no denominator.
        if !enabled() {
            return;
        }
        let viewport = caps.viewport.area();
        if viewport <= 0.0 {
            return;
        }
        let damaged = diagnostics
            .spatial
            .damaged_rects
            .iter()
            .map(ResolvedRect::area)
            .sum::<f32>()
            .max(0.0);
        self.repaint = (damaged / viewport * 100.0) as f64;
        if let Some(waited) = diagnostics.input_wait {
            let waited = ms(waited);
            self.input_wait = Some(self.input_wait.map_or(waited, |held: f64| held.max(waited)));
        }
        self.repaint_rects = diagnostics.spatial.damaged_rects.len();
    }

    fn on_frame(&mut self, diagnostics: &FrameDiagnostics) {
        if !enabled() {
            return;
        }
        // Sampled before the presented gate, on purpose: the frame that costs a second is the one
        // the compile thread or the driver holds, and a frame that deferred its present never
        // reaches the code below.
        if let Some(gpu) = diagnostics.renderer.gpu_ns {
            let total = gpu.total_ns();
            self.gpu_ns_max = Some(self.gpu_ns_max.map_or(total, |held| held.max(total)));
        }
        self.compiled += diagnostics.renderer.compositions.unwrap_or(0);
        if !diagnostics.presented {
            return;
        }
        // The cadence is the presented interval when the backend measures one, and otherwise the
        // gap between frames as this hook sees it. Both are "how often a frame lands", which is
        // what the budget is a share of; neither is a scanout timestamp.
        let now = Instant::now();
        let interval = diagnostics
            .timings
            .present_interval
            .map(ms)
            .or_else(|| self.last_frame_at.map(|at| now.duration_since(at).as_secs_f64() * 1000.0))
            .unwrap_or(0.0);
        self.last_frame_at = Some(now);
        let cost = ms(diagnostics.timings.total);
        self.interval_ms.push(interval);
        if self.interval_ms.len() > WINDOW {
            self.interval_ms.remove(0);
        }
        self.presented_frames += 1;
        self.window_ms += interval;

        // A hitch is judged against what this machine actually presents, not a nominal refresh: the
        // pacing target is not visible from an extension, and 1.5 periods is a miss either way.
        let period = percentile(&self.interval_ms, 0.5);
        if period > 0.0 && cost > period * 1.5 {
            self.late += 1;
        }

        if rebuilt(diagnostics) {
            self.work_ms.push(cost);
            self.phases.raster += ms(diagnostics.timings.raster);
            self.phases.compile += ms(diagnostics.timings.compile);
            self.phases.layout += ms(diagnostics.timings.layout);
            self.phases.spatial += ms(diagnostics.timings.spatial);
            self.phases.encode += ns(diagnostics.renderer.encode_submit_cpu_ns);
            self.phases.scene += ns(diagnostics.renderer.scene_build_ns);
            let counters = &diagnostics.renderer;
            self.phases.acquire += ns(counters.acquire_cpu_ns);
            self.phases.view += ns(counters.view_cpu_ns);
            self.phases.pre_encode += ns(counters.pre_encode_cpu_ns);
            self.phases.plan += ns(counters.plan_cpu_ns);
            self.phases.submit += ns(counters.submit_cpu_ns);
            self.phases.present_call += ns(counters.present_call_cpu_ns);
            self.last = Counts {
                chunks: diagnostics.compile.chunks_emitted,
                cached: diagnostics.compile.cached_chunks,
                layers: diagnostics.compile.layers_opened,
                draws: diagnostics.compile.surface_draws,
                gpu_bytes: diagnostics.renderer.gpu_bytes,
            };
        }

        if self.window_ms < PRINT_MS || self.presented_frames < 8 {
            return;
        }
        if self.warmed_up {
            self.print(period);
        }
        self.warmed_up = true;
        self.work_ms.clear();
        self.presented_frames = 0;
        self.late = 0;
        self.window_ms = 0.0;
        self.input_wait = None;
        self.gpu_ns_max = None;
        self.compiled = 0;
        self.phases = Phases::default();
    }
}

impl Stats {
    fn print(&self, period: f64) {
        let presented = if period > 0.0 { 1000.0 / period } else { 0.0 };
        let rebuilding = self.work_ms.len() as f64 * 1000.0 / self.window_ms.max(f64::EPSILON);
        let gpu = match self.last.gpu_bytes {
            Some(bytes) => format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0)),
            None => "n/a".to_string(),
        };
        let passes = match self.gpu_ns_max {
            Some(total) => format!("{:.2} ms", total as f64 / 1_000_000.0),
            None => "n/a".to_string(),
        };
        let counts = format!(
            "chunks {} ({} cached, {} layers, {} draws) · gpu {gpu} · passes max {passes} · \
             compiled {}",
            self.last.chunks, self.last.cached, self.last.layers, self.last.draws, self.compiled,
        );
        let repaint = format!("{:.0}% ({} rects)", self.repaint, self.repaint_rects);
        let waited = match self.input_wait {
            Some(waited) => format!("input wait {waited:.1} ms"),
            None => "input wait none".to_string(),
        };
        if self.work_ms.is_empty() {
            eprintln!(
                "stats | {presented:.0}/s presented ({} frames) · settled, nothing rebuilt | \
                 repaint {repaint} · {waited} · {counts}",
                self.presented_frames,
            );
            return;
        }

        let frames = self.work_ms.len() as f64;
        let cost = self.work_ms.iter().sum::<f64>() / frames;
        let phases = &self.phases;
        eprintln!(
            "stats | {presented:.0}/s presented · {rebuilding:.0}/s rebuilding | \
             frame {cost:.2} ms · budget {:.0}% · ceiling {:.0}/s (CPU) | \
             p50 {:.2} p95 {:.2} max {:.2} ms · late {}/{} | \
             raster {:.2} [acquire {:.2} view {:.2} pre {:.2} plan {:.2} submit {:.2} present {:.2}] · \
             encode {:.2} scene {:.2} compile {:.2} layout {:.2} spatial {:.2} ms | \
             repaint {repaint} · {waited} · {counts}",
            if period > 0.0 { cost / period * 100.0 } else { 0.0 },
            if cost > 0.0 { 1000.0 / cost } else { 0.0 },
            percentile(&self.work_ms, 0.5),
            percentile(&self.work_ms, 0.95),
            percentile(&self.work_ms, 1.0),
            self.late,
            self.presented_frames,
            phases.raster / frames,
            phases.acquire / frames,
            phases.view / frames,
            phases.pre_encode / frames,
            phases.plan / frames,
            phases.submit / frames,
            phases.present_call / frames,
            phases.encode / frames,
            phases.scene / frames,
            phases.compile / frames,
            phases.layout / frames,
            phases.spatial / frames,
        );
    }
}
