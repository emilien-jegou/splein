// Responsibility: RenderOptions — every render dial as a value, and the one place the environment is read.

//! The renderer's dials, as a value instead of ambient state.
//!
//! Nine environment variables used to change what this engine draws, read through `OnceLock`s at
//! first use: `RIODE_SCALE`, `RIODE_RENDER_SCALE`, `RIODE_REFERENCE`, `RIODE_SHOW_DAMAGE`,
//! `RIODE_DITHER`, `RIODE_GPU_TIME`, `RIODE_TEMP_FULL_CLEAR`, `RIODE_TRACE_FRAME`,
//! `RIODE_PIPELINE_CACHE` and `RIODE_PIPELINE_CACHE_DIR`. Three problems with that shape, none of
//! them hypothetical (`roadmap/audit.md` M7):
//!
//! - **No trace.** Any library, script or stray export in the shell's environment flipped
//!   supersampling, dither or the clear strategy with nothing in the code saying so.
//! - **First read wins.** `OnceLock` meant the arm was decided by whichever code path happened to
//!   ask first, for the whole process — so a probe could not render both arms of one frame.
//! - **Global by construction.** `force_reference_mode` existed only to paper over the second
//!   point with a process-wide atomic; two renderers in one process could not disagree.
//!
//! The dials are a struct now. [`RenderOptions::from_env`] is the *only* code in this crate that
//! reads the environment, and it is called by a host bootstrap
//! ([`create_backend`](crate::create_backend)), never by the render path. Everything below reads
//! fields, so two contexts in one process can carry different arms, and a test says what it wants
//! rather than mutating the process's environment.

use std::path::PathBuf;

/// The pixel size a context renders into: one fact, stated once.
///
/// A context is built from a surface, a size and the [dials](RenderOptions). The size is two
/// numbers that always travel together — a width without a height is not a surface — so it is a
/// value rather than two parameters. That is also what keeps a constructor that states every fact
/// at three arguments: `init_target(target, extent, options)` reads its arguments positionally, and
/// a fourth one would be a number the reader cannot name (`cargo lint`, `shorthand-arity`; the same
/// reason [`RenderOptions`] is a struct and not nine booleans).
///
/// Not `wgpu::Extent3d`: this surface is two-dimensional, and no depth may be invented for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    pub width: u32,
    pub height: u32,
}

impl Extent {
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

impl From<(u32, u32)> for Extent {
    fn from((width, height): (u32, u32)) -> Self {
        Self::new(width, height)
    }
}

/// Whether the disk-backed pipeline cache is used, and where it lives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PipelineCache {
    /// `$XDG_CACHE_HOME/riode/pipeline-cache/<adapter>-<driver>-<wgpu major>.bin`.
    #[default]
    Auto,
    /// Compiled per process, nothing on disk (`RIODE_PIPELINE_CACHE=off`).
    Off,
    /// A directory the caller owns — a probe asserting the write-back must not touch the
    /// developer's real cache (`RIODE_PIPELINE_CACHE_DIR`).
    At(PathBuf),
}

/// Every dial that changes what the renderer draws.
///
/// [`Default`] is the shipped arm: native density, supersampling off, dither on (banding is
/// visible and one LSB of ordered noise is not), GPU timestamps on where the hardware has them,
/// reference mode off, no overlay, no frame trace, the shared pipeline cache.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderOptions {
    /// Device pixels per logical pixel, or `None` to take the window's own factor.
    ///
    /// Not a zoom: layout stays in logical units, so the surface must be big enough to hold them.
    /// A density decides whether a material's rim is visible at all — a stage authored for 2x–3x
    /// has sub-pixel edges at 1x, so they alias into dirt instead of drawing a rim.
    pub scale: Option<f32>,
    /// Samples per device pixel, on top of [`scale`](Self::scale).
    ///
    /// Orthogonal on purpose: a rim that aliases at density 1 is not fixed by rendering the UI
    /// bigger, and a UI that must stay its size needs somewhere to put the extra samples.
    /// [`reference`](Self::reference) forces this to `1.0` — a probe comparing two schedules must
    /// not also compare two sample counts.
    pub render_scale: f32,
    /// The conservative arm every equivalence probe compares against: every pass materialises in a
    /// group of its own, the target is native, no layer is retained, no chunk is replayed from the
    /// compile cache, every frame is a full repaint. The only path that makes no claims.
    pub reference: bool,
    /// Tint every region the frame repaints, after the frame is drawn.
    pub show_damage: bool,
    /// Whether the present blit dithers its 8-bit quantization.
    pub dither: bool,
    /// Per-pass timestamp pairs, where the hardware has `Features::TIMESTAMP_QUERY`.
    pub gpu_time: bool,
    /// Record the frame's execution plan as text and write it out.
    pub trace_frame: bool,
    /// Force a full clear instead of the incremental one.
    pub full_clear: bool,
    /// Whether a frame that meets an uncompiled pipeline may hand it to the compile thread and draw
    /// nothing, instead of compiling it on the frame and drawing it.
    ///
    /// The two arms are a real trade, not a preference. Deferring keeps the frame's own cost at
    /// zero for a material it has never drawn, and pays for it by showing the *previous* frame until
    /// the compile answers — an idle page shows stale pixels, a page that just mounted something
    /// shows nothing at all until it lands. Compiling inline pays the compile on the frame that
    /// discovered it, inside the damage of a click, and shows the new pixels immediately.
    /// `RIODE_DEFER=0` is the inline arm, because which of those two a click feels like is answered
    /// by running it (`bench/draw_canvas`), not by reading this comment.
    pub defer_materials: bool,
    /// How many threads compile a material pipeline the frame has not drawn before.
    ///
    /// A dial rather than a constant because a pipeline's compile is 10-50 ms of driver work and a
    /// page that mounts something new misses several at once: one thread serialises them, which is
    /// what a click measuring 165 ms was paying for. More than one compiled nothing different —
    /// the signatures are independent and the results are keyed — but it is the machine's cores
    /// that decide how much of that 165 a click keeps. `RIODE_COMPILE_THREADS` states it.
    pub compile_threads: usize,
    /// The disk half of pipeline compilation.
    pub pipeline_cache: PipelineCache,
    /// Which swapchain present mode to ask for, when a platform offers more than one.
    ///
    /// A dial rather than a decision because the choice is a platform judgement, not a taste:
    /// `Mailbox` is the low-latency arm and the one a compositor may starve (a starved Vulkan
    /// swapchain blocks in acquire for `wgpu`'s own one-second timeout), `Fifo` is the arm that lets
    /// the presentation engine pace us instead of the other way round. `RIODE_PRESENT=fifo` exists so
    /// that question is answered by running it, not by reading the driver's release notes.
    pub present_mode: PresentChoice,
    /// How many frames the presentation engine may hold before it must reuse one.
    ///
    /// A swapchain asks the driver for `latency + 1` images, so this is also the depth that
    /// decides how many images a compositor can sit on before acquire has none left. Two is the
    /// default every renderer of this shape uses: deep enough that a compositor holding the frame
    /// it is about to draw does not starve us, shallow enough to keep a click's pixels on screen
    /// in two frames. `RIODE_FRAME_LATENCY` exists because the other end of the trade is real
    /// too — a compositor that holds *three* images while it animates a window open leaves a
    /// two-deep swapchain with nothing to hand out, and acquire then waits out `wgpu`'s full
    /// one-second timeout. Raising it costs one swapchain image and one frame of input latency.
    pub frame_latency: u32,
}

/// Which present mode to ask the surface for.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum PresentChoice {
    /// The renderer's own order: `Mailbox`, then `Fifo`, then `AutoVsync`, then `Immediate`.
    #[default]
    Auto,
    /// Wait for the display: the presentation engine paces the loop.
    Fifo,
    /// The newest frame wins: lowest latency, and the arm that can starve.
    Mailbox,
    /// Never wait.
    Immediate,
}

impl PresentChoice {
    /// The choice `RIODE_PRESENT` states, or `Auto`.
    #[must_use]
    pub fn from_env() -> Self {
        match std::env::var("RIODE_PRESENT")
            .ok()
            .as_deref()
            .map(str::trim)
        {
            Some("fifo") => Self::Fifo,
            Some("mailbox") => Self::Mailbox,
            Some("immediate") => Self::Immediate,
            _ => Self::Auto,
        }
    }
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            scale: None,
            render_scale: 1.0,
            reference: false,
            show_damage: false,
            dither: true,
            gpu_time: true,
            trace_frame: false,
            full_clear: false,
            defer_materials: true,
            compile_threads: default_compile_threads(),
            pipeline_cache: PipelineCache::Auto,
            present_mode: PresentChoice::Auto,
            frame_latency: DEFAULT_FRAME_LATENCY,
        }
    }
}

/// The most compile threads a click is worth: the knee, not the ceiling.
///
/// Measured on `bench/draw_canvas`, a click that mounts the picker card, click to pixels:
/// one thread 163/166/174 ms, four 71/79/73, eight 80/70/71. Four is where it stops paying —
/// a click misses six signatures, four workers cover them in two rounds and the longest single
/// compile (41 ms) is then the floor either way.
const MAX_COMPILE_THREADS: usize = 4;

/// The compile threads a renderer starts when nothing says otherwise: the knee, or the machine's
/// own core count when it has fewer.
///
/// Bounded by cores because a compile is CPU work inside the driver, and a machine that has two
/// cores gains nothing from four threads competing with the frame that is waiting.
fn default_compile_threads() -> usize {
    std::thread::available_parallelism()
        .map_or(MAX_COMPILE_THREADS, usize::from)
        .min(MAX_COMPILE_THREADS)
}

/// The swapchain depth a renderer of this shape asks for when nothing says otherwise.
const DEFAULT_FRAME_LATENCY: u32 = 2;

/// The deepest latency worth accepting from the environment.
///
/// `wgpu` clamps to what the adapter reports, so this bound is about the request rather than the
/// result: nine images is already a frame and a half of display latency, and a number larger than
/// that is a typo rather than a dial.
const MAX_FRAME_LATENCY: u32 = 8;

impl RenderOptions {
    /// The dials as the environment states them — for a host bootstrap, not for the render path.
    ///
    /// Every variable is optional and every one degrades to its [`Default`]. Kept as one function
    /// so "what can a stray export change" has a single answer that fits on a screen.
    pub fn from_env() -> Self {
        let reference = std::env::var_os("RIODE_REFERENCE").is_some();
        Self {
            scale: positive_env("RIODE_SCALE"),
            render_scale: render_scale(reference, std::env::var("RIODE_RENDER_SCALE").ok().as_deref()),
            reference,
            show_damage: std::env::var_os("RIODE_SHOW_DAMAGE").is_some(),
            dither: not_off(std::env::var("RIODE_DITHER").ok().as_deref()),
            gpu_time: not_off(std::env::var("RIODE_GPU_TIME").ok().as_deref()),
            trace_frame: std::env::var_os("RIODE_TRACE_FRAME").is_some(),
            full_clear: std::env::var_os("RIODE_TEMP_FULL_CLEAR").is_some(),
            defer_materials: not_off(std::env::var("RIODE_DEFER").ok().as_deref()),
            compile_threads: compile_threads_from_env(),
            pipeline_cache: if not_off(std::env::var("RIODE_PIPELINE_CACHE").ok().as_deref()) {
                match std::env::var_os("RIODE_PIPELINE_CACHE_DIR") {
                    Some(dir) => PipelineCache::At(PathBuf::from(dir)),
                    None => PipelineCache::Auto,
                }
            } else {
                PipelineCache::Off
            },
            present_mode: PresentChoice::from_env(),
            frame_latency: frame_latency_from_env(),
        }
    }

    /// The density to render at, given the window's own factor.
    pub fn density(&self, window_factor: f32) -> f32 {
        self.scale
            .filter(|scale| scale.is_finite() && *scale > 0.0)
            .unwrap_or(window_factor)
    }
}

/// A positive, finite `f32` from `var`, or `None`.
fn positive_env(var: &str) -> Option<f32> {
    std::env::var(var)
        .ok()
        .and_then(|raw| raw.trim().parse::<f32>().ok())
        .filter(|value| value.is_finite() && *value > 0.0)
}

/// The supersampling factor, clamped to what the surface can hold, and native in reference mode.
fn render_scale(reference: bool, raw: Option<&str>) -> f32 {
    if reference {
        return 1.0;
    }
    raw.and_then(|raw| raw.trim().parse::<f32>().ok())
        .filter(|scale| scale.is_finite() && *scale > 0.0)
        .map_or(1.0, |scale| scale.clamp(0.25, 4.0))
}

/// A flag that is on unless the variable says off: `0`, `off` or `false`.
fn not_off(value: Option<&str>) -> bool {
    !matches!(value, Some("0") | Some("off") | Some("false"))
}

/// `RIODE_FRAME_LATENCY` as a swapchain depth, in `1..=MAX_FRAME_LATENCY`, or the default.
///
/// A depth of zero is not a swapchain, so it is a typo rather than a request: it falls back with
/// the rest of the unparsable values instead of being clamped to one image.
fn frame_latency_from_env() -> u32 {
    frame_latency(std::env::var("RIODE_FRAME_LATENCY").ok().as_deref())
}

/// `RIODE_COMPILE_THREADS`, clamped to `1..=MAX_COMPILE_THREADS`, or the default.
fn compile_threads_from_env() -> usize {
    compile_threads(
        std::env::var("RIODE_COMPILE_THREADS").ok().as_deref(),
        default_compile_threads(),
    )
}

/// The pool size a raw `RIODE_COMPILE_THREADS` states.
///
/// Unlike the other dials this one *clamps* its range rather than falling back on a typo: a
/// request for more threads than the knee is a request for the knee, and a request for zero is a
/// request for one. What it cannot read at all is the default.
fn compile_threads(raw: Option<&str>, default: usize) -> usize {
    raw.and_then(|raw| raw.trim().parse::<usize>().ok())
        .map_or(default, |threads| threads.clamp(1, MAX_COMPILE_THREADS))
}

/// The depth a raw `RIODE_FRAME_LATENCY` states, or the default.
fn frame_latency(raw: Option<&str>) -> u32 {
    raw.and_then(|raw| raw.trim().parse::<u32>().ok())
        .filter(|depth| (1..=MAX_FRAME_LATENCY).contains(depth))
        .unwrap_or(DEFAULT_FRAME_LATENCY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_arm_is_the_default() {
        let options = RenderOptions::default();
        assert!(!options.reference);
        assert!(!options.show_damage);
        assert!(options.dither, "banding is visible; one LSB of noise is not");
        assert!(options.gpu_time);
        assert_eq!(options.render_scale, 1.0);
        assert_eq!(options.pipeline_cache, PipelineCache::Auto);
        assert_eq!(options.density(2.0), 2.0, "the window decides when nothing overrides it");
    }

    #[test]
    fn a_dial_is_off_only_when_it_says_so() {
        assert!(not_off(None));
        assert!(not_off(Some("1")));
        assert!(!not_off(Some("0")));
        assert!(!not_off(Some("off")));
        assert!(!not_off(Some("false")));
    }

    #[test]
    fn the_supersampling_factor_follows_the_reference_rule_and_the_clamp() {
        assert_eq!(render_scale(false, None), 1.0);
        assert_eq!(render_scale(false, Some("2")), 2.0);
        assert_eq!(render_scale(false, Some("9")), 4.0, "clamped to what the surface holds");
        assert_eq!(render_scale(false, Some("0.01")), 0.25);
        assert_eq!(render_scale(false, Some("nah")), 1.0);
        assert_eq!(render_scale(true, Some("2")), 1.0, "reference mode is native by definition");
    }

    #[test]
    fn the_swapchain_depth_is_two_unless_the_environment_asks_for_more() {
        assert_eq!(frame_latency(None), 2);
        assert_eq!(frame_latency(Some(" 4 ")), 4);
        assert_eq!(frame_latency(Some("8")), 8);
        assert_eq!(frame_latency(Some("9")), 2, "past the bound is a typo");
        assert_eq!(frame_latency(Some("0")), 2, "zero images is a typo too");
        assert_eq!(frame_latency(Some("deep")), 2);
    }

    #[test]
    fn the_compile_pool_clamps_instead_of_falling_back() {
        // The one dial whose range is a clamp: asking for more workers than the knee is asking for
        // the knee, and a pool of zero would be the inline path with a channel in front of it.
        assert_eq!(compile_threads(None, 3), 3, "unreadable is the machine's own default");
        assert_eq!(compile_threads(Some("2"), 3), 2);
        assert_eq!(compile_threads(Some(" 8 "), 3), MAX_COMPILE_THREADS);
        assert_eq!(compile_threads(Some("0"), 3), 1);
        assert_eq!(compile_threads(Some("many"), 3), 3);
        assert!((1..=MAX_COMPILE_THREADS).contains(&default_compile_threads()));
    }

    #[test]
    fn an_override_can_be_asked_for_on_a_default_context() {
        let options = RenderOptions {
            reference: true,
            show_damage: true,
            ..RenderOptions::default()
        };
        assert!(options.reference && options.show_damage);
    }
}
