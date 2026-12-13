// Responsibility: Probes for what a `font-family` request lowers to — the one family it resolves to,
// the CSS list the shaper gets, and the default that answers a run which names nothing.

use super::*;

/// The choice a request lowers to, without shaping anything.
fn choice(ctx: &TextContext, request: Option<&str>) -> family::FamilyChoice {
    let mut fcx = ctx.engine.font_ctx.lock();
    ctx.engine.resolve_family(&mut fcx, None, request)
}

/// The family the embedded face carries, read from the collection rather than assumed.
fn embedded_family(ctx: &TextContext) -> String {
    ctx.engine.blob_families.lock()[0]
        .first()
        .cloned()
        .expect("the embedded face carries a family")
}

/// The generic keywords are what make a request reach the reader's own face, so the short forms
/// (`mono`, `sans`) and the CSS spelling must mean the same generic. The list pushed is the keyword
/// itself: the platform's list is the authority on what `mono` is, and it can change under a running
/// process.
#[test]
fn mono_and_sans_lower_to_the_generic_keyword() {
    let ctx = TextContext::new();
    assert_eq!(choice(&ctx, Some("mono")).stack, "monospace");
    assert_eq!(choice(&ctx, Some("monospace")).stack, "monospace");
    assert_eq!(choice(&ctx, Some("sans")).stack, "sans-serif");
    assert_eq!(choice(&ctx, Some("sans-serif")).stack, "sans-serif");
    assert_eq!(choice(&ctx, Some("serif")).stack, "serif");
}

/// A generic resolves to no family in a collection that holds none, and that is not an error: the
/// keyword is still pushed, so the shaper's own per-script fallback gets its chance.
#[test]
fn a_generic_with_no_family_behind_it_still_lowers() {
    let ctx = TextContext::new();
    let mono = choice(&ctx, Some("mono"));
    assert_eq!(
        mono.canonical, None,
        "a collection with no faces cannot name a monospace family"
    );
    assert_eq!(mono.stack, "monospace", "the keyword is kept as spelled");
}

/// A named family is one name plus the generic, which is the difference between "this face or
/// nothing" and the CSS an author expects.
#[test]
fn a_named_family_still_appends_its_generic() {
    let ctx = TextContext::new();
    ctx.load_font(DEFAULT_FONT);
    let name = embedded_family(&ctx);
    let named = choice(&ctx, Some(&name));
    assert_eq!(named.canonical.as_deref(), Some(name.as_str()));
    assert_eq!(named.stack, format!("{name}, sans-serif"));
}

/// A declared name is the caller's own word for the face, so it wins over the generic keyword that
/// happens to be spelled the same way — `load_font_named("mono", …)` means *that* face.
#[test]
fn a_declared_name_wins_over_a_generic_of_the_same_spelling() {
    let ctx = TextContext::new();
    ctx.load_font_named("mono", DEFAULT_FONT);
    let name = embedded_family(&ctx);
    let declared = choice(&ctx, Some("mono"));
    assert_eq!(
        declared.canonical.as_deref(),
        Some(name.as_str()),
        "the declared name did not reach the face it was declared for"
    );
    assert_eq!(
        declared.stack,
        format!("{name}, sans-serif"),
        "a declared name resolves through the face, not through the keyword"
    );
}

/// A run that names nothing belongs to the machine: the platform's UI face, then its sans face, and
/// never the embedded one while the platform has either.
#[test]
fn the_platform_answers_a_run_that_names_nothing() {
    let ctx = TextContext::with_system_fonts();
    let none = choice(&ctx, None);
    if none.stack.is_empty() {
        // A machine with no fonts at all: the next test states what happens then.
        return;
    }
    assert!(
        none.stack.starts_with("system-ui") || none.stack.starts_with("sans-serif"),
        "the default is not the platform's: {}",
        none.stack
    );
    assert!(
        !none.stack.contains("Inter"),
        "the embedded face is the default again: {}",
        none.stack
    );
}

/// The embedded face answers when the platform offers nothing, which is the whole reason it is
/// still loaded: a container image with no fonts, a target with no font service.
#[test]
fn the_embedded_face_answers_when_the_platform_has_nothing() {
    let ctx = TextContext::new();
    ctx.load_font(DEFAULT_FONT);
    let name = embedded_family(&ctx);
    let none = choice(&ctx, None);
    assert_eq!(none.canonical.as_deref(), Some(name.as_str()));
    assert_eq!(none.stack, format!("{name}, sans-serif"));
}

/// With no platform face either, the app's own face answers last: an app that ships one face and
/// names it nowhere still renders type instead of nothing.
#[test]
fn the_face_an_app_registers_answers_last() {
    let ctx = TextContext::new();
    ctx.load_font_named("Brand", EMOJI_FONT);
    let none = choice(&ctx, None);
    assert_eq!(
        none.canonical.as_deref(),
        Some("Noto Color Emoji"),
        "the family the face carries is the canonical name, not the declared spelling"
    );
}

/// A request the collection cannot answer falls to the default rather than to nothing: a typo'd
/// family name is a wrong-looking run, not an invisible one.
#[test]
fn an_unknown_family_still_names_a_face() {
    let ctx = TextContext::new();
    ctx.load_font(DEFAULT_FONT);
    let name = embedded_family(&ctx);
    let typo = choice(&ctx, Some("No Such Face"));
    assert_eq!(typo.canonical.as_deref(), Some(name.as_str()));
    assert!(
        typo.stack.starts_with(&name),
        "the default face answers a name nobody knows: {}",
        typo.stack
    );
}

/// With no face at all there is nothing to name, and the shaper is left with its own default rather
/// than with an empty family that would shape `.notdef` for every codepoint.
#[test]
fn an_empty_collection_lowers_to_no_list() {
    let ctx = TextContext::new();
    let none = choice(&ctx, None);
    assert_eq!(none.canonical, None);
    assert_eq!(none.stack, "", "nothing to push: the shaper's default stands");
}

/// The platform's own faces are reachable, which is the whole point: `mono` on a machine that has a
/// monospace family resolves to one, and the request never falls back to the bundled face.
#[test]
fn a_generic_reaches_the_platform_face() {
    let ctx = TextContext::with_system_fonts();
    let mono = choice(&ctx, Some("mono"));
    let Some(platform) = mono.canonical else {
        // A machine with no monospace family has nothing to prove; CI images are like this.
        return;
    };
    assert_eq!(mono.stack, "monospace");
    assert_ne!(
        platform, "Inter",
        "a monospace request landed on the bundled sans face"
    );
}
