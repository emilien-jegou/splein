# Domain Boundary Review

Use this checklist when adding behavior or changing a dependency across
`riode-primitives`, `riode-elements`, core, UI integration, or a rendering
backend.

## Before implementation

- **Owner:** Which domain owns the concept's meaning, defaults, limits, and
  formulas?
- **Contract:** What is the smallest backend-neutral or integration contract
  consumers need?
- **Consumers:** Which crates consume that contract, and are they adapting it,
  orchestrating a workflow, or reimplementing semantics?
- **Dependency direction:** Does the owner depend on a downstream builder or
  renderer only to expose its own API? If so, move the adapter to a crate that
  already depends on both sides.
- **Tests:** Do policy tests live with the owner? Do integration tests verify
  the boundary without copying formulas or effect-specific constants?

## Before closing the change

- Check for a second implementation of each changed default, formula, or
  semantic constant.
- Check fixtures and benchmarks: scenario choices may be local, but
  effect-derived bounds and behavior should come from the owner.
- Record legitimate cross-boundary exceptions and their rationale in
  `docs/domain-separation-roadmap.md`.
- Run `git diff --check`; run Cargo verification only when explicitly requested
  under the workspace build instructions.
