# crate-migration.md — the moves, renames and gates that realise the ladder

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · `[PENDING]` awaiting the owner's decision · there is no `[~]` — see `.agents/roadmap-process.md`

The target shape, the crate table and the two placement tests are in `crate.md`. This file is the other
half of the same feature: the work that gets the tree there, one reviewable commit per item, in the
order at the bottom. Nothing here changes the DSL — `<img>`, `<scroll>` and `use riode::prelude::*` are
untouched; only Rust paths and manifests move.

## p1 — the trees move

- [ ] 🧱 **C5 — `crates/riode/` owns the app crate and its two optional parts.** The package is already
  `riode`; only the directory (`crates/core/riode-facade`) and the word "facade" survive from when it
  was a concept. `riode-inspector` and `riode-devkit` move under it: each is *an optional part of the
  app crate*, not a layer beside it — the inspector is UI the app opens, the devkit is the app built as
  a dylib.
  - Why: `riode-devkit` at the top of the tree read as a peer of the engine, and `devtools` as a crate
    a user chooses between. Inside `crates/riode/`, "internal" is the folder's meaning.
  - Where: `crates/core/riode-facade/` → `crates/riode/`; `crates/core/riode-devtools` →
    `crates/riode/inspector/`; `crates/core/riode-shared` → `crates/riode/devkit/`. 24 example manifests
    and the parked wayland platform follow.
  - Gate: `grep -rn "riode-facade\|riode-shared\|riode-devtools" -r .` empty but the git log;
    `cargo test -p riode` green; the example matrix builds; the inspector's 240 test lines pass as
    `riode-inspector`.

- [ ] 🧱 **C6 — `riode-a11y` joins `riode-core`.** Its only dependency is core; the only thing making it
  a crate is `zbus`, which a feature gates. An app enables `riode/a11y` and reaches `riode::a11y`.
  - Why: 1 462 lines with one consumer (the facade's re-export) and one optional dependency exists to
    satisfy a `Cargo.toml`; publishing the tree over AT-SPI is core's own job (`adversarial/A16`).
  - Where: `crates/core/riode-a11y/src/{bridge,tree,extension,host,socket}.rs` →
    `crates/core/riode-core/src/a11y/` behind `feature = "a11y"`.
  - **Decision the item must settle first**: `riode-core/src/a11y.rs` already exists (the roles) and
    already trades references with `tree` (`tree/style.rs:41,80` reads `crate::a11y`, `a11y.rs:2` reads
    `crate::tree`). So this is not only a move: say which half owns the role table before 1 462 lines
    land beside it.
  - Gate: `crates/core/riode-a11y` gone; `cargo build -p riode-core --features a11y` links `zbus` and
    `--no-default-features` links none of it; `riode::a11y` is the app's door; no module cycle is added
    between the merged halves.

- [ ] 🧱 **C7 — `riode-render-contract` folds into the engine, after a prerequisite.** It compiles a
  paint chain into WGSL source, layouts and a capture pyramid, and it emits **WGSL** — no CL or CPU
  backend can consume it, so the "swap the engine" seam has one taker.
  - **Prerequisite, verified:** `riode-primitives → riode-render-contract` exists for exactly one line,
    `primitives/blend/mod.rs:8`, re-exporting five WGSL constants of which **only
    `BLEND_LIBRARY_WGSL` is used anywhere** (inside `composition.rs:237`) — the other four and the whole
    re-export have no consumer. Fold without deleting that and primitives gains a `wgpu` dependency the
    moment the contract joins the engine.
  - Why: the backend-neutral seam is `SceneSink` + the command stream, and that is core's; what is left
    is the wgpu-flavoured half of the rasterizer. `BlendMode` is already core's (`foundation`), so the
    blend vocabulary needs nothing from the contract.
  - Where: delete the dead `pub use` in `primitives/blend/mod.rs`; then
    `crates/core/riode-render-contract/src/*` → `crates/engines/riode-engine-wgpu/src/compose/`.
  - Gate: `cargo tree -p riode-primitives --no-default-features` names no engine and no contract;
    `cargo test -p riode-engine-wgpu` green including the naga suites; no crate is named "contract"
    while its content is WGSL composition.

- [ ] 🧱 **C12 — `riode-shader-glue` moves inside the deliverable it serves.**
  `plugins/riode-shader-glue` (287 lines, `naga` only, no riode dependency) exists to be embedded in
  `hyprland-plugin-riode.so` and dlopen'd by `src/ShaderGlue.cpp`; nothing else may depend on it.
  - Why: a crate that only one deliverable loads should not sit beside that deliverable as a peer —
    the folder is the statement that it is internal to the plugin.
  - Where: `plugins/riode-shader-glue/` → `plugins/hyprland-plugin-riode/shader-glue/`; the
    workspace member list and the plugin's `Makefile`.
  - Gate: the plugin builds and loads its shim; `grep -rn "riode-shader-glue" --include=Cargo.toml .`
    names no crate but its own; the workspace member list has no `plugins/*` entry.

## p2 — the rules that keep it true

- [ ] 🧱 **C10 — the layout, the publish flag, the boundaries and the editors are lint rules.**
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
  - Where: `crates/riode-lint/src/`, siblings of the module-boundary check.
  - Gate: probes in `riode-project-lint`'s tests — `crates/whatever/foo` refused with the owner list;
    `publish = true` inside `crates/riode/inspector` refused; a `riode-core` edge from `crates/maio/maio`
    refused; a `paint` module under `crates/core/grammar` refused. The existing tree passes.

## Migration order

Each step is independently landable and ends green, because a rename that also moves code cannot be
reviewed:

C14 (the four `riode = { package = "riode-core" }` aliases, 599 uses), C13 (two diverged
`modular_glass.wgsl` copies, with `shader_reach_probe` as the gate), C3 (the attribute tables to their
owners, the six paint grammar families to `riode-primitives/grammar`), C1+C4 (one vocabulary crate:
tags, paint, `input`, `field`; `riode-elements` and `riode-input` are deleted, not shimmed) and C2 (one
`riode-primitives-macros` for the vocabulary, `riode-macro-support` beside it) landed 2026-12-18 and
have left this file. What remains:

C11 (the image pipeline joins the tag: one spec leaf at `riode-primitives/image-task/`, and the
journal round trip `tests/image_bake_journal_probe.rs` drives through `compile_and_commit`) and the
facade half of C9 (the feature table, measured on all four extremes) landed 2026-12-19 and have left
this file. What remains:

1. **C9**'s backend rows — `wgpu` and `platform-*` — which are C5's, because they are the app crate's
   flags and `crates/riode/` does not own the engine yet.
2. **C5, C6, C7, C12**: moves and renames, one commit each, lint-baseline paths renamed beside them —
   and C7 only after its one-line prerequisite.
3. **C10** last, so the rules describe the tree that exists.

## What this costs, honestly

- **Rename churn is the bill, not the code move.** `riode-elements` is named in 46 markdown pages,
  `riode-primitives` in 31, `riode-input` in 25, `riode-shared` in 26 manifests, `riode-facade` in 13.
  The lint baseline (`scripts/riode-project-lint-baseline.txt`) is path-keyed, so every move renames its
  entries in the same commit. The pages that *teach* the architecture are worth rewriting.
- **`publish` is a chain, not a choice.** A published `riode` needs its internals published whether or
  not anyone installs them; the descriptions and the `Internal —` prefix are what keep them invisible.
  No script publishes today, so the flag can be flipped freely until the first release — check that
  before C10 turns it into a failure.
- **`documentation/` compiles its snippets**, so every page that names a crate is a build target: a
  stale page fails the build rather than lying. The doc sweep is a real step, not a cosmetic one.
