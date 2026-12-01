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

Neither is a proof; review functions over ~80 lines for mixed "what" and "how".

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
See `architectural-research.md` Part II for the current exceptions.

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
