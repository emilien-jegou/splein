// Responsibility: Pins the stub text engine's behaviour — empty, and quiet, never a panic.

//! The `text-runtime` kill-switch selects a different engine, and until 2026-12-10 no build had ever
//! compiled it: the re-enabled dependency defaults in `audit.md` A18 kept the flag on, so the stub
//! was unreachable rather than merely untested. "Content measures empty" was a comment.
//!
//! These probes hold it to the sentence. A build without a shaper must still answer the same questions
//! a caller asks — how wide is this, what do I paint — with the answers an empty layout gives: no
//! lines, no size, no glyphs. The failure this rules out is the one a stub invites, which is answering
//! by panicking (`unimplemented!`) rather than by returning nothing.

use super::config::TextShapeParams;
use super::engine::ParleyEngine;
use super::{TextAlign, TextOverflow, TextWrap};
use riode_core::foundation::{Color, Constraints};

/// Every shaping input stated, because `TextShapeParams` has no `Default`: the stub has to answer a
/// fully-specified request, not a convenient one.
fn params() -> TextShapeParams<'static> {
    TextShapeParams {
        text: "A paragraph that a real shaper would measure.",
        font: None,
        family: None,
        style: super::fonts::FontStyle::Normal,
        size: 16.0,
        line_height: 20.0,
        letter_spacing: 0.0,
        align: TextAlign::Start,
        wrap: TextWrap::Wrap,
        overflow: TextOverflow::Clip,
        max_lines: None,
        weight: 400,
        variations: &[],
        color: Color::WHITE,
        spans: &[],
        features: None,
        constraints: Constraints::UNCONSTRAINED,
    }
}

#[test]
fn the_stub_measures_empty_instead_of_panicking() {
    let layout = ParleyEngine::new().shape(params());
    assert!(
        layout.lines.is_empty(),
        "the stub produced {} shaped lines; without a shaper there is nothing to break",
        layout.lines.len()
    );
    assert_eq!(
        layout.total_size,
        riode_core::foundation::IntrinsicSize::default(),
        "the stub claimed a size for text it cannot measure"
    );
    assert_eq!(
        layout.run.len(),
        0,
        "the stub emitted glyphs, so a paint over it would sample an atlas nothing filled"
    );
    assert!(
        layout.runs_by_color.is_empty(),
        "the stub produced styled runs"
    );
}

#[test]
fn the_stub_takes_a_font_and_retains_it_without_shaping_anything() {
    // A display-less build still embeds its fonts (`load_font` is on every startup path), so the
    // door has to accept one and stay quiet. What it must not do is pretend the font shaped.
    let engine = ParleyEngine::new();
    engine.load_font(&[0, 1, 2, 3], 0);
    let layout = engine.shape(params());
    assert!(layout.lines.is_empty());
    assert_eq!(layout.run.len(), 0);
}

#[test]
fn an_empty_string_is_the_same_answer_as_a_paragraph() {
    // Both are empty, which is the honest answer, and it is also what makes the stub's two callers
    // (measure and paint) agree: nothing to lay out, nothing to draw.
    let engine = ParleyEngine::new();
    let empty = engine.shape(TextShapeParams {
        text: "",
        ..params()
    });
    let paragraph = engine.shape(params());
    assert_eq!(empty.total_size, paragraph.total_size);
    assert_eq!(empty.run.len(), paragraph.run.len());
}
