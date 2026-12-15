// Responsibility: End-to-end proof of the styled-paragraph grammar — a
// `<text>` with string and `<span>` children is one paragraph, and a span's
// style reaches the paint as its own glyph run (T5.3).

//! The plan's Terms example, laid out for real: the paragraph's runs paint one
//! `DrawGlyphs` per distinct colour, the base text keeps its colour, and the
//! span's bytes paint in the link colour. Selection and caret offsets are byte
//! offsets into the concatenated content, so the span styling does not move
//! them — the marker under the paragraph is untouched by any of it.

use std::cell::RefCell;
use std::rc::Rc;

use riode_core::dsl::element::Element;
use riode_core::dsl::IntoElement;
use riode_core::foundation::Size;
use riode_core::reactive::{Cx, ReactiveRuntime};
use riode_core::runtime::Engine;
use riode_core::scene::{
    chunk_base, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink,
};
use riode_primitives::group::group;
use riode_primitives::text::build;
use riode_primitives_macros::view;

/// Counts the glyph stamps and the distinct colours the scene paints.
#[derive(Default)]
struct GlyphProbe {
    commands: usize,
    colours: Vec<Color>,
    glyphs: usize,
}

impl SceneSink for GlyphProbe {
    fn push_clip(&mut self, _c: &PlacedClip) {}
    fn pop_clip(&mut self) {}
    fn material(&mut self, _m: &PlacedMaterial) {}
    fn glyphs(&mut self, g: &PlacedGlyphs) {
        self.commands += 1;
        if !self.colours.contains(&g.color) {
            self.colours.push(g.color);
        }
        self.glyphs += g.run.lines.iter().map(|l| l.glyphs.len()).sum::<usize>();
    }
    fn image(&mut self, _i: &PlacedImage) {}
}

fn compiled(paragraph: Element) -> GlyphProbe {
    load_font(DEFAULT_FONT);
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
    let mut probe = GlyphProbe::default();
    for chunk in engine.scene().iter() {
        riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
    }
    probe
}

/// The paragraph, lowered by the view macro: one styled run in the middle.
fn terms_paragraph() -> Element {
    IntoElement::into_element({
        view! {
            <text fs=14.0 color=0xE4E4E7>
                "By continuing you agree to the "
                <span fw=600> "Terms" </span>
                " and the "
                <span color=0x6366F1> "Privacy Policy" </span>
                "."
            </text>
        }
    })
}

#[test]
fn a_styled_paragraph_paints_one_command_per_colour() {
    let probe = compiled(terms_paragraph());
    // Two inks: the base (which the weight-only Terms span keeps) and the
    // Privacy Policy's link colour. A weight changes the shape, not the ink.
    assert_eq!(probe.commands, 2, "base ink, Privacy ink");
    assert_eq!(probe.colours.len(), 2);
    assert!(probe.glyphs > 0);
}

#[test]
fn a_plain_paragraph_paints_one_command() {
    let probe = compiled(
        build()
            .fs(14.0)
            .color(Color::from(0xE4E4E7))
            .append("just one style")
            .into_element(),
    );
    assert_eq!(probe.commands, 1, "no spans, no split");
}

#[test]
fn the_builder_path_splits_two_colours_the_same_way() {
    let probe = compiled(
        build()
            .fs(14.0)
            .color(Color::from(0xE4E4E7))
            .append("By continuing you agree to the ")
            .append_span("Terms", TextSpan::default().weight(600))
            .append(" and the ")
            .append_span(
                "Privacy Policy",
                TextSpan::default().color(Color::from(0x6366F1)),
            )
            .append(".")
            .into_element(),
    );
    assert_eq!(probe.commands, 2, "builder path: {}", probe.commands);
    assert!(probe.glyphs > 0, "the run carries glyphs");
}

// ── Interactive spans (T5.3, on:click) ─────────────────────────────────────

use riode_core::foundation::Color;
use riode_core::foundation::Constraints;
use riode_primitives::text::{
    config::{TextConfig, TextSpan},
    load_font, TextContext, DEFAULT_FONT,
};
use std::sync::Arc;

type Log = Rc<RefCell<Vec<&'static str>>>;

/// Builds and steps an engine for the paragraph, ready to take pointer input.
#[path = "rich_text_probe_tests/clicks.rs"]
mod rich_text_probe_cases;
