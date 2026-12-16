// Responsibility: What one encode did with the frame it was handed.

/// The result of encoding one frame.
pub(super) enum Encoded {
    /// The frame reached the GPU.
    Submitted {
        /// The CPU time encoding cost, when that was measured.
        ns: Option<u64>,
        /// The swapchain image it painted into, when it was painting into one.
        ///
        /// Handed back rather than presented here: the image is acquired only once the frame knows
        /// it has something to show, so whoever asked for it is also the one that presents it. An
        /// image that is acquired and then dropped is never given back by the presentation engine,
        /// and a run of those starves the swapchain.
        target: Option<wgpu::SurfaceTexture>,
    },
    /// Nothing was submitted.
    ///
    /// A pipeline the frame draws was still compiling on the material thread, so the frame is not
    /// the frame it should be — and it is not shown at all. The caller owes a full repaint before
    /// drawing again: the raster step that ran before the miss may already have touched the canvas.
    ///
    /// No swapchain image was acquired, because the decision precedes the acquire: a deferred frame
    /// must not spend one.
    Deferred,
}
