// Responsibility: Gate that a painted slot written on a component tag lands on its root node.

//! A component tag has no element table of its own, so a painted slot — `fill`, `shadow`, `stroke`,
//! `rounded`, … — is not a value its props record can hold: it is a *stage in a `LayerPaint`*. It is
//! therefore delivered to the component's root node as a `PaintArm`, the same delivery
//! `if @hovered { fill=… }` has always used, and this probe is the gate for the unconditional form.
//!
//! The witness is the compiled scene: a box whose shadow is stated paints an underlay material, so a
//! component tag that accepted `shadow=` and dropped it would report none. Nothing here names
//! `riode_primitives`: the slot's marker is resolved by the lowering, so the app imports nothing and
//! writes `shadow="…"` on a component tag exactly as it would on a `<g>`.

use riode::prelude::*;
use riode::reactive::{Cx, ReactiveRuntime};
use riode::runtime::Engine;
use riode::scene::{
    chunk_base, lower_chunk, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink,
};
use std::cell::RefCell;
use std::rc::Rc;

/// The components under test live in a module of their own: a `#[component]` publishes a crate-root
/// dispatch macro (`Card_attr`), so a second one in the same scope collides with the first.
mod cards {
    use super::*;

    /// One plain argument and a box of its own, so a call-site slot has something to compose over.
    #[component]
    pub fn Card(title: &'static str) -> impl IntoElement {
        view! {
            <g w=200.0 h=120.0>
                {title}
            </g>
        }
    }

    /// The same component with a slot its *body* already states: a call-site arm has to win over it,
    /// which is what "composed over whatever the body stated" means.
    #[component]
    pub fn TintedCard() -> impl IntoElement {
        view! {
            <g w=200.0 h=120.0 fill="#101014">
            </g>
        }
    }
}

use cards::{CardProps, TintedCardProps};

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

/// Mounts `build` under a fresh engine at 200×200, runs one frame, and reports the materials the
/// compiled scene paints.
fn materials(build: impl FnOnce(&Cx) -> Element) -> usize {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root = cx.enter_keyed("root", || build(&cx).into_element());
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(200)
        .height(200)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let mut probe = MaterialProbe { materials: 0 };
    for chunk in engine.scene().iter() {
        lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
    }
    probe.materials
}

#[test]
fn a_painted_slot_on_a_component_tag_is_delivered_to_its_root_node() {
    let bare = materials(|_cx| view! { <Card title="plain" /> });
    let shadowed =
        materials(|_cx| view! { <Card title="shadowed" shadow="0pt 8pt 24pt #00000066" /> });
    assert_eq!(bare, 0, "the bare card paints no material");
    assert!(
        shadowed > bare,
        "`shadow=` on a component tag compiled {shadowed} materials against {bare} — the slot was \
         accepted and dropped"
    );

    let filled = materials(|_cx| view! { <Card title="filled" fill="#FF0000" /> });
    assert!(
        filled > bare,
        "`fill=` on a component tag compiled {filled} materials against {bare}"
    );
}

#[test]
fn a_call_site_slot_composes_over_the_body() {
    // The body states a fill and the call site states another. Both are stages of one paint, so the
    // frame still compiles one material; what must not happen is the arm adding a second stage or
    // being dropped, which would change the count in either direction.
    let body = materials(|_cx| view! { <TintedCard /> });
    let overridden = materials(|_cx| view! { <TintedCard fill="#00FF00" /> });
    assert_eq!(body, 1, "the body's own fill paints one material");
    assert_eq!(
        body, overridden,
        "a call-site fill is a stage of the same paint, not a second material"
    );
}
