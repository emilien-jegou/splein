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
use riode_core::scene::{chunk_base, PlacedClip, PlacedGlyphs, PlacedImage, PlacedMaterial, SceneSink};
use riode_elements::group::group;
use riode_elements::text::build;
use riode_elements_macros::view;

/// Counts the glyph stamps and the distinct colours the scene paints.
#[derive(Default)]
struct GlyphProbe {
    commands: usize,
    colours: Vec<riode_core::foundation::Color>,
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
    riode_elements::text::load_font(riode_elements::text::DEFAULT_FONT);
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
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 300, 60);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    let mut probe = GlyphProbe::default();
    for chunk in engine.scene().chunks.iter() {
        riode_core::scene::lower_chunk(&chunk.commands, &chunk_base(chunk), &mut probe);
    }
    probe
}

/// The paragraph, lowered by the view macro: one styled run in the middle.
fn terms_paragraph() -> Element {
    IntoElement::into_element({
        view! {
            <text s=14.0 color=0xE4E4E7>
                "By continuing you agree to the "
                <span weight=600> "Terms" </span>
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
            .s(14.0)
            .color(riode_core::foundation::Color::from(0xE4E4E7))
            .append("just one style")
            .into_element(),
    );
    assert_eq!(probe.commands, 1, "no spans, no split");
}

#[test]
fn the_builder_path_splits_two_colours_the_same_way() {
    let probe = compiled(
        build()
            .s(14.0)
            .color(riode_core::foundation::Color::from(0xE4E4E7))
            .append("By continuing you agree to the ")
            .append_span("Terms", riode_elements::text::config::TextSpan::default().weight(600))
            .append(" and the ")
            .append_span("Privacy Policy", riode_elements::text::config::TextSpan::default().color(riode_core::foundation::Color::from(0x6366F1)))
            .append(".")
            .into_element(),
    );
    assert_eq!(probe.commands, 2, "builder path: {}", probe.commands);
    assert_eq!(probe.glyphs > 0, true, "the run carries glyphs");
}

// ── Interactive spans (T5.3, on:click) ─────────────────────────────────────

use riode_core::foundation::Constraints;
use riode_elements::text::{config::{TextConfig, TextSpan}, load_font, TextContext, DEFAULT_FONT};
use riode_core::foundation::Color;
use std::sync::Arc;

type Log = Rc<RefCell<Vec<&'static str>>>;

/// Builds and steps an engine for the paragraph, ready to take pointer input.
fn click_engine(paragraph: Element) -> Engine {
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
    let mut engine = Engine::with_runtime(Rc::clone(&runtime), root, 300, 60);
    runtime.borrow_mut().end_build_window(true);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine
}

/// Presses and releases at one point, stepping the engine so the router runs.
fn click(engine: &mut Engine, x: f32, y: f32) {
    engine.queue_pointer_down(x, y);
    engine.advance(1.0 / 60.0);
    engine.frame();
    engine.queue_pointer_up(x, y);
    engine.advance(1.0 / 60.0);
    engine.frame();
}

fn spanned_paragraph(log: &Log, handled_first: bool) -> Element {
    let a = Rc::clone(log);
    let b = Rc::clone(log);
    IntoElement::into_element(match handled_first {
        true => view! {
            <text s=14.0 color=0xE4E4E7>
                <span on:click={move |_| a.borrow_mut().push("a")}> "Abc" </span>
                <span on:click={move |_| b.borrow_mut().push("b")}> "Xyz" </span>
            </text>
        },
        false => view! {
            <text s=14.0 color=0xE4E4E7>
                <span weight=600> "Abc" </span>
                <span on:click={move |_| b.borrow_mut().push("b")}> "Xyz" </span>
            </text>
        },
    })
}

#[test]
fn a_click_inside_a_span_fires_its_handler() {
    let log: Log = Rc::default();
    let mut engine = click_engine(spanned_paragraph(&log, true));
    click(&mut engine, 4.0, 8.0);
    assert_eq!(*log.borrow(), vec!["a"], "a click on the span's bytes fires its handler");
}

#[test]
fn a_click_outside_any_span_does_not_fire() {
    let log: Log = Rc::default();
    let mut engine = click_engine(spanned_paragraph(&log, true));
    click(&mut engine, 295.0, 8.0); // past both runs' bytes
    assert!(log.borrow().is_empty(), "a click outside every span keeps today's behaviour");
}

#[test]
fn each_span_fires_its_own_handler() {
    let log: Log = Rc::default();
    let mut engine = click_engine(spanned_paragraph(&log, true));
    click(&mut engine, 4.0, 8.0);
    click(&mut engine, 30.0, 8.0); // within "Xyz"
    assert_eq!(*log.borrow(), vec!["a", "b"], "each span fired its own handler, once");
}

#[test]
fn a_handlerless_span_never_fires() {
    let log: Log = Rc::default();
    let mut engine = click_engine(spanned_paragraph(&log, false));
    click(&mut engine, 4.0, 8.0); // on the unhandled "Abc"
    click(&mut engine, 40.0, 8.0); // on the handled "Xyz"
    assert_eq!(*log.borrow(), vec!["b"], "only the handled span fired");
}

#[test]
fn a_click_handler_is_not_part_of_the_shaping_cache_key() {
    let ctx = TextContext::new();
    ctx.load_font(DEFAULT_FONT);
    let with = TextConfig {
        content: "Abc def".into(),
        size: 14.0,
        spans: vec![TextSpan::new(0, 3).color(Color::from(0xFF0000)).on_click(|_| {})],
        ..Default::default()
    };
    let without = TextConfig {
        spans: vec![TextSpan::new(0, 3).color(Color::from(0xFF0000))],
        ..with.clone()
    };
    let constraints = Constraints::loose(300.0, f32::INFINITY);
    let a = ctx.shape_config(&with, constraints, false);
    let b = ctx.shape_config(&without, constraints, false);
    // The second shape hit the first one's cache entry: same retained layout.
    assert!(Arc::ptr_eq(&a, &b), "a handler must not split the shaping cache entry");
}

#[test]
fn a_span_click_fires_innermost_first_then_the_text_handler() {
    let log: Log = Rc::default();
    let span = Rc::clone(&log);
    let text = Rc::clone(&log);
    let paragraph = IntoElement::into_element(view! {
        <text s=14.0 color=0xE4E4E7 on:click={move |_| text.borrow_mut().push("text")}>
            <span on:click={move |_| span.borrow_mut().push("span")}> "Abc" </span>
            " def"
        </text>
    });
    let mut engine = click_engine(paragraph);
    click(&mut engine, 4.0, 8.0); // on the span
    assert_eq!(*log.borrow(), vec!["span", "text"], "span first, the node's own handler bubbles");
    click(&mut engine, 30.0, 8.0); // on the plain bytes
    assert_eq!(*log.borrow(), vec!["span", "text", "text"], "a click elsewhere keeps the node handler only");
}
