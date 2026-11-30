// Responsibility: End-to-end proof that a leaf's `clip` and its paint bundle reach the scene.

//! A leaf had no `clip` and no paint, so a round or faded avatar meant wrapping the picture in a
//! `<g>`: one box and one layer per image. Both now travel on the leaf's own node, and both are the
//! kind of field that can be written and read by nothing — so this compiles the scene and counts
//! what the engine was told: a clipped leaf pushes a clip, a leaf with a paint bundle opens a layer
//! (its chains have no surface to run on otherwise), and a plain leaf does neither.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::leaf::LeafBuilder;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Chain, Color, LayerPaint, Mask, Size, Solid};
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::image::ImageSource;
use riode_core::scene::{SceneSink, chunk_base, lower_chunk};
use riode_elements::group::group;
use riode_elements::image::image;

/// The framing a compiled leaf asks for: clips pushed, and whether a layer opened.
#[derive(Default)]
struct Frames {
    clips: usize,
    layers: usize,
}

impl SceneSink for Frames {
    fn push_clip(&mut self, _clip: &riode_core::scene::PlacedClip) {
        self.clips += 1;
    }
    fn begin_layer(&mut self, _layer: &riode_core::scene::PlacedLayer) {
        self.layers += 1;
    }
}

fn frames(configure: impl FnOnce(riode_elements::image::ImageElement) -> riode_elements::image::ImageElement) -> Frames {
    let source = ImageSource::from_rgba8(4, 4, [255u8, 0, 0, 255].repeat(4 * 4));
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        let mut leaf = image(source).fit(riode_core::foundation::ImageFit::Fill);
        leaf.props.width = Some(Size::Fixed(36.0).into());
        leaf.props.height = Some(Size::Fixed(36.0).into());
        group()
            .col()
            .w(Size::Fixed(64.0))
            .h(Size::Fixed(64.0))
            .child(configure(leaf).into_element())
            .into_element()
    });
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 64, 64);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let mut sink = Frames::default();
    for chunk in engine.scene().chunks.iter() {
        lower_chunk(&chunk.commands, &chunk_base(chunk), &mut sink);
    }
    sink
}

#[test]
fn a_clipped_leaf_pushes_the_clip_the_group_path_pushes() {
    let plain = frames(|leaf| leaf);
    let clipped = frames(|leaf| leaf.clip(true));
    assert_eq!(
        plain.clips, 0,
        "an unclipped leaf asks for no clip, so the count below is the leaf's own"
    );
    assert_eq!(
        clipped.clips, 1,
        "`<img clip>` has to cut at the leaf's box, or a cover-scaled picture bleeds out of it"
    );
}

/// A mask has no surface to run on — a leaf paints content, not a background — so asking for one
/// also asks for the layer whose composite it cuts. Without that coupling the coverage would be
/// evaluated in a group that is never drawn.
#[test]
fn a_masked_leaf_opens_the_layer_its_coverage_runs_in() {
    let plain = frames(|leaf| leaf);
    let masked = frames(|leaf| leaf.mask(Mask::new(Solid::new(Color::rgba(1.0, 1.0, 1.0, 0.5)))));
    assert_eq!(plain.layers, 0, "a plain image stamps no layer");
    assert_eq!(
        masked.layers, 1,
        "the mask cuts the layer's content, so the layer has to exist"
    );
}

#[test]
fn a_paint_bundle_opens_a_layer_and_lands_its_chain() {
    let plain = frames(|leaf| leaf);
    let faded = frames(|leaf| {
        leaf.paint(LayerPaint {
            composite: Some(Chain::from(Solid::new(Color::rgba(1.0, 1.0, 1.0, 0.5)))),
            ..LayerPaint::default()
        })
    });
    assert_eq!(plain.layers, 0, "a plain image stamps no layer");
    assert_eq!(
        faded.layers, 1,
        "an opacity chain runs on the composite of a layer, and a leaf has none of its own"
    );
}
