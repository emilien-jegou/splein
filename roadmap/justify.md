# `justify.md` — paragraph justification with fast-justify

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

## Decision

Riode will expose text-line alignment as a `word-align` prop on `<text>`, with values `start`, `end`, `center`, `left`, `right`, and `justify`. `justify` uses fast-justify's paragraph-level line-breaking and spacing algorithm, replacing the existing even-distribution behavior. This is text alignment, not flex/group `justify`.

`word-align` owns the horizontal placement/alignment of text lines. Keep group `justify` independent: it positions child boxes on a container's main axis. Do not retain the old even-gap algorithm as an implicit fallback for `word-align="justify"`; unsupported input or execution must have an explicit, tested policy.

## What “justify” means here

The word is used for related but distinct layout operations:

1. **Flex/container justification** positions or distributes child boxes along a container's main axis. Riode exposes this in flow/group layout (for example, `justify=...` on a row or column). It acts on boxes, not words or glyphs.
2. **Text justification** makes paragraph lines fill their available inline width. Riode's current `<text align="justify">` does this after line breaking by spreading positive slack evenly across whitespace in every line except the last. The proposed `<text word-align="justify">` uses fast-justify instead.
3. **`fast-justify`** jointly chooses paragraph line breaks and computes word- and letter-spacing adjustments for those lines. It aims to avoid the uneven gaps produced by browser-style, one-line-at-a-time justification. It can also hyphenate, hang punctuation, and apply optical margins.

The package name does not mean flexbox `justify-content`; its domain is paragraph typography.

## Proposed DSL

```rust
// Current — text alignment is named align:
<text align="justify">"The paragraph text..."</text>

// Proposed — word-align selects text alignment; justify uses fast-justify:
<text word-align="justify">"The paragraph text..."</text>
```

The six values are the requested vocabulary. `start`/`end` are logical-direction alignment; `left`/`right` are physical alignment; `center` centers lines. `justify` invokes fast-justify. Define default behavior when omitted and how logical versus physical values resolve under text direction. This must not be wired to the flex/group `justify` property.

## Upstream behavior and API

Repository inspected: `https://github.com/aidenybai/fast-justify`, cloned at `/tmp/opencode/fast-justify`. Its README describes the public contract; its implementation is under `packages/fast-justify/src/`.

The core pipeline is numerical and deliberately separate from DOM/font access:

1. `prepare(text, measure)` tokenizes words and caches measured widths for repeated fragments; `measure` is supplied by the caller.
2. `breakLines(prepared, width, options?)` searches candidate paragraph breaks together and scores layouts. Width can also be supplied per line. Its result has lines and aggregate search information.
3. Each returned line includes its source range/break information and spacing values, including `wordSpacing`, `letterSpacing`, `startHang`, and `endHang`; `getLineText` reconstructs displayed line text and includes an inserted hyphen where the chosen break requires one.
4. The caller renders each chosen line in the font that was measured, applying the returned spacing. The README's browser example uses block-level, `white-space: nowrap` spans.

Defaults/options include balanced versus strict fitting, stretch/shrink limits, maximum letter spacing, punctuation/quote hanging, optical protrusion strength, desired last-line fill, and optional line-count policy. Hyphenation dictionaries are separate entry points; preparation can also represent styled and unbreakable runs. `renderStatic`/`compileStatic` are web-oriented static HTML/CSS facilities and are not the core line-breaking API.

The upstream README explicitly limits the algorithm to left-to-right text with spaces; it does not handle bidirectional text or CJK line breaking. These are material limits for a general-purpose framework integration, not incidental implementation details.

## Riode's current text path

The relevant implementation is in `crates/core/riode-elements/src/text/`:

- `align.rs::apply_alignment` implements `TextAlign::{Start, Center, End, Justify}`. For `Justify`, it counts whitespace glyph clusters and shifts later glyph positions by an equal share of positive slack. It does not choose line breaks.
- `shape.rs::shape_text` obtains a wrap width from `Constraints`, shapes text through Parley, extracts `ShapedLine`s, and applies alignment at the final width before building render-side glyph runs.
- `TextShapeParams` in `config.rs` carries text, font/style, size, variations/features, letter spacing, alignment, wrapping, spans, and constraints to shaping.
- `TextConfig` is the `<text>` run's configuration. Its props are exposed through text prop markers and the element schema; shape-affecting changes participate in layout dirt and the shaped-layout cache key.
- `leaf.rs` measures/refits a text run under layout constraints and retains its shaped layout for paint. The shaper already receives actual font settings and width constraints.
- `TextWrap` currently offers `Wrap`, `NoWrap`, and `Balance`. `Balance` is an existing Riode-specific strategy that searches candidate widths but delegates breaking to Parley; it is not Knuth–Plass paragraph fitting.
- A `TextLayout` retains shaped lines and a projected `GlyphRun` used for rendering. Any new spacing/break result must reach these actual shaped glyph positions or equivalent render data before projection; changing only a style label cannot affect output.

The existing surface is consequently already split along the right conceptual lines: line wrapping is `wrap`, while horizontal line placement is `align`. A fast-justify integration should preserve that distinction.

## The integration seam and the hard part

`fast-justify` expects a measurement callback over words/fragments in the exact font/style used for rendering. Riode has access to resolved fonts and Parley shaping, but its normal shaping pass also performs script shaping, fallback, cluster mapping, and styled-span handling. Re-measuring isolated words with a different browser/canvas-like mechanism would not reliably match those shaped runs. Measuring each word through Parley may be possible, but must preserve the same resolved face, variations, features, shaping behavior, and spacing assumptions as the final paragraph.

More importantly, the package returns line strings/ranges and spacing; it does not return Riode's `ShapedGlyph`s. Riode cannot safely throw away its Parley-shaped glyphs and render raw substrings without losing its established shaping, fallback, selection/caret cluster mapping, span colors/styles, and glyph cache identities. A viable adapter must map the solver's selected line boundaries back to Parley cluster boundaries, then place/adjust the retained shaped glyphs consistently with the returned spacing. Hyphenation adds synthetic glyph/content behavior and needs an explicit mapping to a rendered hyphen. Punctuation hanging changes ink bounds and may affect clipping/culling.

Styled spans are another nontrivial seam: upstream supports styled runs when the caller supplies per-style measurements, but Riode spans can change weight, size, face style, and color. The solver's breaks must agree with the actual shaped widths across those ranges. Unbreakable inline spans, selection/caret offsets, explicit newlines, and editing also need defined behavior.

Finally, Riode is Rust/native and GPU-rendered; upstream is a TypeScript library for the web. Adding the npm package itself is not a direct dependency option. Integration would mean porting/reimplementing the solver in Rust, maintaining a bridge/runtime boundary, or invoking an external process—which is not a reasonable per-layout rendering path. Before choosing a port, confirm the upstream license and pin a commit/version; the checked-out README states MIT, but implementation reuse still needs normal license attribution and a source pin.

## Surface options

### A. The `word-align` prop (the chosen surface)

Represent this as a text alignment policy on `TextConfig`, exposed through text prop markers and the schema. `word-align="justify"` selects fast-justify; the old equal-gap pass must not run for that mode. Decide whether unset preserves the current default and whether `align=` remains a compatibility spelling, rather than silently changing either contract.

This keeps the distinction visible to callers and puts behavior at the shaping/layout seam where constraints and font configuration exist. It is not a small prop-only change: it alters shape identity/cache inputs, requires solver integration and line/glyph mapping, and needs fallback/error policy for unsupported scripts and styles.

### B. Encoding it as a text alignment value

Do not encode this as a `justification=` prop: the requested `word-align` vocabulary is the one text alignment surface.

### C. A flex/group prop

Do not integrate this as group `justify` or any flex alignment prop. Those operate on child boxes; `fast-justify` needs the text content, font measurement, and paragraph inline width. Applying it to a row/column would be the wrong abstraction.

### D. Keeping the old equal-gap mechanism as fallback

Do not silently fall back to it after selecting fast justification. Define an explicit unsupported-input outcome and settle whether `align=` remains as a legacy compatibility spelling or is migrated.

## Recommendation

Use `word-align="justify"` for fast-justify and replace the old even-gap implementation for that value. Keep the text prop distinct from flex/group `justify`.

Before implementation, do a focused Rust feasibility spike:

1. Pin and review the upstream solver's exact algorithm, licensing, and API version.
2. Build a small corpus covering plain Latin text, explicit line breaks, styled spans, fallback fonts, ligatures, punctuation, and long/unbreakable words.
3. Compare candidate measurement through Riode's Parley/font database with final Parley-shaped advances; reject a separate approximate measurement path if it causes mismatched line widths.
4. Demonstrate mapping from selected line ranges to retained `ShapedGlyph` clusters, including synthetic hyphens and selection offsets.
5. Measure layout cost/cache behavior against Riode's existing greedy wrapping and `Balance`; the new policy should not impose its cost on ordinary text.
6. State unsupported-script behavior up front. Do not claim general multilingual support while the underlying algorithm is LTR/space-delimited.

The implementation must preserve Riode's shaping/cluster/render contract; if a direct port cannot, document the specific incompatibility and resolve it before exposing a prop that promises fast justification.

## Current status

Research and surface decision recorded; implementation remains open. No Riode source code, prop schema, documentation site, or text behavior has been changed. No builds or visual checks were run. Any eventual visual quality claim must be left to the developer's visual verification; the repository explicitly prohibits agent screenshots or visual confirmation.
