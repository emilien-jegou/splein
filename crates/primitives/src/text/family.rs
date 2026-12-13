// Responsibility: Which face a `font-family` request lowers to — the one family it names, and the
// CSS list the shaper is handed.

// Two different questions live here, and keeping them apart is the point of the module. *Which
// family did the author mean?* is answered from the app's own declarations and the platform's
// collection. *What does the shaper get?* is a CSS `font-family` list, which can name more than one
// family so a glyph the first cannot draw still lands somewhere.
//
// Nothing in here knows about shaping, caches, glyph atlases or the engine that owns a collection:
// it is a pure lowering from a request plus a collection to a choice. The engine adds the caching.

use parley::fontique::GenericFamily;
use parley::FontContext;
use rustc_hash::FxHashMap;

/// What a `font-family` request lowered to.
///
/// The two fields are not the same question. `canonical` is the one family the request *resolved
/// to* — optical sizing asks about it, and it is what makes an otherwise opaque CSS string
/// answerable. `stack` is the CSS list pushed on the builder, and it can name more than one family:
/// a request that reaches a face by name still appends `sans-serif`, so a glyph that face lacks
/// lands on the platform's default face rather than on `.notdef`.
///
/// Both are `None`/empty only when the collection holds nothing to name at all — a build with the
/// text feature off, or a measurement over no faces. A released build always has one.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct FamilyChoice {
    /// The family the request resolved to. `None` when the collection cannot name one.
    pub(crate) canonical: Option<String>,
    /// The CSS `font-family` list handed to the shaper. Empty when nothing resolved.
    pub(crate) stack: String,
}

impl FamilyChoice {
    /// A request that resolved to one named family: the family first, the default generic after it.
    ///
    /// The trailing generic is the difference between "this face or nothing" and the CSS
    /// `font-family: SomeFace` a reader expects.
    fn named(canonical: String) -> Self {
        Self {
            stack: format!("{canonical}, {FALLBACK_GENERIC}"),
            canonical: Some(canonical),
        }
    }

    /// A request that named a generic keyword: the keyword is kept as spelled.
    ///
    /// Expanding it into the families behind it would freeze the platform's list into a cache: a
    /// font installed while the app runs would then be invisible to it. `canonical` still names the
    /// first family of that list, because optical sizing needs a face to ask for an axis.
    fn generic(fcx: &mut FontContext, generic: GenericFamily) -> Self {
        let first = fcx.collection.generic_families(generic).next();
        let canonical = first.and_then(|id| fcx.collection.family_name(id).map(str::to_string));
        Self {
            canonical,
            stack: generic.to_string(),
        }
    }
}

/// The generic a named request appends, and the one a run with no platform faces falls back to.
///
/// This is CSS's own default and the whole fallback policy in one word: the face the author named
/// answers first, and what it cannot draw comes from the platform's sans face. An author who wants
/// a *class* of face asks for the generic — `font-family="mono"` — and that keyword is handed over
/// unresolved, so the platform's whole monospace chain applies to every glyph.
const FALLBACK_GENERIC: &str = "sans-serif";

/// The generics a run with no `font-family` is built from, in order.
///
/// `system-ui` is the platform's own UI face (SF, Segoe UI, Cantarell …); `sans-serif` stands in
/// when the platform names no UI font. Both are keywords rather than families, so every glyph,
/// whatever its script, keeps the platform's own chain behind it.
const DEFAULT_GENERICS: &[GenericFamily] = &[GenericFamily::SystemUi, GenericFamily::SansSerif];

/// The generic a `font-family` spelling asks for, or `None` when the spelling names a family.
///
/// Every CSS generic keyword is accepted, plus the two short forms applications actually write:
/// `mono` and `sans`. Keywords are reserved in CSS, so a spelling that resolves to one never also
/// selects a family that happens to carry the same name.
pub(crate) fn generic(request: &str) -> Option<GenericFamily> {
    match request {
        "mono" => Some(GenericFamily::Monospace),
        "sans" => Some(GenericFamily::SansSerif),
        other => GenericFamily::parse(other),
    }
}

/// The app-supplied half of resolution: what a call site declared, and what its bytes carry.
///
/// Both are indices the engine maintains as faces load; resolution reads them and never writes.
pub(crate) struct FamilySources<'a> {
    /// A declared spelling → the family the bytes that answered to it carry.
    pub(crate) declared: &'a FxHashMap<String, String>,
    /// The families each loaded blob carries, indexed by load order.
    pub(crate) loaded: &'a [Vec<String>],
}

impl FamilySources<'_> {
    /// The canonical family a declared name stands for, when that family is in the collection.
    ///
    /// A declaration whose family never made it in would resolve to nothing, so it is checked here
    /// rather than trusted.
    fn declared_family(&self, fcx: &mut FontContext, request: &str) -> Option<String> {
        let canonical = self.declared.get(request)?.clone();
        fcx.collection
            .family_id(&canonical)
            .is_some()
            .then_some(canonical)
    }

    /// The first family of a loaded blob, by load order.
    fn loaded_family(&self, blob: usize) -> Option<String> {
        self.loaded.get(blob).and_then(|names| names.first()).cloned()
    }

    /// The first family any loaded blob carries, in load order.
    fn first_loaded(&self) -> Option<String> {
        self.loaded.iter().find_map(|names| names.first().cloned())
    }
}

/// Lowers a `font-family` request to the family it means and the CSS list to shape with.
///
/// The request is answered in this order, and each rung is a statement about whose word wins:
///
/// 1. **A declared name** — the spelling a call site gave when it loaded the bytes
///    (`App::config().font("Commit Mono", …)`). It is the caller's own word, so it wins outright.
/// 2. **A generic keyword** — `mono`, `sans`, or any CSS generic. Reserved in CSS, so it never also
///    selects a family that happens to carry the same name, and it is what makes the request reach
///    the reader's own face.
/// 3. **A family the collection knows** — the face's `name` table, or a platform family by name.
/// 4. **The blob's first family** — a call site that handed a face over directly, ignoring names.
/// 5. **The default** — the platform's own UI face, then its sans face, then the app's own.
///
/// A request that matches nothing falls to rung 5 rather than to nothing: a typo'd family is a
/// wrong-looking run, not an invisible one.
pub(crate) fn resolve(
    fcx: &mut FontContext,
    sources: &FamilySources<'_>,
    blob: Option<usize>,
    request: Option<&str>,
) -> FamilyChoice {
    if let Some(request) = request {
        if let Some(canonical) = sources.declared_family(fcx, request) {
            return FamilyChoice::named(canonical);
        }
        if let Some(generic) = generic(request) {
            return FamilyChoice::generic(fcx, generic);
        }
        if fcx.collection.family_id(request).is_some() {
            return FamilyChoice::named(request.to_string());
        }
    }
    if let Some(first) = blob.and_then(|blob| sources.loaded_family(blob)) {
        return FamilyChoice::named(first);
    }
    platform(fcx).unwrap_or_else(|| embedded(fcx, sources))
}

/// A run that names nothing belongs to the machine: the platform's UI face, then its sans face.
///
/// `None` when the platform offers neither, which is the case of a container image with no fonts.
fn platform(fcx: &mut FontContext) -> Option<FamilyChoice> {
    let mut stack = String::new();
    let mut canonical = None;
    for generic in DEFAULT_GENERICS.iter().copied() {
        let first = fcx.collection.generic_families(generic).next();
        let Some(id) = first else { continue };
        if !stack.is_empty() {
            stack.push_str(", ");
        }
        stack.push_str(&generic.to_string());
        if canonical.is_none() {
            canonical = fcx.collection.family_name(id).map(str::to_string);
        }
    }
    (!stack.is_empty()).then_some(FamilyChoice { canonical, stack })
}

/// The app's own face, for when the platform has none: the first one loaded, in load order.
///
/// The embedded face is loaded first when an app declares no fonts, so this is Inter there and the
/// app's own face otherwise — the same rule, with no name hardcoded either way.
fn embedded(fcx: &mut FontContext, sources: &FamilySources<'_>) -> FamilyChoice {
    let first = sources
        .first_loaded()
        .or_else(|| fcx.collection.family_names().next().map(str::to_string));
    match first {
        Some(name) => FamilyChoice::named(name),
        None => FamilyChoice::default(),
    }
}
