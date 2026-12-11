# crate.md — the crate ladder: what each crate is, and what may extend it

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · `[PENDING]` awaiting the owner's decision · there is no `[~]` — see `.agents/roadmap-process.md`

This file is the *shape*: the crates, what each holds, and the two tests that decide where a thing
lives. The moves, renames and lint rules that realised it are in the git log (`refactor(crate):` and
`feat(lint):`), one reviewable commit each. `leaks.md` (closed 2026-12-18) fixed what *crosses* a boundary; these two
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
                                        image, svg, vec, field, devtools. No socket: decoding is
                                        here, fetching is `riode`'s `image-remote`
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
  platforms/        riode-platform-*   the five OS integration crates, parked until one is needed
  shims/            riode-*            the thin re-export crates a platform build names
  toolkit/          (unchanged)        public, one crate per OS service, installed à la carte
  maio/             (unchanged)        the asset pipeline — no riode concept, ever
  bench/            riode-bench        tooling
  lint/             riode-lint,        the coding-practice engine and the workspace policy that
                      riode-project-lint  runs it
```

Every owner folder above is one segment under `crates/`, and a member is either the owner folder
itself (`crates/riode`, `crates/primitives` — the two products own theirs) or something below it.
C10 makes that a rule, so the twelfth utility folder cannot appear by accident.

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
- **A backend is a dependency choice, not a feature.** `riode` + `riode-engine-wgpu` is how an
  app says which rasterizer it links. Features are additive, so a `wgpu` row would link a second
  engine the day a second one exists, and a feature cannot say "exactly one". Same reasoning for
  `platform-*`: a platform is a crate an app depends on, not a flag the facade forwards.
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
