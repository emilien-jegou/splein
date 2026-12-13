# rich-text.md — the cursor tools are the framework's, the document is a toolkit's

**Re-scoped 2026-12-21 on the owner's word.** Rich text is a **toolkit built on the primitives**, not a
framework feature: the framework's job is to hand out the tools for controlling a cursor — shaping,
caret geometry, hit testing, IME, clipboard — and a rich-text crate is then an extension of that with its
own document and its own layout management. This file used to ask whether `<text>` should accept children
or whether a new flow container should exist. Both were the wrong question, and the answer to "is the
framework ready for that toolkit" turned out to be **yes, nearly all of it is already public**.

## The toolkit surface, as it stands

Everything below is reachable from an application today, through `riode::text`, `riode::input` and
`riode::scene` — verified by reading the façade's re-exports, not by trusting a doc page.

| What a rich-text engine needs | What exists | Where |
| :-- | :-- | :-- |
| Shape a range at a width, and read its lines | `TextContext::shape` / `shape_config` → `Arc<TextLayout>` | `text/context.rs:115,138` |
| Per-line and per-glyph geometry (id, pen x/y, font, size, per-glyph size) | `TextLayout::run: Arc<GlyphRun>` with `GlyphLine`/`GlyphPoint`, every field public and `Clone` | `text/layout.rs`, `scene/glyph.rs:89,106,121` |
| Draw a shaped run, and re-draw a *modified* one (shifted or re-sliced) | `PaintContext::draw_glyphs(origin, run, color, shadow)`; `GlyphRun` is plain data, so a segment is built by moving x | `scene/context.rs:99` |
| Per-colour runs, already split | `TextLayout::runs_by_color` | `text/layout.rs` |
| Point → byte, and byte → line/column | `caret_at_point`, `caret_line_col`, `offset_at_visual_line`, `line_byte_ranges` | `text/selection.rs`, re-exported `text/mod.rs:88` |
| Caret rectangle, at a byte, with affinity | `caret_rect_at`, `caret_rect`, `CARET_WIDTH`, `CaretAffinity` | same |
| Grapheme and word motion, selection expansion, boundaries | `move_grapheme`, `grapheme_boundaries`, `word_bounds`, `word_edge`, `expand_selection`, `snap_to_boundary` | same |
| Caret blink policy | `CaretBlink`, `CaretTheme` | `text/caret.rs` |
| Selection bands over a range | `selection_rects`, `selection_bands`, `TextSelection` | same |
| IME preedit and commit | `Composition`, `TextInput` | `input/text_input.rs`, re-exported `input/mod.rs:171` |
| Clipboard, including markup | `ClipboardPayload::Html { html, plain }` | already shipped |
| A leaf that owns its own paint | `#[derive(LeafElement)]` + `PrimitiveShape::paint` → a `PaintContext`, proven out-of-crate | `crates/riode/tests/custom_leaf_probe.rs` |
| A paragraph inside a scroll viewport, with a handle | `<scroll>` + `ScrollHandle` | already shipped |

So an out-of-tree rich-text engine can be written **today** for content it draws itself: shape a
paragraph, lay out its inline items in the same pass, draw the runs with `draw_glyphs`, and put carets and
selections down with the exported geometry. The document is the toolkit's (a rope), the items are the
toolkit's, the line breaker is the toolkit's. Nothing in that list is a copy of engine code, which is the
test of whether a door is real.

## What is missing, and it is not text

- **A container that arranges children by a rule** (`roadmap/own-elements.md` p1). A leaf has no children,
  so a toolkit can *draw* an inline badge or an icon — as a path, a surface or an image command, all of
  which it already can — but it cannot host an author's `<Card/>` mid-sentence. That is the leaf/container
  distinction, not a paragraph distinction, and it is filed where the missing node kind belongs.
- **Nothing else.** No paragraph item model, no inline container, no `<text>` that accepts children.

## What landed 2026-12-21, kept here because it is the framework's half

**A span's own background.** `TextSpan::background(chain)` paints behind the bytes a span owns — one band
per line it crosses, stamped *before* the selection band and before the glyphs. The geometry is the same
arithmetic a selection already used, now one function (`selection::range_rects`) that a selection, a
per-span highlight and a background all call. Three paint probes (`text/background_paint_tests.rs`) and
three geometry probes in `span_band_tests`; `03Text.mdx` gained "Part of a paragraph, styled".

That also corrected a stale claim: **a link inside a paragraph has been expressible** since the
interactive-span work — a span with a colour, a decoration and `on_click` receives clicks over exactly its
bytes (`text/span_click.rs` maps the click point to a byte through the same rule the caret uses).

## p1

- [ ] 🧭 **A rich text toolkit crate** (`riode-toolkit-richtext`) — a document, a paragraph layout over the
      exported shaping and caret doors, inline content drawn by the toolkit, and an editable surface.
  - Why: it is the feature, and it is the last thing an app should not have to write. The framework half
    is done; the toolkit is a crate that consumes it, which is exactly the split the other twenty-five
    toolkits already follow.
  - Where: `crates/toolkit/riode-toolkit-richtext/`, depending on `riode` and nothing of core's internals.
  - Gate: a probe at the crate boundary — a two-run paragraph with an inline box between them wraps as one
    block, a click inside the box reaches the box, a click inside a run maps to its byte, and the caret
    lands on the box's far side when the arrow key crosses it.
  - Needs: the doc model's shape (a rope of inline items, or a flat item list rebuilt per edit) — the
    owner's call, because it decides how undo and collaborative editing would later attach.

- [ ] 🧭 **Hover on a clickable span** — a cursor change and a hover colour, so a link reads as a link
      before it is clicked.
  - Why: `on_click` made a span a target, and a target with no hover affordance is a trap the author has
    to fake with a whole-paragraph handler. The leaf already hit-tests a point to a byte for clicks; hover
    is the same query on motion.
  - Where: `text/leaf.rs` (pointer move) beside `span_click::clickable`, plus a per-span hover paint in
    `text/paint.rs` — a background or a colour swap, resolved the same way a `@hovered` arm is.
  - Gate: moving the pointer over a handled span paints its hover colour and moving off restores the
    shaped one; a paragraph with no handled span never re-paints on motion.
  - Needs: whether hover is *observed by the app* (a callback, like `on_click`) or only painted. The
    painted form covers the common case and costs no subscription.

## p2

- [ ] 🧭 **A span's accessibility identity** — a handled span is a link to a screen reader, not a run of
      text that happens to be clickable.
  - Why: `role` and a label are on the node, and a span is not a node — so the accessibility tree sees one
    text leaf and cannot say "this word is a link".
  - Where: the a11y publication for a text leaf, and whatever `SpanClick` grows into carrying a role and a
    name.
  - Gate: a captured accessibility tree lists the span's range as a link with its own name.

## p3 — decided, recorded

- **Rich text is a toolkit, not a framework feature** (2026-12-21, the owner). The framework owns the
  cursor tools listed above; the document, the line breaker and the inline items belong to a crate that
  consumes them. Two consequences: the row leaves `missing-features.md`'s High band, and no `<text>`
  grows children.
- **A span is a byte range, and that is why its text must be static.** Interpolating a value inside a
  paragraph would shift every range after it; the builder refuses in a debug build rather than
  miscolouring the second half. Interpolate outside the paragraph — a toolkit owns ranges it can repair,
  which is the difference.
- **Only shaping properties re-shape.** Weight, size and style change the glyphs, so they join the shaping
  cache key (`SpanKey`); colour, background, selection colour and the click handler do not, so a
  highlight change paints from the layout that already exists.
- **A background is a line box, not the ink.** It is as tall as the line, which is what makes two
  side-by-side highlights line up across a descender.
- **Declaration order is paint order.** Two overlapping backgrounds resolve the way the style cascade
  already resolves two overlapping spans: the later one wins.
