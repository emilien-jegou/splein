// Responsibility: Gate that a clip's frames reach the screen through `<video>` — the tag, the hook, the live handle.

//! The pieces are each proven elsewhere: `riode-media`'s probes pin the drop-late clock,
//! `live_image_probe` pins that a `SceneImage` handle is drawn as a handle rather than snapshotted, and
//! `riode-media-gst`'s probes pin that a real container decodes. What none of them can pin is the
//! wiring between them — that `<video src={player} />` draws the player's handle, that a player is
//! remembered across re-renders, and that its frames dirty the box they are drawn in.
//!
//! So this file installs a scripted decoder of its own through the public seam and runs the real
//! engine. It is the app's own path: `riode::media::install_decoder`, `use_video`, `<video>`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use riode::media::{install_decoder, DecodedFrame, Decoder, Poll, VideoError, VideoSource};
use riode::prelude::*;
use riode::reactive::{Cx, ReactiveRuntime};
use riode::runtime::Engine;
use riode::scene::{
    chunk_base, lower_chunk, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial,
    PlacedSceneImage, SceneSink,
};

thread_local! {
    /// The probe's grip on the player: `use_video` returns to the view, not to the test.
    static PLAYER: RefCell<Option<VideoPlayer>> = const { RefCell::new(None) };
    /// Where the scripted sink says it is, when a probe gives it a clock at all. Thread-local on
    /// purpose: two probes run in parallel and only one of them is about a clock.
    static SINK: Cell<Option<Duration>> = const { Cell::new(None) };
}

/// The red channel of each frame, so a probe can say *which* frame it saw.
const FRAMES: [u8; 3] = [10, 120, 230];

/// A decoder that hands back [`FRAMES`] a tenth of a second apart and then ends.
struct Scripted {
    next: usize,
}

impl Decoder for Scripted {
    fn poll(&mut self) -> Poll {
        let Some(red) = FRAMES.get(self.next).copied() else {
            return Poll::Ended;
        };
        let pts = Duration::from_millis(100 * self.next as u64);
        self.next += 1;
        Poll::Frame(DecodedFrame {
            image: riode::scene::image::ImageSource::from_rgba8(4, 4, [red, 0, 0, 255].repeat(16)),
            pts,
        })
    }

    fn seek(&mut self, _to: Duration) -> Result<(), VideoError> {
        self.next = 0;
        Ok(())
    }

    fn duration(&self) -> Option<Duration> {
        Some(Duration::from_millis(100 * FRAMES.len() as u64))
    }

    fn size(&self) -> (u32, u32) {
        (4, 4)
    }

    /// Silent unless a probe says otherwise, which is the same answer a clip with no audio gives.
    fn clock(&self) -> Option<Duration> {
        SINK.with(Cell::get)
    }
}

/// The backend the probe installs: every source is the same three frames.
fn backend(_source: &VideoSource) -> Result<Box<dyn Decoder>, VideoError> {
    Ok(Box::new(Scripted { next: 0 }))
}

/// The view under test, in a module of its own: a `#[component]` publishes a dispatch macro named
/// after the function, so a second one in the same scope would collide with it.
mod clip {
    use super::*;

    /// One clip, `16x16`, drawn straight from the player.
    #[component]
    pub fn Clip() -> impl IntoElement {
        let player = use_video(VideoSource::file("/probe/clip.webm"));
        PLAYER.with(|slot| *slot.borrow_mut() = Some(player.clone()));
        view! {
            <col w=16.0 h=16.0>
                <video src={player} w=16.0 h=16.0 fit="fill" />
            </col>
        }
    }
}

/// Every live frame the scene drew, in draw order, as its first pixel's red channel.
#[derive(Default)]
struct Drawn(Vec<u8>);

impl SceneSink for Drawn {
    fn push_clip(&mut self, _c: &PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, _m: &PlacedMaterial) {}
    fn glyphs(&mut self, _g: &PlacedGlyphs) {}
    fn image(&mut self, _i: &PlacedImage) {
        // A still here would be the defect: the clip crossed as bytes, not as a handle.
        self.0.push(u8::MAX);
    }
    fn scene_image(&mut self, drawn: &PlacedSceneImage<'_>) {
        self.0
            .push(drawn.image.frame().data.first().copied().unwrap_or(0));
    }
}

/// One engine running the clip, with the frames it has drawn appended as they are asked for.
struct Harness {
    engine: Engine,
    _runtime: Rc<RefCell<ReactiveRuntime>>,
}

impl Harness {
    fn new() -> Self {
        // Idempotent by design (`install_decoder` keeps the first backend), so every test may call
        // this and whichever runs second is a no-op rather than a failure.
        let _ = install_decoder(backend);
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root = cx.enter_keyed("root", || clip::Clip().into_element());
        let engine = Engine::with_runtime()
            .runtime(Rc::clone(&runtime))
            .root(root)
            .width(16)
            .height(16)
            .call();
        runtime.borrow_mut().end_build_window(true);
        let mut harness = Self {
            engine,
            _runtime: runtime,
        };
        harness.step();
        harness
    }

    /// One frame of `1/60 s`, and whatever the scene drew in it.
    fn step(&mut self) -> Vec<u8> {
        self.engine.advance(1.0 / 60.0);
        self.engine.frame();
        let mut sink = Drawn::default();
        for chunk in self.engine.scene().iter() {
            lower_chunk(&chunk.commands, &chunk_base(chunk), &mut sink);
        }
        sink.0
    }

    /// Steps until `seconds` have passed, collecting the frames drawn.
    ///
    /// The casts are the probe's own clock arithmetic: a step count from a duration, which is small
    /// and positive by construction.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn run(&mut self, seconds: f32) -> Vec<u8> {
        let steps = (seconds * 60.0).round() as usize;
        (0..steps).flat_map(|_| self.step()).collect()
    }
}

fn player() -> VideoPlayer {
    PLAYER.with(|slot| slot.borrow().clone().expect("the view ran"))
}

#[test]
fn the_first_frame_is_on_screen_before_anything_ticks() {
    let harness = Harness::new();

    let drawn = harness.engine.scene().iter().count();
    assert!(drawn > 0, "the clip draws at all");
    assert_eq!(
        player().size(),
        (4, 4),
        "the decoder reported its frame size"
    );
}

#[test]
fn a_new_frame_reaches_the_scene_and_never_a_still() {
    let mut harness = Harness::new();
    let drawn = harness.run(0.35);

    let seen = FRAMES.iter().filter(|want| drawn.contains(want)).count();
    assert!(
        seen >= 2,
        "0.35 s of a 3 x 100 ms clip draws more than one frame; saw {drawn:?}"
    );
    assert!(
        !drawn.contains(&u8::MAX),
        "the tag drew a still instead of the player's handle: {drawn:?}"
    );
}

#[test]
fn the_frame_on_screen_follows_the_playhead() {
    let mut harness = Harness::new();
    let drawn = harness.run(0.25);

    let last = *drawn.last().expect("a frame was drawn");
    assert_eq!(
        last, FRAMES[2],
        "0.25 s into a 3 x 100 ms clip is the third frame; drew {drawn:?}"
    );
}

#[test]
fn the_picture_follows_the_sink_and_not_the_frame_ticks() {
    let mut harness = Harness::new();
    // The sink is a quarter of a second in, and only one 1/60 s has gone by: the frame that is due is
    // the sound's choice, so the third one is on screen after a single tick.
    SINK.with(|slot| slot.set(Some(Duration::from_millis(250))));
    let drawn = harness.step();

    assert_eq!(
        drawn.last().copied(),
        Some(FRAMES[2]),
        "0.25 s of sound is the third of three 100 ms frames; drew {drawn:?}"
    );
}

#[test]
fn a_paused_clip_stops_asking_for_frames() {
    let mut harness = Harness::new();
    harness.run(0.05);
    player().pause();

    let drawn = harness.run(0.35);

    assert!(
        !drawn.contains(&FRAMES[2]),
        "a paused clip advances nothing; drew {drawn:?}"
    );
    assert!(
        !harness.engine.has_active_motion(),
        "a paused clip must let the loop idle"
    );
}

#[test]
fn playing_after_the_end_starts_over() {
    let mut harness = Harness::new();
    harness.run(0.4);
    assert!(player().ended());

    player().play();
    let drawn = harness.run(0.05);

    assert_eq!(
        *drawn.last().expect("a frame was drawn"),
        FRAMES[0],
        "a finished clip that is played again starts at its first frame"
    );
}
