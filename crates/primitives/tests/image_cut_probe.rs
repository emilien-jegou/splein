// Responsibility: End-to-end proof that the shape an image names cuts the image's own pixels.

//! An image is replaced content: it has no paint of its own to shape, and the engine draws it as
//! one textured quad. So `rounded=` on a picture is a *cut* of that quad, resolved out of the
//! node's shape and carried to the scene as [`ImageCut`] — a box, four corner radii and a
//! superellipse exponent, which is everything the five shape constructors resolve to.
//!
//! Three links can each drop it silently: the prop writing the leaf's shape slot, the leaf
//! resolving a cut out of that slot, and the scene command carrying it. Here the scene is
//! compiled through the real engine and the `PlacedImage` it emits is read back, so a cut that
//! never arrives is a failing test rather than a square picture nobody notices.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::{IntoElement, PrimitiveBuilder};
use riode_core::foundation::{ImageCut, ImageFit, ResolvedRect, Size};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::chunk_base;
use riode_core::scene::image::ImageSource;
use riode_core::scene::{lower_chunk, SceneSink};
use riode_primitives::group::group;
use riode_primitives::image::image;
use riode_primitives::props::{rounded, squircle, superellipse};

/// Every cut the compiled scene will paint an image with.
struct Cuts(Vec<Option<ImageCut>>);

impl SceneSink for Cuts {
    fn push_clip(&mut self, _c: &riode_core::scene::PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, _m: &riode_core::scene::PlacedMaterial) {}
    fn glyphs(&mut self, _g: &riode_core::scene::PlacedGlyphs) {}
    fn image(&mut self, i: &riode_core::scene::PlacedImage) {
        self.0.push(i.cut);
    }
}

/// The cut of one image, `24x24` in a `64x64` box, with `paint` shaping the leaf.
fn cut_of(
    paint: impl FnOnce(riode_primitives::image::ImageElement) -> riode_primitives::image::ImageElement,
) -> Option<ImageCut> {
    // A landscape source in a square box: `cover` paints wider than the node, so a cut taken from
    // the painted rect instead of the box would say `64x38` and this would see it.
    let source = ImageSource::from_rgba8(40, 20, [255u8; 40 * 20 * 4].to_vec());
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        let mut leaf = image(source).fit(ImageFit::Cover);
        leaf.props.width = Some(Size::Fixed(24.0).into());
        leaf.props.height = Some(Size::Fixed(24.0).into());
        group()
            .col()
            .w(Size::Fixed(64.0))
            .h(Size::Fixed(64.0))
            .child(paint(leaf).into_element())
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
    let mut sink = Cuts(Vec::new());
    for chunk in engine.scene().iter() {
        lower_chunk(&chunk.commands, &chunk_base(chunk), &mut sink);
    }
    assert_eq!(sink.0.len(), 1, "one image, one stamp");
    sink.0[0]
}

#[test]
fn an_unshaped_image_is_not_cut() {
    assert_eq!(
        cut_of(|leaf| leaf),
        None,
        "a cut that cuts nothing is a quad's worth of arithmetic for nothing"
    );
}

#[test]
fn rounded_carries_four_circular_corners() {
    let cut = cut_of(|leaf| leaf.prop::<rounded>(12.0)).expect("`rounded` cuts the quad");
    assert_eq!(cut.corners, [12.0; 4]);
    assert_eq!(
        cut.exponent, 2.0,
        "a rounded rect is the exponent-2 squircle"
    );
}

#[test]
fn squircle_carries_its_exponent_which_is_what_tells_the_two_apart() {
    let cut = cut_of(|leaf| leaf.prop::<squircle>(12.0)).expect("`squircle` cuts the quad");
    assert_eq!(cut.corners, [12.0; 4]);
    assert_eq!(
        cut.exponent, 4.0,
        "the exponent is the whole difference between this and `rounded`, and the scene around \
         it is identical — so nothing but this number can report it"
    );
}

#[test]
fn a_named_exponent_arrives() {
    let cut = cut_of(|leaf| leaf.prop::<superellipse>((10.0, 3.2))).expect("`superellipse` cuts");
    assert_eq!(cut.corners, [10.0; 4]);
    assert_eq!(cut.exponent, 3.2);
}

#[test]
fn the_cut_is_stated_against_the_node_box_not_the_painted_rect() {
    let cut = cut_of(|leaf| leaf.prop::<rounded>(6.0)).expect("`rounded` cuts the quad");
    assert_eq!(
        cut.box_rect,
        ResolvedRect::builder()
            .x(0.0)
            .y(0.0)
            .width(24.0)
            .height(24.0)
            .build(),
        "`cover` paints wider than the box; the corners belong to the box"
    );
}
