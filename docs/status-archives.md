# Documentation status archives

This is the single place that records what happened to the task-tracking
documents that used to live at the repository root. Completed and obsolete
trackers were moved to `keep_dont_delete/archive/` on 2026-12-01; research
specs were moved to `docs/research/`. Nothing was deleted: the originals are
in the archive folder, recoverable as-is.

## Why each file was archived

| Archived file | State at archival | Where the work lives now |
|---|---|---|
| `agent-roadmap/01-prop-contract.md` | All deliverables checked and verified in code (traits in `riode-core/src/dsl/`, derive in `riode-elements/macros/`) | The code itself; contract described in `.agents/dsl.md` |
| `agent-roadmap/02-named-props.md` | Every checklist item verified (`GroupViewProp`, `IntoPropValue`, `ViewProps` derive) | Same; one pending human visual sign-off noted below |
| `agent-roadmap/03-conditionals.md` | Inline `@name` conditions shipped (rstml fork, `prop_when`, comparison lowering) | Same |
| `agent-roadmap/04-element-coverage.md` | Example/bench migrations verified in-tree; images deferred | Same |
| `agent-roadmap/README.md` | Index for the four files above | This file |
| `ui-ux-roadmap.md` | Phases 1–11 landed and verified (scroll/motion, keymap, focus, selection) | Residual gaps tracked in `bugs.md` and `docs/research/ui-ux-parity.md` |
| `continuity-animation-impl.md` | Session log; its TODO list exhausted (observer, layout_id, scrubber, enter) | `animation-roadmap.md` (active) |
| `toolkit-bug-audit.md` | 84 findings; fixes spot-checked and verified in `crates/toolkit/` | `bugs.md` for anything still open |
| `docs/architecture-interface-review.md` | All five boundary refactors (P0–P2) implemented and verified | `docs/api-surface-tiers.md`, `rioproject` lint rules |

The four `agent-roadmap` files were the only ones blocked on a human visual
sign-off (per the project's no-screenshot rule). They were archived with that
caveat: if a visual regression shows up in demo output, recover the relevant
file from `keep_dont_delete/archive/` before investigating.

## Research and spec documents (moved, not archived)

| File | New home | Role |
|---|---|---|
| `desired-toolkit-api.md` | `docs/research/` | API spec implemented by `crates/toolkit/` system crates |
| `desired-more-toolkit-api.md` | `docs/research/` | API spec implemented by the six app toolkit crates |
| `more-toolkid.md` | `docs/research/` | Research catalog of 20+ further toolkit ideas |
| `html-gap.md` | `docs/research/` | HTML/CSS parity gap inventory feeding `roadmap/dsl.md` |
| `quickshell-research.md` | `docs/research/` | Quickshell feature inventory; its hook-library sketch is unstarted |
| `ui-ux-parity.md` | `docs/research/` | Parity audit; its open findings feed `bugs.md` |

## Active trackers (kept in place)

`roadmap/dsl.md`, `bugs.md`, `animation-roadmap.md`, `roadmap/toolkit.md`,
`roadmap/toolkit.md`, `roadmap.md`, `agent-roadmap/05-prop-value-syntax.md`,
`docs/domain-separation-roadmap.md`.

Unstarted but current plans: `roadmap/architecture.md` (GPU text phases 0–7),
`docs/instant-reload-plan.md` (Tier 1 machinery not started),
`docs/embedded-renderer/plan.md` (phase 1 measurement done, phases 2+ pending).
