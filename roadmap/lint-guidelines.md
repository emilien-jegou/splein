# lint-guidelines.md — the general rules this audit earned

> `[ ]` open · `[!]` deferred · `[?]` unverified — see `.agents/roadmap-process.md`

The mechanical residue of the closed `hardening.md` and `hardening-state.md`: the few
shapes from that audit that are worth refusing **as a rule**. A rule here is a sentence that would be
true in any Rust codebase — no crate name, no module path, no symbol of this repository in its
definition. If a rule needs to know that `pump::register` exists, or that `riode-grammar` owns float
parsing, it is not a guideline: it is one finding wearing a rule's clothes, and it is deleted on the
next refactor. Those stayed in the hardening files, where their repair lived.

Landed 2026-12-06: the inline escape (`R18`), `vacuous-assertion` (`R19`), `unbounded-read` (`R20`)
and the `display-as-identity` practice are in `crates/riode-lint`, documented in `docs/riode-lint.md`,
and gated by `scan_tests: ["vacuous-assertion"]` in the workspace policy. Six of the audit's
findings are now a build failure: the retry cap's tautological sibling, the three unbounded socket and
pipe reads, the age cast, and the keyed identity. The rules also found one site the review missed —
`riode-toolkit-auth`'s greetd reader, which `hardening.md`'s socket item closed.

## The filter, as it was applied

| Candidate from the audit | Why it is not a rule |
| :-- | :-- |
| no `thread::spawn` outside the executor | the executor is ours; "no threads" is false advice for a program that wants one |
| only one module may register a pump | names a private function of one crate |
| no `parse::<f32>` outside the grammar's text module | names a module; the real answer is the `Finite` type |
| no blocking bus call on a reactive path | names a library, and "reactive path" is not a textual property |
| these five crates get checked arithmetic | enumerating packages is the overfit; `cast_*` is workspace-wide or it is nothing |
| an error turned into absence (`.ok()`, `unwrap_or_default()`) | measured at 62 sites in a toolkit built on best-effort system reads: the text cannot tell a probe from the operation's outcome, so the rule would be wallpaper before it was a rule |
| check that `path:line` citations resolve | a convention of `roadmap/`, and `documentation.md` already owns the drifted-citation item |

Two rules decide when one lands, and both are legitimate: **now**, with the offending sites escaped
inline so the escape is the to-do list and the finding's commit deletes it; or **with its type**,
because the type made the old spelling unwritable and the rule exists only to keep it that way. A
rule that has to wait for every site to be clean never lands.

## Items

- [ ] 🧱 **The sign-changing and width-changing casts are counted, and now they drain.** The rule
  landed: `cast_sign_loss`, `cast_possible_wrap` and `cast_possible_truncation` are in
  `[workspace.lints.clippy]`, inherited by every crate that says `workspace = true`, and the ratchet
  records what the tree already owes — **382 warnings: 256 truncation, 22 wrap, 104 sign loss**
  (`scripts/riode-project-lint-clippy-baseline.json`), down from 533 when the rule landed. A new one
  fails `cargo lint`; that part is done. The ratchet counts `cargo clippy --workspace`, so `tests/`
  and `#[cfg(test)]` code is out of the debt: what is left is shipped code. What is left is the debt itself, and it is type work, not `#[allow]` work: each site is
  narrowed where the value is produced (`u32::try_from(width).unwrap_or(u32::MAX)`,
  `Even`-flavoured arithmetic, or a `usize` that never came from a float), so the cast stops being
  a promise about a range nobody checked.
  - Why: `magnitude as i64` and `count as i64` are the two findings the audit named, and 533 is how
    many more of that shape the tree holds. The lint is what stops the figure growing while it drains.
  - Where: the whole workspace; the baseline's three counts are the measure. Dense in
    `crates/engines/`, `crates/core/riode-core/src/anim/`, and the geometry in `riode-facade`.
  - Gate: the three counts in `scripts/riode-project-lint-clippy-baseline.json` reach zero, and
    `cargo lint` still exits 0 at each step down — the ratchet is only worth running if the number
    moves.
  - `arithmetic_side_effects` stays out: it fires on every `+`, which is why the increment and the
    `Instant` add are a `Counter` type rather than a lint.
  - Needs: one `cargo lint --update` with the owner's nod — enabling a lint over an existing tree is the flag's approved use, and the alternative (a red gate until the baseline is written) is worse
