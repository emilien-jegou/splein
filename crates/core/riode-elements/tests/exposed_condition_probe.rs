// Responsibility: proof that an `if @name` arm whose exposed attribute is a *signal* re-resolves
// per frame — the value is read when the arm is evaluated, not polled once at build time.

//! `dsl-plan.md` §8 claimed exposed-attribute arms ride the `PropsWhen` bag and re-resolve per
//! frame. Only *named-prop* arms were pinned (`component_axes_probe.rs`), so this probe names the
//! other half: a plain `<g>` exposes `@hot` from a signal, the arm tests it, and flipping the
//! signal flips the paint with no rebuild.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::{Element, IntoElement};
use riode_core::reactive::{Cx, ReactiveRuntime, Signal};
use riode_core::runtime::Engine;
use riode_core::scene::{chunk_base, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink};
use riode_elements_macros::view;
use riode_primitives::props::fill;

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
    for chunk in &engine.scene().chunks {
        riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
    }
    probe.materials
}

/// A group that paints only while the signal behind its exposed attribute says so.
#[test]
fn an_exposed_attribute_arm_re_resolves_when_its_signal_flips() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let hot: Signal<bool> = Signal::new(Rc::clone(&runtime), false);
    let exposed = hot.clone();

    let element: Element = cx.enter_keyed("probe", || {
        view! {
            <g @hot={exposed} w=40.0 h=40.0 if @hot { fill=0xFF0000 }></g>
        }
        .into_element()
    });

    let mut engine = Engine::with_runtime(Rc::clone(&runtime), element, 100, 100);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        compiled_materials(&engine),
        0,
        "the arm is inactive while the exposed signal is false"
    );

    hot.set(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        compiled_materials(&engine),
        1,
        "the arm re-resolved from the signal, without a rebuild"
    );

    hot.set(false);
    engine.advance(1.0 / 60.0);
    engine.frame();
    assert_eq!(
        compiled_materials(&engine),
        0,
        "and it withdraws again when the signal says so"
    );
}
