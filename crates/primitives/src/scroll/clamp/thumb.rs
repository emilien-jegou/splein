// Responsibility: Computes and eases the scrollbar thumb from settled scroll motion.

use super::ScrollClamp;
use super::*;

#[derive(Clone, Copy)]
pub(super) struct ThumbMetrics {
    pub view_extent: f32,
    pub content_extent: f32,
    pub max: f32,
    pub current: f32,
    pub dt: f32,
}

impl ScrollClamp {
    /// The width the thumb is easing toward.
    pub(super) fn thickness_target(&self) -> f32 {
        if self.bar_hovered.get() {
            THUMB_WIDTH_HOVER
        } else {
            THUMB_WIDTH
        }
    }

    pub(super) fn update_thumbs(&self, metrics: ThumbMetrics) {
        let ThumbMetrics {
            view_extent,
            content_extent,
            max,
            current,
            dt,
        } = metrics;
        let lane = (view_extent - 2.0 * THUMB_EDGE).max(0.0);
        // Keep the clamp bounds ordered during resize frames smaller than the minimum thumb.
        let thumb_size = if max <= 0.0 {
            0.0
        } else {
            (view_extent * view_extent / content_extent)
                .max(THUMB_MIN)
                .min(view_extent.max(THUMB_MIN))
                .max(0.0)
                .min(lane)
        };
        self.thumb_size.set_if_changed(thumb_size);
        let travel = (lane - thumb_size).max(0.0);
        self.thumb_travel.set_if_changed(travel);
        let pos = if max <= 0.0 {
            0.0
        } else {
            THUMB_EDGE + current.clamp(0.0, max) / max * travel
        };
        self.thumb_pos.set_if_changed(pos);

        let target = if max <= 0.0 {
            0.0
        } else if !self.style.fades() || self.bar_hovered.get() {
            THUMB_ALPHA
        } else {
            let idle = self.idle.get();
            if idle < FADE_DELAY {
                THUMB_ALPHA
            } else if idle >= FADE_DELAY + FADE_TIME {
                0.0
            } else {
                THUMB_ALPHA * (1.0 - (idle - FADE_DELAY) / FADE_TIME)
            }
        };

        let opacity = if target > 0.0 && self.last_op.get() == 0.0 {
            self.reveal.set(self.reveal.get() + dt);
            (THUMB_ALPHA * self.reveal.get() / FADE_IN).min(target)
        } else {
            if target == 0.0 {
                self.reveal.set(0.0);
            }
            target
        };
        self.thumb_op.set_if_changed(opacity);
        self.last_op.set(opacity);
        let width = damp()
            .x(self.thumb_w.get())
            .y(self.thickness_target())
            .lambda(LAMBDA_THICK)
            .dt(dt)
            .call();
        self.thumb_w.set_if_changed(width);
        self.last_thumb_w.set(width);
    }
}
