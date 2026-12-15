// Responsibility: End-to-end proof that `visible={false}` stops the paint and keeps the slot.

//! The whole of T1.9 is one bool and one guard, and both failure modes are invisible: a `visible`
//! that still paints looks like a prop that does nothing, and one that also collapses the box looks
//! like the old behaviour. So the column is laid out for real and both facts are measured: the
//! picture stamps nothing when hidden, and the marker under it does not move — the 40-px slot is
//! still there, reserved and empty.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::element_ref::ElementRef;
use riode_core::dsl::primitive::PrimitiveBuilder;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{ImageFit, Size};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::image::ImageSource;
use riode_core::scene::{chunk_base, lower_chunk, SceneSink};
use riode_primitives::group::group;
use riode_primitives::image::image;

/// Every image stamp the compiled scene will paint.
struct Images(usize);

impl SceneSink for Images {
    fn push_clip(&mut self, _c: &riode_core::scene::PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, _m: &riode_core::scene::PlacedMaterial) {}
    fn glyphs(&mut self, _g: &riode_core::scene::PlacedGlyphs) {}
    fn image(&mut self, _i: &riode_core::scene::PlacedImage) {
        self.0 += 1;
    }
}

/// A 200×120 column: a 40-px picture, then a 20-px marker under it.
fn column(hidden: bool) -> (usize, f32) {
    let source = ImageSource::from_rgba8(4, 4, [200u8, 40, 40, 255].repeat(4 * 4));
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let marker = ElementRef::new(Rc::clone(&runtime));
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        let mut picture = image(source).fit(ImageFit::Fill).visible(!hidden);
        picture.props.width = Some(Size::Fixed(40.0).into());
        picture.props.height = Some(Size::Fixed(40.0).into());
        group()
            .col()
            .w(Size::Fixed(200.0))
            .h(Size::Fixed(120.0))
            .child(picture.into_element())
            .child(
                group()
                    .w(Size::Fixed(20.0))
                    .h(Size::Fixed(20.0))
                    .bind_ref(marker.clone())
                    .into_element(),
            )
            .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(120)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let mut sink = Images(0);
    for chunk in engine.scene().iter() {
        lower_chunk(&chunk.commands, &chunk_base(chunk), &mut sink);
    }
    let y = marker.rect().expect("the marker was laid out").y;
    (sink.0, y)
}

#[test]
fn an_invisible_leaf_paints_nothing_and_keeps_its_slot() {
    let (visible_stamps, visible_y) = column(false);
    let (hidden_stamps, hidden_y) = column(true);
    assert_eq!(visible_stamps, 1, "the control has to paint the picture");
    assert_eq!(
        hidden_stamps, 0,
        "`visible=false` has to reach the paint walk, or the prop does nothing"
    );
    assert_eq!(
        hidden_y, visible_y,
        "and it must not move anything: the 40-px slot stays reserved, empty"
    );
    assert!(
        visible_y >= 40.0,
        "the marker sits below the picture, so the slot was real to begin with"
    );
}
