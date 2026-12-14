// Responsibility: The `text:` namespace's audit, as an instrument — a container's `text:x=` and the
// run's own `x=` must build the same template, and the words the grammar refuses must not silently
// become a different word.

//! `roadmap/grammars.md`'s audit, applied to the second grammar family: the `text:` prefix a
//! container reaches its own runs through.
//!
//! The finding this file was written for is symmetry between two doors, not coverage of one. A
//! container spells a property `text:fs=12`; the run spells it `fs=12`; and the container's door
//! used to hand its setter a bare `&str` where the run's door handed it a checked literal. The
//! assertions below are both doors on one input.

use super::build;
use riode_core::foundation::Color;
use riode_primitives_macros::view;

/// The template a container's `text:` attributes built.
fn template(element: crate::group::GroupElement) -> crate::text::TextElement {
    element.text.expect("the container built a run")
}

/// A run's size is a value the run shapes with, so an arm on it has to land on the template —
/// there is no `<text>` axis to write `if @hovered { fs=30 }` on, and no reason a conditional size
/// should be the one typography attribute with no spelling.
#[test]
fn a_conditional_run_size_lands_on_the_container_template() {
    let container = template(view! {
        <g if @hovered { text:fs={30} text:fw={700} }>"a b"</g>
    });
    let leaf = container.into_leaf();
    assert!(
        leaf.paint_dynamic,
        "the arm is a live entry, not a build-time constant"
    );
}

#[test]
fn a_container_and_a_run_read_the_same_split_word() {
    let container = template(view! { <col text:split="words">"a b"</col> });
    let run = view! { <text split="words">"a b"</text> };
    assert_eq!(
        container.resolved_config().split,
        run.resolved_config().split,
        "`text:split=\"words\"` and `split=\"words\"` are one declaration"
    );
}

#[test]
fn the_split_words_are_the_ones_the_enum_names() {
    // One word per variant, and the singular a stylesheet-trained author writes too.
    for word in ["chars", "char", "words", "word", "lines", "line"] {
        let run = template(view! { <col text:split=word>"x"</col> });
        assert!(
            run.resolved_config().split.is_some(),
            "`{word}` is a granularity"
        );
    }
}

#[test]
fn a_shadow_literal_reaches_a_container_the_way_it_reaches_a_run() {
    let container = template(view! { <col text:glyph-shadow="0pt 2pt 12pt #00000080">"x"</col> });
    let literal: riode_core::scene::glyph_shadow::GlyphShadow =
        crate::text::syntax::glyph_shadow::__prop!("0pt 2pt 12pt #00000080");
    // The shadow is a *deferred* entry rather than a builder field (2026-12-16, so that a binding or
    // a condition can re-apply it), so the assertion reads the config the template folds into.
    let leaf = container.into_leaf();
    let shaped = leaf
        .primitive
        .as_any()
        .downcast_ref::<crate::text::leaf::TextLeaf>()
        .expect("a text template builds a text leaf");
    assert_eq!(
        shaped.config.borrow().text_shadow,
        Some(literal),
        "the container's `text:glyph-shadow=` is the glyph-shadow grammar"
    );

    // The run's own attribute is the second door, and until now it needed the author to import the
    // marker struct — the generated call was a bare `prop::<glyph_shadow>`. It is a *deferred* prop
    // entry, not a field write (it lands on `TextConfig` at build, so a conditional or signal value
    // re-applies), which is why this half asserts that it builds rather than that the field is set.
    let _run = view! { <text glyph-shadow="0pt 2pt 12pt #00000080">"x"</text> };
}

#[test]
fn the_colour_words_reach_a_run_too() {
    // The paint props learned the six colour words; the `text:` namespace reads the same grammar,
    // so `text:color="white"` cannot be the one place the word still fails.
    let container = template(view! { <col text:color="white">"x"</col> });
    let run = view! { <text color="white">"x"</text> };
    // Both are deferred entries, so the ink is asked of the config rather than of a builder field.
    assert_eq!(container.resolved_config().color, Color::WHITE);
    assert_eq!(container.resolved_config().color, run.resolved_config().color);
}

#[test]
fn the_typography_scalars_agree_across_the_two_doors() {
    let container = template(view! {
        <col text:fs={14} text:fw={600} text:lh="140%" text:ls="0.5pt">"x"</col>
    });
    let run = view! { <text fs={14} fw={600} lh="140%" ls="0.5pt">"x"</text> };
    let container = container.resolved_config();
    let run = run.resolved_config();
    assert_eq!(container.size, run.size, "`text:fs` and `fs`");
    assert_eq!(container.weight, run.weight, "`text:fw` and `fw`");
    assert_eq!(container.line_height, run.line_height, "`text:lh` and `lh`");
    assert_eq!(container.letter_spacing, run.letter_spacing, "`text:ls` and `ls`");
}

#[test]
fn the_container_setter_is_the_same_door_as_the_attribute() {
    // The third door: `group::build().text_split(`words`)`, which is what the attribute lowers to.
    // If the attribute and the setter disagreed, the macro would be doing something the type does
    // not say.
    let set = build().text_split("words").text.expect("the setter minted a template");
    let attributed = template(view! { <col text:split="words">"x"</col> });
    assert_eq!(
        set.resolved_config().split,
        attributed.resolved_config().split
    );
}
