# lint-guidelines.md — the general rules this audit earned

> `[ ]` open · `[!]` deferred · `[?]` unverified — see `.agents/roadmap-process.md`

The mechanical residue of `hardening.md`, `hardening-lifecycle.md` and `hardening-state.md`: the few
shapes from that audit that are worth refusing **as a rule**. A rule here is a sentence that would be
true in any Rust codebase — no crate name, no module path, no symbol of this repository in its
definition. If a rule needs to know that `pump::register` exists, or that `riode-grammar` owns float
parsing, it is not a guideline: it is one finding wearing a rule's clothes, and it is deleted on the
next refactor. Those stay in the hardening files, where their repair lives.

Landed 2026-12-06: the inline escape (`R18`), `vacuous-assertion` (`R19`), `unbounded-read` (`R20`)
and the `display-as-identity` practice are in `crates/riode-lint`, documented in `docs/riode-lint.md`,
and gated by `scan_tests: ["vacuous-assertion"]` in the workspace policy. Six of the audit's
findings are now a build failure: the retry cap's tautological sibling, the three unbounded socket and
pipe reads, the age cast, and the keyed identity. The rules also found one site the review missed —
`riode-toolkit-auth`'s greetd reader — which is `hardening.md`'s socket item now.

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

- [ ] 🧱 **A cast that changes sign or width is the compiler's job.** Two findings are a
  `magnitude as i64` and a `count as i64`; `clippy::cast_sign_loss`, `cast_possible_wrap` and
  `cast_possible_truncation` name both, need no configuration per package, and belong in
  `[workspace.lints.clippy]`, inherited by every crate that already says `workspace = true`. The
  existing ratchet (`scripts/riode-project-lint-clippy-baseline.json`, empty today) holds the count
  from there. `arithmetic_side_effects` is deliberately not in: it fires on every `+`, which is why
  the increment and the `Instant` add are a `Counter` type rather than a lint.
  - Where: `Cargo.toml` `[workspace.lints.clippy]`; findings it would have named: `intl/src/datetime.rs:176,183`
  - Gate: the three codes appear in the clippy baseline and drain to zero; `cargo lint` exits 0 with the counts recorded
  - Needs: one `cargo lint --update` with the owner's nod — enabling a lint over an existing tree is the flag's approved use, and the alternative (a red gate until the baseline is written) is worse
