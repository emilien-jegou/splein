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
  Policy rationale: `never-crash.md`.
- Clippy ratchet — a lint code got noisier than `scripts/riode-project-lint-clippy-baseline.json`.

See `.agents/coding-style.md` for the underlying engineering rules.
