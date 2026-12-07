// Responsibility: One text run's vertical motion, as the frame-to-frame tracker sees it.

use std::sync::Arc;

use super::{Batch, TextMotion};

impl Batch {
    /// Whether `run` moved vertically since the previous frame; records this frame either way.
    ///
    /// `sharp` is false for a shadow layer's offset pass: its placement quantization follows the
    /// sharp run's, so only the sharp pass may disturb the tracking. A run seen for the first time
    /// is *stationary* — text that appears must not be quantized as if it were sliding.
    pub(crate) fn track_text_motion(
        &mut self,
        run_id: u64,
        run: &Arc<riode::scene::GlyphRun>,
        screen_y: f32,
        sharp: bool,
    ) -> bool {
        let current_frame = self.frame;
        let moving = match self.text_motion.get(&run_id) {
            Some(motion) if motion.frame + 1 == current_frame => {
                (screen_y - motion.last_y).abs() > 0.001
            }
            _ => false,
        };
        if sharp {
            self.text_motion
                .insert(run_id, TextMotion::tracking(run, screen_y, current_frame));
        }
        sharp && moving
    }
}
