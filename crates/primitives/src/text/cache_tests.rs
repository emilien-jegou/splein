// Responsibility: Probes for the shaped-layout cache — what an entry retains, what near-width
// reuse buys, and that the byte budget evicts the representation it actually holds.

use super::*;
use riode_core::foundation::{Constraints, IntrinsicSize, Px};
use riode_core::scene::glyph::{GlyphLine, GlyphPoint};

fn params_for(text: &str, max_width: f32) -> TextShapeParams<'_> {
    TextShapeParams {
        text,
        font: None,
        family: None,
        style: FontStyle::Normal,
        size: 16.0,
        line_height: 20.0,
        letter_spacing: 0.0,
        align: TextAlign::Start,
        wrap: TextWrap::Wrap,
        overflow: TextOverflow::Clip,
        max_lines: None,
        weight: 400,
        variations: &[],
        color: Default::default(),
        spans: &[],
        features: None,
        constraints: Constraints::loose(max_width, f32::INFINITY),
    }
}

fn dummy_layout() -> Arc<TextLayout> {
    Arc::new(TextLayout::new(
        Vec::new(),
        IntrinsicSize::of(Px::from(10.0), Px::from(20.0)),
    ))
}

/// Nearby widths reuse within tolerance during resize drags, miss
/// outside it, and never match across styles or content.
#[test]
fn nearby_width_reuse() {
    let cache = ShapedTextCache::new();
    let stored = dummy_layout();
    cache.store(&params_for("hello", 400.0), Arc::clone(&stored));

    // 400.4px = 6.4 quanta away: within ±8.
    let near = cache
        .get_nearby(&params_for("hello", 400.4), 8)
        .expect("nearby width must hit");
    assert!(Arc::ptr_eq(&near, &stored));
    // Exact lookup still misses (cache stays exact, not polluted).
    assert!(cache.get(&params_for("hello", 400.4)).is_none());
    // 401.0px = 16 quanta: outside tolerance.
    assert!(cache.get_nearby(&params_for("hello", 401.0), 8).is_none());
    // Different content or style never fuzzy-matches.
    assert!(cache.get_nearby(&params_for("other", 400.4), 8).is_none());
    let mut wide = params_for("hello", 400.4);
    wide.size = 20.0;
    assert!(cache.get_nearby(&wide, 8).is_none());
}

/// Fractional width jitter within 1/16px must hit the same entry:
/// this is what keeps animated/resizing text off the cold-shape path.
#[test]
fn fractional_widths_share_one_cache_entry() {
    let cache = ShapedTextCache::new();
    let stored = dummy_layout();
    cache.store(&params_for("hello", 400.0), Arc::clone(&stored));

    for width in [400.0, 400.01, 400.03, 399.98, 400.02] {
        let hit = cache
            .get(&params_for("hello", width))
            .expect("jittered width must hit");
        assert!(
            Arc::ptr_eq(&hit, &stored),
            "width {width} must reuse the 400.0 entry"
        );
    }
}

/// Widths beyond the quantum and different strings must still miss.
#[test]
fn distant_widths_and_strings_miss() {
    let cache = ShapedTextCache::new();
    cache.store(&params_for("hello", 400.0), dummy_layout());

    assert!(cache.get(&params_for("hello", 500.0)).is_none());
    assert!(cache.get(&params_for("other", 400.0)).is_none());
}

/// Non-finite and signed-zero widths collapse instead of keying apart.
#[test]
fn degenerate_widths_share_one_bucket() {
    assert_eq!(quantize_bits(f32::INFINITY), quantize_bits(f32::NAN));
    assert_eq!(quantize_bits(0.0), quantize_bits(-0.0));
}

/// A run that cannot break has the same layout at every width, so a box that animates its width
/// must not re-shape the text inside it.
///
/// This is the shape of the drag cliff: a card's width animates, every `fill` descendant's
/// available width changes, and a width-keyed cache misses wholesale — one Parley shape per run
/// per width bucket per frame, for a layout that cannot differ. Keying a no-break, start-aligned
/// run without its width is what makes the animation path a cache hit.
#[test]
fn a_run_that_cannot_break_is_one_entry_across_widths() {
    let cache = ShapedTextCache::new();
    let stored = dummy_layout();
    let mut wide = params_for("hello", 400.0);
    wide.wrap = TextWrap::NoWrap;
    cache.store(&wide, Arc::clone(&stored));

    for width in [40.0, 120.0, 399.0, 4_000.0] {
        let mut narrow = params_for("hello", width);
        narrow.wrap = TextWrap::NoWrap;
        let hit = cache
            .get(&narrow)
            .unwrap_or_else(|| panic!("a no-break run at {width}px must hit the 400px entry"));
        assert!(Arc::ptr_eq(&hit, &stored), "width {width}");
    }
}

/// The two exceptions stay keyed on their width, because their layout really does depend on it.
#[test]
fn alignment_and_wrapping_still_key_on_the_width() {
    let cache = ShapedTextCache::new();
    cache.store(&params_for("hello", 400.0), dummy_layout());

    // Wrapping: the width decides where the breaks are.
    assert!(cache.get(&params_for("hello", 300.0)).is_none());

    // Centred, end and justified runs place their lines across the box, so a narrower box is a
    // different layout even when the run cannot break.
    for align in [TextAlign::Center, TextAlign::End, TextAlign::Justify] {
        let mut wide = params_for("hello", 400.0);
        wide.wrap = TextWrap::NoWrap;
        wide.align = align;
        let mut narrow = params_for("hello", 300.0);
        narrow.wrap = TextWrap::NoWrap;
        narrow.align = align;
        assert!(
            StyleKey::from_params(&wide) != StyleKey::from_params(&narrow),
            "{align:?} places lines across the box, so width is part of its layout"
        );
    }
}

/// A layout that retains a projected glyph run and no shaped lines.
fn layout_with_run(glyphs: usize) -> Arc<TextLayout> {
    let run = GlyphRun {
        fonts: Vec::new(),
        lines: vec![GlyphLine {
            font_size: 16.0,
            align_offset: 0.0,
            glyphs: (0..glyphs)
                .map(|i| GlyphPoint {
                    id: i as u32,
                    x: i as f32,
                    y: 0.0,
                    font: 0,
                    size: 16.0,
                })
                .collect(),
        }],
    };
    Arc::new(TextLayout::with_run(
        Vec::new(),
        IntrinsicSize::of(Px::from(10.0), Px::from(20.0)),
        Arc::new(run),
    ))
}

/// T09: the byte budget must count the render representation an entry retains, not only the shaped
/// output it was derived from.
///
/// This entry has no shaped lines at all and 500 glyph points behind an `Arc<GlyphRun>` the entry
/// holds — the shape a paint-ready layout actually takes. The arithmetic that counted `text_len +
/// header + 40 B per *shaped* glyph ` reported a few hundred bytes for it, so the cache held
/// several hundred times the budget it claimed.
#[test]
fn the_footprint_counts_the_glyph_run_the_entry_retains() {
    let cache = ShapedTextCache::new();
    cache.store(&params_for("hello", 400.0), layout_with_run(500));
    let retained = 500 * size_of::<GlyphPoint>();
    let footprint = cache.footprint();
    assert_eq!(footprint.entries, 1);
    assert!(
        footprint.bytes >= retained,
        "the cache reports {} B for an entry whose retained run alone is {retained} B",
        footprint.bytes
    );
}

/// The budget is a bound on what the cache holds, so filling past it evicts.
///
/// Both halves matter: the number must be the retained size (above), and the cache must act on it —
/// a budget compared against a number the cache never enforces is a comment.
#[test]
fn filling_past_the_byte_budget_evicts() {
    let budget = TextCacheBudget {
        entries: 1024,
        bytes: 64 << 10,
    };
    let cache = ShapedTextCache::with_budget(budget);
    // One entry is ~10 KiB of glyph points, so 40 of them are six times the budget.
    for i in 0..40 {
        let text = format!("run {i}");
        cache.store(&params_for(&text, 400.0), layout_with_run(500));
    }
    let footprint = cache.footprint();
    assert!(
        footprint.entries < 40,
        "nothing was evicted: {} entries against a {}-entry budget",
        footprint.entries,
        budget.entries
    );
    assert!(
        footprint.bytes <= budget.bytes,
        "the cache holds {} B against a {} B budget it reports",
        footprint.bytes,
        budget.bytes
    );
    // What survives is the newest, and the oldest is gone.
    assert!(cache.get(&params_for("run 39", 400.0)).is_some());
    assert!(cache.get(&params_for("run 0", 400.0)).is_none());
}
