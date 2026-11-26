# riode-project-lint — Riode workspace policy

`riode-project-lint` is the Riode workspace wrapper around the distributable
[`riode-lint`](riode-lint.md) engine. It adds nothing to the rule catalogue; it
only supplies the Riode policy and the two baselines.

Run:

```bash
cargo lint                       # policy + Clippy ratchet
```

Update both baselines deliberately (review the diff):

```bash
cargo lint --update
```

## Policy

The Riode preset is built into `riode-project-lint`: roots, exclusions,
250-code-line budget, responsibility headers, and both baselines. The checked-in
`riode-project-lint.ron` is only a RON override point and starts empty, so the
usual workflow has no configuration to read or maintain.

If the workspace needs a deliberate exception, uncomment the relevant key:

```ron
(
    max_code_lines: 300,
    // skip_dirs: ["target", "node_modules", "keep_dont_delete", "maio", "rstml", ".git"],
)
```

- `scripts/riode-project-lint-baseline.txt` — structural debt ratchet.
- `scripts/riode-project-lint-clippy-baseline.json` — Clippy warning counts.

## Developer tools

- `cargo lint` — the one command; exit code is the gate.
- `cargo lint --report` — concise counts for dashboards/editors.
- `cargo lint --update` — rewrite both baselines (review the diff).
- `bacon` — the `lint` job (press `l`, or `bacon --job lint`) runs the same command.
- Git hook — `.githooks/pre-commit` runs `cargo lint`, so a red gate blocks
  the commit. Enable it once per clone with:
  ```bash
  git config core.hooksPath .githooks
  ```
- CI — run `cargo lint`; no subcommands or extra flags needed.

The rule catalogue, configuration reference, and engine usage are documented
once in [`riode-lint.md`](riode-lint.md).
