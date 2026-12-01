// Responsibility: The dev console — a debug overlay that scrubs `TimelineHandle`s.
//
// §9.4 of the animation roadmap: an overlay extension over `TimelineHandle`s.
// The console owns a list of tracks; each track wraps one handle (a clone, so
// the console shares the same cursor the animation wrote). Its job is to make
// a running timeline *inspectable and steerable*: a layout answer for whoever
// paints the overlay, a hit test for the thumb, and a drag that seeks the
// underlying handle. It paints nothing itself — the paint side is one method
// returning the `SceneCommand`s (a panel `DrawSurface`, then channel / fill /
// thumb surfaces per track), because the console must not depend on a backend
// and the engine already knows how to stamp a `LayerPaint`.

use super::imports::TimelineHandle;
use super::imports::Chain;
use super::imports::Color;
use super::imports::{Point, ResolvedRect};
use super::imports::LayerPaint;
use super::imports::SceneCommand;

/// The metrics of one timeline as the console shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct TrackView {
    /// The caller's label for the track.
    pub label: String,
    /// Where the playhead sits, `0.0..=1.0`.
    pub progress: f32,
    /// Whether the timeline is still playing (a scrubbed one is paused).
    pub playing: bool,
    /// The accent this track paints in. Round-robin from the palette, or the
    /// caller's own.
    pub color: Color,
}

/// The dev console: one entry per watched timeline.
#[derive(Default)]
pub struct DevScrubber {
    tracks: Vec<Track>,
    /// Which track a drag is on, if any.
    grabbed: Option<usize>,
    /// Panel padding and track geometry, in logical px.
    metrics: ScrubberMetrics,
}

/// One watched timeline: its label, its handle, and the colour it paints in.
pub struct Track {
    label: String,
    handle: TimelineHandle,
    color: Color,
}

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
    pub(crate) fn hit_slop(&self) -> f32 {
        4.0
    }

    /// The panel box for `count` tracks inside `area`.
    fn panel_for(&self, area: ResolvedRect, count: usize) -> ResolvedRect {
        let height = (self.padding * 2.0
            + count as f32 * self.channel_height
            + count.saturating_sub(1) as f32 * self.gap)
            .min(area.height);
        ResolvedRect::new(area.x, area.y, area.width, height)
    }

    /// The channel box of track `index` inside `panel`.
    fn channel_at(&self, panel: ResolvedRect, index: usize) -> ResolvedRect {
        ResolvedRect::new(
            panel.x + self.padding,
            panel.y + self.padding + index as f32 * (self.channel_height + self.gap),
            (panel.width - self.padding * 2.0).max(0.0),
            self.channel_height,
        )
    }

    /// The thumb box of track `index` at `progress` inside `panel`.
    fn thumb_at(&self, panel: ResolvedRect, index: usize, progress: f32) -> ResolvedRect {
        let channel = self.channel_at(panel, index);
        ResolvedRect::new(
            channel.x + progress.clamp(0.0, 1.0) * channel.width - self.thumb_width * 0.5,
            channel.y + (channel.height - self.channel_height * 2.2) * 0.5,
            self.thumb_width,
            self.channel_height * 2.2,
        )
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

/// The palette tracks cycle through when the caller names no colour.
const PALETTE: [Color; 4] = [
    Color::rgba(0.30, 0.72, 1.00, 1.0),
    Color::rgba(1.00, 0.62, 0.22, 1.0),
    Color::rgba(0.55, 0.85, 0.45, 1.0),
    Color::rgba(0.85, 0.45, 0.90, 1.0),
];

/// The panel's backing colour: near-black, mostly opaque, like every dev
/// overlay worth its name.
const PANEL: Color = Color::rgba(0.06, 0.06, 0.08, 0.92);
/// The channel's resting colour (the unfilled part of a track).
const CHANNEL: Color = Color::rgba(1.0, 1.0, 1.0, 0.18);
/// The thumb's colour (white; the track accent is the channel fill).
const THUMB: Color = Color::WHITE;

impl DevScrubber {
    pub fn new() -> Self {
        Self {
            tracks: Vec::new(),
            grabbed: None,
            metrics: ScrubberMetrics::default(),
        }
    }

    /// Replaces the overlay's metrics.
    pub fn with_metrics(mut self, metrics: ScrubberMetrics) -> Self {
        self.metrics = metrics;
        self
    }

    /// Watches a timeline. Round-robin colour when the caller names none.
    pub fn track(&mut self, label: impl Into<String>, handle: TimelineHandle) {
        let color = PALETTE[self.tracks.len() % PALETTE.len()];
        self.tracks.push(Track {
            label: label.into(),
            handle,
            color,
        });
    }

    /// Watches a timeline under an explicit accent.
    pub fn track_with_color(
        &mut self,
        label: impl Into<String>,
        handle: TimelineHandle,
        color: Color,
    ) {
        self.tracks.push(Track {
            label: label.into(),
            handle,
            color,
        });
    }

    /// How many timelines the console watches.
    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    /// Whether the console watches anything.
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    /// A snapshot of the watched tracks, for whoever renders or logs it.
    pub fn tracks(&self) -> Vec<TrackView> {
        self.tracks
            .iter()
            .map(|t| TrackView {
                label: t.label.clone(),
                progress: t.handle.progress(),
                playing: !t.handle.is_finished(),
                color: t.color,
            })
            .collect()
    }

    /// Mutable access to the watched tracks, for tests and hosts that want
    /// to scrub without going through the console's own verbs.
    pub fn tracks_mut(&mut self) -> impl Iterator<Item = &mut Track> {
        self.tracks.iter_mut()
    }

    /// Lays the overlay out in `area`: the panel spans the area's top, one
    /// channel row per track below it, each thumb centred on its progress.
    pub fn layout(&self, area: ResolvedRect) -> ScrubberLayout {
        let panel = self.metrics.panel_for(area, self.tracks.len());
        let mut channels = Vec::with_capacity(self.tracks.len());
        let mut thumbs = Vec::with_capacity(self.tracks.len());
        for (index, _) in self.tracks.iter().enumerate() {
            channels.push(self.metrics.channel_at(panel, index));
            thumbs.push(self.metrics.thumb_at(panel, index, self.tracks[index].handle.progress()));
        }
        ScrubberLayout {
            panel,
            channels,
            thumbs,
        }
    }

    /// The paint side: the commands a backend stamps to draw the overlay —
    /// panel, then one channel + filled progress + thumb per track.
    pub fn commands(&self, area: ResolvedRect) -> Vec<SceneCommand> {
        let layout = self.layout(area);
        let mut commands = vec![panel_command(layout.panel)];
        for (index, track) in self.tracks.iter().enumerate() {
            let channel = layout.channels[index];
            let fill = ResolvedRect::new(
                channel.x,
                channel.y,
                channel.width * track.handle.progress().clamp(0.0, 1.0),
                channel.height,
            );
            let thumb = layout.thumbs[index];
            commands.push(surface_command(channel, CHANNEL));
            commands.push(surface_command(fill, track.color));
            commands.push(surface_command(thumb, THUMB));
        }
        commands
    }

    /// Hit-tests `point` against the layout in `area`; returns the track a
    /// drag starting here steers.
    pub fn hit_test(&self, area: ResolvedRect, point: Point) -> Option<usize> {
        let layout = self.layout(area);
        if contains(layout.panel, point) {
            return Some(self.grabbed.unwrap_or(0));
        }
        let slop = self.metrics.hit_slop();
        self.tracks
            .iter()
            .enumerate()
            .find(|(index, _)| {
                let channel = &layout.channels[*index];
                let thumb = &layout.thumbs[*index];
                contains(grown(*channel, slop), point) || contains(grown(*thumb, slop), point)
            })
            .map(|(index, _)| index)
    }

    /// Drags track `index` to the pointer: seeks its handle to the fraction
    /// of the channel the point sits at, and pauses it while held.
    pub fn drag(&mut self, index: usize, area: ResolvedRect, point: Point) {
        let Some(handle) = self.tracks.get(index).map(|t| t.handle.clone()) else {
            return;
        };
        let layout = self.layout(area);
        let Some(channel) = layout.channels.get(index) else {
            return;
        };
        let fraction = ((point.x - channel.x) / channel.width.max(1.0)).clamp(0.0, 1.0);
        handle.pause();
        handle.seek(fraction);
        self.grabbed = Some(index);
    }

    /// Releases the grab; the track resumes from where the drag left it.
    pub fn release(&mut self) {
        if let Some(index) = self.grabbed.take() {
            if let Some(track) = self.tracks.get(index) {
                track.handle.resume();
            }
        }
    }
}

/// A `DrawSurface` command for one flat-coloured box: the console's whole
/// paint vocabulary. `Solid` is the engine's own material, so the surface
/// costs nothing to describe and nothing new for a backend to honour.
fn surface_command(rect: ResolvedRect, color: Color) -> SceneCommand {
    SceneCommand::DrawSurface {
        rect,
        extent: rect,
        paint: LayerPaint {
            surface: Some(Chain::from_boxes(vec![Box::new(
                crate::foundation::solid::Solid { color },
            )])),
            ..LayerPaint::default()
        },
    }
}

/// The panel's `DrawSurface`, stamped before every track's.
fn panel_command(rect: ResolvedRect) -> SceneCommand {
    surface_command(rect, PANEL)
}

/// Whether `rect` contains `point` — the one geometry test the console
/// needs, written here because `ResolvedRect` carries no containment.
fn contains(rect: ResolvedRect, point: Point) -> bool {
    point.x >= rect.x
        && point.x <= rect.right()
        && point.y >= rect.y
        && point.y <= rect.bottom()
}

/// The rect grown by `amount` on every side — the hit-slop envelope.
fn grown(rect: ResolvedRect, amount: f32) -> ResolvedRect {
    ResolvedRect::new(
        rect.x - amount,
        rect.y - amount,
        rect.width + amount * 2.0,
        rect.height + amount * 2.0,
    )
}

#[cfg(test)]

#[cfg(test)]
#[path = "scrubber_tests.rs"]
mod scrubber_tests;
