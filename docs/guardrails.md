# Engineering guardrails

These rules turn the standards in `.agents/coding-style.md` and the findings in
`architectural-research.md` into checks. Some are compiler/Clippy lints, some
are a structural script because Rust has no lint for them.

Run locally:

```bash
cargo clippy --workspace --all-targets
python3 scripts/guardrails.py --check
python3 scripts/clippy-ratchet.py --check
```

`scripts/guardrails-baseline.txt` records the existing structural debt.
`--check` fails only on **new** violations; remove an entry when its file is
fixed. Update it deliberately with
`python3 scripts/guardrails.py --update-baseline` (review the diff — it is an
architectural decision, not a formality).

`scripts/clippy-baseline.json` is the same ratchet for lint counts:
`clippy-ratchet.py` runs workspace Clippy, counts every lint code, and fails if
any code got noisier. It lets the 1k existing warnings be burned down without
blocking work, while new violations fail immediately.

## Automated rules

### R1 — one responsibility per file, stated first

Every `.rs` file starts with:

```rust
// Responsibility: <one line>
```

(or a `//!` module doc for module roots). Enforced by
`guardrails.py:responsibility`.

### R2 — hard 250-code-line file limit

A file over 250 **code** lines is procedural spillover (blank lines, `//`
comments and `///`/`//!` doc comments are excluded). Split along the domain
boundaries, not by line count. Enforced by `guardrails.py:file-length`.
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

Enforced by `guardrails.py:module-import`, `mod-imports`, and `internal-path`.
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

`scripts/clippy-ratchet.py --check` fails if any lint code produces more
warnings than `scripts/clippy-baseline.json`. Burn down the baseline; never
raise it without a review note. This covers the enabled lints in R3/R4/R7/R8
and the default `clippy::all` set.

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
