# crate.md — two crates you install, and what a feature buys

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · `[PENDING]` awaiting the owner's decision · there is no `[~]` — see `.agents/roadmap-process.md`

`leaks.md` (closed 2026-12-18) fixed what *crosses* a crate boundary; this fixes the boundaries. The rule:

> **Two crates are installable. Every other crate exists because Cargo requires it, is reached
> through a feature of one of the two, and is documented as internal.**

```toml
# an application
riode = { version = "0.2", features = ["devtools", "a11y", "hot-reload"] }   # wgpu, text, desktop on by default
# a peer crate that ships its own tags (a toolkit, a design system, a widget library)
riode-primitives = { version = "0.2", features = ["input", "image"] }
```

`riode-core` arrives transitively under `riode-primitives`, so a peer that takes the vocabulary gets
the engine without ever naming it.

| crate | rung | purpose | why it is not a module |
| :-- | :-- | :-- | :-- |
| `riode` | product | the app: engine re-exports, the prelude, the enumerated gate, `riode::image` | — |
| `riode-primitives` | product | the vocabulary: tags, paint stages, input behaviour, field boxes, the image pipeline | a peer takes it without the app layer (`winit`, the runner, the platform) |
| `riode-core` | internal | the engine: reactive, dsl, layout, scene, routing, app, pipeline, `a11y` | both products depend on it |
| `riode-core/macros` | internal | `view!` lowering, `#[component]`, `#[context]`, and the surface table | a proc-macro crate cannot be a module |
| `riode-grammar` | internal | the text kit, and the grammars for the values core owns (colour, sizing, geometry, spacing, place, grid, transition, timeline) | core's runtime and both products' macros read it |
| `riode-grammar/macros` | internal | the grammar literals (`transition!("spring:bouncy")`) | proc-macro crate |
| `riode-primitives/macros` | internal | element arms + prop derives (was `elements/macros` + `prop-macros`) | proc-macro crate |
| `riode-primitives/macro-support` | internal | the attribute tables, and code two proc-macro crates share | a proc-macro crate exports macros only |
| `riode-primitives/grammar` | internal | the grammars for the values primitives owns: `paint`, `shadow`, `stroke`, `mask`, `filter`, `drag` | their values are `Paint`/`Shadow`/`Stroke`/`Mask`/`Filter`/`DragSpec`, and a macro crate cannot read the runtime crate they live in |
| `riode-rsx` | internal | the view-syntax parser (was `rstml`) | a proc-macro crate cannot be a module |
| `riode-engine-wgpu` | internal | the rasterizer and the chain→WGSL composition | optional dependency: `wgpu` leaves the graph with the feature |
| `riode-inspector` | internal | the inspector panel (`devtools`) | optional: an app that never opens it pays nothing |
| `riode-devkit` | internal | the dev loop's host image: `devkit_run` watches, builds, swaps a dylib (`hot-reload`) | it is a `cdylib`, built by examples |

Twelve crates, two installable, where there are twenty-one. The layout says which is which without a
table: **a product crate sits at the top of a folder, everything inside that folder is an internal of
it, and `crates/core/` holds what both products are made of.**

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
    grammar/          riode-primitives/grammar          — paint/shadow/stroke/mask/filter/drag
    rsx/              riode-rsx         internal — the view-syntax parser
  core/             riode-core         internal — the engine (was riode-core + riode-a11y)
    macros/           riode-core/macros  (+ the surface table)
    utils/grammar/    riode-grammar     internal — the text grammars
      macros/         riode-grammar/macros
  engines/          riode-engine-wgpu  internal — the backend (+ compose/, was riode-render-contract)
  toolkit/          (unchanged)        public, one crate per OS service, installed à la carte
  maio/             (unchanged)        the asset pipeline — **no riode concept, ever**
  bench/ lint/      (unchanged)        tooling
```

`crates/core/utils/` holds a leaf that serves more than one owner's machinery and names no owner's
words. It is a rule, not a drawer: anything naming a tag, a paint stage or a runtime concept goes to
that concept's owner.

## p1 — the surface an app author and a peer author each touch

- [ ] 🧭 **C9 — two installs, and the feature table is the API.** `riode` gets the features an app
  selects (`wgpu`, `text`, `desktop` on by default; `devtools`, `a11y`, `image`, `hot-reload`,
  `tracy`, `platform-*` opt-in) and `riode-primitives` gets the ones a peer selects by capability
  (`input`, `text`, `scroll`, `image`, `image-remote`, `svg`, `vec`, `field`, `devtools`). Today the
  flags exist but are scattered and named for their history: `text-runtime`, `core-default`,
  `os-clipboard` at the core/facade level, and `riode-primitives` has **no `[features]` section at
  all**.
  - Why: the only part of this file a framework *user* reads. A feature is also the honest place for
    "the vocabulary, minus what I do not draw": an embedded build drops `text` and `image`, a peer
    with no viewport drops `scroll`, and neither has to know that five crates are involved.
  - Where: `crates/riode/Cargo.toml`, `crates/primitives/Cargo.toml`, and the forward in every
    internal manifest. `text-runtime` → `text`; `core-default` disappears (defaults are spelled in
    the product's `default = […]`).
  - Rule: **a feature exists when it removes a dependency, a platform API, or a tag family.** Never
    for taste — `paint` stays unconditional, because a `<g>` without a fill is not a `<g>`.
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
    `--features devtools,a11y` builds the panel and the bridge;
    `cargo build -p riode-primitives --no-default-features --features input` builds without parley;
    the manifest lint (`manifest-default-features`) keeps every edge `default-features = false`.

- [ ] 🧱 **C1 — `elements`, `primitives`, `input`, `widgets` and the image pipeline are one crate:
  `riode-primitives`.** Four directories, one vocabulary: `tags/` (g, group, col, row, scroll, text,
  img, svg, vec), `paint/` (fill, gradient, glass, shadow, blur, stroke, mask, effects, shapes),
  `input/` (focus, keymap, chord, roving, scope, reveal, autoscroll, theme), `field/` (the
  Input/TextArea boxes), `image/` (see C11).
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

- [ ] 🧱 **C3 — `riode-attribute-schema` dissolves; each table moves to the crate that owns its
  words.** It is two disjoint tables with disjoint readers, and I verified the readers before writing
  this: `surface.rs` (`SURFACE` 14 rows, `BODY_OWNED` 13) is read *only* by `riode-core/macros`
  (`props.rs`, and its `surface_tests`); `GROUP_PROPERTIES` (~60 rows), `tags.rs` (11 tags),
  `route.rs` and `sizes.rs` are read *only* by the elements' macro side
  (`macro-support`, `macros`) plus two probes under `riode-elements/tests/`. Nothing in core's runtime
  and nothing in elements' runtime reads either half.
  - Why: the crate exists for one constraint — "a proc-macro crate cannot depend on the crate it
    generates for" — and that constraint holds *per side*, not between them. Today a crate named
    "attribute schema", sitting at the core rung, carries the container's entire attribute vocabulary
    (`fill`, `drag`, `tab_index`, `<scroll>`'s `overscroll`), which is primitives' words in core's
    folder. Splitting by reader is what removes the last cross-owner concept table.
  - Where: `crates/core/riode-attribute-schema/src/surface.rs` → a module of
    `riode-core/macros/src/engine/`; the rest → `crates/primitives/macro-support/src/table/`.
  - Same shape, same fix, in `riode-grammar`: its six modules whose *values* live in primitives —
    `paint` (314 lines), `shadow` (206), `mask` (268), `filter` (140), `stroke` (129), `drag` (200) —
    move to `crates/primitives/grammar`. The other 2 100 lines stay: `colour` parses `Color`,
    `sizing` parses `Size`, `geometry` parses `Px`, `transition`/`timeline`/`phases` parse the
    animation values — all core's — plus the kit (`text`, `error`, `finite`, `spelling`,
    `namespace`) which names no vocabulary at all. The ladder holds: primitives' grammars depend on
    core's for the kit, and nothing depends upward.
  - Gate: the crate is gone; `crates/core/macros` names no tag and no element attribute;
    `cargo test -p riode-core -p riode-primitives` green, including `surface_tests` and the two
    probes; no module under `crates/core/utils/grammar` names a `Paint`, a `Shadow` or a `DragSpec`.

- [ ] 🧱 **C11 — `riode-image-assets` and `elements/tasks` dissolve into the `<img>` tag.** The four
  parts, and where each belongs:
    `loader.rs` (214 lines, `load_asset`) is called by *generated code* —
    `::riode::image::load_asset(…)`, which `<img src=…>`'s preshape emits — so it is the tag's own
    lowering calling the tag's own loader; `pixels.rs` (35, premultiply) is the byte form that loader
    and bake agree on; `raster.rs` (49) is the `image:rasterize` processor; `remote.rs` (182) is
    URL→`ImageSource` over the net toolkit. All of it is `<img>`'s, none of it is an app's.
  - Why: an element and the loader its own macro emits a call into are one concept, and the only
    consumer of the crate today is the facade's re-export list. **`maio` must not gain any of it**:
    maio is a standalone pipeline used by non-riode projects, and it depends on no `riode-*` crate —
    so `image:rasterize`, its `ImageTask` spec and its processor are *riode's* concept implemented
    against maio's `TaskProcessor` trait, not maio's.
  - Where: `crates/core/riode-image-assets/src/{loader,pixels,raster}.rs` and
    `crates/core/riode-elements/tasks/` → `crates/primitives/src/image/{load,pixels,bake}.rs`
    (feature `image`); `remote.rs` → `image/remote.rs` (feature `image-remote`).
    `riode::image` keeps its name — it is already the path the macro emits.
  - Wiring gap this closes: nothing in the tree calls `ProcessorRegistry::register("image:rasterize",
    …)`, so build-time baking has never run and every `<img>` is baked by the JIT fallback inside
    `load_asset`. The feature must expose the registration (`fn register(&mut Compiler)`) for the bake
    runner to call, and state it in the gate.
  - Gate: `grep -rn "maio" --include=Cargo.toml crates/maio/` shows no `riode` edge;
    `cargo build -p riode-primitives --features image` links maio-compiler and `image`, and
    `--no-default-features --features input` links neither; a probe asserts a compiler built with the
    tag's registration bakes `image:rasterize` and `load_asset` reads the artifact back.

## p2 — deleting the crates nobody installs

- [ ] 🧱 **C8 — `rstml` is `riode-rsx`, at `crates/primitives/rsx/`.** It is a fork of a crate someone
  else publishes, its name appears in a macro crate's manifest, and its only reader is the `view!`
  element lowering.
  - Why: a dependency called `rstml` reads as upstream at every `cargo tree` line, and this is not
    upstream — the fork is where the RSX dialect lives, and it sits with its one reader.
  - Where: `crates/core/rstml/` → `crates/primitives/rsx/`, package `riode-rsx`; the `use rstml::…`
    lines in the element macros.
  - Gate: `grep -rn "rstml" --include=Cargo.toml .` empty; the element macros parse through
    `riode_rsx::…`; `cargo test -p riode-primitives` green.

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
  - Why: a crate for 1 312 lines with one consumer (the facade's re-export) and one optional dependency
    exists to satisfy a `Cargo.toml`; its purpose — publish the tree at run time over AT-SPI — is
    core's own (`adversarial/A16`).
  - Where: `crates/core/riode-a11y/src/{bridge,tree,extension,host,socket}.rs` →
    `crates/core/riode-core/src/a11y/` behind `feature = "a11y"`.
  - Gate: `crates/core/riode-a11y` gone; `cargo build -p riode-core --features a11y` links `zbus` and
    `--no-default-features` links none of it; `riode::a11y` is the app's door.

- [ ] 🧱 **C7 — `riode-render-contract` folds into the engine.** It compiles a paint chain into WGSL
  source, uniform blocks, bind-group layouts and a capture pyramid — and it emits **WGSL**, which no
  CL or CPU backend can consume, so its "swap the engine" promise has one taker today.
  - Why: the backend-neutral seam is `SceneSink` + the command stream, and that is core's. What is
    left is the wgpu-flavoured half of the rasterizer, which belongs beside the renderer that consumes
    it. `riode-gpu-compose` would be honest naming for a subsystem with no second reader.
  - Where: `crates/core/riode-render-contract/src/*` →
    `crates/engines/riode-engine-wgpu/src/compose/`; its one consumer outside the engine is
    `riode-primitives`' `blend` re-export, which points at the engine instead.
  - Gate: `cargo test -p riode-engine-wgpu` green including the naga suites; no crate is named
    "contract" while its content is WGSL composition; `cargo lint` baseline loses its entries.

- [ ] 🧱 **C5 — `crates/riode/` owns the app crate and its two optional parts.** The package is
  already `riode`; only the directory (`crates/core/riode-facade`) and the word "facade" survive from
  when it was a concept. `riode-inspector` and `riode-devkit` move under it, because each is *an
  optional part of the app crate*, not a layer beside it: the inspector is UI the app opens, and the
  devkit is the app built as a dylib.
  - Why: `riode-devkit` at the top of the tree read as a peer of the engine, and `devtools` as a crate
    a user chooses between. Inside `crates/riode/`, "internal" is the folder's meaning, and the one
    path an app depends on is the one path an app can find.
  - Where: `crates/core/riode-facade/` → `crates/riode/`; `crates/core/riode-devtools` →
    `crates/riode/inspector/`; `crates/core/riode-shared` → `crates/riode/devkit/`. 24 example
    manifests and the parked wayland platform follow.
  - Gate: `grep -rn "riode-facade\|riode-shared\|riode-devtools" -r .` empty but for the git log;
    `cargo test -p riode` green; the example matrix builds; the inspector's 240 test lines pass as
    `riode-inspector`.

## p3 — the rules that keep it this way

- [ ] 🧱 **C10 — the layout, the publish flag and the third-party boundary are lint rules.**
  `riode-project-lint` gains three checks. **Layout:** every member under `crates/` is
  `crates/<owner>/<crate>` with `<owner>` in `riode`, `primitives`, `core`, `engines`, `toolkit`,
  `maio`, `bench`, `lint` — a crate may not sit loose at the top, and a crate inside a product's
  folder or in `core/` must declare `publish = false`. **Voice:** every internal crate's description
  starts with "Internal —" and names the feature that enables it. **Boundary:** no crate under
  `crates/maio/` may depend on a `riode-*` crate, and no crate outside `crates/toolkit/` may depend
  on a toolkit crate.
  - Why: C1–C11 are a one-time cleanup; without the rules the twelfth utility crate returns in a
    month, and the third check is what keeps `maio` standalone instead of trusting the next author.
  - Where: `crates/riode-lint/src/` (siblings of the module-boundary check).
  - Gate: probes in `riode-project-lint`'s tests: `crates/whatever/foo` is refused with the owner
    list in the message; `publish = true` inside `crates/riode/inspector` is refused; a
    `riode-core` edge from `crates/maio/maio` is refused; the tree that exists passes.

## Migration order

Each step is independently landable and ends green, because a rename that also moves code cannot be
reviewed:

1. **C4** first: it deletes a crate and proves the pattern (member removal, baseline update) on the
   cheapest case, before anything depends on the answer.
2. **C3 + C11** together: both are "the same crate, dissolved into its owners", and both are proven by
   their readers rather than their paths.
3. **C1**, files only: move directories, keep every crate name and every `pub use` path alive by
   re-exporting from the new location. No call site changes.
4. **C2 + C8** on top: collapse the two macro crates now that their tables are one crate's, and rename
   the parser while its manifest is already open.
5. **C1**, paths: rewrite `riode_elements::` → `riode_primitives::` across the workspace, then delete
   the re-export shims from step 3. This is the commit that changes what an app's `use` line sees.
6. **C9** features: one commit per product, so a `--no-default-features` build failure names the edge
   that was missed.
7. **C5, C6, C7**: moves and renames, one commit each, lint-baseline paths renamed beside them.
8. **C10** last, so the rules describe the tree that exists.

## What this costs, honestly

- **Rename churn is the bill, not the code move.** `riode-elements` is named in 46 markdown pages,
  `riode-primitives` in 31, `riode-input` in 25, `riode-shared` in 26 manifests, `riode-facade` in 13
  pages. The pages that *teach* the architecture are worth rewriting rather than replacing.
- **The lint baseline is path-keyed** (`scripts/riode-project-lint-baseline.txt`), so every move renames
  entries in the same commit or `cargo lint` reports the whole crate as new violations.
- **`publish` is a chain, not a choice.** A published `riode` needs its internals published whether or
  not anyone installs them; the descriptions and the `Internal —` prefix are what keep them invisible.
  No script publishes today, so the flag can be flipped freely until the first release — check that
  before C10 turns it into a failure.
- **`maio` gains nothing and must not.** It is a standalone engine for non-riode projects: the edge
  points one way (`riode-primitives → maio-core`), and everything riode-shaped about images — task
  kind, spec, processor, loader — stays on riode's side. C10 makes that a lint, not a habit.
- **`documentation/` compiles its snippets**, so every page that names a crate is a build target: a
  stale page fails the build rather than lying. The doc sweep is a real step, not a cosmetic one.
