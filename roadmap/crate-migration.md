# crate-migration.md — the moves, renames and gates that realise the ladder

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · `[PENDING]` awaiting the owner's decision · there is no `[~]` — see `.agents/roadmap-process.md`

The target shape, the crate table and the two placement tests are in `crate.md`. This file is the other
half of the same feature: the work that gets the tree there, one reviewable commit per item, in the
order at the bottom. Nothing here changes the DSL — `<img>`, `<scroll>` and `use riode::prelude::*` are
untouched; only Rust paths and manifests move.

## p1 — the rules that keep it true

- [ ] 🧱 **C10 — the layout, the publish flag, the boundaries and the editors are lint rules.**
  *The layout half landed first*: `crates/primitives/` is the vocabulary's folder (was
  `crates/core/riode-primitives/`, which said the product was made of the engine), `crates/core/grammar/`
  is `riode-grammar`'s directory, and `riode-bench`, `riode-lint` and `riode-project-lint` live in
  `crates/bench/` and `crates/lint/`. The empty `crates/ui/` is gone. What is left of the item is the
  five checks themselves.
  `riode-project-lint` gains four checks. **Layout:** every member under `crates/` is
  `crates/<owner>/<crate>` with `<owner>` in `riode`, `primitives`, `core`, `engines`, `toolkit`, `maio`,
  `bench`, `lint`. **Publish:** a crate inside a product's folder or in `core/` declares
  `publish = false`, and every internal's description starts with "Internal —" plus the feature that
  enables it. **Boundary:** no `crates/maio/` manifest may name a `riode-*` crate, and no crate outside
  `crates/toolkit/` may name a toolkit crate. **Editors:** a spelling family has one editor — the
  modules listed in `primitives/grammar` may not reappear in `crates/core/grammar`, and vice versa.
  **Paint families:** `crates/core/` may name a *value* (`Color`, `Point`, `Transform`) and the `Pass`
  trait; it may not name a paint family (`Gradient`, `Glass`, `Radial`, `Shadow`, `Stroke`, `Mask`,
  `Filter`, `Brush`, `Texture`, `Sampler`) as a type. One collision to settle first:
  `foundation/path/triangulate.rs` "strokes" a polyline into a ribbon — geometry, not a paint — so that
  module is renamed (`Ribbon`) rather than the rule weakened.
  - Why: the first three stop the twelfth utility crate and the first riode edge in maio; the fourth is
    the rule this file was rewritten to discover, and it is the only one that keeps a vocabulary
    extensible by its owner.
  - Where: `crates/lint/riode-lint/src/`, siblings of the module-boundary check.
  - Gate: probes in `riode-project-lint`'s tests — `crates/whatever/foo` refused with the owner list;
    `publish = true` inside `crates/riode/inspector` refused; a `riode-core` edge from `crates/maio/maio`
    refused; a `paint` module under `crates/core/grammar` refused. The existing tree passes.

## Migration order

Each step is independently landable and ends green, because a rename that also moves code cannot be
reviewed. Most of the ladder is behind us: C14 (the four `riode = { package = "riode-core" }` aliases,
599 uses), C13 (two diverged `modular_glass.wgsl` copies, with `shader_reach_probe` as the gate), C3
(the attribute tables to their owners, the six paint grammar families to `riode-primitives/grammar`),
C1+C4 (one vocabulary crate: tags, paint, `input`, `field`; `riode-elements` and `riode-input` are
deleted, not shimmed) and C2 (one `riode-primitives-macros` for the vocabulary, `riode-macro-support`
beside it) landed 2026-12-18; C11 (the image pipeline joins the tag: one spec leaf at
`riode-primitives/image-task/`, and the journal round trip `tests/image_bake_journal_probe.rs` drives
through `compile_and_commit`), the feature tables of C9, C12 (`riode-shader-glue` lives inside
`plugins/hyprland-plugin-riode/`) and C7 (`riode-render-contract` is `riode-engine-wgpu::compose`)
landed 2026-12-19; C6 landed the same day (`riode-a11y` is `riode_core::a11y`; the role table stays
the vocabulary, the bridge and its AT-SPI session sit behind the `a11y` feature).

**C5 landed 2026-12-19**, and it is the one that renamed crates rather than files:
`crates/core/riode-facade/` → `crates/riode/`, with `inspector/` and `devkit/` inside it, so
`riode-inspector` and `riode-devkit` are packages in the app crate's folder and not layers beside it.
The two halves that were C5's alone: `devtools` is now the inspector's *payload* — the facade's
`devtools` row carries `dep:riode-inspector`, so an app turns the feature on and writes
`riode::inspector::Inspector` instead of adding a second dependency — and every path that counted
directory depth was repointed (eighteen example and bench manifests, the parked wayland platform,
`scripts/doc-snippets.py`, `riode-macro-support`'s crate-name resolution list, the four probes that
walk `../../..` from their own manifest). The lint baseline is path-keyed, so its one `riode-facade`
entry moved in the same commit, as did the project-lint `feature_opt_out_roots` row.

C9's "backend rows" are not missing work: `wgpu` and `platform-*` are a *dependency choice*, not
features (`roadmap/crate.md` C9 — features are additive, so two engines on at once would link both),
and that line was the only place still reading them as owed.

What remains:

1. **C10** last, so the rules describe the tree that exists.

## What this costs, honestly

- **Rename churn is the bill, not the code move.** `riode-elements` is named in 46 markdown pages,
  `riode-primitives` in 31, `riode-input` in 25, `riode-devkit` in 26 manifests, `riode-facade` in 13.
  The lint baseline (`scripts/riode-project-lint-baseline.txt`) is path-keyed, so every move renames its
  entries in the same commit. The pages that *teach* the architecture are worth rewriting.
- **`publish` is a chain, not a choice.** A published `riode` needs its internals published whether or
  not anyone installs them; the descriptions and the `Internal —` prefix are what keep them invisible.
  No script publishes today, so the flag can be flipped freely until the first release — check that
  before C10 turns it into a failure.
- **`documentation/` compiles its snippets**, so every page that names a crate is a build target: a
  stale page fails the build rather than lying. The doc sweep is a real step, not a cosmetic one.
