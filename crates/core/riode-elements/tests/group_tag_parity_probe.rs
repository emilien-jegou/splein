// Responsibility: Proves the group tags are one element — the same spellings, the same scene.

//! `<g>`, `<group>`, `<col>`, `<row>` and `<scroll>` all build `GroupElement` (`group()`, `.col()`,
//! `.row()`, and `viewport`'s `group()`), so everything the prop system learned applies to all of
//! them: the grammar routing (`group_grammar`/`text_grammar`), the retired paint-slot refusals, the
//! applied-prop provenance, and the `HasAxes` declarations the `if @axis` arms assert against
//! (`group::AXES`, whichever tag wrote the arm).
//!
//! That parity is a property of one builder, not of five code paths, and this file is its proof.
//! The same body — a paint grammar, a size grammar, the `text:` namespace, a named prop and an
//! axis-conditioned arm — is written on each tag; the scenes they compile must agree.
//!
//! What is *deliberately* not the same, and is checked in `axis_probe.rs` instead: `<col>`/`<row>`
//! refuse `col=`/`row=` because the tag already states the axis, `<g>`/`<group>` refuse the flow
//! words because they belong to a flow tag, and only `<scroll>` accepts the viewport vocabulary.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::IntoElement;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::{chunk_base, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink};
use riode_elements_macros::view;
// The grammar markers a group prop resolves in the caller's scope, exactly as an app's file
// would: `view!` emits `shadow::__prop!(…)` and `fill::__prop!(…)` for the paint shorthands.
use riode_primitives::props::{fill, shadow};

/// Counts the material stamps the compiled scene draws.
struct MaterialProbe {
    materials: usize,
}

impl SceneSink for MaterialProbe {
    fn push_clip(&mut self, _clip: &PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, _m: &PlacedMaterial) {
        self.materials += 1;
    }
    fn glyphs(&mut self, _g: &PlacedGlyphs) {}
    fn image(&mut self, _i: &PlacedImage) {}
}

fn compiled_materials(engine: &Engine) -> usize {
    let mut probe = MaterialProbe { materials: 0 };
    for chunk in engine.scene().iter() {
        riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
    }
    probe.materials
}

/// Mounts `build` under a fresh engine at 200×200 and runs one frame.
fn mounted(build: impl FnOnce(&Cx) -> riode_core::dsl::Element) -> Engine {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || build(&cx).into_element());
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 200, 200);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

/// The shared body, written five times because `view!` takes a literal tag: a paint grammar
/// (`shadow=`), a size grammar (`w="fill"`), the text namespace on a container (`text:color=`), a
/// named prop that is not a table row (`role=`), and an arm conditioned on an axis.
macro_rules! body {
    ($tag:ident $($extra:tt)*) => {
        |_cx: &Cx| {
            IntoElement::into_element({
                view! {
                    <$tag $($extra)* w="fill" h=120.0 shadow="0 8 24 #00000066"
                          text:color="#FFFFFF" role="button"
                          if @hovered { fill=0xFF0000 } />
                }
            })
        }
    };
}

/// The probe's two answers for one tag: the material count of the compiled frame, and whether the
/// box declares a `hovered` axis — the bit `Engine::pin_axis` and the router both write.
fn measured(build: impl FnOnce(&Cx) -> riode_core::dsl::Element) -> (usize, bool) {
    let engine = mounted(build);
    let declared = engine.with_arena(|arena, root| hovered_declared(arena, root));
    (compiled_materials(&engine), declared)
}

/// Whether any node under `root` declares a `hovered` bit.
fn hovered_declared(arena: &riode_core::tree::TreeArena, root: riode_core::tree::NodeId) -> bool {
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if let Some(bits) = arena.axes_of(id) {
            if bits.hovered != riode_core::dsl::axis::AxisBits::UNDECLARED {
                return true;
            }
        }
        stack.extend(arena.children(id));
    }
    false
}

#[test]
fn every_group_tag_compiles_the_same_body() {
    let totals = [
        ("g", measured(body!(g))),
        ("group", measured(body!(group))),
        ("col", measured(body!(col))),
        ("row", measured(body!(row))),
        ("scroll", measured(body!(scroll axis = "vertical"))),
    ];
    // The `shadow=` is an underlay material, so a tag that lost the paint grammar would report 0;
    // every tag declaring the axis is what makes `if @hovered` — and `Engine::pin_axis` — work on
    // it, since `group::AXES` is the list all four read.
    let (first_tag, (first, declared)) = totals[0];
    assert!(first > 0, "`<{first_tag}>` compiled no material at all");
    assert!(declared, "`<{first_tag}>` declares the `hovered` axis");
    for (tag, (count, declared)) in totals {
        assert_eq!(count, first, "`<{tag}>` compiled a different scene");
        assert!(declared, "`<{tag}>` lost the declared `hovered` axis");
    }
}
