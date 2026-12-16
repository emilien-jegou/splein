# riode-icons-hugeicons

The [Hugeicons](https://hugeicons.com) set as one component: a tag, a name, and a name that is checked
while compiling.

```rust
use riode_icons_hugeicons::*; // the component, its props record, its dispatch macro

view! {
    <row gap=8 items="center">
        <Icon i="minus-sign" size=20.0 />
        <Icon i="delete-02" size=32.0 tint=0xE5484D />
    </row>
}
```

`size` is the square the mark is drawn in, `tint` is its ink; both are optional (24 points, and the
set's own `#141B34`). The glob matters: a tag is lowered through `IconProps` and `Icon_attr`, so a
caller that imports the component alone gets "cannot find macro `Icon_attr`" on its first `<Icon>`.

## The name is checked while compiling

`i="minus-sign"` is not a string the component looks up at run time. The literal goes through
`riode_icons_hugeicons::icon!`, which resolves it against the shipped set *during expansion*, reads
that file, and hands the document to the `<svg>` element — so the picture ships in the binary and
nothing touches the filesystem when the window opens.

A name that is not in the set is therefore a build error, at the literal, with the nearest names in it:

```text
error: `mniuss` is not an icon in this set

       help: did you mean `minus-sign`, `minus-plus-01`, `minus-plus-02`, `minus-sign-circle`?
 --> src/main.rs:6:29
  |
6 |     let _ = view! { <Icon i="mniuss" /> };
  |                             ^^^^^^^^
```

Four names at most, and only ones above a floor: `trash` is one substitution away from `bash` and gets
no suggestion at all, because a fifth of four thousand names is a noise list rather than an answer. A
name that only differs by case, `_` or the `.svg` extension gets one sentence instead — the word to
write.

## What is drawn

The vendor's document, unchanged but for one value. Hugeicons states `#141B34` on every stroke, and its
own component data states `currentColor` for the same icon, so the shorthand writes that: it is what
lets `tint` reach a mark at all. Geometry, `stroke-width`, caps and joins are the file's, the element
parses them once at build, and the curves are what gets painted: nothing in the tree rasterizes an SVG
(`resvg` is absent, the parse is `usvg` for geometry), so a mark is sharp at any size, pen included.

## The box

`size` defaults to `24.0`, the set's own grid: one unit per point, so the 1.5 stroke lands where the
designer put it and the geometry sits on integers. Any other size scales the geometry and the pen
together, so a mark stays the same drawing at twice the size — which also means a mark at 20 points
carries a 1.25 px pen, and one below about 16 points asks the frame for a stroke thinner than a pixel.

At one device pixel per point a pen that thin is barely wider than a pixel, and the frame answers it
with **exact area coverage**: a mark under 96 device px is baked once into a coverage tile and drawn as
one tinted quad, which is the same path every glyph of text takes. Past that size the frame draws the
curves themselves — a pen that thick shows the sampling error as a fraction of its width instead of all
of it (`roadmap/vector-coverage.md` owns what remains).

## The set

4 497 files in `riode-icons-hugeicons-macros/assets/icons/`, byte-for-byte as
[`@hugeicons/static`](https://www.npmjs.com/package/@hugeicons/static) 0.1.5 ships them — nothing
re-typed, re-expressed or re-scaled. They live beside the macro that reads them, because a proc macro
is the only thing that can read a file while the crate compiles; the runtime crate ships no markup it
has no way to look at.

`assets/LICENSE.md` is Hugeicons' MIT licence (© 2025 Hugeicons); this crate is OSL-3.0.

To refresh them, unpack the package and copy the directory over, then check that nothing differs:

```bash
curl -sSL https://registry.npmjs.org/@hugeicons/static/-/static-0.1.5.tgz | tar xz
rsync -a --delete package/icons/ crates/primitives/riode-icons-hugeicons-macros/assets/icons/
diff -rq package/icons crates/primitives/riode-icons-hugeicons-macros/assets/icons   # prints nothing
```

A replaced file recompiles both the macro crate and every caller that named a mark, so a refreshed set
reaches the picture without a `cargo clean`. The count above, and every `i="…"` this page shows, are
asserted against the directory by the macro crate's own tests.

## What this crate is not

It owns no parser: `<svg>` and the document walk live in `riode-primitives` and `riode-svg`. It has no
runtime lookup either — a name that arrives from a config file or a server is `svg::build().src(…)`,
not this tag. Gradients, clip paths, masks, a group's `opacity` and filters are the engine's SVG
roadmap rather than gaps here; a mark that uses one draws its geometry without that effect today.
