# crate.md — the crates a person has to know, and the ladder they form

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · `[PENDING]` awaiting the owner's decision · there is no `[~]` — see `.agents/roadmap-process.md`

`leaks.md` (closed 2026-12-18) fixed what *crosses* the core/elements boundary. This file fixes the
boundary itself: twenty-one framework crates where five would do, and a dozen names that describe
when a crate was carved rather than what it holds. Nothing here changes the DSL — `<scroll>`,
`scrollbar="auto"` and `use riode::prelude::*` are untouched. What changes is the Rust path under
them, and which crate a contributor has to open to answer a question.

Four findings, each one a crate boundary that does not correspond to a concept:

- **`elements` and `primitives` are one vocabulary cut in two.** `riode-elements`' macro emitter
  writes `::riode_primitives::primitives::fill::Gradient::linear` into a caller's code, and each crate
  takes the other as a *dev*-dependency so its tests can spell a tag: `primitives`' tests write
  `<g fill=…>` (needs elements), `elements`' tests name `riode_primitives::props::{fill, shadow}`.
  Mutual dev-dependencies are a crate cut in half. The doubled `primitives::primitives` in the path is
  the same fact, told by a path.
- **`input` is a primitive, not a toolbox.** Focus, keymap, chords, roving and reveal are what a tag is
  *made of*; `riode-input` already depends on `elements` and `primitives`, which is the signature of a
  layer above them, and it lives in `crates/ui/` as though it were an application concern.
- **Four crates have no consumer.** `riode-widgets` (556 lines) and `riode-devtools` (826) are depended
  on by nothing at all; `riode-a11y` and `riode-image-assets` are reached only through the facade's
  re-export list. Dead weight is not a boundary problem, but a reader cannot tell it from a layer.
- **The names describe history.** `render-contract`, `shared`, `facade`, `attribute-schema`,
  `grammar`, `elements`, `primitives` — none says what it holds, and three of them say "this is the
  other half of something".

The target is a ladder: each crate may depend only on the ones below it, and its name says its rung.

```
crates/
  schema/      riode-schema          the words: property/tag tables, grammar specs, asset task specs
               riode-schema/macros    the `transition!("…")`-style literals, parsed at expansion
  core/        riode-core            the engine: reactive, dsl, layout, scene, routing, app, pipeline
               riode-core/macros      #[component], #[context], view! lowering
               riode-core/rstml       the vendored view syntax parser (was crates/core/rstml)
  primitives/  riode-primitives      the built-in vocabulary: tags, paint stages, input behaviour, fields
               riode-primitives/macros        view! element arms + prop derives (was elements/macros + prop-macros)
               riode-primitives/macro-support proc-macro crates cannot share code; this is where they do
  gpu/         riode-engine-wgpu     the rasterizer, and the chain→WGSL composition it owns
  a11y/        riode-a11y            the system bridge (atspi), optional by feature
  assets/      riode-assets          image task + loader + processor (maio integration)
  devkit/      riode-devkit          the hot-reload runtime image examples build against
               riode-inspector        the inspector panel
  riode/       riode                 the facade: the one name an app depends on
  toolkit/     (unchanged)           platform and service integrations, one crate per service
  maio/        (unchanged)           the asset pipeline
```

The mapping, every crate accounted for:

| today | rung | becomes |
| :-- | :-- | :-- |
| `riode-attribute-schema` | schema | `riode-schema` |
| `riode-grammar` + `riode-grammar/macros` | schema | `riode-schema` + `riode-schema/macros` |
| `riode-elements/tasks` | schema | `riode-schema::tasks` (17 lines) |
| `riode-core` + `riode-core/macros` | core | unchanged |
| `rstml` | core | `riode-core/rstml`, still vendored |
| `riode-elements` | primitives | `riode-primitives::tags::{group,image,scroll,text}` |
| `riode-primitives` | primitives | `riode-primitives::paint::*` (was `primitives::primitives::*`) |
| `riode-input` | primitives | `riode-primitives::input::*` |
| `riode-widgets` | primitives | `riode-primitives::field::*` (deleted as a crate: no consumer) |
| `riode-elements/macros` + `prop-macros` | primitives | `riode-primitives/macros` |
| `riode-elements/macro-support` | primitives | `riode-primitives/macro-support` |
| `riode-render-contract` | gpu | folded into `riode-engine-wgpu` — see C6 |
| `riode-facade` | riode | the crate is already named `riode`; the folder and the word "facade" go |
| `riode-shared` | devkit | `riode-devkit` |
| `riode-devtools` | devkit | `riode-inspector` |
| `riode-image-assets` | assets | `riode-assets` |
| `riode-a11y` | a11y | unchanged, moved to `crates/a11y/` |

## p1 — a contributor opens the crate that holds the answer

- [ ] 🧱 **C1 — `elements`, `primitives`, `input` and `widgets` are one crate: `riode-primitives`.**
  Four directories, one vocabulary: `tags/` (the four element families), `paint/` (fill, gradient,
  glass, shadow, blur, stroke, mask, effects, shapes), `input/` (focus, keymap, chord, roving, scope,
  reveal, autoscroll, theme), `field/` (the Input/TextArea boxes). Thirty thousand code lines is not a
  reason to split a vocabulary — `riode-core` is seventy-two — and the split costs a dev-dependency
  pair that exists only so each half's tests can write the other half's tags.
  - Why: the doubled path `riode_primitives::primitives::fill::Gradient` is emitted into a *caller's*
    code by `elements`' own emitter (`group/syntax/paint.rs`), so the seam is paid for by every app
    that writes `fill=`. And `riode-input` cannot be understood without `elements`, which is the
    definition of one layer split in two.
  - Where: `crates/core/riode-elements/src/{group,image,scroll,text}`, `crates/core/riode-primitives/`,
    `crates/ui/riode-input/src/*`, `crates/core/riode-widgets/src/field`,
    `crates/core/riode-elements/src/{drag_spec,drag_value,gesture,config,property_syntax}.rs`.
  - Gate: `grep -rn "riode_elements\|riode_input\|riode_primitives::primitives" crates/ examples/`
    finds nothing but the facade's `pub use riode_primitives`; `cargo test -p riode-primitives`
    green including the probes currently under `riode-elements/tests/`; `cargo lint` at baseline
    with the baseline file's paths renamed.

- [ ] 🧱 **C2 — one macros crate per runtime crate.** `riode-elements/macros` (5 881 lines) and
  `riode-elements/prop-macros` (3 381) both generate attribute machinery for the same tags; merged
  they are `riode-primitives/macros`. The rule the ladder states: **a runtime crate may own exactly
  one `-macros` companion, plus one `macro-support`** — because a proc-macro crate can export only
  macros, so code two of them share needs a third home.
  - Why: two proc-macro crates means two copies of the "which attribute is this" context, and
    `primitives`' `__private` module re-exports `parse_prop` *and* `define_blend_prop` to paper over
    the seam. One companion per runtime crate is the version of this rule a newcomer can apply.
  - Where: `crates/core/riode-elements/{macros,prop-macros,macro-support}`,
    `crates/core/riode-core/macros` (stays), `crates/core/riode-grammar/macros` (→ schema).
  - Gate: `cargo tree -p riode-primitives -e normal,proc-macro` names one proc-macro crate;
    `riode-primitives`' `__private` shrinks to one entry; the six proc-macro crates in the workspace
    become three, plus one `macro-support`.

- [ ] 🧱 **C3 — the words are one crate: `riode-schema`.** The property/tag tables
  (`riode-attribute-schema`, 1 005 lines), the grammars (`riode-grammar`, 5 388, plus its 330-line
  macros) and the asset task specs (`riode-elements/tasks`, 17) are the same kind of thing: data and
  parsers the proc macros and the runtime must agree on, with no dependency of their own.
  - Why: "does the `transition!("spring:bouncy")` spelling live in `grammar` or in
    `attribute-schema`?" is a question with no good answer today, and the answer is what a contributor
    needs before adding one word. Two words for one crate is the confusion.
  - Where: `crates/core/{riode-attribute-schema,riode-grammar}` →
    `crates/schema/{riode-schema,riode-schema/macros}`.
  - Gate: `crates/core/` holds only engine crates; `riode-schema` is dependency-free except
    `riode-schema-macros` and the maio task-derive it needs; four members become two.

- [ ] 🧱 **C4 — `riode-widgets` is deleted.** 556 lines, two components (`Input`, `TextArea`) over the
  editable text run, and no crate in the workspace depends on it — not the facade, not an example.
  The boxes become `riode-primitives::field`, where the run they wrap already lives.
  - Why: a crate nobody depends on is indistinguishable from a layer, and the next reader has to
    prove it dead. Folding it means the field boxes ship or they do not, visibly.
  - Where: `crates/core/riode-widgets/`.
  - Gate: the workspace has no `riode-widgets` member; `Input`/`TextArea` compile as
    `riode_primitives::field::{Input, TextArea}` and the facade's prelude names them; `cargo lint`
    baseline loses the crate's entries.

- [ ] 🧱 **C5 — the facade folder says `riode`.** The package is already `riode`; only the directory
  (`crates/core/riode-facade`) and the word "facade" survive from when it was a concept rather than a
  re-export list. It becomes `crates/riode/`, and the ladder reads top to bottom.
  - Why: `riode-facade` appears in 13 markdown files and every architecture conversation; it makes a
    re-export list sound like a layer with behaviour. The one crate an app depends on should be the
    one path an app can find.
  - Where: `crates/core/riode-facade/` → `crates/riode/`.
  - Gate: `grep -rn "riode-facade" crates/ documentation/ roadmap/` empty but for the git log;
    `cargo test -p riode` green.

## p2 — names that mislead, and one real seam to decide

- [PENDING] 🧱 **C6 — `riode-render-contract`: fold it into the engine, or rename it.** It compiles a
  paint chain into WGSL source, uniform blocks, bind-group layouts and a capture pyramid, and it
  depends on `riode-core` alone. Two readings, and the choice is the owner's:
  **fold** (recommended) — it emits WGSL text, which is not a backend-neutral artifact: a GL or CPU
  backend cannot consume it, so the "swap the engine without touching this crate" promise has exactly
  one taker, `riode-engine-wgpu`, and would have kept one under any name.
  **rename** — keep the seam and call it `riode-gpu-compose`, admitting what it emits.
  - Why: this is the only boundary in the tree that promises portability it does not deliver. Folding
    deletes a crate and a promise; renaming keeps a real 3 092-line subsystem named for what it does.
    What it costs when folded: a second WGSL backend re-imports the module instead of depending on a
    crate — which is what it would do anyway, since it must also agree with the engine's bind groups.
  - Where: `crates/core/riode-render-contract/` → `crates/gpu/riode-engine-wgpu/src/compose/`.
  - Gate (either arm): the tree has no crate whose name says "contract" and whose content is WGSL
    composition; `cargo test -p riode-engine-wgpu` green, including the naga suites;
    `riode-primitives`' one use of it (`blend` re-export) points at the engine or the renamed crate.

- [ ] 🧱 **C7 — `shared` and `devtools` are devkit, and named for what they give you.**
  `riode-shared` (285 lines) is the hot-reload runtime image examples link against, and
  `riode-devtools` (826) is the inspector panel. They are the two crates that exist *for people
  building riode*, not for an app built with it, which is a folder, not two names.
  - Why: `shared` says nothing — searched for by nobody, found by accident; `devtools` reads as "the
    devtools crate of some other framework". Both have zero framework consumers, so their home should
    say whose they are.
  - Where: `crates/core/riode-shared` → `crates/devkit/riode-devkit`;
    `crates/core/riode-devtools` → `crates/devkit/riode-inspector`. 24 example manifests and the
    parked wayland platform follow.
  - Gate: `grep -rn "riode-shared\|riode-devtools" --include=Cargo.toml .` empty; the example matrix
    builds; the inspector's 240 test lines pass under the new name.

- [ ] 🧱 **C8 — `riode-image-assets` is `riode-assets`.** It is the maio bridge for `<img>` —
  task spec, loader, processor — and it will take the next non-image asset the day one exists. Only
  the facade depends on it.
  - Why: the `image-` prefix hard-codes today's only asset kind into a published crate name, and the
    crate's own modules (`loader`, `pixels`, `raster`, `remote`) are not image-specific except `raster`.
  - Where: `crates/core/riode-image-assets/` → `crates/assets/riode-assets/`.
  - Gate: the facade names `riode-assets`; `cargo test -p riode-assets` green.

- [ ] 🧱 **C9 — `riode-a11y` moves out of `crates/core/`.** It is a system bridge (atspi over zbus),
  optional by feature, and core does not depend on it — the facade does. It belongs beside the other
  satellites, not among the engine's halves.
  - Why: `crates/core/` currently means four different things (engine, schema, devkit, bridge), so
    the folder teaches nothing. After C1–C9 it means "the engine", and that is a rule a reader can use.
  - Where: `crates/core/riode-a11y/` → `crates/a11y/riode-a11y/`.
  - Gate: `ls crates/core` names only engine crates and their macro companions.

## p3 — the rule that keeps it this way

- [ ] 🧱 **C10 — the layout is a lint rule, not a convention.** `riode-project-lint` gains one check:
  every workspace member under `crates/` is `crates/<layer>/<crate>`, where `<layer>` is one of the
  words the ladder names (`schema`, `core`, `primitives`, `gpu`, `a11y`, `assets`, `devkit`,
  `toolkit`, `maio`, `engines`, `bench`, `lint`), and a crate whose name repeats a layer's word lives
  on that layer's rung.
  - Why: C1–C9 are a one-time cleanup; without the rule the twelfth utility crate returns in a month,
    and the fix is one table plus one refusal. It is also the cheapest possible answer to "where does
    this go?" — the lint refuses the path rather than explaining a philosophy.
  - Where: `crates/riode-lint/src/` (a sibling of the module-boundary check).
  - Gate: a probe in `riode-project-lint`'s tests: a member at `crates/whatever/foo` is refused with
    the layer list in the message; the current tree passes.

## Migration order

Each step is independently landable and ends green, because a rename that also moves code cannot be
reviewed:

1. **C4 first.** Deletes a crate and proves the pattern (member removal, baseline update) on the
   cheapest case, before anything depends on the answer.
2. **C3**, alone: schema and grammar are leaf crates, so the move touches manifests and `use` lines
   and nothing else.
3. **C1**, files only: move the directories, keep every crate's name and every `pub use` path working
   by re-exporting from the new location. No call site changes.
4. **C2** on top: collapse the two macro crates now that their input tables are one crate's.
5. **C1**, paths: rewrite `riode_elements::` → `riode_primitives::` across the workspace, then delete
   the re-export shims from step 3. This is the commit that changes what an app's `use` line sees.
6. **C5, C7, C8, C9**: pure renames, one commit each, baseline paths renamed beside them.
7. **C6** last, once the owner picks an arm; it is the only step whose shape is still open.
8. **C10** after the dust settles, so the rule describes the tree that exists.

## What this costs, honestly

- **Rename churn is the bill, not the code move.** `riode-elements` is named in 46 pages,
  `riode-primitives` in 31, `riode-input` in 25, `riode-shared` in 26 manifests, `riode-facade` in 13
  pages. Every one is a find-and-replace, but the pages that *teach* the architecture are the ones
  worth rewriting rather than replacing.
- **The lint baseline is path-keyed** (`scripts/riode-project-lint-baseline.txt`), so each move
  renames entries in the same commit or `cargo lint` reports the whole crate as new violations.
- **`publish = true` at 0.2.0 on fourteen crates.** If none of them is on crates.io this is free; if
  one is, C1/C3/C5/C7 are breaking releases and deserve a version bump in the same commit. Check
  before starting C1 rather than after.
- **`documentation/` is a repository, not a directory of prose** — its pages carry compiled snippets
  (`documentation/snippets/`, `snippets-toolkits/`), and every snippet that names a crate is a compile
  target that fails loudly. That is the good outcome; a stale page is a build error, not a lie.
