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

- [ ] 🧱 **C8 — `rstml` is `riode-rsx`, at `crates/core/rsx/`.** A fork of a crate someone else
  publishes, in an element macro crate's manifest, with exactly one reader: the `view!` element lowering.
  - Why: `rstml` reads as upstream at every `cargo tree` line, and this is not upstream — the fork is
    where the RSX dialect lives. Under `crates/core/` it sits at the rung of the crates that read it,
    with `utils/` reserved for a base both products read (there is none today).
  - Where: `crates/core/rstml/` → `crates/core/rsx/`, package `riode-rsx`, `lib.name = riode_rsx`;
    the `use rstml::…` lines in the element macros. Also fix `repository`/`authors`, which still point
    upstream.
  - Gate: `grep -rn "rstml" --include=Cargo.toml .` empty; the element macros parse through
    `riode_rsx::…`; `cargo test -p riode-primitives` green.

- [ ] 🧱 **C12 — `riode-shader-glue` moves inside the deliverable it serves.**
  `plugins/riode-shader-glue` (287 lines, `naga` only, no riode dependency) exists to be embedded in
  `hyprland-plugin-riode.so` and dlopen'd by `src/ShaderGlue.cpp`; nothing else may depend on it.
  - Why: a crate that only one deliverable loads should not sit beside that deliverable as a peer —
    the folder is the statement that it is internal to the plugin.
  - Where: `plugins/riode-shader-glue/` → `plugins/hyprland-plugin-riode/shader-glue/`; the
    workspace member list and the plugin's `Makefile`.
  - Gate: the plugin builds and loads its shim; `grep -rn "riode-shader-glue" --include=Cargo.toml .`
    names no crate but its own; the workspace member list has no `plugins/*` entry.

## p2 — tree hygiene that the design made visible

- [ ] 🧱 **C13 — three shader files are in neither the build nor the tree's account.**
  `primitives/glass/modular_glass.wgsl` (332 lines) and `primitives/modular_glass.wgsl` are both
  unreferenced by any `include_str!` and are **not identical** (`46d9b956…` vs `418a1fb5…`) — they have
  diverged since one was copied; `primitives/effect/effect_abi.wgsl` is likewise referenced by nothing
  under `crates/`.
  - Why: shader source that no build reads is a second, silently stale copy of the program — the exact
    failure `roadmap/glass.md` exists to prevent, one directory over.
  - Where: `crates/core/riode-primitives/src/primitives/{glass/modular_glass,modular_glass}.wgsl`,
    `.../effect/effect_abi.wgsl`.
  - Gate: every `.wgsl` under `crates/` is either reached by an `include_str!` or deleted, checked by a
    probe in the primitives tests; `cargo test -p riode-primitives` green.

- [ ] 🧱 **C14 — four crates alias core as `riode`.** `riode-primitives`, `riode-render-contract`,
    `riode-engine-wgpu` and `riode-bench` declare `riode = { package = "riode-core", … }`, so their
    sources read `use riode::foundation::Chain;` — which is why a dependency grep for "where does
    primitives touch the product?" returns a false hit on every line, and why a naive graph dump reports
    cycles that do not exist.
  - Why: the alias buys one line of typing and costs every reader and every tool a wrong answer.
  - Where: the four manifests; `riode::` → `riode_core::` in their sources.
  - Gate: `grep -rn 'package = "riode-core"' --include=Cargo.toml crates/` empty; a graph dump from the
    manifests reports zero cycles without alias resolution.

## p3 — the rules that keep it true

- [ ] 🧱 **C10 — the layout, the publish flag, the boundaries and the editors are lint rules.**
  `riode-project-lint` gains four checks. **Layout:** every member under `crates/` is
  `crates/<owner>/<crate>` with `<owner>` in `riode`, `primitives`, `core`, `engines`, `toolkit`, `maio`,
  `bench`, `lint`. **Publish:** a crate inside a product's folder or in `core/` declares
  `publish = false`, and every internal's description starts with "Internal —" plus the feature that
  enables it. **Boundary:** no `crates/maio/` manifest may name a `riode-*` crate, and no crate outside
  `crates/toolkit/` may name a toolkit crate. **Editors:** a spelling family has one editor — the
  modules listed in `primitives/grammar` may not reappear in `crates/core/grammar`, and vice versa.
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

1. **C4** first: deletes a crate and proves the pattern (member removal, baseline update) on the
   cheapest case, before anything depends on the answer.
2. **C13 then C14**: both are pure tree hygiene that make the later moves legible — no dead shader, no
   fake `riode` edges — and neither touches behaviour.
3. **C3** alone: schema and grammars are leaves, so the move touches manifests and `use` lines.
4. **C1**, files only: move directories, keep every crate name and `pub use` path alive by re-exporting.
   No call site changes.
5. **C2 + C8** on top: collapse the two macro crates now that their tables are one crate's, and rename
   the parser while its manifest is open.
6. **C1**, paths: rewrite `riode_elements::` → `riode_primitives::`, then delete the shims from step 4.
   This is the commit that changes what an app's `use` line sees.
7. **C11**: the image pipeline joins the tag, with the bake registration probe that closes the gap.
8. **C9** features: one commit per product, so a `--no-default-features` failure names the missed edge.
9. **C5, C6, C7, C12**: moves and renames, one commit each, lint-baseline paths renamed beside them —
   and C7 only after its one-line prerequisite.
10. **C10** last, so the rules describe the tree that exists.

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
