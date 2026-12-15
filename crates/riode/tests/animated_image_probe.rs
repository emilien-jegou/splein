// Responsibility: Gate that an animated picture advances on screen — one handle, a new frame per tick, and a repaint that shows it.

//! `missing-features.md` files animated images at High, and the honest reason is not decoding: it is
//! that a picture used to be *bytes*, so a new frame was a new texture and a fresh CPU mip chain.
//! `SceneImage` fixed the identity half. What this file pins is the half that can still be wrong with
//! a perfect handle — the frame is written but the box keeps drawing the first one, because nothing
//! dirtied the tree and the chunk cache replayed its finished ops.
//!
//! So the witness is not the handle's own bytes (those are right either way). It is the *scene*: a
//! `#[component]` reads the player, the engine runs real frames, and each frame's drawn pixels are
//! read back through `SceneSink::scene_image`. If the rebuild does not happen, every frame reports
//! frame zero and that is exactly the bug this gate exists to catch.
//!
//! Written from outside the crates, deliberately: the surface under test is `riode::prelude::*`.

use std::cell::RefCell;
use std::rc::Rc;

use riode::prelude::*;
use riode::reactive::{Cx, ReactiveRuntime};
use riode::runtime::Engine;
use riode::scene::image::ImageSource;
use riode::scene::{
    chunk_base, lower_chunk, PlacedClip, PlacedGlyphs, PlacedMaterial, PlacedSceneImage, SceneSink,
};

thread_local! {
    /// The probe's grip on the player: `use_animation` returns to the view, not to the test.
    static PLAYER: RefCell<Option<AnimatedImage>> = const { RefCell::new(None) };
}

/// The red channel of each frame, so a probe can say *which* frame it saw.
const FRAMES: [u8; 3] = [10, 120, 230];

/// `FRAMES.len()` frames of one tenth of a second each, one flat colour apiece.
fn frames() -> Animation {
    Animation::new(FRAMES.map(|red| {
        Frame::new(
            ImageSource::from_rgba8(4, 4, [red, 0, 0, 255].repeat(16)),
            std::time::Duration::from_millis(100),
        )
    }))
}

/// The view under test, in a module of its own: a `#[component]` publishes a dispatch macro named
/// after the function, so a second one in the same scope would collide with it.
mod sticker {
    use super::*;

    /// One animated image, `16x16`, playing its three frames.
    #[component]
    pub fn Sticker() -> impl IntoElement {
        let player = use_animation(frames());
        PLAYER.with(|slot| *slot.borrow_mut() = Some(player.clone()));
        view! {
            <col w=16.0 h=16.0>
                <image src={player.image()} w=16.0 h=16.0 fit="fill" />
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
    fn image(&mut self, _i: &riode::scene::PlacedImage) {
        self.0.push(0);
    }
    fn scene_image(&mut self, drawn: &PlacedSceneImage<'_>) {
        let frame = drawn.image.frame();
        self.0.push(frame.data.first().copied().unwrap_or(0));
    }
}

/// One engine running the sticker, with the frames it has drawn appended as they are asked for.
struct Harness {
    engine: Engine,
    _runtime: Rc<RefCell<ReactiveRuntime>>,
}

impl Harness {
    fn new() -> Self {
        let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
        runtime.borrow_mut().begin_build_window();
        let cx = Cx::new(Rc::clone(&runtime));
        let root = cx.enter_keyed("root", || sticker::Sticker().into_element());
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

    /// Steps until `seconds` of animation have passed, collecting the frames drawn.
    fn run(&mut self, seconds: f32) -> Vec<u8> {
        let steps = (seconds * 60.0).round() as usize;
        (0..steps).flat_map(|_| self.step()).collect()
    }
}

fn player() -> AnimatedImage {
    PLAYER.with(|slot| slot.borrow().clone().expect("the view ran"))
}

#[test]
fn the_first_frame_is_on_screen_before_anything_ticks() {
    let harness = Harness::new();
    assert_eq!(
        harness.engine.scene().iter().count() > 0,
        true,
        "the sticker draws at all"
    );
    assert_eq!(player().frame_index(), 0);
}

#[test]
fn a_new_frame_reaches_the_scene() {
    let mut harness = Harness::new();
    let drawn = harness.run(0.35);
    let seen: Vec<u8> = FRAMES
        .iter()
        .copied()
        .filter(|want| drawn.contains(want))
        .collect();
    assert!(
        seen.len() >= 2,
        "0.35 s of a 3 × 100 ms animation draws more than one frame; saw {drawn:?}"
    );
    assert!(
        !drawn.contains(&0),
        "the scene drew a still-snapshot instead of the handle: {drawn:?}"
    );
}

#[test]
fn the_frame_shown_follows_the_playhead() {
    let mut harness = Harness::new();
    // Two thirds of a pass: the third frame is due.
    let drawn = harness.run(0.25);
    let last = *drawn.last().expect("a frame was drawn");
    assert_eq!(
        last, FRAMES[2],
        "0.25 s into a 3 × 100 ms list is the third frame; drew {drawn:?}"
    );
}

#[test]
fn pausing_stops_the_frames_and_stops_asking_for_them() {
    let mut harness = Harness::new();
    player().pause();
    let drawn = harness.run(0.35);
    let distinct: Vec<u8> = drawn
        .iter()
        .copied()
        .filter(|red| *red == FRAMES[1] || *red == FRAMES[2])
        .collect();
    assert!(
        distinct.is_empty(),
        "a paused player advances nothing; drew {drawn:?}"
    );
    assert!(
        !harness.engine.has_active_motion(),
        "a paused animation must let the loop idle"
    );
}

#[test]
fn resuming_starts_from_where_it_stopped() {
    let mut harness = Harness::new();
    let player = player();
    harness.run(0.05);
    player.pause();
    assert_eq!(player.frame_index(), 0, "paused inside the first frame");
    harness.run(0.5);
    assert_eq!(
        player.frame_index(),
        0,
        "a paused player holds its frame however long it rests"
    );
    player.play();
    harness.run(0.1);
    assert_eq!(
        player.frame_index(),
        1,
        "playback continues from the paused playhead rather than restarting"
    );
}

#[test]
fn seeking_shows_the_frame_due_there_without_waiting_a_tick() {
    let harness = Harness::new();
    let player = player();
    player.seek(0.21);
    assert_eq!(player.frame_index(), 2);
    let mut harness = harness;
    assert_eq!(
        harness.step(),
        vec![FRAMES[2]],
        "the seek wrote the frame, and the next scene draws it"
    );
}
