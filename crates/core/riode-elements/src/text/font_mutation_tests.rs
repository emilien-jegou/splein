// Responsibility: Probes for what a font load invalidates — a face that arrives after its name has
// been shaped must not leave the older (or empty) layout cached under the same key.

use super::*;
use riode_core::foundation::Constraints;

/// A run of text in one declared family, at a width no glyph of it needs.
fn config(family: &str) -> TextConfig {
    TextConfig {
        content: "Hamburgefonstiv".into(),
        family: Some(family.to_owned()),
        size: 16.0,
        ..TextConfig::default()
    }
}

/// A19: the font database is mutable, and the shaped-layout cache keys on the *style* — family name,
/// size, weight, axis settings. None of those change when a face is registered under a name that was
/// already shaped, so the cache answered for a face the database no longer had.
///
/// The witness is output, not identity: a name shaped before its face exists resolves nothing and
/// shapes an empty run. If the load does not invalidate the layout, that empty run survives the face
/// arriving — text stays blank for a font the application has since loaded, which is the failure a
/// hot-reloaded font file produces in production.
#[test]
fn a_face_that_arrives_after_its_name_was_shaped_replaces_the_empty_layout() {
    let ctx = TextContext::new();
    let constraints = Constraints::loose(400.0, f32::INFINITY);

    let missing = ctx.shape_config(&config("Late"), constraints, false);
    assert_eq!(
        missing.run.len(),
        0,
        "a name with no registered face cannot shape glyphs"
    );

    ctx.load_font_named("Late", DEFAULT_FONT);

    let arrived = ctx.shape_config(&config("Late"), constraints, false);
    assert!(
        arrived.run.len() > 0,
        "the face arrived and the name kept the empty layout shaped before it existed"
    );
}

/// The same invalidation, seen from the other side: re-registering a face under a name that has
/// already shaped must not serve the layout shaped before the reload.
///
/// With identical bytes the two layouts are equal in content by construction, so allocation identity
/// is what is left to observe; the shape is what a hot-reloaded font file does when its bytes change
/// but its family name does not.
#[test]
fn re_loading_a_face_resheds_what_its_name_had_shaped() {
    let ctx = TextContext::new();
    ctx.load_font_named("Reloaded", DEFAULT_FONT);
    let constraints = Constraints::loose(400.0, f32::INFINITY);

    let before = ctx.shape_config(&config("Reloaded"), constraints, false);
    assert!(before.run.len() > 0, "the first load must shape glyphs");

    ctx.load_font_named("Reloaded", DEFAULT_FONT);
    let after = ctx.shape_config(&config("Reloaded"), constraints, false);

    assert!(
        !std::sync::Arc::ptr_eq(&before, &after),
        "a font load left the layout it replaced cached"
    );
}
