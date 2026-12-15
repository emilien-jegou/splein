// Responsibility: End-to-end proof of the `glyph-shadow=` prop — the shared
// shadow grammar reaches the glyph draw call as a resolved payload (T1.18).

//! The plan's Hero example, laid out for real: `glyph-shadow=` takes the same
//! string `shadow=` takes on a box, the literal parses at macro expansion, and
//! the lowered `PlacedGlyphs` carries the resolved layers the engine paints
//! under the sharp run. A run without the prop carries no shadow payload.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::Size;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::glyph_shadow::GlyphShadow;
use riode_core::scene::{
    chunk_base, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink,
};
use riode_primitives::group::group;
use riode_primitives::text::build;
use riode_primitives_macros::view;

/// Captures the shadow payload of every glyph stamp the scene paints.
#[derive(Default)]
struct ShadowProbe {
    shadows: Vec<Option<GlyphShadow>>,
}

impl SceneSink for ShadowProbe {
    fn push_clip(&mut self, _c: &PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, _m: &PlacedMaterial) {}
    fn glyphs(&mut self, g: &PlacedGlyphs) {
        self.shadows.push(g.shadow.map(|s| (**s).clone()));
    }
    fn image(&mut self, _i: &PlacedImage) {}
}

fn compiled(paragraph: Element) -> ShadowProbe {
    riode_primitives::text::load_font(riode_primitives::text::DEFAULT_FONT);
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    runtime.borrow_mut().begin_build_window();
    let cx = Cx::new(Rc::clone(&runtime));
    let root: Element = cx.enter_keyed("root", || {
        group()
            .w(Size::Fixed(300.0))
            .h(Size::Fixed(60.0))
            .child(paragraph)
            .into_element()
    });
    let mut engine = Engine::with_runtime()
        .runtime(Rc::clone(&runtime))
        .root(root)
        .width(300)
        .height(60)
        .call();
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let mut probe = ShadowProbe::default();
    for chunk in engine.scene().iter() {
        riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
    }
    probe
}

#[test]
fn the_literal_grammar_reaches_the_draw_call() {
    let probe = compiled(IntoElement::into_element(view! {
        <text fs=48.0 glyph-shadow="0pt 2pt 12pt 0pt #00000080"> "Riode" </text>
    }));
    assert!(!probe.shadows.is_empty(), "the run painted");
    for shadow in &probe.shadows {
        let shadow = shadow
            .as_ref()
            .expect("every colour group carries the shadow");
        assert_eq!(shadow.layers.len(), 1, "one authored layer");
        let layer = &shadow.layers[0];
        assert_eq!(layer.dx, 0.0);
        assert_eq!(
            layer.dy, 2.0,
            "logical px, engine-scaled by dpr at draw time"
        );
        assert!(
            (layer.sigma - 6.0).abs() < 1e-4,
            "a CSS blur radius of 12 is a sigma of 6"
        );
        assert_eq!(layer.spread, 0.0);
        assert!((shadow.color.a - 0x80 as f32 / 255.0).abs() < 1e-4);
    }
}

#[test]
fn a_run_without_the_prop_carries_no_payload() {
    let probe = compiled(build().fs(14.0).append("no shadow here").into_element());
    assert!(!probe.shadows.is_empty());
    assert!(
        probe.shadows.iter().all(|s| s.is_none()),
        "`None` paints no shadow stage"
    );
}

#[test]
fn the_none_spelling_is_no_payload() {
    let probe = compiled(IntoElement::into_element(view! {
        <text fs=14.0 glyph-shadow="none"> "Riode" </text>
    }));
    assert!(!probe.shadows.is_empty());
    assert!(
        probe
            .shadows
            .iter()
            .all(|s| s.as_ref().is_none_or(GlyphShadow::is_noop)),
        "`none` paints nothing: a zero-elevation shadow is a no-op the engine skips"
    );
}
