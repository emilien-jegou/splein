# riode-project-lint — Riode workspace policy

`riode-project-lint` is the Riode workspace wrapper around the distributable
[`riode-lint`](riode-lint.md) engine. It adds nothing to the rule catalogue; it
only supplies the Riode policy and the two baselines.

Run:

```bash
cargo riode-project-lint check          # policy + Clippy ratchet
cargo riode-project-lint policy check   # structural policy only
cargo riode-project-lint clippy check   # Clippy ratchet only
```

Update baselines deliberately (review the diff):

```bash
cargo riode-project-lint policy update
cargo riode-project-lint clippy update
```

## Policy

`riode-project-lint.toml`:

```toml
roots = ["crates", "examples", "bench", "plugins"]
skip_dirs = ["target", "node_modules", "keep_dont_delete", "maio", "rstml", ".git"]
max_code_lines = 250
header_prefixes = ["// Responsibility:", "// Single responsibility:"]
allow_module_doc = true
baseline = "scripts/riode-project-lint-baseline.txt"
clippy_baseline = "scripts/riode-project-lint-clippy-baseline.json"
```

- `scripts/riode-project-lint-baseline.txt` — structural debt ratchet.
- `scripts/riode-project-lint-clippy-baseline.json` — Clippy warning counts.

The rule catalogue, configuration reference, and engine usage are documented
once in [`riode-lint.md`](riode-lint.md).
