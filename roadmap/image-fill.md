# image-fill.md — an image as a paint, and why the answer is a lowering rather than a shader stage

**The row this answers (2026-12-21).** `missing-features.md` asked for "pattern fills, image fills,
`fill=\"url(#…)\"`". **No `url(#…)`**: that syntax exists because CSS has no way to pass a resource
except by naming it in a document, and this DSL passes values. This file is the investigation of what to
do instead. **No code changed.**

## What exists

| Fact | Where |
| :--- | :--- |
| A paint is a `Chain` — an ordered list of `Pass`es with identity equality, so it clones for free | `foundation/chain.rs:15` |
| A pass is three things: a shader body, its param lanes, and how far it reaches outside the box. **No resource slot** | `foundation/pass.rs` (`body`/`params`/`reach`), `primitives/stroke/mod.rs:132` |
| So a paint can be a solid, a gradient, glass, a colour matrix, a blur, a mask — all shader stages | `grep 'impl Pass for'` — 20 implementations |
| An image is its own element with `fit: ImageFit::{Cover, CenterCrop, Contain, Fill, None}` | `primitives/src/image/mod.rs:108`, `foundation/content.rs:19` |
| An image draw is its own vertex stream and texture bind, not a rect shader | `engines/…/command/batch.rs` (`image_verts`, `image_binds`) |

So today a card with a photo behind its content is written the long way:

```rust
<g rounded=12 w=320 h=200>
    <image src=hero fit="cover" rounded=12 w="fill" h="fill" absolute=true />
    <col p=16>{content}</col>
</g>
```

Which already works — the image's own `rounded` is what cuts it, because a leaf carries the same paint
bundle a box does (`<img rounded=12>` reaches `style.paint`, `dsl/primitive.rs:10,245`). What is missing is that the author has to know to write it — and that `fill=` looks
like it should do the same thing and cannot.

## The three ways it could be done

**A. An image `Pass` in the chain.** `fill=hero` where the paint chain gains an image stage: a texture
handle per pass, UV math in the shader, the batch binding the texture for a *rect* draw. Rejected, and
the reasons are structural rather than effort:

- The pass ABI is `body`/`param_lanes`/`params`/`needs`/`space`/`blend_mode`/`reach`/`backdrop_sigma`/
  `resolve_geo`/`revision` (`foundation/pass.rs:196`) — a uniform block and a shader body, with `Needs`
  naming only textures that already exist (the layer's content, the parent capture). A resource slot is a
  new axis of that ABI, and every `Pass` crossing a layer boundary currently carries no handles at all.
  `roadmap/render-contract.md` is the file that would have to allow it.
- `reach` and `Needs` are computed per pass to grow the coverage box; an image stage's coverage is the
  whole box, so the fast path gets slower for a stage most boxes do not have.
- It buys nothing the element cannot do: the image shader already exists, with `fit` already implemented.

**B. A lowering: `fill` accepts an image and the assembly adds a clipped child.** `fill=hero` (a typed
value, not a string) lowers to exactly the long way above — one absolute `<image>` first, clipped to the
box's own `shape`. Accepted, and it is the design this file recommends:

- **Precedent, not invention.** `GroupElement::into_element` already hands a box to an assembly that
  produces more than the box — `scroll::assemble` (`group/mod.rs:1635`); `Shape`/`mask` are value-typed
  paints; `image` implements the fit maths, the decode and the caps.
- **No clip layer is needed, which the first read got wrong.** An image is cut by *its own* node's shape
  (`style.paint.image_cut(bounds)`, `primitives/src/config.rs:81`) rather than by an ancestor's clip, so
  the hidden child is given the box's `shape` (radii + exponent) and is cut to the rounded rect directly.
  A `roadmap/frame-integrity.md`-style isolation is avoided, not spent.
- **CSS-correct where it matters.** A background image never contributes to intrinsic size, so the
  hidden child is `absolute` — a `w="fit"` card does not grow because its fill is a photo. That is the
  one behaviour a stage would have given free and a child needs stating.
- **Paint order is free**: the hidden child is declared first, so it paints under the content by the same
  rule every sibling follows.
- **Two real costs, both named**: one node per filled box (a list of 500 photo cards is 500 nodes), and a
  child-list change when the image value changes, which reconciliation handles as a normal prop change.
- **It does not swallow clicks.** `HitTest::Auto` skips handler-less nodes in the router's target search
  (`input/hit.rs:18`), so a decorative fill child is invisible to the pointer without any opt-out — the
  same reason `portal.rs:102` has to set `Passthrough` explicitly when it builds a node that *is* meant to
  be invisible.

**C. Do nothing but document it.** The long way works. This is the baseline, and it is honest: an image
fill is a *convenience*, and the framework's own material is a `<g>`. What tips it to B is that the DSL
is the product — `fill=hero` being refused while `fill=red` works is a seam an author hits on day one.

## The API, if B

Value-typed, because a name is what makes `url(#…)` bad:

```rust
let hero = use_image("assets/hero.jpg");     // an ImageSource handle, not a URL string in a paint

<Card fill={hero} fit="cover" p=16>{content}</Card>
```

- **`fill` takes an `impl Into<Fill>`**, and `Fill` is either a paint (today's grammar and typed
  `Chain`s) or an image. Both already reach the same prop, so nothing new enters the prop system.
- **`fit` on the box applies to the fill only when the fill is an image** — `fit` already exists on
  `<image>`, so the value is reused rather than re-spelled. A box with an image fill and no `fit` is
  `Cover`, the element's own default.
- **No string spelling.** `fill="image(hero)"` would need a name to resolve, which is `url(#…)` with
  different punctuation. A *literal path* is spelled `fill=img!("assets/hero.jpg")` at most, and even
  that is a value, so it needs no resolver.
- **Tiling is `fit="tile"`** — one new `ImageFit` variant, and a pattern fill becomes an image fill that
  repeats. It is strictly better than a separate `repeat()` grammar, because it is the same maths with a
  loop. **Corrected on re-read:** `SceneCommand::DrawImage { rect, image, tint, cut }` carries no source
  rect and no UVs (`scene/context.rs:82`), so tiling is *N quads* — one `draw_image` per tile from
  `ImageConfig::paint`'s existing `match fit` (`primitives/src/config.rs:52`) — not a sampler wrap. N
  quads is exact, needs no renderer change, and is the right first answer; a repeat-addressing variant is
  an optimisation for a tile count nobody has measured yet.

## p1

- [ ] 🎨 **`fill` accepts an image, and the box's assembly lowers it.** The typed value, the absolute
      clipped child, and the `fit` pass-through.
  - Why: an author who has `fill=red` will try `fill=hero`, and the seam is a refusal for something the
    engine can already draw.
  - Where: `primitives/src/group/` (assembly — the place `<scroll>` proves a box may add children),
    `foundation/content.rs` (`Fill`), `primitives/src/image/` (`fit` reuse).
  - Gate: a probe mounts a card with an image fill and asserts the compiled scene draws one image whose
    placed rect is the card's padding box, under a sibling run; a second asserts the card's intrinsic
    size is unchanged by the fill (the CSS rule above).
  - Needs: a decision on whether `fit` on a box without an image fill is an error or ignored.

- [ ] 🎨 **`ImageFit::Tile`** — a pattern fill, as a variant rather than a grammar.
  - Gate: a probe asserts a tiled 32×32 image in a 100×100 box draws 16 `DrawImage` commands whose rects
    tile the box exactly, with no quad spilling outside it.
  - Note: `DrawImage` carries no UVs, so this is N quads by construction. A repeat-addressing variant
    would need the command to grow a source rect first — an optimisation with no measurement behind it.

## Re-verified 2026-12-21

| First read | The tree | Evidence |
| :--- | :--- | :--- |
| the hidden child needs the parent's `clip` | it needs its own paint bundle, not a clip: an image is cut by its *own* node's shape, so `rounded=` on the child is enough | `primitives/src/config.rs:81`, `layer_paint.rs:166` |
| `Tile` may be cheaper as repeat addressing | `DrawImage` has no UVs or source rect, so tiling is N quads — and that needs no renderer change | `scene/context.rs:82` |
| "precedent: `<scroll>` assembly" | sharper: the door is `GroupElement::into_element`, which already branches to an assembly | `group/mod.rs:1635` |
| (unasked) whether a fill child eats pointer input | it does not: handler-less nodes are skipped by target search | `input/hit.rs:18` |

## p3 — decided, recorded

- **`url(#…)` will not be added.** A paint is a value here; a fragment identifier is a document-scoped
  name, and this DSL has no document to scope it to.
- **The image is not a shader stage.** The pass ABI carries no resources, and making it carry one would
  charge every pass for a stage almost no box uses.
- **A background image does not size its box.** Content sizes a box; a fill paints one.
- **Runtime SVG and animated images are separate rows** (`missing-features.md` §1 and §4): both are about
  what an `ImageSource` can *be*, not about where an image can be painted.
