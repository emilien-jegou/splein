// Responsibility: The typography module — shaping stack, fonts, selection,
// the text leaf, and the [`TextElement`] builder.
//
// Owns the entire text pipeline: font database → shaper (Parley) → line runs
// → [`TextLayout`] with its embedded [`GlyphRun`](riode_core::scene::GlyphRun).
// The leaf measures/paints against this module's retained shaper ([`shared_text`]);
// the engines raster from the run data (`riode-engine-wgpu::glyph`); the scene
// command carries the run as pure data. The engine core never learns any of it.

mod setters;

use std::sync::{Arc, OnceLock};

use riode_core::dsl::primitive::PrimitiveProps;
use riode_core::foundation::LayerPaint;

use riode_core::reactive::prop::{IntoProp, Prop};
use riode_core::tree::binding::{DynamicBindings, PrimitivePaint};
use riode_core::tree::kind::PrimitiveDirt;
use std::rc::Rc;

use crate::text::config::TextSpan;
use crate::text::leaf::TextLeaf;
use riode_primitives_macros::LeafElement;

// ── Public surface (long-form module map) ────────────────────────────────

pub mod align;
pub mod axes;
pub mod balance;
pub mod cache;
pub mod caret_edges;
pub mod config;
pub mod context;
pub mod decoration;
pub mod engine;
#[cfg(feature = "text")]
pub(crate) mod family;
pub mod fonts;
pub mod glyph;
pub mod layout;
pub mod leaf;
pub(crate) mod min_content;
pub mod normalize;
pub mod overflow;
pub(crate) mod paint;
pub mod into_text;
pub mod props;
pub mod props_settle;
pub mod caret;
pub mod runs;
pub mod selection;
pub mod settle;
pub mod shape;
pub mod split;
pub mod span_click;
#[doc(hidden)]
pub mod syntax;
pub mod wrap;

// Shaping-dependent, like the other text probes: the stub engine shapes nothing, so a coverage table
// over faces is a `text` test.
#[cfg(all(test, feature = "text"))]
#[path = "script_coverage_tests.rs"]
mod script_coverage_tests;

// The stub engine's probes, gated to the configuration they describe: a build without a shaper.
#[cfg(all(test, not(feature = "text")))]
#[path = "stub_tests.rs"]
mod stub_tests;

pub use align::TextAlign;
pub use axes::{LetterSpacing, Variations};
pub use cache::ShapedTextCache;
pub use caret_edges::{caret_edges, cluster_step, snap_to_edge};
pub use caret::{CaretBlink, CaretTheme};
pub use config::{LineHeight, TextConfig, TextInput, TextShapeParams};
pub use span_click::SpanClick;
pub use context::TextContext;
pub use decoration::TextDecoration;
pub use engine::ParleyEngine;
pub use fonts::{FontData, FontId, FontStyle, FontVariation};
pub use glyph::{GlyphKey, ShapedGlyph, ShapedLine};
pub use layout::TextLayout;
pub use overflow::TextOverflow;
pub use into_text::IntoText;
pub use props::{text_color, TextViewProp};
pub use selection::{
    caret_at_point, caret_line_col, caret_rect, expand_selection, grapheme_boundaries, is_word_char,
    line_byte_ranges, move_grapheme, selection_rects, snap_to_boundary, word_bounds, word_edge,
    SelectionGranularity, TextSelection, CARET_WIDTH,
};
pub use riode_core::input::CaretAffinity;
pub use props_settle::PropSettle;
pub use settle::TextPlacement;
pub use split::{split_pieces, SplitGranularity, SplitPiece};
pub use wrap::TextWrap;

/// The embedded default typeface (Inter variable), so applications render
/// type out-of-the-box when they configure no fonts of their own.
pub const DEFAULT_FONT: &[u8] = include_bytes!("../../assets/inter-var.ttf");
/// The colour emoji face this project vendors — Noto Color Emoji 2.051, SIL OFL 1.1.
///
/// A **CBDT/CBLC** face: its emoji are PNG pictures in bitmap strikes, which is the representation the
/// glyph pipeline needed before it could draw one at all. It is not the default family and it is in no
/// fallback chain — an app registers it and names it on the runs that want emoji:
///
/// ```ignore
/// riode::text::load_font(riode::text::EMOJI_FONT);
/// // then, in a view: <text font-family="Noto Color Emoji">"an emoji"</text>
/// ```
///
/// It costs 10 MB inside the binary that references it, which is why nothing references it for you.
/// `crates/primitives/assets/README.md` carries the licence and the reason it is committed.
pub const EMOJI_FONT: &[u8] = include_bytes!("../../assets/noto-color-emoji.ttf");


// ── The retained shaping service ─────────────────────────────────────────
//
// Leaves must shape at measure time, and leaves are constructed in user code
// before any `App` exists — so the shaping engine is a lazily-initialized
// module singleton inside the text subsystem itself, not an engine field.
// The first [`shared_text`] call constructs it; font bytes load into the
// same instance at bootstrap (`load_font`).

static SHARED_TEXT: OnceLock<Arc<TextContext>> = OnceLock::new();

/// The retained shaping context, self-initializing on first use.
pub fn shared_text() -> Arc<TextContext> {
    SHARED_TEXT
        .get_or_init(|| Arc::new(TextContext::new()))
        .clone()
}

/// Loads font bytes into the retained shaping context (and thereby into
/// every glyph run it produces, for the engines to raster from).
///
/// The face answers to the family name in its own `name` table. To also answer
/// to a name of your choosing, [`load_font_named`] — which is what
/// `App::config().font(name, bytes)` does.
pub fn load_font(bytes: &[u8]) {
    shared_text().load_font(bytes)
}

/// Loads font bytes such that `font-family="<name>"` selects the face.
///
/// The `name` table name keeps working; this adds the caller's word for the
/// same face, and a declared name wins where both spell it.
pub fn load_font_named(name: &str, bytes: &[u8]) {
    shared_text().load_font_named(name, bytes)
}

/// Loads a font file from disk into the retained shaping context.
pub fn load_font_file(path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
    shared_text().load_font_file(path)
}

/// Adds the platform's own fonts to the retained shaping context, once.
///
/// This is what makes text belong to the machine it renders on: a run with no `font-family` draws
/// in the platform's UI face, `font-family="mono"` reaches the reader's monospace, and a script the
/// bundled Inter does not cover — Han, Arabic, Hebrew, Devanagari — reaches a face that does.
///
/// An application calls it once at startup, before the first frame; `App::config()` does that for
/// you. It is deliberately **not** the default: a context that scans the platform answers differently
/// on every machine, and a test that measures type should not move with the reviewer's desktop. The
/// cost is the platform's font enumeration, paid once — tens of milliseconds on Linux, bounded by
/// the machine's font count.
pub fn use_system_fonts() {
    shared_text().use_system_fonts();
}

/// Whether Y placement of resting glyph runs snaps to whole pixels
/// (bitmap-rasterizer crispness) — `false` keeps quarter-glide subpixel
/// placement. The debug tooling's `B` key toggles it.
pub static BASELINE_SNAP_Y: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(true);

/// Reads the baseline Y-snap policy.
#[inline]
pub fn baseline_snap_y() -> bool {
    BASELINE_SNAP_Y.load(std::sync::atomic::Ordering::Relaxed)
}

/// Toggles the baseline Y-snap policy, returning the new value.
pub fn toggle_baseline_snap_y() -> bool {
    let v = !BASELINE_SNAP_Y.load(std::sync::atomic::Ordering::Relaxed);
    BASELINE_SNAP_Y.store(v, std::sync::atomic::Ordering::Relaxed);
    v
}

// ── TextElement: the authoring builder ───────────────────────────────────

#[derive(Clone)]
struct TextPropEntry {
    dynamic: bool,
    active: Option<Rc<dyn Fn() -> bool>>,
    apply: Rc<dyn Fn(&mut TextConfig) -> bool>,
}

#[derive(Clone, LeafElement)]
#[leaf_element(core = riode_core, build = false)]
pub struct TextElement {
    pub props: PrimitiveProps,
    pub content: Prop<String>,
    /// An explicit face index, when the caller resolved one instead of naming a family.
    pub font_id: Option<FontId>,
    /// Styled byte ranges within the content — `append_span` writes them.
    pub spans: Vec<TextSpan>,
    /// Notified with the new content after every edit.
    pub on_input: Option<TextInput>,
    /// Every other typography value: one entry per `text:` attribute, in write order.
    text_prop_entries: Vec<TextPropEntry>,
    /// The stacking level as a prop, when a signal was written.
    ///
    /// A run's `z` is not an entry in the list above: that list is typography, and this one changes
    /// no box and no glyph — it is the node's own depth, which a leaf states through
    /// [`DynamicBindings::z_index`](riode_core::tree::binding::DynamicBindings) like a group does.
    /// `text("x").z(2)` and `text("x").z({@depth})` are the same setter; only the storage differs.
    pub live_z: Option<Prop<i32>>,
}

pub fn text<P: IntoText>(content: P) -> TextElement {
    TextElement {
        props: PrimitiveProps::default(),
        content: content.into_text(),
        font_id: None,
        spans: Vec::new(),
        on_input: None,
        text_prop_entries: Vec::new(),
        live_z: None,
    }
}

pub fn build() -> TextElement {
    text("")
}

/// Builds one unstyled run — the factory a container hands to a text child when it
/// has no typography of its own to lend.
///
/// This is the shape [`IntoSplice`] wants for its `run` argument, so a `String` child
/// of a component (which owns no `text:` template) still becomes a visible run instead
/// of needing a `<text>` wrapper at every call site.
///
/// [`IntoSplice`]: riode_core::dsl::IntoSplice
pub fn run(content: Prop<String>) -> riode_core::dsl::Element {
    use riode_core::dsl::IntoElement as _;
    build().child(content).into_leaf().into_element()
}

impl TextElement {
    /// The content so far, when it is a static string.
    fn is_static_text(&self) -> bool {
        matches!(self.content, Prop::Static(_))
    }

    fn static_text(&self) -> String {
        match &self.content {
            Prop::Static(s) => s.clone(),
            _ => String::new(),
        }
    }

    /// Applies a text-owned named property. Its marker is resolved by Rust;
    /// group paint props cannot satisfy the `TextViewProp` bound.
    pub fn prop<P: TextViewProp>(mut self, args: impl IntoProp<P::Args>) -> Self {
        self.add_prop::<P>(args.into_prop(), None);
        self
    }

    /// Applies a text-owned named property while its condition holds.
    pub fn prop_when<P: TextViewProp>(
        mut self,
        condition: impl Fn() -> bool + 'static,
        args: impl IntoProp<P::Args>,
    ) -> Self {
        self.add_prop::<P>(args.into_prop(), Some(Rc::new(condition)));
        self
    }

    fn add_prop<P: TextViewProp>(
        &mut self,
        args: Prop<P::Args>,
        active: Option<Rc<dyn Fn() -> bool>>,
    ) {
        let dynamic = args.is_dynamic() || active.is_some();
        let apply = Rc::new(move |config: &mut TextConfig| {
            let before = config.clone();
            P::apply(args.evaluate(), config);
            *config != before
        });
        self.text_prop_entries.push(TextPropEntry {
            dynamic,
            active,
            apply,
        });
    }

    pub fn child<P: IntoText>(mut self, content: P) -> Self {
        self.content = content.into_text();
        self
    }

    pub fn text<P: IntoText>(mut self, content: P) -> Self {
        self.content = content.into_text();
        self
    }

    /// Appends one unstyled run to a paragraph built from several.
    ///
    /// Static content only: a span's range is a byte range of the
    /// concatenated string, and a dynamic piece inside styled runs would
    /// shift every range after it (T5.3). Mixing the two **panics in debug
    /// builds** and drops the run with a log in release — the same no-crash
    /// contract as the foundation literals, because ranges are byte offsets
    /// and no fallback can keep them consistent.
    pub fn append(mut self, content: impl Into<String>) -> Self {
        let content = content.into();
        if !self.is_static_text() {
            let msg =
                "riode: `append` needs the content to stay static; interpolate outside the paragraph";
            #[cfg(debug_assertions)]
            panic!("{msg}");
            #[cfg(not(debug_assertions))]
            {
                tracing::error!("{msg}; the run is dropped");
                return self;
            }
        }
        self.content = Prop::Static(self.static_text() + &content);
        self
    }

    /// Appends one styled run: the text joins the paragraph and the style
    /// applies to exactly the bytes this call adds.
    ///
    /// Like [`Text::append`], static content only: a dynamic piece inside
    /// styled runs would shift every span range after it.
    pub fn append_span(
        mut self,
        content: impl Into<String>,
        style: TextSpan,
    ) -> Self {
        let content = content.into();
        if !self.is_static_text() {
            let msg = "riode: `append_span` needs the content to stay static; interpolate outside the paragraph";
            #[cfg(debug_assertions)]
            panic!("{msg}");
            #[cfg(not(debug_assertions))]
            {
                tracing::error!("{msg}; the run is dropped");
                return self;
            }
        }
        let start = self.static_text().len();
        self.content = Prop::Static(self.static_text() + &content);
        self.spans.push(TextSpan {
            start,
            end: self.static_text().len(),
            ..style
        });
        self
    }

    /// The config this run builds before any named property is applied.
    ///
    /// Only the three facts a leaf owns and an attribute cannot state: the content it was built
    /// with, the spans `append_span` recorded, and the edit callback. Every typography value is an
    /// entry, so this is `TextConfig::default()` plus those — which is why a value cannot be
    /// half-declared (a builder field that a setter forgot to copy).
    pub fn base_config(&self) -> TextConfig {
        let resolved = match &self.content {
            Prop::Static(s) => s.clone(),
            _ => String::new(),
        };
        TextConfig {
            content: resolved,
            spans: self.spans.clone(),
            on_input: self.on_input.clone(),
            font_id: self.font_id,
            ..TextConfig::default()
        }
    }

    /// The config this run builds, every named property applied — what a leaf paints from.
    ///
    /// A builder field is not the answer for an attribute that is an entry: `color=` is deferred, so
    /// asking the run for its ink means asking the config.
    pub fn resolved_config(&self) -> TextConfig {
        let mut config = self.base_config();
        for entry in &self.text_prop_entries {
            (entry.apply)(&mut config);
        }
        config
    }

    pub fn into_leaf(self) -> riode_core::dsl::primitive_def::PrimitiveDef {
        let dynamic = self.content.is_dynamic();
        let mut config = self.base_config();
        let paint_dynamic = self.text_prop_entries.iter().any(|entry| entry.dynamic);
        if !paint_dynamic {
            for entry in &self.text_prop_entries {
                (entry.apply)(&mut config);
            }
        }
        let primitive_binding = if !paint_dynamic {
            None
        } else {
            let entries = self.text_prop_entries.clone();
            let base = self.base_config();
            Some(Rc::new(move |primitive: &mut dyn std::any::Any| {
                let Some(config) = primitive.downcast_mut::<TextConfig>() else {
                    return PrimitiveDirt::None;
                };
                let before = config.clone();
                // Every value an entry owns is restated from scratch each drain, so an arm that
                // goes off withdraws without a rebuild. The content is the leaf's own — an edit or
                // the content binding wrote it — so it is carried across rather than reset.
                *config = TextConfig {
                    content: std::mem::take(&mut config.content),
                    ..base.clone()
                };
                for entry in &entries {
                    if entry.active.as_ref().is_none_or(|active| active()) {
                        (entry.apply)(config);
                    }
                }
                config.dirt_since(&before)
            }) as PrimitivePaint)
        };
        // A run has no box, so its blend cannot be a glyph attribute: it is the *layer* the run lands
        // in. The config owns the value (that is where an attribute writes it, statically, under an
        // arm or through a producer) and it is translated here into the leaf's paint bundle — the one
        // field of a node that states how its content composites. A live value needs both halves:
        // the paint bundle *now*, and a paint binding so a drain re-composites instead of painting
        // the mode the run was built with forever.
        let base_config = self.base_config();
        // The depth, read once for the node's first style and bound for every drain after: a static
        // `z` costs the `Static` clone calls nothing, and a live one restates itself in place.
        let live_z = self.live_z;
        let mut props = self.props;
        if let Some(z) = &live_z {
            props.core.z = z.evaluate();
        }
        let unblended = props.paint.clone();
        props.paint = landed(&unblended, config.blend);
        let paint_binding = if !paint_dynamic {
            None
        } else {
            let entries = self.text_prop_entries.clone();
            let base_config = base_config.clone();
            let unblended = unblended.clone();
            Some(Rc::new(move || {
                let mut config = base_config.clone();
                for entry in &entries {
                    if entry.active.as_ref().is_none_or(|active| active()) {
                        (entry.apply)(&mut config);
                    }
                }
                landed(&unblended, config.blend)
            }) as Rc<dyn Fn() -> LayerPaint>)
        };
        riode_core::dsl::primitive_def::PrimitiveDef {
            props,
            primitive: Rc::new(TextLeaf::new(config)),
            bindings: DynamicBindings {
                content: self.content.dynamic_closure(),
                z_index: live_z.as_ref().and_then(Prop::dynamic_closure),
                primitive_paint: primitive_binding,
                paint: paint_binding,
                ..Default::default()
            },
            dynamic,
            paint_dynamic,
        }
    }
}

/// The run's paint bundle with its landing blend stated, or with none stated when the mode is the
/// identity.
///
/// One function for both halves of the translation — the value the leaf mounts with and the one a
/// drain recomputes — so a static run and a live one cannot disagree about what `normal` means: no
/// composite chain at all, and a non-normal mode a chain of exactly that landing pass, which is what
/// [`LayerPaint::requires_isolation`] reads to decide the run needs a layer.
fn landed(paint: &LayerPaint, mode: riode_core::foundation::BlendMode) -> LayerPaint {
    let mut paint = paint.clone();
    paint.composite = (!mode.is_normal()).then(|| riode_core::foundation::Chain::from(mode));
    paint
}

#[cfg(test)]
#[path = "interpolation_tests.rs"]
mod interpolation_tests;

#[cfg(all(test, feature = "text"))]
#[path = "font_mutation_tests.rs"]
mod font_mutation_tests;

#[cfg(all(test, feature = "text"))]
#[path = "family_tests.rs"]
mod family_tests;

#[cfg(all(test, feature = "text"))]
mod run_tests {
    use super::*;
    use parley::fontique::GenericFamily;
    use riode_core::foundation::Constraints;

    /// A name declared when the bytes load is a family `font-family` can spell:
    /// resolution reaches the collection through the declared name, and the
    /// face it lands on is the one whose bytes were loaded.
    #[test]
    fn a_declared_family_name_resolves_to_the_face_it_named() {
        let ctx = TextContext::new();
        ctx.load_font_named("Display", include_bytes!("../../assets/inter-var.ttf"));
        let canonical = ctx.engine.blob_families.lock()[0]
            .first()
            .cloned()
            .expect("the loaded face declares a family");
        assert_eq!(
            ctx.engine.declared_families.lock().get("Display"),
            Some(&canonical),
            "the declared name is not recorded against the loaded face"
        );
        let mut fcx = ctx.engine.font_ctx.lock();
        assert_eq!(
            ctx.engine
                .resolve_family(&mut fcx, None, Some("Display"))
                .canonical,
            Some(canonical),
            "a declared name does not resolve to its face"
        );
    }

    /// Loading bytes without a name declares nothing: `font-family` must fall
    /// back to the `name` table, so an invented name is not silently accepted as
    /// if it were a family.
    #[test]
    fn bytes_loaded_without_a_name_declare_no_family() {
        let ctx = TextContext::new();
        ctx.load_font(include_bytes!("../../assets/inter-var.ttf"));
        assert!(ctx.engine.declared_families.lock().is_empty());
    }

    /// The colour face is reachable by name, which is the path an app takes for an emoji run.
    ///
    /// This is the whole chain's first link: the engine can rasterize, atlas and draw a colour glyph
    /// (`glyph_colour.rs` in the wgpu crate proves the last three), and this proves shaping hands it
    /// one — the family resolves to the vendored CBDT face, and the codepoint is a real glyph in it
    /// rather than `.notdef`.
    #[test]
    fn an_emoji_run_in_the_colour_face_shapes_to_a_real_glyph() {
        let ctx = TextContext::new();
        ctx.load_font(EMOJI_FONT);
        let cfg = TextConfig {
            content: "\u{1F600}".to_string(),
            size: 16.0,
            family: Some("Noto Color Emoji".to_string()),
            ..TextConfig::default()
        };
        let layout = ctx.shape_config(&cfg, Constraints::loose(400.0, f32::INFINITY), false);

        let face = layout.run.fonts.first().expect("the run names a face");
        assert_eq!(
            face.data.bytes.len(),
            EMOJI_FONT.len(),
            "the family resolved to the colour face, not to the UI face"
        );
        let glyph = layout.run.lines[0].glyphs.first().expect("one glyph");
        assert_ne!(glyph.id, 0, "the emoji is `.notdef`: the face did not map it");
    }

    /// An emoji inside a Latin sentence reaches a face **when the collection has one**, and this is
    /// the side that used to be a limitation: the shaper selects per cluster, chaining the `emoji`
    /// generic after the run's families and the platform's per-script fallbacks behind them.
    ///
    /// What a *registered* face cannot do is be found that way — bytes handed over at startup join no
    /// generic list, so a colour face loaded by an app is reachable by name or not at all. That half is
    /// hermetic and states exactly it; the platform half is the machine's business and says so.
    #[test]
    fn an_emoji_inside_a_latin_run_reaches_a_face_when_the_collection_has_one() {
        let cfg = TextConfig {
            content: "a\u{1F600}b".to_string(),
            size: 16.0,
            ..TextConfig::default()
        };
        let shapes_to_notdef = |ctx: &TextContext| {
            let layout = ctx.shape_config(&cfg, Constraints::loose(400.0, f32::INFINITY), false);
            layout.run.lines[0].glyphs.iter().any(|glyph| glyph.id == 0)
        };

        let hermetic = TextContext::new();
        hermetic.load_font(DEFAULT_FONT);
        hermetic.load_font(EMOJI_FONT);
        assert!(
            shapes_to_notdef(&hermetic),
            "a registered colour face joined a generic list, which it cannot do: this probe is stale"
        );

        let platform = TextContext::with_system_fonts();
        let has_emoji = {
            let mut fcx = platform.engine.font_ctx.lock();
            let first = fcx
                .collection
                .generic_families(GenericFamily::Emoji)
                .next();
            first.is_some()
        };
        if has_emoji {
            assert!(
                !shapes_to_notdef(&platform),
                "the platform has an emoji family and the sentence still lost its emoji"
            );
        }
    }

    /// The full run-construction path: a loaded font must reach the scene
    /// IR with resolvable per-glyph font indices — this is what the engines'
    /// rasterizers consume.
    #[test]
    fn glyph_run_carries_resolvable_fonts() {
        let ctx = TextContext::new();
        ctx.load_font(include_bytes!("../../assets/inter-var.ttf"));
        let cfg = TextConfig {
            content: "Hello, shapes!".to_string(),
            size: 16.0,
            ..TextConfig::default()
        };
        let layout = ctx.shape_config(&cfg, Constraints::loose(400.0, f32::INFINITY), false);
        assert!(!layout.lines.is_empty(), "shaping produced no lines");
        assert!(!layout.run.fonts.is_empty(), "glyph run carries no fonts");
        for line in &layout.run.lines {
            for g in &line.glyphs {
                assert!(
                    (g.font as usize) < layout.run.fonts.len(),
                    "glyph font index {} out of range ({} fonts)",
                    g.font,
                    layout.run.fonts.len()
                );
            }
        }
    }

    /// A span's *size* survives lowering: a 24 px span inside a 12 px paragraph advances from the
    /// styled run and rasterizes at 24 px.
    ///
    /// The glyph identity already hashed the run's size, but the size itself was dropped on the way
    /// out — every glyph took its line's base size, so the renderer asked for 12 px coverage of a
    /// glyph whose advances were shaped at 24. The size is now per glyph, on both sides of the scene
    /// boundary.
    #[test]
    fn a_span_keeps_its_own_raster_size_through_the_scene() {
        let ctx = TextContext::new();
        ctx.load_font(include_bytes!("../../assets/inter-var.ttf"));
        let cfg = TextConfig {
            content: "plain BIG plain".to_string(),
            size: 12.0,
            spans: vec![TextSpan::new(6, 9).size(24.0.into())],
            ..TextConfig::default()
        };
        let layout = ctx.shape_config(&cfg, Constraints::loose(400.0, f32::INFINITY), false);
        let in_span = |cluster: usize| (6..9).contains(&cluster);

        let shaped = layout.lines[0].glyphs.as_slice();
        assert!(
            shaped.iter().any(|g| in_span(g.cluster) && g.size == 24.0),
            "the shaped glyph kept its run's size"
        );
        assert!(
            shaped.iter().any(|g| !in_span(g.cluster) && g.size == 12.0),
            "the surrounding text kept the paragraph's size"
        );

        // The same answer after projection: what the engine rasterizes from.
        let projected = layout.run.lines[0].glyphs.as_slice();
        assert!(
            projected.iter().any(|g| g.size == 24.0),
            "the scene dropped the span's size and left the line's"
        );
        assert!(
            projected.iter().any(|g| g.size == 12.0),
            "the scene flattened every glyph to one size"
        );
    }

    /// A span's style reaches the shaper: the bytes inside the span shape to
    /// different glyphs than the same text at the base weight (T5.3).
    ///
    /// The witness is a *variable* axis, and the face that carries one here is the loaded Inter: a
    /// context that scanned the platform would answer with whatever face the machine prefers, and a
    /// static one makes every weight the same glyph.
    #[test]
    fn a_span_weights_its_own_bytes_only() {
        let ctx = TextContext::new();
        ctx.load_font(include_bytes!("../../assets/inter-var.ttf"));
        let base = TextConfig {
            content: "plain BOLD plain".to_string(),
            size: 16.0,
            ..TextConfig::default()
        };
        let styled = TextConfig {
            spans: vec![TextSpan::new(6, 10).weight(800)],
            ..base.clone()
        };
        let a = ctx.shape_config(&styled, Constraints::loose(400.0, f32::INFINITY), false);
        let b = ctx.shape_config(&base, Constraints::loose(400.0, f32::INFINITY), false);
        // Single line expected; compare the span's glyphs against the base's.
        let span_glyphs = &a.lines[0].glyphs;
        let base_glyphs = &b.lines[0].glyphs;
        assert_eq!(span_glyphs.len(), base_glyphs.len());
        let span_keys: Vec<_> = span_glyphs[6..10].iter().map(|g| g.cache_key).collect();
        let base_keys: Vec<_> = base_glyphs[6..10].iter().map(|g| g.cache_key).collect();
        assert_ne!(
            span_keys, base_keys,
            "the span's bytes must shape at the heavier weight"
        );
        // Bytes outside the span shape identically.
        let before_a: Vec<_> = span_glyphs[..6].iter().map(|g| g.cache_key).collect();
        let before_b: Vec<_> = base_glyphs[..6].iter().map(|g| g.cache_key).collect();
        assert_eq!(before_a, before_b, "unspanned bytes keep the base style");
    }

    /// A span's colour reaches the paint: one glyph run per colour, the
    /// span's run carrying only its glyphs (T5.3).
    #[test]
    fn a_span_colours_its_own_bytes_only() {
        let ctx = TextContext::new();
        ctx.load_font(include_bytes!("../../assets/inter-var.ttf"));
        let base_color = riode_core::foundation::Color::BLACK;
        let link_color = riode_core::foundation::Color::from(0x6366F1);
        let cfg = TextConfig {
            content: "plain LINK plain".to_string(),
            size: 16.0,
            color: base_color,
            spans: vec![TextSpan::new(6, 10).color(link_color)],
            ..TextConfig::default()
        };
        let layout = ctx.shape_config(&cfg, Constraints::loose(400.0, f32::INFINITY), false);
        assert_eq!(
            layout.runs_by_color.len(),
            2,
            "one run per colour, base and link"
        );
        assert_eq!(layout.runs_by_color[0].0, base_color);
        assert_eq!(layout.runs_by_color[1].0, link_color);
        let total: usize = layout.run.lines.iter().map(|l| l.glyphs.len()).sum();
        let split: usize = layout
            .runs_by_color
            .iter()
            .map(|(_, run)| run.lines.iter().map(|l| l.glyphs.len()).sum::<usize>())
            .sum();
        assert_eq!(split, total, "the per-colour runs partition the glyphs");
        let link_glyphs: usize = layout.runs_by_color[1]
            .1
            .lines
            .iter()
            .map(|l| l.glyphs.len())
            .sum();
        assert!(link_glyphs > 0 && link_glyphs < total, "only the link's glyphs");
    }

    /// The paragraph builder: spans land as byte ranges of the concatenation.
    #[test]
    fn the_paragraph_builder_concatenates_and_ranges() {
        let el = build()
            .append("By continuing you agree to the ")
            .append_span("Terms", TextSpan::default().weight(600))
            .append(".");
        assert_eq!(el.static_text(), "By continuing you agree to the Terms.");
        assert_eq!(el.spans.len(), 1);
        assert_eq!(el.spans[0].start, 31);
        assert_eq!(el.spans[0].end, 36);
    }
}
