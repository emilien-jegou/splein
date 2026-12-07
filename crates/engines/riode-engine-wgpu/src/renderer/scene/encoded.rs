// Responsibility: What one encode did with the frame it was handed.

/// The result of encoding one frame.
pub(super) enum Encoded {
    /// The frame reached the GPU. Carries the CPU time encoding cost, when that was measured.
    Submitted(Option<u64>),
    /// Nothing was submitted.
    ///
    /// A pipeline the frame draws was still compiling on the material thread, so the frame is not
    /// the frame it should be — and it is not shown at all. The caller owes a full repaint before
    /// drawing again: the raster step that ran before the miss may already have touched the canvas.
    Deferred,
}
