// Responsibility: Probes for the glyph bitmap cache — the adaptive cap, and what a bitmap too
// large for it is handed back to.

use super::*;


fn bitmap(w: u32, h: u32) -> CachedBitmap {
    CachedBitmap::new(0, 0, w, h, vec![128u8; (w * h) as usize])
}

#[test]
fn store_and_hit() {
    let cache = GlyphBitmapCache::new();
    assert!(cache.get(&GlyphKey(1), 0).is_none());
    cache.note_miss();
    assert!(cache.store(GlyphKey(1), 0, bitmap(4, 4)).is_none());
    let hit = cache.get(&GlyphKey(1), 0).expect("must hit");
    assert_eq!(hit.data.len(), 16);
    // Phases are distinct entries: same glyph, other phase misses.
    assert!(cache.get(&GlyphKey(1), 1).is_none());
    let stats = cache.stats();
    assert_eq!((stats.0, stats.1), (1, 1));
}

#[test]
fn fixed_budget_evicts_lru() {
    // Entries cost data + struct overhead (~56 B for 4x4); size the cap
    // so two fit but three force exactly one eviction.
    let cache = GlyphBitmapCache::with_budget(GlyphCacheBudget {
        min_bytes: 176,
        max_bytes: 176,
    });
    cache.store(GlyphKey(1), 0, bitmap(4, 4));
    cache.store(GlyphKey(2), 0, bitmap(4, 4));
    // Advance the clock on key 1 so key 2 is the victim.
    cache.get(&GlyphKey(1), 0);
    cache.store(GlyphKey(3), 0, bitmap(8, 8));
    assert!(cache.get(&GlyphKey(1), 0).is_some());
    assert!(cache.get(&GlyphKey(3), 0).is_some());
    let stats = cache.stats();
    assert!(stats.3 <= 176, "must respect the cap");
    assert!(stats.4 >= 1);
}

/// An entry the cap cannot hold is handed back rather than dropped: the caller still has the
/// coverage and must draw from it, or a memory-bounded target draws nothing (T06).
#[test]
fn an_oversized_entry_is_returned_to_the_caller() {
    let cache = GlyphBitmapCache::with_budget(GlyphCacheBudget {
        min_bytes: 64,
        max_bytes: 128,
    });
    let handed_back = cache.store(GlyphKey(9), 0, bitmap(64, 64));
    assert_eq!(cache.stats().2, 0, "the cap must not retain it");
    let returned = handed_back.expect("a bitmap over the cap comes back to the caller");
    assert_eq!((returned.width, returned.height), (64, 64));
    assert_eq!(returned.data.len(), 64 * 64);
}

/// A colour glyph is counted apart from a miss, because the two are different facts and one of them
/// is a blank glyph on screen.
///
/// The coverage path cannot hold an RGBA payload — the atlas is R8 and the shader reads `.r` — so a
/// bitmap strike or a COLR paint graph is cached as an empty entry and draws nothing. That is a
/// missing representation (`roadmap/architecture-text.md` Phase 4), not traffic, and it is reported
/// in its own field so it can never be read as a miss rate: a frame whose `colour_glyphs` is above
/// zero is a frame with invisible text in it.
#[test]
fn a_colour_glyph_is_not_a_miss() {
    let cache = GlyphBitmapCache::new();
    assert_eq!(cache.colour_glyphs(), 0);
    cache.note_colour_glyph();
    cache.note_colour_glyph();
    assert_eq!(cache.colour_glyphs(), 2, "every dropped glyph is counted");
    let stats = cache.stats();
    assert_eq!(stats.0, 0, "nothing was looked up");
    assert_eq!(stats.1, 0, "and nothing missed: a colour payload is not traffic");
}
