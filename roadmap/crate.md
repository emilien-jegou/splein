# crate.md — the crate ladder: what each crate is, and what may extend it

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · `[PENDING]` awaiting the owner's decision · there is no `[~]` — see `.agents/roadmap-process.md`

This file is the *shape*: the crates, what each holds, and the two tests that decide where a thing
lives. The moves, renames and lint rules that realise it are in `crate-migration.md`, one item each,
in the order they must land. `leaks.md` (closed 2026-12-18) fixed what *crosses* a boundary; these two
files fix the boundaries.

The rule:

> **Two crates are installable. Every other crate exists because Cargo requires it, is reached
> through a feature of one of the two, and is documented as internal.**

```toml
# an application
riode = { version = "0.2", features = ["devtools", "a11y", "hot-reload"] }   # wgpu, text, desktop by default
# a peer crate that ships its own tags (a toolkit, a design system, a widget library)
riode-primitives = { version = "0.2", features = ["input", "image"] }
```

| crate | rung | purpose | why it is not a module |
| :-- | :-- | :-- | :-- |
| `riode` | product | the app: engine re-exports, the prelude, the enumerated gate, `riode::image` | — |
| `riode-primitives` | product | the vocabulary: tags, paint stages, input behaviour, field boxes, the image pipeline | a peer takes it without the app layer (`winit`, the runner, the platform) |
| `riode-core` | internal | the engine: reactive, dsl, layout, scene, routing, app, pipeline, `a11y` | both products depend on it |
| `riode-core/macros` | internal | `view!` lowering, `#[component]`, `#[context]`, the surface table | proc-macro crate |
| `riode-grammar` | internal | the text kit + the spelling families **core owns** (colour, sizing, geometry, spacing, place, grid, transition, timeline) | core's runtime reads 10 of its parsers; a macro crate cannot read core |
| `riode-grammar/macros` | internal | the grammar literals (`transition!("spring:bouncy")`) | proc-macro crate |
| `riode-primitives/grammar` | internal | the spelling families **primitives owns** (paint, shadow, stroke, mask, filter, drag) | their editor is primitives, and its macros cannot read its runtime crate |
| `riode-primitives/macros` | internal | element arms + prop derives (was `elements/macros` + `prop-macros`) | proc-macro crate |
| `riode-primitives/macro-support` | internal | the attribute tables, and code two proc-macro crates share | proc-macro crate exports macros only |
| `riode-rsx` | internal | the view-syntax parser (was `rstml`) | proc-macro crate cannot be a module |
| `riode-engine-wgpu` | internal | the rasterizer and the chain→WGSL composition | `wgpu` must leave the graph with its feature |
| `riode-inspector` | internal | the inspector panel (`devtools`) | optional: an app that never opens it pays nothing |
| `riode-devkit` | internal | the dev loop's host image: watches, builds, swaps a dylib (`hot-reload`) | it is a `cdylib`, built by examples |

Thirteen crates, two installable, where there are twenty-one.

```
crates/
  riode/            riode              public — the app. features: wgpu, text, desktop, devtools,
                                        a11y, image, hot-reload, tracy, platform-*
    inspector/        riode-inspector    internal — the devtools panel
    devkit/           riode-devkit      internal — the hot-reload host image
  primitives/       riode-primitives   public — the vocabulary. features: input, text, scroll,
                                        image, image-remote, svg, vec, field, devtools
    macros/           riode-primitives/macros
    macro-support/    riode-primitives/macro-support   (+ the attribute tables)
    grammar/          riode-primitives/grammar         — paint, shadow, stroke, mask, filter, drag
    rsx/              riode-rsx         internal — the view-syntax parser
  core/             riode-core         internal — the engine (was riode-core + riode-a11y)
    macros/           riode-core/macros  (+ the surface table)
    grammar/          riode-grammar     internal — the kit + core's spelling families
      macros/         riode-grammar/macros
  engines/          riode-engine-wgpu  internal — the backend (+ compose/, was riode-render-contract)
  toolkit/          (unchanged)        public, one crate per OS service, installed à la carte
  maio/             (unchanged)        the asset pipeline — no riode concept, ever
  bench/ lint/      (unchanged)        tooling
```

Outside `crates/`, and part of the same picture:

```
plugins/      hyprland-plugin-riode/     a deliverable (C++/GL compositor plugin)
                shader-glue/               riode-shader-glue: naga WGSL→GLSL, dlopen'd by that .so
examples/     ~30 demo apps — the dev loop's real consumers
bench/        benchmark workloads (workspace members)
documentation/ the Astro site + its compiled snippets
scripts/      lint, release helper, the project-lint baseline
```

## The four rules, in the order they decide

1. **Two installs.** `riode` and `riode-primitives`; every other crate is `publish = false` and reached
   through a feature of one of them.
2. **A product owns its folder.** Anything inside `crates/riode/` is an optional part of the app crate,
   not a layer beside it — which is why `inspector` and `devkit` live there and not at the top.
3. **`crates/core/` means "what both products are made of"** — the engine, its macros, and the bases
   both read (`grammar`). A crate both products read cannot belong to either.
4. **Every crate answers why it is not a module**: proc-macro crate, proc-macro can't depend on the
   crate it generates for, `wgpu` must leave the graph, `cdylib`.

## The two tests

Two different questions, and a crate can pass one and fail the other. Both are needed.

- **Naming: does it name another owner's type?** This is what dissolved `riode-attribute-schema` — its
  `surface.rs` names core's surface slots and its property table names `<scroll>`'s attributes, so one
  table was two owners' words in one crate. It is also why `riode-grammar`'s modules may keep their
  names: `paint.rs` yields a `Spec` declared in that crate and states "the grammar does not name
  either", so a module called `paint` names a *spelling*, not an owner.
- **Ownership: who may extend it?** This is what splits `riode-grammar` anyway. A crate two owners may
  *read* is shared; a crate two owners must *edit* is contended. Adding one production for
  `fill="glass(…)"` needs a `Material` arm in the paint grammar, and while that grammar lives at the
  core rung the change is a cross-owner commit to a crate core also depends on. So the spelling
  families split by editor, not by type.

## Decisions this file fixes

- **`riode-grammar` splits by editor** (see above), not by value type. `primitives/grammar` depends on
  core's for the kit (`text`, `error`, `finite`, `spelling`, `namespace`), and the ladder still points
  one way.
- **`Color` stays in core.** It is a renderer payload, not a widget value: `scene/command.rs` carries
  `tint`/`fill`/`color` fields, `scene/command/hash.rs::color_bits` folds it into the chunk hash, and
  `scene/sink.rs` hands it to a backend. Moving it up would leave core unable to encode a solid fill or
  hash a command. The *type* is core's; the *spelling* (`#abc`, `oklch`, six names) is core's grammar;
  `Paint::Solid(Color)` in primitives is a consumer.
- **The `FromStr` twins stay.** `Size`, `Color`, `Place`, `GridCols`, `Transform`, `Transition`,
  `Ease`, `Spring` and `Presence` parse through the grammar at run time, which is the crate's whole
  point: a spelling answers identically at expansion and at run time. No in-tree code calls them yet —
  they are the door a data-driven theme file walks through, and the lint already says the macro is the
  better spelling *inside a view body*.
- **`maio` gains nothing, ever.** It is a standalone asset engine for non-riode projects, and it has
  zero `riode-*` edges today. Everything riode-shaped about images — the task kind, its spec, its
  processor, the loader — is riode's, implemented against maio's `TaskProcessor`. A lint enforces it.
- **No `utils/` folder.** Its only candidate was the grammars, and they are core's *peer* (zero
  dependencies, six dependents), not their utility. It appears only if a third neutral base needs it.
- **`plugins/` holds deliverables, not crates.** `riode-shader-glue` exists to be dlopen'd by
  `hyprland-plugin-riode.so`; it depends on nothing of ours and nothing may depend on it, so it lives
  inside the plugin's folder.

- [PENDING] 🧭 **Two repo directories are unclassified.** `docs/` (46 files) sits beside the live
  `documentation/` site, and five research directories carry the material the shaders were ported from:
  `glass_research/` (146 files), `liquid/` (407), `synthesis/` (33, six `.wgsl`), `crt-shader/` (189),
  `Liquid-Glass-Design-Spec/` (38). They are inputs, not build inputs — nothing includes them. Each is
  either an archive (join `keep_dont_delete/`) or a documented reference the shader work reads, and only
  the owner can say which.

## p1 — merges and deletions that make the shape true

- [ ] 🧭 **C9 — two installs, and the feature table is the API.** `riode` gets the features an app
  selects (`wgpu`, `text`, `desktop` by default; `devtools`, `a11y`, `image`, `hot-reload`, `tracy`,
  `platform-*` opt-in) and `riode-primitives` the ones a peer selects by capability (`input`, `text`,
  `scroll`, `image`, `image-remote`, `svg`, `vec`, `field`, `devtools`). Today the flags are scattered
  (`text-runtime`, `core-default`, `os-clipboard`) and `riode-primitives` has **no `[features]` section
  at all**.
  - Why: the only part of this plan a framework user reads, and the honest place for "the vocabulary,
    minus what I do not draw" — an embedded build drops `text` and `image`, a peer with no viewport
    drops `scroll`, and neither learns that five crates are involved.
  ```toml
  # before — an app author adds three crates to get an inspector and a screen-reader bridge
  riode = "0.2"
  riode-a11y = "0.2"      # then calls riode_a11y::host::… by hand
  riode-devtools = "0.2"  # which the facade does not even re-export
  riode-shared = "0.2"    # for the hot-reload image

  # after — one dependency, three words
  riode = { version = "0.2", features = ["devtools", "a11y", "hot-reload"] }
  riode-primitives = { version = "0.2", features = ["input", "image"] }
  ```
  - Rule: **a feature exists when it removes a dependency, a platform API, or a tag family** — never
    for taste. `paint` stays unconditional: a `<g>` without a fill is not a `<g>`.
  - Where: both products' manifests and the forward in every internal one.
  - Gate: `cargo build -p riode --no-default-features` links no `wgpu`, `parley` or `winit`;
    `--features devtools,a11y` builds both; `cargo build -p riode-primitives --no-default-features
    --features input` excludes parley. `manifest-default-features` holds on every new edge.

- [ ] 🧱 **C1 — `elements`, `primitives`, `input`, `widgets` and the image pipeline are one crate:
  `riode-primitives`.** `tags/` (g, group, col, row, scroll, text, img, svg, vec), `paint/` (fill,
  gradient, glass, shadow, blur, stroke, mask, effects, shapes), `input/` (focus, keymap, chord,
  roving, scope, reveal, autoscroll, theme), `field/`, `image/` (C11).
  - Why: the doubled path `riode_primitives::primitives::fill::Gradient` is emitted into a *caller's*
    code by elements' own emitter, and each crate takes the other as a dev-dependency only so its tests
    can spell a tag — mutual dev-dependencies are a crate cut in half.
  - Where: `crates/core/riode-elements/src/{group,image,scroll,text}`,
    `crates/core/riode-primitives/`, `crates/ui/riode-input/src/*`,
    `crates/core/riode-widgets/src/field`.
  - Gate: no `riode_elements`/`riode_input`/`riode_primitives::primitives` path outside the products'
    own names; the probes under `riode-elements/tests/` pass under `riode-primitives`; lint at baseline.

- [ ] 🧱 **C3 — `riode-attribute-schema` dissolves, and `riode-grammar` splits by editor.** Verified
  readers: `surface.rs` (`SURFACE` 14 rows, `BODY_OWNED` 13) is read **only** by `riode-core/macros`;
  `GROUP_PROPERTIES` (~60), `tags.rs`, `route.rs`, `sizes.rs` **only** by the element macros and two
  probes. Nothing in either runtime reads either half. The grammar's six primitives-owned families are
  `paint` (314 lines), `mask` (268), `shadow` (206), `drag` (200), `filter` (140), `stroke` (129).
  - Why: the schema exists for "a proc-macro crate cannot depend on the crate it generates for", a
    constraint that holds *per side*; and a spelling family that primitives must edit cannot live at a
    rung primitives only reads.
  - Where: `attribute-schema/src/surface.rs` → a module of `riode-core/macros/src/engine/`; the rest →
    `crates/primitives/macro-support/src/table/`; the six grammar families →
    `crates/primitives/grammar/src/`.
  - Gate: the crate is gone; `crates/core/grammar` names no `paint`, `shadow`, `stroke`, `mask`,
    `filter` or `drag` module; `cargo test -p riode-core -p riode-primitives` green including
    `surface_tests`, the two probes, and each grammar's own tests.

- [ ] 🧱 **C11 — `riode-image-assets` and `elements/tasks` dissolve into the `<img>` tag.**
  `loader.rs` (214 lines, `load_asset`) is called by *generated code* — `::riode::image::load_asset(…)`,
  emitted by `<img src=…>`'s preshape — so the loader is the tag's own lowering calling the tag's own
  loader; `pixels.rs` (35) is the byte form; `raster.rs` (49) is the `image:rasterize` processor;
  `remote.rs` (182) is URL→`ImageSource`.
  - Why: an element and the loader its own macro emits a call into are one concept, and the crate's only
    consumer is the facade's re-export list. **`maio` must not gain any of it** — it is a standalone
    pipeline for non-riode projects, so the task kind, spec and processor are riode's concept against
    maio's trait.
  - Where: `image-assets/src/{loader,pixels,raster}.rs` + `elements/tasks/` →
    `crates/primitives/src/image/{load,pixels,bake}.rs` (feature `image`); `remote.rs` →
    `image/remote.rs` (feature `image-remote`). `riode::image` keeps its name; it is what the macro emits.
  - Gap this closes: nothing calls `ProcessorRegistry::register("image:rasterize", …)`, so build-time
    baking has never run and every `<img>` is baked by the JIT fallback in `load_asset`. The feature
    exposes the registration for the bake runner and proves it.
  - Gate: no `riode` edge in any `crates/maio/` manifest; `--features image` links maio-compiler and
    `image`, `--no-default-features --features input` links neither; a probe bakes a task through the
    tag's registration and reads the artifact back.

- [ ] 🧱 **C4 — `riode-widgets` is deleted; the boxes are `primitives/field`.** 556 lines, two
  components over the editable text run, and no crate in the workspace depends on it.
  - Why: a crate nobody depends on is indistinguishable from a layer, and folded, the boxes ship or
    they do not, visibly.
  - Where: `crates/core/riode-widgets/`.
  - Gate: no member; `Input`/`TextArea` compile as `riode_primitives::field::*` behind feature `field`.

- [ ] 🧱 **C2 — one macros crate per runtime crate.** `elements/macros` (5 881 lines) and
  `elements/prop-macros` (3 381) both generate attribute machinery for the same tags; merged they are
  `primitives/macros`. The rule: **a runtime crate owns one `-macros` companion plus one
  `macro-support`**, because a proc-macro crate exports macros only.
  - Why: two copies of "which attribute is this", and `__private` re-exports `parse_prop` *and*
    `define_blend_prop` to paper over it.
  - Where: `crates/core/riode-elements/{macros,prop-macros,macro-support}` → `crates/primitives/`.
  - Gate: one proc-macro dependency in `cargo tree -p riode-primitives`; six proc-macro crates become
    three plus one `macro-support`.
