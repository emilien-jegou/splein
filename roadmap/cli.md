# Riode CLI

## p1

- [ ] 🧭 **Create one user-facing CLI for app setup, development, checks and delivery** — Add an installable `riode` binary with Cargo-conventional `new` (create an app) and `init` (integrate Riode into an existing project, also scaffolding an empty directory), plus `run`, `build`, `lint`, `bench`, `doctor`, `lsp`, and `packaging init|build`. `run` is development by default and `--release` selects production; `build` targets production by default. `packaging build` performs release checks, a production build, and creates a distributable package. `bench`, `lint`, and `lsp` delegate to existing tools without losing their capabilities; the LSP process must reserve stdout for protocol messages. Keep packaging formats limited to implemented formats, with Flatpak first. Define a package-local Riode manifest for application identity, selected binary target, builder, and packaging metadata; Cargo metadata remains authoritative for packages, targets, and workspaces.
  - Why: app authors currently have to discover internal workspace binaries and hand-maintain the packaging workflow; a stable CLI should make the supported app lifecycle coherent and safe in existing repositories.
  - Where: new CLI crate under `crates/tools/`, shared project discovery/configuration/planning/execution modules, `crates/lint/riode-lint`, `crates/bench/riode-bench`, `crates/tools/riode-lsp`, and `packaging/flatpak/`.
  - Gate: unit tests cover pure discovery, resolution, validation, and change planning without terminal simulation; integration probes use temporary Git/Cargo fixtures for empty directories, Git-only directories, single packages, workspace roots and members, glob-included new members, ambiguous packages/targets, `default-run`, malformed manifests, existing and incomplete configs, conflicts, and repeat initialization. Verify `--dry-run` performs no writes, `--yes` does not bypass ambiguity/conflicts, canceled changes leave files untouched, profile selection and builder delegation are correct, lint/bench/LSP preserve arguments and exit codes, LSP stdout contains only framed protocol messages, generated Flatpak metadata is consistent, and version warnings include offline behavior.
  - Needs: choose the CLI distribution/update channel and settle the project manifest schema before implementation; verify Blaze's command-line interface and availability before promising support.

### Command surface

- `riode new [PATH]` creates an application. It may add a new Cargo workspace member when the destination is inside a workspace; workspace manifest changes require confirmation unless already covered by a glob.
- `riode init [PATH]` integrates with the detected package/workspace or scaffolds an empty directory. Existing source is preserved; initialization never rewrites an entry point. Existing project changes default to confirmation `No`; a new destination created explicitly by `new` needs no final confirmation.
- `riode run` runs in development mode by default; `--release` selects the production profile. The configured builder can be overridden on the command line.
- `riode build` targets production by default and preserves Cargo-native output when delegating to Cargo.
- `riode lint` and `riode bench` expose the existing tools through stable top-level commands, retaining their meaningful options.
- `riode doctor` reports environment and project readiness, distinguishing required capabilities from optional ones (such as an absent Flatpak builder).
- `riode lsp` launches the stdio server with no human-facing output on stdout; editor configuration remains documented separately.
- `riode packaging init [FORMAT]` initializes supported packaging metadata; `riode packaging build FORMAT` runs release checks and emits a deliverable. Initially expose only formats the CLI can actually build.

### Discovery and resolution

Use Cargo-native project facts (`cargo metadata`, or `cargo_metadata`) rather than reimplementing workspace membership and target selection. Distinguish invalid manifests from absent manifests; metadata failure must not silently turn a broken project into a scaffold operation. Detect Git context from the current directory and ancestors, and do not initialize a nested repository when already inside one.

Resolve values in this order: explicit CLI arguments, existing Riode configuration, current Cargo package, then a unique eligible candidate. Running inside a workspace member selects that member without prompting. Use Cargo `default-run` when available; prompt for a binary target only when multiple eligible targets remain. Persist the resolved target in `riode.toml`. Ambiguity prompts interactively and produces an actionable error in non-interactive mode. An explicit application ID conflicting with persisted configuration is an error, not an implicit overwrite.

`new` and `init` share discovery, resolution, planning, validation, and execution. Keep the engine independent of terminal prompts: the interactive layer resolves only missing choices, while non-interactive execution requires sufficient explicit input. `init` is idempotent, preserves existing configuration, reconciles missing values, and previews changes. Existing incompatible configuration stops before writes. Validate all planned changes and recheck preconditions before applying; atomic replacement and best-effort rollback limit partial writes without claiming multi-file atomicity.

### Interactive terminal contract

Use `inquire` for unresolved interactive choices, with one centralized render configuration: cyan active prompt and highlighted option, green completed-prompt marker, bold question/section headings, dim contextual help, red validation errors, yellow warnings. Keep prompts compact and collapse each completed prompt to one line. Show inferred facts in a detection summary, never as fake answered prompts. Text inputs use reliable inferred values as prefilled defaults and examples only as placeholders; selections are searchable; multiselect uses Space and Enter; Escape cancels the session; Ctrl+C restores the terminal. Use native `inquire` validators for contextual, actionable input errors.

Show a concise context summary (directory, project/package, target/workspace, Git state) before questions. Show a change plan using `+` create, `~` modify, `=` preserve, and `-` remove markers. For `init` against an existing project, ask `Apply changes?` with default No; no final confirmation for a new `riode new PATH` destination. Cancellation and interruption are normal outcomes, not diagnostic dumps. Existing file conflicts stop before any mutation.

Every interactive choice has a corresponding argument for automation. Support `--no-interactive`, `--dry-run`, `-y/--yes`, `--quiet`, `--verbose`, `--json`, and color control. Automatically avoid prompts without interactive terminal streams. `--yes` approves a resolved plan but neither resolves ambiguity nor authorizes destructive overwrites. `--dry-run` prints the plan and guarantees no files change.

### Builder and CLI update behavior

Allow `cargo` or `blaze` for `run`, `build`, and packaging through project configuration plus a per-command override. Do not silently switch builders; report a clear error if the selected builder is missing. Verify Blaze's actual CLI and support before exposing it as a stable choice. Preserve Cargo output rather than recreating its build progress UI. Warn when a newer CLI version is known and print the exact update command for the configured distribution channel; a network failure or offline environment never blocks work. The distribution/update mechanism must be selected before this behavior can be finalized.

### Architecture and dependencies

Keep CLI parsing (`clap`), project discovery (Cargo/Git/filesystem), config resolution, interactive prompts (`inquire`), plan generation/validation, and execution as distinct responsibilities. Use `toml_edit` to preserve user formatting in Cargo manifests; use `serde` for Riode configuration. Rich diagnostics (`miette`), progress (`indicatif`), and completions (`clap_complete`) are implementation options, not prerequisites for the command contract. Progress indicators must be suspended before prompts; Cargo's own output is preferred while Cargo is running.

Document the settled user-facing workflow in the documentation site when the command behavior lands.
