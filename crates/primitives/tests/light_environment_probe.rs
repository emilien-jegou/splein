// Responsibility: End-to-end proof that a declared `LIGHT` reaches the shadow a subtree paints.
//
// `27LightEnvironment.mdx` promised "one declaration feeds every glass surface in the subtree" while
// nothing consumed a declared environment: every elevation shadow resolved against
// `LightEnvironment::DEFAULT` inside the uniform writer, so a scene with two lighting moods was
// unexpressible. Now the shadow's offset is resolved where a context prop is resolved — during the
// node's own evaluation — and baked into the value.
//
// What this pins is the whole chain: a provider declares a light, the group under it writes a
// shadow, and the lanes that shadow contributes carry the declared direction instead of the default
// one. It reads the *scene's* paint, not the value the test built, so a resolver that silently
// dropped the declaration would fail here.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::{Chain, Geo, LayerPaint};
use riode_core::reactive::context::Data;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::{chunk_base, lower_chunk, PlacedMaterial, SceneSink};
use riode_primitives::group::group;
use riode_primitives::foundation::{LightEnvironment, LIGHT};
use riode_primitives::props::shadow;
use riode_primitives::Shadow;

/// Collects the paint of every surface the scene draws.
#[derive(Default)]
struct Surfaces {
    paints: Vec<LayerPaint>,
}

impl SceneSink for Surfaces {
    fn material(&mut self, placed: &PlacedMaterial<'_>) {
        self.paints.push(placed.paint.clone());
    }
}

/// The lanes every pass of the surface chain writes, in chain order.
///
/// The shadow's parameter block is the only one that carries a resolved offset, so reading it back
/// is what "the declaration arrived" means: a pass that never saw the light writes the default
/// direction instead.
fn lanes_of(paint: &LayerPaint) -> Vec<f32> {
    let geo = Geo::new(64.0, 64.0, [6.0; 4], 0.0);
    let mut lanes = Vec::new();
    // A shadow lands in the `underlay` slot, not `surface`: it is painted behind the box's own
    // content. Every chain a box carries is read, so the probe follows the slot rather than assuming one.
    for pass in paint
        .underlay
        .iter()
        .chain(paint.surface.iter())
        .flat_map(Chain::passes)
    {
        let mut own = vec![0.0; pass.param_lanes()];
        pass.params(&geo, &mut own);
        lanes.extend(own);
    }
    lanes
}

/// A box carrying an elevation shadow, under an optional declared light.
fn surfaces_of(declared: Option<LightEnvironment>) -> Vec<f32> {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let elevation = 8.0_f32;
    let root: Element = cx.enter_keyed("root", || {
        let card = || {
            group()
                .prop::<shadow>(Shadow::elevation(elevation))
                .w(64.0)
                .h(64.0)
        };
        match declared {
            Some(env) => group()
                .col()
                .child(
                    group()
                        .provider(Data::live(cx.signal(env)))
                        .child(card()),
                )
                .into_element(),
            None => group().col().child(card()).into_element(),
        }
    });
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 64, 64);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();

    let mut sink = Surfaces::default();
    for chunk in engine.scene().iter() {
        lower_chunk(&chunk.commands, &chunk_base(chunk), &mut sink);
    }
    sink.paints.first().map_or_else(Vec::new, lanes_of)
}

/// The resolved offset the shadow's first layer writes.
///
/// The block is `colour(4) spread/layers/inset/shape(4) corners(4)`, then eight lanes per layer —
/// offset, softness, extent, opacity — so the first layer's direction is lanes 12 and 13. Read out
/// of the pass's own `params`, which is the writer the uniform block is built from.
fn offset_of(lanes: &[f32]) -> (f32, f32) {
    assert!(
        lanes.len() >= 14,
        "a shadow writes its first layer's offset: got {} lanes",
        lanes.len()
    );
    (lanes[12], lanes[13])
}

#[test]
fn a_declared_light_reaches_the_shadow_a_subtree_paints() {
    let declared = LightEnvironment::from_angles(0.0, 0.0);
    let lanes = surfaces_of(Some(declared));
    let (x, y) = offset_of(&lanes);
    let (want_x, want_y) = declared.offset_for(8.0);
    assert!(
        (x - want_x).abs() < 0.01 && (y - want_y).abs() < 0.01,
        "the declared light reaches the lane: wrote ({x}, {y}), want ({want_x}, {want_y})"
    );
}

#[test]
fn an_undeclared_light_is_the_default_direction() {
    let lanes = surfaces_of(None);
    let (x, y) = offset_of(&lanes);
    let (want_x, want_y) = LightEnvironment::DEFAULT.offset_for(8.0);
    assert!(
        (x - want_x).abs() < 0.01 && (y - want_y).abs() < 0.01,
        "nothing declared means the default direction: wrote ({x}, {y}), want ({want_x}, {want_y})"
    );
}
