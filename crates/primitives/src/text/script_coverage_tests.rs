// Responsibility: Pins which scripts the embedded face draws on its own and which ones only the
// platform's faces can answer, so script coverage is a measured table with a tripwire rather than an
// assumption.

// Two questions, and they deserve separate answers.
//
// **What does the embedded face cover?** Measured against a collection that holds nothing but Inter,
// so the answer is about those bytes and not about the machine the test runs on.
//
// **Does a script reach a face once the platform is in the collection?** Measured against a normal
// collection: every sample must draw *unless* the platform reports no fallback family for its
// script — a container image with no CJK face is a valid machine, and the probe has nothing to say
// about it. The assertion is therefore conditional on the platform, never on our own behaviour.
//
// The day a script that used to shape to `.notdef` starts drawing without the platform, this file
// fails naming it: that is a face arriving in the bundle, and the table below is where it belongs.

use super::*;
use parley::fontique::{FallbackKey, Script};

/// One sample per script family: its name, its ISO 15924 tag for the platform's fallback query, and
/// a string that exercises it.
const SAMPLES: &[(&str, [u8; 4], &str)] = &[
    ("latin", *b"Latn", "Hello"),
    ("greek", *b"Grek", "Ελληνικά"),
    ("cyrillic", *b"Cyrl", "Привет"),
    ("arabic", *b"Arab", "شكرا"),
    ("hebrew", *b"Hebr", "שלום"),
    ("han", *b"Hani", "漢字"),
    ("emoji", *b"Zyyy", "🙂"),
    ("devanagari", *b"Deva", "नमस्ते"),
];

/// `.notdef` — the glyph a shaper emits for a codepoint the face has nothing for.
const NOTDEF: u32 = 0;

/// The samples that shape to `.notdef` in the given context.
fn undrawable(ctx: &TextContext) -> Vec<&'static str> {
    let constraints = riode_core::foundation::Constraints::loose(400.0, f32::INFINITY);
    let mut missing = Vec::new();
    for (script, _, sample) in SAMPLES {
        let cfg = TextConfig {
            content: (*sample).to_string(),
            size: 16.0,
            ..TextConfig::default()
        };
        let layout = ctx.shape_config(&cfg, constraints, false);
        if layout
            .lines
            .iter()
            .flat_map(|line| &line.glyphs)
            .any(|glyph| glyph.glyph_id == NOTDEF)
        {
            missing.push(*script);
        }
    }
    missing
}

/// The scripts the embedded face draws on its own, measured. Latin, Greek and Cyrillic are what its
/// designer drew; everything else is the platform's job.
#[test]
fn the_embedded_face_draws_latin_greek_and_cyrillic() {
    let ctx = TextContext::new();
    ctx.load_font(DEFAULT_FONT);
    assert_eq!(
        undrawable(&ctx),
        vec!["arabic", "hebrew", "han", "emoji", "devanagari"],
        "the set of scripts the embedded face draws changed: a face was added to the bundle, so \
         update this table (and `docs`' font coverage) rather than the assertion"
    );
}

/// Every script a sample stands for reaches a face when the platform has one, which is the contract
/// that makes CJK, Arabic, Hebrew and Indic text renderable at all.
#[test]
fn every_script_reaches_a_platform_face() {
    let ctx = TextContext::with_system_fonts();
    let unanswerable: Vec<&str> = {
        let mut fcx = ctx.engine.font_ctx.lock();
        SAMPLES
            .iter()
            .filter(|(_, tag, _)| {
                let script = Script::from_bytes(*tag);
                let key = FallbackKey::new(script, None);
                fcx.collection.fallback_families(key).next().is_none()
            })
            .map(|(script, _, _)| *script)
            .collect()
    };
    let missing: Vec<&str> = undrawable(&ctx)
        .into_iter()
        .filter(|script| !unanswerable.contains(script))
        .collect();
    assert!(
        missing.is_empty(),
        "the platform has a face for {missing:?} and the paragraph still shaped to `.notdef` — \
         either fallback is not reaching the shaper, or the collection is not carrying the \
         platform's families"
    );
}

/// A script no face can draw still shapes to a layout: one glyph per codepoint, all `.notdef`, with
/// the line's metrics intact. Dropping the run instead would make an unsupported string vanish
/// rather than show boxes, and the leaf would measure it as empty.
#[test]
fn an_undrawable_script_shapes_to_notdef_rather_than_nothing() {
    let ctx = TextContext::new();
    ctx.load_font(DEFAULT_FONT);
    let cfg = TextConfig {
        content: "漢字".to_string(),
        size: 16.0,
        ..TextConfig::default()
    };
    let layout = ctx.shape_config(
        &cfg,
        riode_core::foundation::Constraints::loose(400.0, f32::INFINITY),
        false,
    );
    assert_eq!(layout.lines.len(), 1, "the paragraph still has one line");
    let glyphs = &layout.lines[0].glyphs;
    assert_eq!(glyphs.len(), 2, "one glyph per codepoint, notdef or not");
    assert!(
        glyphs.iter().all(|glyph| glyph.glyph_id == NOTDEF),
        "a collection with no Han face shapes both glyphs to notdef"
    );
    assert!(
        layout.total_size.height.get() > 0.0,
        "a run of notdefs still occupies a line's height"
    );
}
