// Single responsibility: Per-compilation emission counters, threaded through
// the hierarchy walk into the frame diagnostics.

/// What one compilation emitted beyond the chunk framing already counted by
/// `CompileResult`. Diagnostics only — never load-bearing.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct CompileCounters {
    /// `BeginLayer` commands emitted this frame: the per-node offscreen
    /// layers the executor must realize (pass boundaries + full-surface
    /// clears per open on the wgpu path).
    pub layers_opened: usize,
    /// `DrawMaterial` ops emitted this frame: direct material stamps
    /// (no offscreen).
    pub material_draws: usize,
}
