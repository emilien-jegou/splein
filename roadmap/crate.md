# crate.md — two crates you install, and what a feature buys

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · `[PENDING]` awaiting the owner's decision · there is no `[~]` — see `.agents/roadmap-process.md`

`leaks.md` (closed 2026-12-18) fixed what *crosses* the core/elements boundary. A first draft of this
file fixed the boundary but kept the shape — nine top-level folders, each a crate a reader could
mistake for something to install. That draft was wrong. The rule now:

> **Two crates are installable. Every other crate exists because Cargo requires it, is reached
> through a feature of one of the two, and is documented as internal.**

```toml
# an application
riode = { version = "0.2", features = ["devtools", "a11y", "hot-reload"] }   # wgpu, text, desktop on by default
# a peer crate that ships its own tags (a toolkit, a design system, a widget library)
riode-primitives = { version = "0.2", features = ["input", "image"] }
```

Nothing else appears in a manifest an app writes. `riode-core` is a dependency of `riode-primitives`,
so a peer that takes the vocabulary still gets the engine transitively — it just never *names* it.

The crates, and the sentence that says why each one cannot be a module:

| crate | rung | purpose | why it is not a module |
| :-- | :-- | :-- | :-- |
| `riode` | product | the app: engine re-exports, the prelude, the enumerated gate | — |
| `riode-primitives` | product | the vocabulary: tags, paint stages, input behaviour, field boxes | a peer takes it without the app layer (`winit`, the runner, the platform) |
| `riode-core` | internal | the engine: reactive, dsl, layout, scene, routing, app, pipeline, and `a11y` | both products depend on it |
| `riode-core/macros` | internal | `view!` lowering, `#[component]`, `#[context]` | a proc-macro crate cannot be a module |
| `riode-schema` | internal | the words: property/tag tables, grammar specs, asset task specs | a proc-macro crate cannot depend on the crate it generates code for |
| `riode-schema/macros` | internal | the grammar literals (`transition!("spring:bouncy")`) | proc-macro crate |
| `riode-rsx` | internal | the view-syntax parser (was `rstml`) | vendored fork, its own test suite, two macro crates read it |
| `riode-primitives/macros` | internal | element arms + prop derives (was `elements/macros` + `prop-macros`) | proc-macro crate |
| `riode-primitives/macro-support` | internal | code two proc-macro crates share | a proc-macro crate exports macros only |
| `riode-engine-wgpu` | internal | the rasterizer and the chain→WGSL composition | optional dependency: `wgpu` leaves the graph with the feature |
| `riode-inspector` | internal | the inspector panel (`devtools`) | optional: it builds UI, and an app that never opens it pays nothing |
| `riode-assets` | internal | the maio bridge — the only crate that knows what an image *file* is (`assets`) | optional: pulls toolkit + maio |
| `riode-devkit` | internal | the dev loop's host image: `devkit_run` watches, builds, swaps a dylib (`hot-reload`) | it is a `cdylib`, built by examples, run by the loader |

Thirteen crates, two of them installable, where there are twenty-one today. The layout says which is
which without a table: **a product crate sits at the top of a folder, everything inside that folder is
an internal of it, and `crates/core/` holds what both products are made of.**

```
crates/
  riode/            riode              public — the app. features: wgpu, text, desktop, devtools,
                                        a11y, assets, hot-reload, tracy, platform-*
    inspector/        riode-inspector    internal — the devtools panel
    assets/           riode-assets      internal — maio bridge for <img src="…">
    devkit/           riode-devkit      internal — the hot-reload host image
  primitives/       riode-primitives   public — the vocabulary. features: input, text, scroll,
                                        image, svg, vec, field, devtools
    macros/           riode-primitives/macros
    macro-support/    riode-primitives/macro-support
  core/             riode-core         internal — the engine (was riode-core + riode-a11y)
    macros/           riode-core/macros
    schema/           riode-schema      internal — tables, grammars, task specs
      macros/         riode-schema/macros
    rsx/              riode-rsx         internal — the view-syntax parser (was rstml)
  engines/          riode-engine-wgpu  internal — the backend (+ compose/, was riode-render-contract)
  toolkit/          (unchanged)        public, one crate per OS service, installed à la carte
  maio/             (unchanged)        the asset pipeline
  bench/ lint/      (unchanged)        tooling
```

## p1 — the surface an app author and a peer author each touch

- [ ] 🧭 **C9 — two installs, and the feature table is the API.** `riode` gets the features an app
  selects (`wgpu`, `text`, `desktop` on by default; `devtools`, `a11y`, `assets`, `hot-reload`,
  `tracy`, `platform-*` opt-in) and `riode-primitives` gets the ones a peer selects by capability
  (`input`, `text`, `scroll`, `image`, `svg`, `vec`, `field`, `devtools`). Today the flags exist but
  are scattered and named for their history: `text-runtime`, `core-default`, `desktop`, `os-clipboard`
  at the core/facade level, and `riode-primitives` has **no `[features]` section at all**.
  - Why: this is the thing the owner asked for and the only part of this file a user of the framework
    reads. A feature is also the honest place for "the vocabulary, minus what I do not draw": an
    embedded build drops `text` and `image`, a peer with no viewport drops `scroll`, and neither has to
    know that five crates are involved.
  - Where: `crates/riode/Cargo.toml`, `crates/primitives/Cargo.toml`, and the forward in every internal
    manifest. `text-runtime` → `text` everywhere but `riode-core`'s internals; `core-default`
    disappears (defaults are spelled in the product's `default = […]`).
  - Rule: **a feature exists when it removes a dependency, a platform API, or a tag family.** Never to
    make a subset of tags optional for taste — `paint` stays unconditional because a `<g>` without a
    fill is not a `<g>`.
  ```toml
  # before — what an app author writes today to get an inspector and a screen-reader bridge
  riode = "0.2"
  riode-a11y = "0.2"          # and calls riode_a11y::host::… by hand
  riode-devtools = "0.2"      # which the facade does not even re-export
  riode-shared = "0.2"        # for the hot-reload image

  # after — one dependency, three words
  riode = { version = "0.2", features = ["devtools", "a11y", "hot-reload"] }
  riode-primitives = { version = "0.2", features = ["input", "image"] }
  ```
  - Gate: `cargo build -p riode --no-default-features` links no `wgpu`, no `parley`, no `winit`;
    `cargo build -p riode --features devtools,a11y` builds the panel and the bridge;
    `cargo build -p riode-primitives --no-default-features --features input` builds without parley;
    the manifest lint (`manifest-default-features`) keeps every edge `default-features = false`.

- [ ] 🧱 **C1 — `elements`, `primitives`, `input` and `widgets` are one crate: `riode-primitives`.**
  Four directories, one vocabulary: `tags/` (g, group, col, row, scroll, text, img, svg, vec),
  `paint/` (fill, gradient, glass, shadow, blur, stroke, mask, effects, shapes), `input/` (focus,
  keymap, chord, roving, scope, reveal, autoscroll, theme), `field/` (the Input/TextArea boxes).
  - Why: the doubled path `riode_primitives::primitives::fill::Gradient` is emitted into a *caller's*
    code by elements' own emitter (`group/syntax/paint.rs`), and each crate takes the other as a
    *dev*-dependency only so its tests can spell a tag. Mutual dev-dependencies are a crate cut in
    half — and `riode-input` cannot be read without `elements`, which is one layer in two.
  - Where: `crates/core/riode-elements/src/{group,image,scroll,text}`,
    `crates/core/riode-primitives/`, `crates/ui/riode-input/src/*`,
    `crates/core/riode-widgets/src/field`.
  - Gate: `grep -rn "riode_elements\|riode_input\|riode_primitives::primitives" crates/ examples/`
    finds nothing but the product crates' own names; the probes now under `riode-elements/tests/` pass
    under `riode-primitives`; `cargo lint` at baseline with its path-keyed file renamed.

- [ ] 🧱 **C2 — one macros crate per runtime crate.** `elements/macros` (5 881 lines) and
  `elements/prop-macros` (3 381) both generate attribute machinery for the same tags; merged they are
  `primitives/macros`. The rule: **a runtime crate owns exactly one `-macros` companion plus one
  `macro-support`** — a proc-macro crate exports macros only, so code two of them share needs a third
  home.
  - Why: two proc-macro crates means two copies of "which attribute is this", and `riode-primitives`'
    `__private` re-exports `parse_prop` *and* `define_blend_prop` to paper over the seam.
  - Where: `crates/core/riode-elements/{macros,prop-macros,macro-support}` → `crates/primitives/`.
  - Gate: `cargo tree -p riode-primitives -e normal,proc-macro` names one proc-macro crate; the
    workspace's six proc-macro crates become three, plus one `macro-support`.

- [ ] 🧱 **C3 — the words are one crate: `riode-schema`.** The property/tag tables (1 005 lines), the
  grammars (5 388, plus 330 of macros) and the asset task specs (17) are the same kind of thing: data
  and parsers the proc macros and the runtime must agree on, with no dependency of their own.
  - Why: "does the `transition!("spring:bouncy")` spelling live in `grammar` or in
    `attribute-schema`?" has no good answer today, and the answer is what a contributor needs before
    adding a word.
  - Where: `crates/core/{riode-attribute-schema,riode-grammar}` → `crates/core/schema/`.
  - Gate: `crates/core/` holds only engine crates; four members become two.

- [ ] 🧱 **C8 — `rstml` is `riode-rsx`, at `crates/core/rsx/`.** It is a vendored fork of a crate that
  is also published by someone else, and it appears in two macro crates' manifests. The name must be
  ours and must say which syntax it parses.
  - Why: a dependency called `rstml` reads as the upstream crate at every call site and in every
    `cargo tree`, and this is not upstream — the fork is where the RSX dialect lives. `rsx` is the
    thing the `view!` macro accepts.
  - Where: `crates/core/rstml/` → `crates/core/rsx/`, package `riode-rsx`; the `use rstml::…` lines in
    `riode-core/macros` and `riode-schema/macros`.
  - Gate: `grep -rn "rstml" --include=Cargo.toml .` empty; the two macro crates parse through
    `riode_rsx::…`; `cargo test -p riode-schema -p riode-core -p riode-primitives` green.

## p2 — deleting the crates nobody installs

- [ ] 🧱 **C4 — `riode-widgets` is deleted; the boxes are `primitives/field`.** 556 lines, two
  components over the editable text run, and no crate in the workspace depends on it — not the facade,
  not an example.
  - Why: a crate nobody depends on is indistinguishable from a layer, and the next reader has to prove
    it dead. Folded, the field boxes ship or they do not, visibly.
  - Where: `crates/core/riode-widgets/`.
  - Gate: no `riode-widgets` member; `Input`/`TextArea` compile as `riode_primitives::field::*` behind
    the `field` feature and the prelude names them.

- [ ] 🧱 **C6 — `riode-a11y` becomes `riode-core`'s `a11y` module.** Its only dependency is core; the
  only thing that makes it a crate is `zbus`, which a feature gates. An app turns it on with
  `riode/a11y` and reaches it as `riode::a11y`.
  - Why: a standalone crate for 1 312 lines with one consumer (the facade's re-export) and one optional
    dependency is a crate that exists to satisfy a `Cargo.toml`, and its purpose — publish the tree at
    run time over AT-SPI — is core's own (`adversarial/A16`).
  - Where: `crates/core/riode-a11y/src/{bridge,tree,extension,host,socket}.rs` →
    `crates/core/riode-core/src/a11y/` behind `feature = "a11y"`.
  - Gate: `crates/core/riode-a11y` gone; `cargo build -p riode-core --features a11y` links `zbus` and
    `--no-default-features` links none of it; `riode::a11y` is the app's door.

- [ ] 🧱 **C7 — `riode-render-contract` folds into the engine.** It compiles a paint chain into WGSL
  source, uniform blocks, bind-group layouts and a capture pyramid, and it emits **WGSL** — a CL or CPU
  backend cannot consume it, so the "swap the engine" promise has exactly one taker today.
  - Why: the backend-neutral seam is `SceneSink` + the command stream, and that is core's. What is left
    is the wgpu-flavoured half of the rasterizer, which belongs beside the renderer that consumes it.
    Keeping it as `riode-gpu-compose` would be honest naming for a subsystem with no second reader.
  - Where: `crates/core/riode-render-contract/src/*` → `crates/engines/riode-engine-wgpu/src/compose/`;
    its one consumer outside the engine is `riode-primitives`' `blend` re-export, which points at the
    engine instead.
  - Gate: `cargo test -p riode-engine-wgpu` green including the naga suites; the tree has no crate
    whose name says "contract" while its content is WGSL composition; `cargo lint` baseline loses its
    entries.

- [ ] 🧱 **C5 — `crates/riode/` owns the app crate and its three optional parts.** The package is
  already `riode`; only the directory (`crates/core/riode-facade`) and the word "facade" survive from
  when it was a concept. `riode-inspector`, `riode-assets` and `riode-devkit` move under it, because
  each is *an optional part of the app crate*, not a layer beside it: the inspector is UI the app
  opens, the assets bridge is the app's wiring of maio, and the devkit is the app built as a dylib.
  - Why: `riode-devkit` at the top of the tree read as a peer of the engine; `devtools` and
    `image-assets` read as crates a user chooses between. Inside `crates/riode/`, "internal" is the
    folder's meaning, and the one path an app depends on is the one path an app can find.
  - Where: `crates/core/riode-facade/` → `crates/riode/`; `crates/core/riode-devtools` →
    `crates/riode/inspector/`; `crates/core/riode-image-assets` → `crates/riode/assets/`;
    `crates/core/riode-shared` → `crates/riode/devkit/`. 24 example manifests and the parked wayland
    platform follow.
  - Gate: `grep -rn "riode-facade\|riode-shared\|riode-devtools\|riode-image-assets" -r .` empty but
    for the git log; `cargo test -p riode` green; the example matrix builds; the inspector's 240 test
    lines pass as `riode-inspector`.

## p3 — the rule that keeps it this way

- [ ] 🧱 **C10 — the layout and the publish flag are lint rules.** `riode-project-lint` gains two
  checks. First: every workspace member under `crates/` is `crates/<owner>/<crate>`, where `<owner>` is
  a product (`riode`, `primitives`), `core`, `engines`, `toolkit`, `maio`, `bench` or `lint` — a crate
  may not sit loose at the top of `crates/`, and a crate inside a product's folder must declare
  `publish = false`. Second: every internal crate's `README`/manifest description starts with
  "Internal —" and names the feature that enables it.
  - Why: C1–C8 are a one-time cleanup; without the rule the twelfth utility crate returns in a month.
    It is also the cheapest answer to "where does this go?" — the lint refuses the path instead of
    explaining a philosophy, and the second check is what stops the next `riode-devtools` from looking
    installable.
  - Where: `crates/riode-lint/src/` (a sibling of the module-boundary check).
  - Gate: probes in `riode-project-lint`'s tests: a member at `crates/whatever/foo` is refused with the
    owner list in the message, a `publish = true` inside `crates/riode/inspector` is refused, and the
    tree that exists passes.

## Migration order

Each step is independently landable and ends green, because a rename that also moves code cannot be
reviewed:

1. **C4** first: it deletes a crate and proves the pattern (member removal, baseline update) on the
   cheapest case, before anything depends on the answer.
2. **C3 + C8** together: schema, grammar and the parser are leaves, so the move touches manifests and
   `use` lines and nothing else.
3. **C1**, files only: move directories, keep every crate name and every `pub use` path alive by
   re-exporting from the new location. No call site changes.
4. **C2** on top: collapse the two macro crates now that their input tables are one crate's.
5. **C1**, paths: rewrite `riode_elements::` → `riode_primitives::` across the workspace, then delete
   the re-export shims from step 3. This is the commit that changes what an app's `use` line sees.
6. **C9** features: one commit per product, so a `--no-default-features` build failure names the edge
   that was missed.
7. **C5, C6, C7**: moves and renames, one commit each, lint-baseline paths renamed beside them.
8. **C10** last, so the rule describes the tree that exists.

## What this costs, honestly

- **Rename churn is the bill, not the code move.** `riode-elements` is named in 46 markdown pages,
  `riode-primitives` in 31, `riode-input` in 25, `riode-shared` in 26 manifests, `riode-facade` in 13
  pages. Each is a find-and-replace, but the pages that *teach* the architecture are worth rewriting
  rather than replacing — the ladder is the thing a contributor needs.
- **The lint baseline is path-keyed** (`scripts/riode-project-lint-baseline.txt`), so every move renames
  entries in the same commit or `cargo lint` reports the whole crate as new violations.
- **`publish` is a chain, not a choice.** `riode` depends on `riode-core`, so a published `riode` needs
  its internals published whether or not anyone installs them; the READMEs and descriptions are what
  keep them invisible, not a `publish = false`. Nothing is on crates.io today and no script publishes,
  so the flag can be flipped freely until the first release — check that before C10 turns
  `publish = true` into a lint failure.
- **`documentation/` compiles its snippets** (`documentation/snippets/`), so every page that names a
  crate is a build target: a stale page fails the build rather than lying. That is the good outcome,
  and it is also why the doc sweep is a real step and not a cosmetic one.
