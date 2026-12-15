// Responsibility: One text run's vertical motion, as the frame-to-frame tracker sees it.

use std::sync::Arc;

use super::Batch;

/// One text run's motion state, holding the run whose address identifies it.
pub(in crate::command) struct TextMotion {
    _run: Arc<riode_core::scene::GlyphRun>,
    pub(crate) last_y: f32,
    pub(crate) frame: u64,
    pub(crate) moving: bool,
}

impl TextMotion {
    /// Tracks `run` at `last_y` on `frame`, holding the run for the entry's lifetime.
    pub(crate) fn tracking(
        run: &Arc<riode_core::scene::GlyphRun>,
        last_y: f32,
        frame: u64,
        moving: bool,
    ) -> Self {
        Self {
            _run: Arc::clone(run),
            last_y,
            frame,
            moving,
        }
    }
}

impl Batch {
    /// Whether `run` moved vertically since the previous frame; records this frame either way.
    ///
    /// `sharp` is false for a shadow layer's offset pass: its placement quantization follows the
    /// sharp run's, so only the sharp pass may disturb the tracking. A run seen for the first time
    /// is *stationary* — text that appears must not be quantized as if it were sliding.
    pub(crate) fn track_text_motion(
        &mut self,
        run_id: u64,
        run: &Arc<riode_core::scene::GlyphRun>,
        screen_y: f32,
        sharp: bool,
    ) -> bool {
        let current_frame = self.frame;
        let moving = match self.text_motion.get(&run_id) {
            // Already decided on this frame. The same run can be emitted more than once per
            // frame (a mid-stream repack rolls the batch back and re-emits it), and asking the
            // question twice must not change the answer: the stored verdict is returned, and the
            // `last_y` it was derived from is left alone.
            Some(motion) if motion.frame == current_frame => motion.moving,
            Some(motion) if motion.frame + 1 == current_frame => {
                (screen_y - motion.last_y).abs() > 0.001
            }
            _ => false,
        };
        if sharp
            && self
                .text_motion
                .get(&run_id)
                .is_none_or(|m| m.frame != current_frame)
        {
            self.text_motion.insert(
                run_id,
                TextMotion::tracking(run, screen_y, current_frame, moving),
            );
        }
        sharp && moving
    }
}
