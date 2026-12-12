// Responsibility: Pins which scripts the shipped face can actually draw, so the fallback work the
// roadmap wants starts from a measured table instead of from an assumption.

// The roadmap's fallback item asks for fallback behaviour to be verified across scripts, emoji and
// bidirectional text. This repository ships one face — Inter — and no face that covers Arabic, Han or
// emoji, so a fallback *path* cannot be exercised here at all. What can be pinned is the boundary: the
// list below is the set of scripts this face draws, measured rather than assumed, and the assertion is
// the tripwire. The day a second face is added — an app's, a test asset, a bundled emoji font — a script
// that used to be undrawable becomes drawable and this test fails naming it, which is the signal to
// turn the probe into the end-to-end fallback test the item actually wants.

use super::*;

/// One sample per script family, with the name a failure message should print.
const SAMPLES: &[(&str, &str)] = &[
    ("latin", "Hello"),
    ("greek", "Ελληνικά"),
    ("cyrillic", "Привет"),
    ("arabic", "شكرا"),
    ("hebrew", "שלום"),
    ("han", "漢字"),
    ("emoji", "🙂"),
    ("devanagari", "नमस्ते"),
];

/// The shipped face, shaped over a paragraph wide enough that nothing wraps.
fn shaped_paragraph(content: &str) -> std::sync::Arc<TextLayout> {
    let ctx = TextContext::new();
    ctx.load_font(DEFAULT_FONT);
    let cfg = TextConfig {
        content: content.to_string(),
        size: 16.0,
        ..TextConfig::default()
    };
    ctx.shape_config(
        &cfg,
        riode_core::foundation::Constraints::loose(400.0, f32::INFINITY),
        false,
    )
}

/// `.notdef` — the glyph a shaper emits for a codepoint the face has nothing for.
const NOTDEF: u32 = 0;

/// The scripts this face cannot draw, measured. Anything that changes here re-opens the roadmap item.
#[test]
fn the_shipped_face_draws_only_the_scripts_it_ships() {
    let mut undrawable: Vec<&str> = Vec::new();
    for (script, sample) in SAMPLES {
        let layout = shaped_paragraph(sample);
        let missing = layout
            .lines
            .iter()
            .flat_map(|line| &line.glyphs)
            .filter(|glyph| glyph.glyph_id == NOTDEF)
            .count();
        if missing > 0 {
            undrawable.push(script);
        }
    }
    assert_eq!(
        undrawable,
        vec!["arabic", "hebrew", "han", "emoji", "devanagari"],
        "the set of scripts the shipped face cannot draw changed. A script that is now drawable \
         means a fallback face arrived: extend this probe into the fallback test \
         `architecture-text.md` asks for (a missing glyph must reach the fallback face, and its \
         identity must survive into the atlas key), then update this list"
    );
}

/// A script the face cannot draw still shapes to a layout: one glyph per codepoint, all `.notdef`,
/// with the line's metrics intact. Dropping the run instead would make an unsupported string vanish
/// rather than show boxes, and the leaf would measure it as empty.
#[test]
fn an_undrawable_script_shapes_to_notdef_rather_than_nothing() {
    let layout = shaped_paragraph("漢字");
    assert_eq!(layout.lines.len(), 1, "the paragraph still has one line");
    let glyphs = &layout.lines[0].glyphs;
    assert_eq!(glyphs.len(), 2, "one glyph per codepoint, notdef or not");
    assert!(
        glyphs.iter().all(|glyph| glyph.glyph_id == NOTDEF),
        "the shipped face has no Han coverage, so both glyphs are notdef"
    );
    assert!(
        layout.total_size.height.get() > 0.0,
        "a run of notdefs still occupies a line's height"
    );
}
