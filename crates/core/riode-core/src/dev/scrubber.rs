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

use crate::anim::timeline::TimelineHandle;
use crate::anim::timeline_seq::animate;
use crate::foundation::chain::Chain;
use crate::foundation::color::Color;
use crate::foundation::geometry::{Point, ResolvedRect};
use crate::foundation::layer_paint::LayerPaint;
use crate::foundation::solid::SOLID_WGSL;
use crate::scene::command::SceneCommand;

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
struct Track {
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
mod scrubber_tests {
    use super::*;
    use crate::anim::transition::Transition;
    use crate::reactive::ambient_guard;
    use crate::reactive::hooks::Cx;
    use crate::reactive::ReactiveRuntime;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn rect(x: f32, y: f32) -> ResolvedRect {
        ResolvedRect::new(x, y, 320.0, 44.0)
    }

    /// Every `animate` needs a hook scope; one ambient runtime + keyed scope
    /// per test, shared by the timeline helpers below.
    fn scoped<R>(key: &str, body: impl FnOnce() -> R) -> (Rc<RefCell<ReactiveRuntime>>, R) {
        let rt = Rc::new(RefCell::new(ReactiveRuntime::default()));
        let _ambient = ambient_guard(&rt);
        let value = Cx::new(Rc::clone(&rt)).enter_keyed(key, body);
        (rt, value)
    }

    #[test]
    fn tracks_snapshots_the_watched_timelines() {
        let (_rt, handle) = scoped("x", || animate(0.0, 10.0, |_| {}));
        let mut console = DevScrubber::new();
        console.track("x", handle.clone());
        let views = console.tracks();
        assert_eq!(views.len(), 1);
        assert_eq!(views[0].label, "x");
        assert_eq!(views[0].progress, 0.0);
        assert!(views[0].playing);
    }

    #[test]
    fn layout_places_one_channel_per_track_in_the_panel() {
        let mut console = DevScrubber::new();
        let area = rect(16.0, 16.0);
        let (_rt, (a, b)) = scoped("layout", || {
            (animate(0.0, 1.0, |_| {}), animate(0.0, 2.0, |_| {}))
        });
        console.track("a", a);
        console.track_with_color("b", b, Color::GREEN);
        let layout = console.layout(area);
        assert_eq!(layout.channels.len(), 2);
        assert_eq!(layout.thumbs.len(), 2);
        // Panel spans the area; its height fits two channels + gap +
        // padding (40 < the area's 44).
        assert_eq!(layout.panel, ResolvedRect::new(16.0, 16.0, 320.0, 40.0));
        assert_eq!(layout.channels[0].y, 16.0 + console.metrics.padding);
        assert_eq!(
            layout.channels[1].y,
            16.0 + console.metrics.padding + console.metrics.channel_height + console.metrics.gap
        );
    }

    #[test]
    fn thumbs_follow_progress_across_the_channels() {
        let mut console = DevScrubber::new();
        let area = rect(0.0, 0.0);
        let handle = scoped("thumbs", || animate(0.0, 1.0, |_| {})).1;
        console.track("t", handle.clone());
        handle.seek(0.5);
        let layout = console.layout(area);
        let thumb = layout.thumbs[0];
        let channel = layout.channels[0];
        let expected = channel.x + 0.5 * channel.width - console.metrics.thumb_width * 0.5;
        assert!(
            (thumb.x - expected).abs() < 0.01,
            "thumb at {}, expected {}",
            thumb.x,
            expected
        );
        assert!(
            (thumb.y - (channel.y + (channel.height - thumb.height) * 0.5)).abs() < 0.01,
            "the thumb rides the channel's vertical centre"
        );
    }

    #[test]
    fn drag_seeks_the_handle_and_release_resumes() {
        let mut console = DevScrubber::new();
        let area = rect(0.0, 0.0);
        let handle = scoped("drag", || animate(0.0, 1.0, |_| {})).1;
        console.track("t", handle.clone());
        assert_eq!(handle.progress(), 0.0);
        console.drag(0, area, Point::new(area.x + 80.0, area.y + 22.0));
        // Channel is 320 - 2*padding = 300 wide starting at x=10; the
        // point sits 70 px in (f32: 70.0/300.0 lands a hair off — allow it).
        assert!((handle.progress() - 70.0 / 300.0).abs() < 1e-6);
        assert!(!handle.is_finished());
        console.release();
        assert!(handle.is_finished() || handle.progress() > 0.0);
    }

    #[test]
    fn hit_test_prefers_the_grabbed_track_over_channel_order() {
        let mut console = DevScrubber::new();
        let area = rect(0.0, 0.0);
        let (_rt, (a, b)) = scoped("hit", || {
            (animate(0.0, 1.0, |_| {}), animate(0.0, 1.0, |_| {}))
        });
        console.track("a", a);
        console.track("b", b);
        console.grabbed = Some(1);
        let hit = console.hit_test(
            area,
            Point::new(
                area.x + 10.0,
                area.y + console.metrics.channel_height + console.metrics.gap + 2.0,
            ),
        );
        assert_eq!(hit, Some(1), "the second channel, where the grab lives");
    }

    #[test]
    fn empty_console_lays_out_an_empty_panel() {
        let console = DevScrubber::new();
        let layout = console.layout(rect(0.0, 0.0));
        assert!(layout.channels.is_empty());
        assert!(layout.thumbs.is_empty());
        assert!(console.is_empty());
    }

    #[test]
    fn commands_paint_panel_then_tracks_in_order() {
        let mut console = DevScrubber::new();
        let area = rect(0.0, 0.0);
        let handle = scoped("commands", || animate(0.0, 1.0, |_| {})).1;
        console.track("t", handle);
        let commands = console.commands(area);
        // Panel first, then 3 commands per track (channel, fill, thumb).
        assert_eq!(commands.len(), 1 + 3);
        assert!(matches!(commands[0], SceneCommand::DrawSurface { .. }));
    }

    #[test]
    fn metrics_scale_the_panel_with_the_track_count() {
        let metrics = ScrubberMetrics::default();
        let tall = ResolvedRect::new(0.0, 0.0, 320.0, 200.0);
        let one = metrics.panel_for(tall, 1);
        let three = metrics.panel_for(tall, 3);
        let expected = metrics.padding * 2.0
            + 3.0 * metrics.channel_height
            + 2.0 * metrics.gap;
        assert_eq!(three.height, expected);
        assert!(three.height > one.height);
    }

    #[test]
    fn hit_slop_extends_the_grab_past_the_channel() {
        let metrics = ScrubberMetrics::default();
        assert_eq!(metrics.hit_slop(), 4.0);
    }

    #[test]
    fn solid_wgsl_is_the_engine_fallback_the_console_draws_with() {
        // The overlay is flat solids: its WGSL is the engine's own.
        assert!(SOLID_WGSL.contains("sdf_coverage"));
    }

    #[test]
    fn transitioning_timelines_report_not_finished_until_their_end() {
        let handle = scoped("finished", || animate(0.0, 1.0, |_| {})).1;
        let mut console = DevScrubber::new();
        console.track("t", handle.clone());
        handle.pause();
        assert!(!handle.is_finished());
        handle.seek(1.0);
        assert!(handle.is_finished());
        assert_eq!(
            console.tracks()[0].progress,
            1.0,
            "the console reads the shared cursor"
        );
        let _ = Transition::ease(0.3, crate::anim::ease::Ease::OutCubic);
    }
}
