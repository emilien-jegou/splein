# riode-lint — distributable Rust coding-practice linter

`riode-lint` is the reusable engine. It enforces structural practices that
stock Rust/Clippy lints cannot express, and ratchets Clippy warnings so new
code cannot make the lint surface noisier.

It is project-agnostic: paths, exclusions, the code-line budget, header
prefixes, and baseline files come from a `riode-lint.ron` in the consuming
project. The Riode workspace consumes it through `riode-project-lint`.

## Install / run

```bash
# from this repository
cargo run -p riode-lint -- --help
cargo run -p riode-lint --

# once published / installed
cargo install --path crates/riode-lint
riode-lint
```

One command:

```text
riode-lint [--config PATH] [--update|--report]
```

- no flag: run the structural policy checks **and** the Clippy ratchet.
- `--update`: rewrite both baselines (review the diff).
- `--report`: print structural counts without failing.

If `riode-lint.ron` is absent, the engine uses conservative defaults
(`roots = ["src"]`, 250 code lines, no header rule).

## Configuration

```ron
(
    roots: ["src", "tests"],
    skip_dirs: ["target", "vendor", "node_modules", ".git"],
    max_code_lines: 250,
    header_prefixes: ["// Responsibility:"],
    allow_module_doc: true,
    baseline: "riode-lint-baseline.txt",
    clippy_baseline: "riode-lint-clippy-baseline.json",
)
```

All fields are optional. `header_prefixes: []` disables the header check.

`forbidden_manifest_dependencies` can enforce selected direct-dependency
boundaries without banning legitimate dependencies elsewhere. Each rule names
a workspace-relative manifest and dependency key under `[dependencies]`:

```ron
forbidden_manifest_dependencies: [
    (manifest: "crates/core/riode-primitives/Cargo.toml", dependency: "riode-elements"),
    (manifest: "crates/core/riode-core/Cargo.toml", dependency: "maio-core"),
    (manifest: "crates/core/riode-elements/Cargo.toml", dependency: "maio"),
],
```

Dev-dependencies and build-dependencies are not matched.
The Riode workspace preset also keeps `maio-core` and `maio-compiler` out of
`riode-elements`, and keeps the raster `image` dependency with
`riode-image-assets`.
`skip_dirs` scopes both the structural checks and the Clippy ratchet, so
vendored or forked trees do not pollute the project's debt counts.

## Baselines

Both baselines are plain files owned by the consuming project:

- `riode-lint-baseline.txt` — `check<TAB>path` structural entries.
- `riode-lint-clippy-baseline.json` — total and per-lint warning counts.

`--update` regenerates them. Never raise a baseline without a review note.

## Automated rules

### R1 — one responsibility per file, stated first

Every `.rs` file starts with:

```rust
// Responsibility: <one line>
```

(or a `//!` module doc for module roots). Enforced by
riode-lint: responsibility.

### R2 — hard 250-code-line file limit

A file over 250 **code** lines is procedural spillover (blank lines, `//`
comments and `///`/`//!` doc comments are excluded). Split along the domain
boundaries, not by line count. Enforced by riode-lint: file-length.
When a file must stay (generated code, data tables), baseline it with a reason
in review.

### R3 — at most 5 function parameters

Use `bon` builders for anything longer. Configured by
`clippy.toml:too-many-arguments-threshold = 5` and the workspace
`too_many_arguments` lint. `#[allow(clippy::too_many_arguments)]` is a debt
marker, not a pattern.

### R4 — functions operate at one level of abstraction (SLAP)

A coordinator reads like a table of contents; it delegates "how". Two proxies:

- `clippy::too_many_lines` (100 lines) — split orchestrators.
- `clippy::cognitive_complexity` (25) — split nested policy.

Neither is a proof, and clippy's 100 is a number nobody reads. The measurable half is
the `long-body` practice below: it counts the code lines of every body and warns at 80,
so a pass that outgrows its name shows up in the `cargo lint` summary instead of in a
bisect. Review the sites it lists for mixed "what" and "how"; a dispatcher, a parser or
a generated arm says `riode-lint: allow(long-body): <reason>` on its signature line.

### R5 — no debugging/placeholder macros in committed code

`dbg!`, `todo!`, and `unimplemented!` are `deny` in the workspace lints. Use
`tracing` and a real error path.

### R6 — module boundary import rule

For a module folder `foo/` with `foo/mod.rs`:

- only `mod.rs` may `use crate::...` pointing outside `foo/`;
- it gathers those dependencies in a `mod imports { … }` block;
- every other file uses `use super::imports::*;`, never `crate::` for a
  dependency from outside `foo/` (and `super::sibling` for siblings, not
  `crate::foo::sibling`).

Enforced by riode-lint: module-import, mod-imports, internal-path.
`use super::imports::*` is deliberate; `clippy::wildcard_imports` is not
enabled.

### R7 — curate the public surface

- Submodules are private by default (`mod`, not `pub mod`); `mod.rs` re-exports
  the deliberate API.
- Use the narrowest visibility: private → `pub(super)` for one parent →
  `pub(crate)` for the crate → `pub` for the crate facade.
- `unreachable_pub`, `private_interfaces`, and `private_bounds` are enabled
  (warn today) to catch items that cannot actually be named and public types
  leaking private ones.

### R7b — a backend-neutral module names no backend

Core depends on no rasterizer: the display list is what a backend consumes, and the modules that
build it may not reach into one. The `backend-vocabulary` rule checks that as configuration rather
than as a review pass — the policy file names the neutral modules, and any of these words appearing
in a **code** line under them is a policy finding:

`wgpu`, `swapchain`, `bind_group`, `pipeline_layout`, `shader`, `wgsl`.

The list is short on purpose. `uniform`, `binding`, `device` and `dpr` all have an honest second
life — a uniform value, an input device, a device pixel ratio — so a rule that named them would
report prose and be muted within a week. `wgsl` joined the list when `Pass::wgsl` left core
(`roadmap/architecture.md`, the paint-ABI item): a pass names a stage, and the source that backs it
lives beside the paints.

Comments are not code. A doc comment saying a blit meets the swapchain is a module telling the
reader where its pixels go, which is not the module knowing a backend; a string literal in code
still is. One finding per file, at its first offending line, because the edit is the same at every
site.

```ron
neutral_roots: [
    "crates/core/riode-core/src/foundation",
    "crates/core/riode-core/src/scene",
    "crates/core/riode-core/src/layout",
],
```

### R8 — unsafe is local and documented

- `unsafe_op_in_unsafe_fn` is enabled: an `unsafe fn` body still needs an
  `unsafe {}` block.
- `undocumented_unsafe_blocks` and `multiple_unsafe_ops_per_block` are enabled:
  each block says why it is sound, and a block does one operation.
- `missing_safety_doc` keeps public unsafe APIs contract-documented.

### R9 — no ad-hoc output in libraries

Libraries use `tracing`; `println!`/`eprintln!` belong to binaries, build
scripts, tests, probes, and the CLI host. Review rule until a crate-scoped lint
is added.

### R10 — bounded type and enum complexity

`clippy::type_complexity` and `clippy::large_enum_variant` flag types that
should be named or boxed.

### R16 — clippy ratchet

`cargo riode-lint` fails if any lint code produces more warnings than
`scripts/riode-lint-clippy-baseline.json`. Burn down the baseline; never raise
it without a review note. This covers the enabled lints in R3/R4/R7/R8 and the
default `clippy::all` set, and ignores warnings whose primary span is inside a
`skip_dirs` tree.

### R17 — best practices: preferred spellings, warned not failed

A *practice* is a spelling that is not wrong but is not what the framework now
prefers. Practices never fail the gate: `check` prints
`riode-lint practices: <count> <rule> · …` and exits 0, `--report` lists each
site with its one-line migration hint, and `--update` does not baseline them
(the count is the progress number, and recording the debt would read as solved).

Every rule is an entry in one table in `crates/riode-lint/src/practices.rs`:
an **id** (part of the config contract — renaming one breaks every consuming
project's policy file), the callee spellings it looks for, the **preferred**
spelling that replaces them, and one sentence of **why**. A rule that cannot
name its replacement is a rule that gets muted.

| id | finds | preferred |
|---|---|---|
| `shorthand-transition` | `Transition::from("…")`, `Transition::from_str("…")` | `transition!("…")` |
| `shorthand-shadow` | `Shadow::from_str("…")`, `Shadow::parse("…")` | `shadow!("…")` |
| `shorthand-stroke` | `Stroke::from_str("…")`, `Stroke::parse("…")` | `stroke!("…")` |
| `shorthand-fill` | `Fill::from_str("…")`, `Fill::parse("…")` | `fill!("…")` |
| `shorthand-drag` | `DragSpec::from_str("…")`, `DragSpec::parse("…")` | `drag!("x snap=0,110,220 elastic=0.15")` |
| `shorthand-sizing` | `Size::from_str("…")`, `Size::from("…")` | `sizing!("50%")` |

**No attribute grammar is a site, and that is the point.** The seven
`attribute-*` rules this family started with existed because an attribute
literal reached a setter and a run-time parser. That premise died one prop at a
time: `fill`, `shadow`, `stroke`, `outline`, `transition`, `enter` and `exit` are
all `LITERAL` now, so a misspelling in any of them fails the build — verified by
compiling `shadow="nonsense"` and `exit="opacity oops"`. A rule that warned on
those spellings was asking for the longer form of an already-checked value, so
all seven were deleted, and `Matcher::Attribute` with them. What is left in the
table are the call-site rules, which name something the compiler cannot see.

`enter=`/`exit=` are the one pair whose expansion is a *check* rather than a
lowering: a phase's transition is the element's own `transition=`, which does not
exist until the element is built, so the literal stays a string and only its
vocabulary is verified while compiling.
| `shorthand-arity` | a `pub fn` with more than three positional parameters | a record argument, or `.chain()` |
| `text-child-shorthand` | a `<g>`/`<col>`/`<row>` whose **only** child is a `<text>` | `<col>"123"</col>`, typography in `text:` props |
| `flag-argument` | a call with two or more opaque arguments (`true`, `false`, `None`, `vec![]`, `Vec::new()`, `Default::default()`, `""`, `&[]`) | a marker method or a value type |
| `hook-arity` | a `use_*` hook taking more than three positional arguments | the chain form, or one spec value |
| `manual-layout-motion` | a `use_layout(…)` call site | nothing: the engine glides a moved box by itself (`layout_motion="none"` is the opt-out) |
| `display-as-identity` | a type parameter bounded by `Display` or `ToString` (`K: ToString`, `+ Display`) | `Hash + Eq` for identity, `Display` for messages — two values can print alike and still be different keys |
| `redundant-braces` | an attribute written `={…}` whose braces hold one expression with no top-level whitespace — a literal, a path, a call, a method chain, an index, a field | the bare value — `gap=8`, `fill=Solid::new(0x1C1C22)`, `on:click=state.on_close`, not the braced twins |
| `prop-separator` | an attribute name written with underscores, whichever namespace owns it | `on:pointer-down`, `max-lines` — an attribute name is not a Rust name |
| `long-body` | a function body reaching 80 code lines, counted from the signature to its closing brace | one body, one job — split at the seam the name already implies |
| `hook-subject` | a hook whose first argument is the thing it is about (`use_transition(t, x)`, `use_flip(r, …)`) | the method on that value — `t.bind(x)`, `r.flip(…)`, `card.viewport_progress()` |
| `double-signal-call` | an immediate second call on a declared signal accessor/field — `handle.offset()()`, `(y.offset)()` | make the read explicit — `handle.offset().get()`, `y.offset.get()`. Callable fields without a matching signal declaration are left alone |

`text-child-shorthand` is the one element-level rule, and its precision is the
point: `sole` **direct** child, not `first` child. A `<text>` inside an `if` branch, a
`for` row or a `match` arm belongs to that control node, not to the container, so
`<g>if show { <text>"123"</text> }</g>` is not a site. A `<text>` with siblings is one run among
several, and one parent run cannot carry three sets of typography — flagging
`<col><text fs={13}>…</text><text fs={12}>…</text></col>` would ask for a rewrite
the shorthand cannot express. A `<g><text fs={16}>"…"</text></g>` becomes
`<g text:fs={16}>"…"</g>`: the container lowers a bare string child as its own
text run (`IntoSplice::splice_into(…, &text::run)`), so the wrapper was an
element and a layout box that said nothing the string did not.

`redundant-braces` and `prop-separator` are the two rules that hold a *spelling*. `redundant-braces`
is the one the compiler cannot see at all: `={8}` and `=8` reach the setter as the same tokens
(`strip_braces` unwraps a block of one expression). What it reports is "any value that would parse
bare": no top-level whitespace, no top-level `;`, no top-level `{`, and no leading `&` or `*`. Each of
those is a fact about the bare spelling rather than a preference — a top-level space is where the
bare value would end (a struct literal, an `if`, a `match`, a range, a closure), `;` is a block of
statements, a top-level `{` is the `{{ … }}` field shorthand (`glass={{ frost: 20.0 }}`) or a struct
literal written without the space, and `&`/`*` are the two prefixes whose bare form nothing has shown
to parse. `prop-separator` is the one the compiler *does*
refuse — `attr_method_at` declines a name that carries an underscore, because the attribute spelling
is kebab and the underscore belongs to the setter — and the rule exists so the site is named in the
file the author is looking at rather than only in a macro error. It is the whole vocabulary, not the
`on:` namespace: `max_lines=` is as wrong as `on:pointer_down=`. The brace rule keeps what needs
braces — a block of statements, a struct literal, an `if`, a closure — and reports the rest. A struct literal keeps them because the
compiler insists: an eager brace is allowed in a value, so `fill=tone {..paint}` reads as the struct
literal `tone { ..paint }` and loses the attribute after it, and `x=Foo { a: 1 }` is refused at
expansion (`refuse_unbraced_struct_literal`) with the message naming `x={Foo { a: 1 }}`.

`hook-subject` is the naming half of the same idea: a hook whose first argument is its subject is
a method on that subject, so `use_transition(t, x)` is `t.bind(x)`, `use_viewport_progress(&card)`
is `card.viewport_progress()`, and `use_flip(r, trigger, spring)` is `r.flip(trigger, spring)`.
The nineteen hooks that claim a slot and take no subject (`use_signal`, `use_effect`,
`use_window_size`, …) keep the `use_` prefix: there is no value to hang the method on, and the
prefix is what says "this line claims a hook slot".

`manual-layout-motion` is a **call-shape** rule rather than a string rule: the
engine's layout motion is builtin, so `use_layout(…)` is doing by hand what the
box already does — and it samples a frame late. The three deliberate escape
hatches stay silent: `use_flip` with a bespoke trigger, `use_layout_id` for a
shared-element hand-off, and `use_follow`.

Two families, one problem. A **shorthand** is a grammar written as a string where
the compiler could read it — at a call site or as a `view!` attribute. An
**unnamed argument** is a value the reader cannot name: `commit(None, None)`,
`shows(true, FocusMode::Keyboard, true)`, `use_gated_transition(spring, None,
vec![(hovered, lift)], 0.0)`.

Only a **string literal** argument is a site: a variable, a constant or a config
value is not knowable while compiling, so the run-time parse is the only
spelling there is.

The shorthand macros are being written one grammar at a time
(`roadmap/grammars.md`); the rules land first so the migration is a lint fix
rather than a review comment. A rule naming a macro that does not exist yet is
still pointing at the right answer — the *runtime* spelling is the degrading one
(`Transition::from_str` panics in debug and substitutes in release).

A crate that has finished migrating can make its practices block:

```ron
// riode-project-lint.ron
practice_deny: ["crates/ui/riode-ui-shell"],
```

Prefix-matched on path components. Warnings for everyone else stay warnings:
a brand-new rule over a large tree either drowns or blocks, and neither gets it
adopted.

### R18 — the escape is local, and it carries a reason

A rule this blunt has to accept that some sites are right. The escape is a comment
on the offending line:

```rust
for line in BufReader::new(&mut stream).lines() { // riode-lint: allow(unbounded-read): a record we framed ourselves
```

Three properties make it a mechanism rather than a loophole. It is **local** — it
covers that line only, so it cannot drift into being about a package the way a
config path list does. It is **in the code** — a reader of the site sees why, and
the finding's ledger entry lives where the finding is. And it **requires a
reason**: `allow(unbounded-read):` with nothing after the colon is not an
allowance, because an escape with no argument is exactly the silence the rules
exist to prevent. A rule may be named bare (`unbounded-read`) or with its family
key (`practice:display-as-identity`).

### R19 — an assertion that cannot fail is a gate that proves nothing

`vacuous-assertion` refuses an `assert!`/`debug_assert!` whose condition contains
`|| true`, or is a literal `true`. It reads as evidence — that is the danger — and
in a regression test it is worse than no test, because the next reader trusts it.

This is the one rule whose subject is the tests, so it needs the config key that
says which rules may look at them:

```ron
// riode-project-lint.ron
scan_tests: ["vacuous-assertion"],
```

Rules skip `tests/`, `*_tests.rs` and `#[cfg(test)]` modules by convention: a
fixture legitimately builds the run-time form, and a test may read whatever it
likes. A rule opts in **by rule id**, never by path, so the exemption stays about
the rule.

### R20 — a read that grows without a bound is the peer's decision

`unbounded-read` refuses `read_line`, a reader's `read_to_string`, and `lines()`
on a buffered reader. A `String` grown to the next newline the peer may never send
is unbounded allocation decided by whoever is on the other end of the socket or
the pipe — the shape of every memory-exhaustion report against a daemon.

Two things it deliberately does not flag: `str::lines()`, which splits text
already in memory and grows nothing, and `fs::read_to_string(path)`, which takes a
path rather than a receiver.

### R21 — a cast states a range, or it is not written

`cast_sign_loss`, `cast_possible_wrap` and `cast_possible_truncation` are on
workspace-wide. A numeric `as` is a promise about a range nobody checked: a
negative count that becomes a huge `usize`, a width that wraps, a fraction
truncated where a pixel was meant.

The fix is not an `#[allow]` at the site, it is the value's producer narrowing
once. A crate that turns floats into indices, texels or counts owns one door —
a function taking the rounded value *and* the rounding it wants (`Floor`,
`Ceil`, `Nearest`) and returning the target type or saturating at its bound —
and every caller goes through it. One cast, one stated reason, one place to fix.

`#[expect(clippy::cast_…, reason = "…")]` is the honest spelling where no
fallible conversion exists: float to integer, a precision-losing integer to
float, a `const fn`. `#[expect]` rather than `#[allow]` because it fails once
the cast is gone, so the reason cannot outlive the site.

The ratchet (R16) is what makes it stay true: the baseline reached zero and a
new cast fails `cargo lint`.

## Review rules (not yet mechanically enforceable)

### R11 — declarative, immutable pipelines

Prefer pure transformations and builders over mutable state threaded through
steps. A function that mutates three unrelated fields is usually a missing
value object.

### R12 — macro before copy-paste

Identical impls per type should go through `macro_rules!`; shape-dependent
impls through a derive; wrapping through an attribute macro. The macro lives
next to the trait it implements.

### R13 — instrumentation is for boundaries and expensive work

`#[instrument(skip_all, fields(...))]` on external calls and significant
computation; never on per-pixel/per-vertex/hot per-event functions. Hot paths
use `semantic_probe`/`frame_trace` instead.

### R14 — domain ownership

- `foundation` holds values, not rendering strategy.
- `scene` holds device-independent display data, not raster policy.
- `layout`/`tree` do not know paint materials beyond the outsets query.
- `pipeline` is the single owner of paint history, not two writers.
- `riode-primitives` describes paint; WGSL/uniform ABI belongs to the backend
  adapter (target: `riode-engine-wgpu`).
- `riode-engine-wgpu` owns GPU resources/caches but does not decide layout or
  paint semantics.
See `roadmap/architecture.md` Part II for the current exceptions.

### R15 — no residue

A public item, field, or per-frame pass with no in-tree consumer is a
maintenance cost. Delete it or gate it behind diagnostics. Removed examples:
`FrameReport.layers`, `DamageRing`/`damage_for_age`, dead snap helpers.

## Applying the module rule

```rust
// foo/mod.rs
mod imports {
    pub(super) use crate::foundation::{Point, ResolvedRect};
    pub(super) use crate::scene::SceneCommand;
}

mod data;
mod paint;

pub use data::Foo;          // deliberate facade
pub(crate) use paint::FooPaint; // crate-internal surface
```

```rust
// foo/paint.rs
use super::imports::*;
use super::data::Foo; // sibling via super, not crate::foo
```

New module checklist:

1. Does it have one responsibility? Write the header first.
2. Is it under 250 code lines (comments/doc comments excluded)? If not, split by domain.
3. Does `mod.rs` own its external imports in `mod imports`?
4. Are submodules private, with a curated `pub use`?
5. Does every public item need `pub`, or is `pub(super)`/`pub(crate)` enough?
6. Any function with 5+ parameters → `bon` builder.
7. Any unsafe block → SAFETY comment, one op.

## Relationship to Clippy and Dylint

`riode-lint` does not replace Clippy: Clippy provides the standard compiler
lints (`too_many_arguments`, `too_many_lines`, unsafe hygiene, visibility,
performance), and the ratchet makes new warnings fail. The structural checks
are repository policy, not item-level compiler diagnostics.

Semantic rules that need resolved paths (private sibling imports, domain
dependency bans) can later be added as Dylint lints and orchestrated by
`riode-lint`; the baseline/CLI layer stays here.

## Riode workspace

Riode's concrete policy lives in `riode-project-lint.ron` and is run with:

```bash
cargo lint
```

See `docs/riode-project-lint.md` for the workspace-specific rules and
baselines.
