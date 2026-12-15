// Responsibility: End-to-end proof that `tint=` reaches the scene command the engine draws with.

//! A tint has three links — the element field, `ImageConfig::paint`, and the vertex colour the
//! engine writes — and the middle one is invisible: a paint that dropped the tint would draw the
//! image exactly as it is, which looks like a working icon and a broken theme. So the scene is
//! compiled through the real engine and the `PlacedImage` it emits is read back: the tint under
//! test must arrive, and an untinted image must arrive white, which is the identity the vertex
//! slot multiplies by.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Color, Size};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::chunk_base;
use riode_core::scene::image::ImageSource;
use riode_core::scene::{lower_chunk, SceneSink};
use riode_primitives::group::group;
use riode_primitives::image::image;

/// The tints of every image stamp the compiled scene will paint.
struct Images(Vec<Color>);

impl SceneSink for Images {
    fn push_clip(&mut self, _c: &riode_core::scene::PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, _m: &riode_core::scene::PlacedMaterial) {}
    fn glyphs(&mut self, _g: &riode_core::scene::PlacedGlyphs) {}
    fn image(&mut self, i: &riode_core::scene::PlacedImage) {
        self.0.push(i.tint);
    }
}

fn stamps(tint: Option<Color>) -> Vec<Color> {
    let source = ImageSource::from_rgba8(4, 4, [255u8, 255, 255, 255].repeat(4 * 4));
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        let mut leaf = image(source).fit(riode_core::foundation::ImageFit::Fill);
        if let Some(tint) = tint {
            leaf = leaf.tint(tint);
        }
        // An image with no size measures to nothing and paints nothing.
        leaf.props.width = Some(Size::Fixed(24.0).into());
        leaf.props.height = Some(Size::Fixed(24.0).into());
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
    let mut sink = Images(Vec::new());
    for chunk in engine.scene().iter() {
        lower_chunk(&chunk.commands, &chunk_base(chunk), &mut sink);
    }
    sink.0
}

#[test]
fn a_named_tint_reaches_the_command() {
    let tints = stamps(Some(Color::hex(0x9CA3AF)));
    assert_eq!(
        tints,
        vec![Color::hex(0x9CA3AF)],
        "the tint has to reach the draw, or the icon keeps its own colours"
    );
}

#[test]
fn an_untinted_image_draws_white_which_is_the_identity() {
    assert_eq!(
        stamps(None),
        vec![Color::WHITE],
        "the vertex slot multiplies the sample, so `none` has to be white"
    );
}
