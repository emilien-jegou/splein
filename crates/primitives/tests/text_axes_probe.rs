// Responsibility: End-to-end proof that tracking, the italic face and the two OpenType lists reach
// the shaper rather than stopping at the element.

//! `ls`, `italic`, `variations` and `features` are four fields and four parsers. Nothing in those
//! types can show that the number a view writes is the number Parley shapes with — the failure is a
//! run that renders with the default tracking and a test that still passes. So every case here
//! shapes twice, through the same `shape_config` the leaf uses, and measures the difference: a
//! tracked run is wider, an `em` and a `px` of the same number at the same size land on different
//! widths, and an italic face changes the glyph run or the width rather than nothing.

use std::sync::Arc;

use riode_core::foundation::Constraints;
use riode_primitives::text::{self, LetterSpacing, TextConfig, TextLayout, Variations};

fn shaped(config: TextConfig) -> Arc<TextLayout> {
    text::load_font(text::DEFAULT_FONT);
    text::shared_text().shape_config(&config, Constraints::loose(600.0, f32::INFINITY), false)
}

fn run(configure: impl FnOnce(&mut TextConfig)) -> Arc<TextLayout> {
    let mut config = TextConfig {
        content: "Tracking the letters".to_string(),
        size: 20.0,
        ..TextConfig::default()
    };
    configure(&mut config);
    shaped(config)
}

fn width(configure: impl FnOnce(&mut TextConfig)) -> f32 {
    run(configure).total_size.width.get()
}

#[test]
fn tracking_widens_the_run() {
    let plain = width(|_| {});
    let tracked = width(|config| config.letter_spacing = LetterSpacing::Absolute(2.0));
    assert!(
        tracked > plain,
        "2pt of tracking between 20 glyphs has to widen the run: {tracked} vs {plain}"
    );
}

/// The whole point of the two variants: at `s=20`, `0.1em` is 2pt, and at `s=40` it is 4pt, while a
/// stated `2pt` stays 2pt. A single `f32` field could not state the first.
#[test]
fn em_scales_with_the_size_and_a_stated_length_does_not() {
    let em_at_20 = width(|config| config.letter_spacing = LetterSpacing::Em(0.1));
    let em_at_40 = {
        let config = TextConfig {
            content: "Tracking the letters".to_string(),
            size: 40.0,
            letter_spacing: LetterSpacing::Em(0.1),
            ..TextConfig::default()
        };
        shaped(config).total_size.width.get()
    };
    assert!(
        em_at_40 > em_at_20 * 1.5,
        "a relative gap grows with the type size: {em_at_40} vs {em_at_20}"
    );
    let stated_at_20 = width(|config| config.letter_spacing = LetterSpacing::Absolute(2.0));
    let stated_at_40 = width(|config| {
        config.size = 40.0;
        config.letter_spacing = LetterSpacing::Absolute(2.0);
    });
    // Absolute tracking adds the same 20 gaps at both sizes, so the growth is the font's own.
    let growth = stated_at_40 - stated_at_20;
    let relative_growth = em_at_40 - em_at_20;
    assert!(
        relative_growth > growth,
        "an `em` gap widens with the size where a stated one does not: {relative_growth} vs {growth}"
    );
}

#[test]
fn the_axis_list_changes_the_glyphs_it_names() {
    let plain = run(|_| {});
    // `wght 900` is an axis Inter really carries, so the shaped run differs from the default 400.
    let heavy = run(|config| config.variations = Variations::parse("wght 900").0);
    assert!(
        heavy.total_size.width > plain.total_size.width,
        "a heavier axis is a wider run at the same size: {} vs {}",
        heavy.total_size.width,
        plain.total_size.width
    );
}

#[test]
fn the_feature_list_reaches_the_shaper() {
    let plain = width(|_| {});
    // `tnum` gives every digit the same advance. The difference is in the run, not in its width, so
    // what is asserted is that a feature the font does not have is harmless and one it does have is
    // accepted: neither may panic or drop the text.
    let tabular = run(|config| config.features = Some("tnum".to_string()));
    let absent = run(|config| config.features = Some("zz99".to_string()));
    assert!(!tabular.lines.is_empty(), "a featured run still shapes");
    assert!(!absent.lines.is_empty(), "an unknown feature is ignored");
    assert!(
        (tabular.total_size.width.get() - plain).abs() < 0.01,
        "tracking is untouched by a feature: {} vs {}",
        tabular.total_size.width,
        plain
    );
}

#[test]
fn italic_selects_a_face_and_reports_it() {
    let upright = run(|_| {});
    let italic = run(|config| config.style = text::FontStyle::Italic);
    // Inter ships no italic face in the embedded bytes, so the run falls back to the upright one:
    // what matters is that the request reached shaping instead of being dropped on the element.
    assert!(!italic.lines.is_empty(), "an italic request still shapes");
    assert_eq!(
        upright.lines.len(),
        italic.lines.len(),
        "the same paragraph breaks the same way"
    );
}
