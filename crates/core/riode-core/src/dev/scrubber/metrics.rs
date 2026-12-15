// Responsibility: Defines the timeline scrubber's layout metrics and geometry answers.

use super::super::imports::ResolvedRect;

/// The pixel vocabulary of the overlay. Fixed by default; `with_metrics`
/// replaces it for tests and hosts that already own a scale factor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrubberMetrics {
    /// Height of the panel backing all tracks.
    pub panel_height: f32,
    /// Height of one track's channel.
    pub channel_height: f32,
    /// Space between channels.
    pub gap: f32,
    /// Padding from the panel edge to the first channel.
    pub padding: f32,
    /// The thumb's width along the track.
    pub thumb_width: f32,
}

impl Default for ScrubberMetrics {
    fn default() -> Self {
        Self {
            panel_height: 44.0,
            channel_height: 6.0,
            gap: 8.0,
            padding: 10.0,
            thumb_width: 12.0,
        }
    }
}

impl ScrubberMetrics {
    /// How far past a channel a hit still counts as a grab.
    pub(super) fn hit_slop(&self) -> f32 {
        4.0
    }

    /// The panel box for `count` tracks inside `area`.
    pub(super) fn panel_for(&self, area: ResolvedRect, count: usize) -> ResolvedRect {
        let height = (self.padding * 2.0
            + count as f32 * self.channel_height
            + count.saturating_sub(1) as f32 * self.gap)
            .min(area.height);
        ResolvedRect::builder()
            .x(area.x)
            .y(area.y)
            .width(area.width)
            .height(height)
            .build()
    }

    /// The channel box of track `index` inside `panel`.
    pub(super) fn channel_at(&self, panel: ResolvedRect, index: usize) -> ResolvedRect {
        ResolvedRect::builder()
            .x(panel.x + self.padding)
            .y(panel.y + self.padding + index as f32 * (self.channel_height + self.gap))
            .width((panel.width - self.padding * 2.0).max(0.0))
            .height(self.channel_height)
            .build()
    }

    /// The thumb box of track `index` at `progress` inside `panel`.
    pub(super) fn thumb_at(
        &self,
        panel: ResolvedRect,
        index: usize,
        progress: f32,
    ) -> ResolvedRect {
        let channel = self.channel_at(panel, index);
        ResolvedRect::builder()
            .x(channel.x + progress.clamp(0.0, 1.0) * channel.width - self.thumb_width * 0.5)
            .y(channel.y + (channel.height - self.channel_height * 2.2) * 0.5)
            .width(self.thumb_width)
            .height(self.channel_height * 2.2)
            .build()
    }
}

/// Where each track sits inside a given area — the layout answer.
pub struct ScrubberLayout {
    /// The panel's own box.
    pub panel: ResolvedRect,
    /// One channel box per track, top to bottom.
    pub channels: Vec<ResolvedRect>,
    /// One thumb box per track, at its progress.
    pub thumbs: Vec<ResolvedRect>,
}
