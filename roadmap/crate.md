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
| `riode-primitives/image-task` | internal | the one `ImageTask` spec the `<img>` macro postcards during expansion and the runtime processor bakes | both halves need the struct, and a proc-macro crate cannot depend on the crate it generates for |
| `riode-rsx` | internal | the view-syntax parser (was `rstml`) | proc-macro crate cannot be a module |
| `riode-engine-wgpu` | internal | the rasterizer and the chain→WGSL composition | `wgpu` must leave the graph with its feature |
| `riode-inspector` | internal | the inspector panel (`devtools`) | optional: an app that never opens it pays nothing |
| `riode-devkit` | internal | the dev loop's host image: watches, builds, swaps a dylib (`hot-reload`) | it is a `cdylib`, built by examples |

Fourteen crates, two installable, where there are sixteen.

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
    image-task/       riode-primitives/image-task      the spec both halves of the bake share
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

- [ ] 🧭 **C9 — two installs, and the feature table is the API.** Landed 2026-12-19, both halves:
  the tag families are declared in `riode-primitives` — the crate that owns the tags — named for the
  tag, and `riode` repeats those spellings verbatim and adds the four doors only an app crate has.
  Nothing is renamed on the way up.
  - **The vocabulary declares:** `default = ["text", "image", "svg", "vec", "field", "scroll",
    "input"]`, plus `image-remote` and `devtools`. `text` was `text-runtime` until this commit: the
    capability name sat at the wrong layer, so an app wrote `text` and a peer wrote `text-runtime`
    for one thing. A feature is named for the tag it ships.
  - **The app crate mirrors:** `default = ["desktop", "clipboard", "hot-reload", "text", "image",
    "svg", "vec", "field", "scroll", "input"]` with each family forwarded untouched, plus
    `desktop`, `clipboard`, `hot-reload`, `tracy`, `devtools`, `a11y`. `core-default` — "core's
    defaults, whatever they are today" — is gone, so a feature added to core can no longer silently
    change what an app that asked for nothing gets. `hot-reload` is in the default set against the
    plan's "opt-in" because the setup page teaches `.hot_reload(true)` as the normal debug
    configuration; a default that contradicts the first page a reader copies is the table lying.
  - **`scroll` is a split, not a flag on the tag alone.** `scroll=` on `<g>` has been refused since
    the viewport became its own tag (`schema/mod.rs`: "`axis=` on `<scroll>`", pinned by
    `table_tests.rs`). What remained was a *modularity* residue: `group/mod.rs` still lowers
    `axis=` through `ScrollAxis`, `finalize_scroll` and `DEFAULT_OVERSCROLL`, all of which lived in
    the viewport module. `scroll/mod.rs` now states the line — `axes` and `axis` are the box half
    and compile whatever the features say; `channel` turned out to be viewport state wearing an
    axis's name (it carries the reveal goal and the key motion) and moved below the line with the
    component, its handle, bars, snap and clamps. `input` asks for `scroll` because it holds
    `ScrollHandle`s for focus-reveal and autoscroll.
  - **`svg` asks for `image`**, because an SVG is an image with a vector source and the tag builds
    the image element. `vec` and `field` are leaves.
  - Measured 2026-12-19, primitives: `--no-default-features` and each of the seven families alone
    compile. Facade: `--no-default-features` and each family alone compile; `-p riode` still links
    `parley`, `winit` and `image`, and `--no-default-features` links none of them.
    `manifest-default-features` holds.
  - **What is still not the app crate's:** `wgpu` and `platform-*` are not rows of this table, and
    should not be. A backend is a *dependency choice* — `riode` + `riode-engine-wgpu` — because
    features are additive: two engines enabled at once would link both, and a feature cannot say
    "exactly one". The plan's `wgpu` row was the wrong shape for a swappable seam.
  - Deferred out of this item: `publish = false` on the ten internal crates is C10's lint rule.
    `riode-inspector` became the `devtools` feature's payload in C5 — the row carries
    `dep:riode-inspector`, so `riode::inspector` is the app's one spelling.

