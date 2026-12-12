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

## Roadmap files archived on 2026-12-19

The `roadmap/` folder was audited file by file against the working tree on 2026-12-19. A roadmap file
is a *plan*: once every item in it is closed, landed or refuted, it stops being a plan and its content
is a decision record. Those moved to `keep_dont_delete/archive/` (nothing deleted), and one review
document moved to `docs/research/`. The table above's convention applies: the code is where the work
lives, and the commit named is how you get the reasoning back.

| Archived file | State at archival | Where the work lives now |
|---|---|---|
| `roadmap/layout.md` | Settled: A20 dropped 2026-12-12, both properties it wanted (idempotent, history-independent) now asserted instead | `layout/purity_tests.rs`; the snapshot refactor is not wanted |
| `roadmap/reactivity.md` | Settled: A01 refuted, A15/A10 fixed, A02 closed-and-dropped — every finding answered | The code; the two binding decisions (epoch-and-panic, the `*const ()` marker) are cited in `reactive/signal.rs` |
| `roadmap/clunky.md` | Settled: all reader-facing items landed or recorded, both work sections empty | `.agents/dsl.md` and the pages; the retired-name refusals are in `macros/src/engine/prop_value.rs` |
| `roadmap/audit-defensive.md` | Settled: the two remaining entries were closed decisions, now plain bullets in the archive | The code; the rule itself is the archive's last section |
| `roadmap/frame-integrity-proposal.md` | A design review, not a plan: F1–F6/F10 landed and transcribed into `roadmap/frame-integrity.md`; F8, §5.5, §10, §11 still live | `docs/research/frame-integrity-proposal.md`, and the open half is F8/§5.5 there |

Three `status.md` rows were removed in the same pass because the files they named were already gone:
`comment-plan.md` (its six items landed as the docs site's comment system — `documentation/lib/comment-*`,
`indexed-db-store`, `CommentCopyMenu`), `crate-migration.md` and `grammars.md` (both rows already said
closed and "the file left the folder").


## Roadmap files archived on 2026-12-20

| Archived file | State at archival | Where the work lives now |
|---|---|---|
| `roadmap/toolkit.md` | Settled: all fourteen items landed across `net`, `query`, `store`, `common`, `intl` and `router`; zero open, zero `[?]`, zero `[!]` | The pages (`libs/net.mdx`, `libs/query.mdx`, `libs/store.mdx`, `libs/common.mdx`, `libs/intl.mdx`, `libs/router.mdx`); the *how* is the git log, and the gates are the named `*_tests` files in each crate |

Two items were defects rather than missing features and are worth naming here: per-request headers
were appended to a client default instead of replacing it, and a `Shared::set` that stranded live
handles said nothing. The system half of the toolkit — wayland, sound, tray, polkit — is untouched
and still `roadmap/toolkit-system.md`.

## Active trackers (kept in place)

`roadmap/dsl.md`, `bugs.md`, `animation-roadmap.md`, `roadmap.md`,
`agent-roadmap/05-prop-value-syntax.md`,
`docs/domain-separation-roadmap.md`.

Unstarted but current plans: `roadmap/architecture.md` (GPU text phases 0–7),
`docs/instant-reload-plan.md` (Tier 1 machinery not started),
`docs/embedded-renderer/plan.md` (phase 1 measurement done, phases 2+ pending).
