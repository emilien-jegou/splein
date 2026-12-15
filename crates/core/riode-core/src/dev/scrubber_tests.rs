// Single responsibility: Tests for the scrubber dev tool.

use super::super::super::anim::animate;
use super::super::imports::{ambient_guard, Cx, ReactiveRuntime, Transition};
use super::*;
use std::cell::RefCell;
use std::rc::Rc;

fn rect(x: f32, y: f32) -> ResolvedRect {
    ResolvedRect::builder()
        .x(x)
        .y(y)
        .width(320.0)
        .height(44.0)
        .build()
}

/// Every `animate` needs a hook scope; one ambient runtime + keyed scope
/// per test, shared by the timeline helpers below.
fn scoped<R>(key: &'static str, body: impl FnOnce() -> R) -> (Rc<RefCell<ReactiveRuntime>>, R) {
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
    assert_eq!(
        layout.panel,
        ResolvedRect::builder()
            .x(16.0)
            .y(16.0)
            .width(320.0)
            .height(40.0)
            .build()
    );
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
    let tall = ResolvedRect::builder()
        .x(0.0)
        .y(0.0)
        .width(320.0)
        .height(200.0)
        .build();
    let one = metrics.panel_for(tall, 1);
    let three = metrics.panel_for(tall, 3);
    let expected = metrics.padding * 2.0 + 3.0 * metrics.channel_height + 2.0 * metrics.gap;
    assert_eq!(three.height, expected);
    assert!(three.height > one.height);
}

#[test]
fn hit_slop_extends_the_grab_past_the_channel() {
    let metrics = ScrubberMetrics::default();
    assert_eq!(metrics.hit_slop(), 4.0);
}

/// The console draws flat solids, and a pass carries its own body: what core can assert is that
/// the console's own pass compiles the engine's solid stage rather than falling through to an
/// empty body.
#[test]
fn the_console_draws_with_the_engine_solid_stage() {
    let solid = super::super::super::foundation::solid::Solid {
        color: super::super::super::foundation::color::Color::hex(0xFFFFFF),
    };
    assert_eq!(
        super::super::super::foundation::pass::Pass::body(&solid),
        super::super::super::foundation::solid::SOLID_BODY
    );
    assert!(super::super::super::foundation::pass::Pass::body(&solid).contains("sdf_coverage"));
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
    let _ = Transition::ease_with(0.3, crate::anim::ease::Ease::OutCubic);
}
