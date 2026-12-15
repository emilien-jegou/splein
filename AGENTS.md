read '.agents/' folder, you need to follow the coding-styles.md guidelines

Before building or changing UI, read `DESIGN.md`.

Never take screenshots and never perform visual confirmation of the UI. The user is in charge of visual verification.

Planned work lives in `roadmap/`: one file per feature, named for the feature, and `roadmap/status.md` is the ledger of what each file still owes. Never create a catch-all `roadmap.md`. Landed work leaves the roadmap — it is documented in `documentation/` and recorded in the git log. Read `.agents/roadmap-process.md` before adding, editing or closing a roadmap file.

Before every commit, run `cargo lint` and require exit 0. It is the blocking gate for module boundaries, responsibility headers, the 250 code-line budget, and Clippy warning regressions. Read `.agents/skills/riode-lint.md`.

## Build environment

All cargo/rust builds MUST run through devenv (e.g. `devenv shell -c cargo build ...` or the devenv-provided toolchain). Never work around the environment with `env -u LD_LIBRARY_PATH ...` or similar ad-hoc env edits: the mismatched toolchain poisons `target/` for the user and breaks their builds. If a build fails with a linker/env error, stop and fix the invocation through devenv — never the environment variables.

### Command sequence

Use `direnv exec .` as the entry point. It evaluates the same `.envrc`/devenv
direnvrc as an interactive shell and exports the devshell for exactly one
command, so nothing has to be sourced or `cd`-ed beforehand:

```bash
direnv exec . cargo build -p <crate>
direnv exec . cargo test -p <crate>
direnv exec . cargo lint
```

`devenv shell -c "<cmd>"` is equivalent and fine in a normal terminal, but it
fails to bootstrap inside agent sandboxes: the harness prepends its own
`_internal` directory to `LD_LIBRARY_PATH`, so the `devenv` CLI itself dies
with `GLIBCXX_3.4.3x not found` before cargo is ever reached. That is a
bootstrap failure of the wrapper, not a toolchain problem — do not read it as
an invitation to edit `LD_LIBRARY_PATH`. Fall back to `direnv exec .`, which
does not need the CLI, and only then to the bare `cargo` already on `PATH`
(the nix-store rust nightly from `.devenv/profile`, i.e. still the
devenv-provided toolchain).

Rules either way:

- Never invoke the host's `rustup`/`cargo` from outside the devshell.
- Never mutate `LD_LIBRARY_PATH`, `RUSTFLAGS`, `PATH` or `CARGO_TARGET_DIR` by
  hand to make a command run.
- If a build still fails with a linker/env error, stop and report it — a
  mismatched invocation poisons `target/` for the user.

### Builds: the agent may run them

`cargo check` is a normal working tool — run it to find out whether a patch
compiles instead of handing over a guess. `cargo build`, `cargo test` and
`cargo run` are fine when the task needs them (proving a test passes, running a
benchmark). Use the narrowest command that answers the question
(`cargo check -p <crate>`, `cargo test -p <crate>`, never `--workspace`, never
`--all-targets`), prefer `check` while iterating, and do not start one while a
`cargo`/`rustc` of the developer's is already running.

`target/debug` is a 21 GB warm tree shared with the developer. Do not create a
second one: no duplicate `CARGO_TARGET_DIR`, no separate profile, and never
"prune" what is there — every unit dir is a build artifact.

`cargo lint` is a commit-time gate. Run it when the developer is about to
commit and asked for it; it is not an iteration tool.

Why: the agent and the developer do not share a `CARGO_HOME`. `direnv exec .`
activates devenv, which exports `CARGO_HOME=$HOME/.local/share/cargo`; a plain
shell falls back to cargo's default `$HOME/.cargo`. The registry source path is
part of every unit's identity, so switching homes invalidates the entire graph:
**a full 455-crate rebuild** on the next `cargo run`. That is what hit the
developer three times (twice from agent runs, once from `cargo lint`). Both
universes are still in the tree — 991 unit dirs built from
`~/.local/share/cargo/registry` and 1130 from `~/.cargo/registry` under
`target/debug/build/<crate>/<hash>/`.

Rule: every agent cargo invocation pins the developer's cargo home, keeping
devenv's toolchain and the developer's unit identities:

```bash
direnv exec . env CARGO_HOME=$HOME/.cargo cargo test -p <crate>
```

A hand-off is warm when only workspace crates recompile; recompiling
third-party crates means the homes diverged again. Check with
`echo $CARGO_HOME` in the shell that runs cargo, and
`stat -c %y ~/.cargo/.global-cache` (that lock is touched by every developer
run) versus `~/.local/share/cargo/.global-cache` (every devenv run).

Note this tree uses cargo's `build-dir` layout: artifacts live in
`target/debug/build/<crate>/<hash>/out/` (hardlinked to `target/debug/`), so
the absence of `target/debug/deps` and `target/debug/.fingerprint` is normal —
never "prune" anything in there, every unit dir is a build artifact.

If isolation is ever genuinely needed, the only cheap form is a throwaway
check-only tree that is deleted afterwards — never a full duplicate:

```bash
CARGO_TARGET_DIR=/tmp/riode-check direnv exec . env CARGO_HOME=$HOME/.cargo \
  cargo check -p <crate>
rm -rf /tmp/riode-check
```

Check units carry metadata only (a few GB for the whole graph, versus the
21 GB of linked artifacts), and a throwaway path cannot poison the warm tree.

`/tmp` is a 16 GB tmpfs, so a throwaway tree is for `cargo check` or a single
test target — a whole-crate `cargo test -p <crate>` links enough binaries to fill
it, and the failure surfaces as `linking ... failed` rather than as a full disk.
Read `df -h /tmp` before assuming a linker error is a toolchain problem, and
delete the tree rather than growing it.


