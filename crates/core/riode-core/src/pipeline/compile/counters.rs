// Single responsibility: Per-compilation emission counters, threaded through
// the hierarchy walk into the frame diagnostics.

/// What one compilation emitted beyond the chunk framing already counted by
/// `CompileResult`. Diagnostics only — never load-bearing.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CompileCounters {
    /// `BeginLayer` commands emitted this frame: the per-node offscreen
    /// layers the executor must realize (pass boundaries + full-surface
    /// clears per open on the wgpu path).
    pub(crate) layers_opened: usize,
    /// `DrawSurface` ops emitted this frame: direct surface stamps
    /// (no offscreen).
    pub(crate) surface_draws: usize,
    /// Contexts whose chunk was served from retention, and the ones that were
    /// not, by the reason `resolve_replay` refused. One counter per reason
    /// because they are four different bugs wearing one symptom: a page that
    /// re-emits 8 000 chunks a frame can be dirty, mis-clipped, unsettled or
    /// truncated, and only the reason says which.
    pub(crate) chunks_replayed: usize,
    pub(crate) denied_dirty: usize,
    pub(crate) denied_clips: usize,
    pub(crate) denied_stale: usize,
    pub(crate) denied_incomplete: usize,
    /// Chunks the viewport did not intersect: emitted, then dropped before the
    /// renderer saw them. The cost a chunked page pays for a boundary it took
    /// outside the window.
    pub(crate) culled_chunks: usize,
    /// Nanoseconds the walk spent serving contexts from retention, and rebuilding the ones it could
    /// not serve. Two numbers because they are two different pages: a replay is a clone of a stream
    /// that exists, and a rebuild is the whole subtree walked again. A frame that reports a large
    /// `walk_ns` next to a small `fresh_ns` is paying for replays, which is a different bug from
    /// paying for work.
    pub(crate) replay_ns: u64,
    pub(crate) fresh_ns: u64,
}
