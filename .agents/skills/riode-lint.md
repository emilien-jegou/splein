# riode-lint — mandatory pre-commit gate

`riode-lint` is the coding-practice linter for this workspace. It runs the
structural policy checks (module boundaries, responsibility headers, 250
code-line budget, baselines) and the Clippy warning ratchet in one command.

## Run it before every commit

```bash
cargo lint
```

A non-zero exit is a **blocking failure**. Do not commit while `cargo lint` is
red. Running the linter is a commit-time gate, not a check on every intermediate
edit.

Useful modes:

```bash
cargo lint --report   # concise counts, no failure on baselined debt
cargo lint --update   # rewrite both baselines; requires explicit user approval
```

- Fix new violations rather than raising a baseline.
- `--update` is only for deliberately accepting existing debt, never to make a
  new violation pass.
- Bacon integration: run `bacon`, then press `l` (or `bacon --job lint`).
- Git hook: `.githooks/pre-commit` runs the same gate. Enable it once with
  `git config core.hooksPath .githooks`.
- Policy lives in `riode-project-lint.ron`; baselines live under `scripts/`.
- Full rule catalogue and config reference: `docs/riode-lint.md`.
- Workspace policy: `docs/riode-project-lint.md`.

## What the checks mean

- `file-length` — a file exceeded the code-line budget; split by domain.
- `module-import` / `mod-imports` / `internal-path` — module boundary leak;
  gather outside dependencies in `mod.rs`'s `mod imports`, use
  `super::imports::*` and `super::sibling` elsewhere.
- `responsibility` — missing `// Responsibility:` header.
- `panic-site` — a `panic!` / `unreachable!` / `todo!` / `unimplemented!` in
  shipped code whose file is not allow-listed. The allow-list lives in
  `riode-project-lint.ron` (`panic_allow`), one line per file with the reason;
  tests, benches, examples, comments and `#[cfg(test)]` modules are out of scope.
  Policy rationale: `roadmap/never-crash.md`.
- `crate-layout` — a crate outside every owner folder under `crates/`. A rung of the ladder is a
  folder, and a crate with no owner is the twelfth directory nobody can place.
- `crate-ladder` — a path dependency that points *up* the ladder. Read as locations, not names: the
  edge may go down (`riode → engines → primitives → toolkit → core → grammar`) and never back up,
  and `maio` sits at the bottom so "maio names nothing of riode's" is the same rule.
- `crate-publish` — a missing `publish` flag, or `publish = false`. Every crate in this tree ships:
  a published `riode` needs its dependencies published, so the flag cannot say "internal".
- `crate-license` — a licence other than the workspace's `OSL-3.0` (`license.workspace = true`), or a
  family that inherits when it must spell its own out (`maio` is Apache-2.0).
- `crate-description` — an internal crate whose description does not start with `Internal — ` and
  then what enables it. That prefix is what keeps a published internal out of sight, since the flag
  cannot say it.
- `spelling-editor` — one module name under two grammar editors (a family with two editors drifts).
- `paint-family` — a paint family declared as a type inside the neutral core. Core owns the
  mechanisms (`Color`, `Pass`, `MaskOp`); the vocabulary owns shadow, stroke, filter, gradient,
  glass — a `struct Shadow` in core would make the twelfth family a core commit.
- Clippy ratchet — a lint code got noisier than `scripts/riode-project-lint-clippy-baseline.json`.
- **practices** — a preferred spelling that the code does not use yet. Two
  families in one table (`crates/lint/riode-lint/src/practices.rs`): a **shorthand**
  grammar written as a string at a call site (`shorthand-transition`,
  `shorthand-sizing`, …); an **unnamed argument** (`shorthand-arity` at a
  definition, `hook-arity` on a `use_*` loop, `flag-argument` when one call
  carries two or more of `true`/`false`/`None`/`vec![]`/`""`); and one
  element-level rule, `text-child-shorthand` (`<col><text>"x"</text></col>` →
  `<col>"x"</col>` — the container lowers a bare string child as its own run, so
  the wrapper is an element that says nothing); and one **call-shape** rule,
  `manual-layout-motion` (`use_layout(…)` where the engine already glides the
  moved box — the escape hatches `use_flip`, `use_layout_id` and `use_follow`
  stay silent). The `double-signal-call` practice warns when a known signal
  accessor or field is immediately called again (`handle.offset()()`,
  `(y.offset)()`), preferring the clearer `.get()` spelling; both `count()` and
  `count.get()` remain valid signal reads. Callable fields without matching
  signal declarations are left alone. There is **no attribute rule and no attribute matcher any more**:
  every attribute grammar (`fill`, `shadow`, `stroke`, `outline`, `transition`,
  `enter`, `exit`) is parsed during expansion now, so a typo is a build error
  there and a rule would only ask for a longer spelling. These are
  **warnings and never fail the gate**: `cargo lint` prints
  `riode-lint practices: <count> <rule> · …` and exits 0. `--report` lists each
  site with its one-line migration hint. They are not baselined — the count is
  the progress number. A crate that finished migrating blocks by naming itself
  in `practice_deny`. The rule table and its rationale: `docs/riode-lint.md`
  R17, `roadmap/lint.md`.

  When a shorthand rule fires, the fix is the spelling in the hint (a
  build-time macro where a literal was parsed at run time), not a
  `#[allow]`. Do not add a practice id to `practice_deny` to silence a site —
  that list is for crates, and it is a ratchet.

See `.agents/coding-style.md` for the underlying engineering rules.
