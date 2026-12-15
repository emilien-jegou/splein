// Responsibility: End-to-end proof that an image over a live handle reaches the scene as a handle, not a snapshot.

//! `ImageData` has two identities and the scene has two commands. The whole point of a live handle
//! is that the renderer keeps one texture for its life; if the leaf downgraded it to a still — by
//! snapshotting the frame on the way to the scene — every frame would be a new upload and nothing
//! would look wrong in a single-frame test. So this probe reads the *kind* of command back, which
//! is the one thing the default `SceneSink::scene_image` (it snapshots) cannot tell you.
//!
//! The second link is the leaf's own sizing: a handle has no pixels before its first frame, and a
//! leaf that pinned a zero size would give the first frame nowhere to land.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Size, Sizing};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::image::ImageSource;
use riode_core::scene::scene_image::SceneImage;
use riode_core::scene::{chunk_base, lower_chunk, SceneSink};
use riode_primitives::group::group;
use riode_primitives::image::{image, ImageElement};

/// How many stamps arrived, and how many of them were live handles.
#[derive(Default)]
struct Stamps {
    still: usize,
    live: usize,
}

impl SceneSink for Stamps {
    fn push_clip(&mut self, _c: &riode_core::scene::PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, _m: &riode_core::scene::PlacedMaterial) {}
    fn glyphs(&mut self, _g: &riode_core::scene::PlacedGlyphs) {}
    fn image(&mut self, _i: &riode_core::scene::PlacedImage) {
        self.still += 1;
    }
    fn scene_image(&mut self, _s: &riode_core::scene::PlacedSceneImage) {
        self.live += 1;
    }
}

/// Paint one image leaf in a `64x64` box and report what reached the scene.
fn stamps_of(leaf: ImageElement) -> Stamps {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        group()
            .col()
            .w(Size::Fixed(64.0))
            .h(Size::Fixed(64.0))
            .child(leaf.into_element())
            .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(64)
        .height(64)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let mut sink = Stamps::default();
    for chunk in engine.scene().iter() {
        lower_chunk(&chunk.commands, &chunk_base(chunk), &mut sink);
    }
    sink
}

#[test]
fn a_handle_is_drawn_as_a_handle() {
    let handle = SceneImage::new();
    handle.write(ImageSource::from_rgba8(8, 8, [255u8; 8 * 8 * 4].to_vec()));
    let stamps = stamps_of(image(handle));
    assert_eq!(stamps.live, 1, "a live handle is one handle stamp");
    assert_eq!(
        stamps.still, 0,
        "snapshotting it here would upload a new texture every frame and look identical in a still"
    );
}

#[test]
fn a_still_is_still_a_still() {
    let source = ImageSource::from_rgba8(8, 8, [255u8; 8 * 8 * 4].to_vec());
    let stamps = stamps_of(image(source));
    assert_eq!(stamps.still, 1, "bytes keep the path they had");
    assert_eq!(stamps.live, 0);
}

/// A leaf over an unwritten handle keeps the size its author stated, rather than freezing at zero.
#[test]
fn an_unwritten_handle_is_not_pinned_to_zero() {
    let mut leaf = image(SceneImage::new());
    leaf.props.width = Some(Size::Fixed(120.0).into());
    let leaf = leaf.into_leaf();
    assert_eq!(
        leaf.props.width,
        Some(Size::Fixed(120.0).into()),
        "the contract is unwritten-handle: authored size, not zero"
    );
    assert!(
        leaf.props.height.is_none(),
        "a handle with no pixels must not state the other axis either"
    );
}

/// A still keeps the behaviour it already had: its pixels are its intrinsic size.
#[test]
fn a_still_still_states_its_pixels() {
    let source = ImageSource::from_rgba8(40, 20, [255u8; 40 * 20 * 4].to_vec());
    let leaf = image(source).into_leaf();
    let (w, h): (Sizing, Sizing) = (Size::Fixed(40.0).into(), Size::Fixed(20.0).into());
    assert_eq!(leaf.props.width, Some(w));
    assert_eq!(leaf.props.height, Some(h));
}
