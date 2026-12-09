// Responsibility: A leaf carries the paint bundle a box does, so `rounded`, `mask` and the rest are
// written on `<img>`/`<svg>`/`<vec>` exactly as on `<g>`.

//! A leaf has no surface of its own, but it does have a layer once it asks for one, and a layer
//! carries the same bundle a node's paint does. So the four things a leaf was missing — `rounded`,
//! `shape`, `clip`, `opacity` — are props, not a `<g>` the author has to wrap a picture in:
//!
//! ```ignore
//! <img src="./avatar.png" rounded=12 />          // the corners, cropped
//! <img src="./avatar.png" w=64 h=64 mask={…} />  // a mask, and the layer it runs on
//! ```
//!
//! Two mechanisms, one per half. `clip` is a field (`LeafProps::clip`) and `LeafBuilder::clip` writes
//! it; every *named paint prop* rides `LeafBuilder::prop`, which builds the prop's own value and
//! applies it to `LeafProps::paint` — the same marker and the same `apply_group`, so a leaf and a box
//! cannot disagree about what `rounded` means.

use riode_core::dsl::{IntoElement, LeafBuilder};
use riode_core::foundation::Mask;
use riode_core::scene::ImageSource;
use riode_elements::vector as vec;
use riode_primitives::primitives::MaskBox;
use riode_primitives::props::{mask, rounded};

fn picture() -> riode_elements::image::ImageElement {
    riode_elements::image::image(ImageSource::from_rgba8(1, 1, vec![0, 0, 0, 0]))
}

#[test]
fn a_rounded_image_carries_a_shape_and_a_layer() {
    let leaf = picture().prop::<rounded>(12.0).into_leaf();

    assert!(
        leaf.props.paint.shape.is_some(),
        "`rounded` wrote the leaf's shape slot"
    );
    assert!(
        leaf.props.has_layer,
        "and asked for the layer the shape runs on"
    );
}

#[test]
fn an_unpainted_leaf_asks_for_no_layer() {
    let leaf = picture().into_leaf();

    assert!(leaf.props.paint.shape.is_none());
    assert!(
        !leaf.props.has_layer,
        "a leaf that paints nothing pays for no layer"
    );
}

#[test]
fn a_mask_is_the_same_door() {
    let leaf = picture()
        .prop::<mask>(Mask::new(MaskBox::new(12.0)))
        .into_leaf();

    assert!(leaf.props.paint.mask.is_some());
    assert!(leaf.props.has_layer);
}

#[test]
fn a_vector_takes_the_same_prop() {
    let leaf = vec::build().d("M 0 0 L 10 0").prop::<rounded>(8.0).into_leaf();

    assert!(leaf.props.paint.shape.is_some());
}

/// The tag spelling, which is what an author writes: the gate this probe exists for.
#[test]
fn the_tag_spelling_is_the_same_value() {
    use riode_elements_macros::view;

    let element = view! { <vec rounded=8 d="M 0 0 L 10 0" /> };
    let _: riode_core::dsl::Element = element.into_element();
}

/// A prop the leaf builder owns keeps its own setter: `clip` is a field, not a stage.
#[test]
fn clip_is_not_a_paint_prop() {
    let leaf = picture().clip(true).into_leaf();

    assert!(leaf.props.clip);
    assert!(!leaf.props.has_layer, "a clip needs no layer of its own");
}
