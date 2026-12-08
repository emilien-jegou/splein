# odds-deferred.md — the oddities audit below the triage line

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see
> `.agents/roadmap-process.md`

The other half of `docs/bug-investigations/odds.md`: these are the audit's entries scoring **below
3/5**. It is the whole of what the audit still owes — the seventeen entries at 3/5 and above were
worked first and landed, so `roadmap/odds.md` is gone. They stay listed rather than dropped because a low score
is a judgement about severity, not about whether the reading is right — several of these are true
observations waiting on a condition, and the condition is written on each so it can be recognised
rather than remembered.

None of them is a correctness claim. The audit says so itself: *finding a source location is not the
same as proving behaviour or impact.* Two classes are folded rather than repeated — the platform
support-claim group (odds 29, 31 and 44, one documentation decision) and the PAM startup-leak
observation (odds 45, which was item 4 of `roadmap/odds.md` and is fixed there).

## Deferred — cost without a demonstrated defect

- [!] 🧱 **Empty platform roots sit beside backend descriptions** *(2/5, odds 29)* — a crate with no
  backend reads as supported. Deferred: documentation and release wording, no runtime behaviour;
  reopen when a release states a support matrix, and consolidate with odds 31 and 44 in one pass.
- [!] 🧱 **Empty Android/macOS readmes imply a complete backend** *(1/5, odds 31)* — deferred into
  odds 29's documentation pass; a separate item would write the same paragraph twice.
- [!] 🧱 **Platform stubs and shims are easy to confuse** *(1/5, odds 44)* — an empty backend and a
  forwarding compatibility crate look alike. Deferred with odds 29: one nomenclature paragraph.
- [!] 🐛 **The artifact write syncs the file but not its parent directory** *(2/5, odds 32)* — a
  rename is only durable once the directory entry is. Deferred behind `roadmap/odds.md`'s store
  durability item, which is where the durability contract is decided; this follows its answer.
- [!] 🧱 **Peak-level range is documented but never enforced** *(2/5, odds 36)* — deferred: the
  producer may already be contractually bounded, and a redundant clamp in the wrong layer hides the
  real one. Reopen if a producer can emit out-of-range values.
- [!] 🧱 **A "ready" monitor can contain no usable metrics** *(2/5, odds 37)* — naming ambiguity that
  may be deliberate event-readiness semantics. Deferred: settle by naming, not by code, when the
  monitor surface next changes.
- [!] 🧭 **The audio peak API can yield zeros on the current backend** *(2/5, odds 38)* — a
  capability-discoverability question owned by `toolkit-system.md`'s native `pipewire` item; a second
  item here would track the same backend.
- [!] 🐛 **The response cap combines headers and body** *(2/5, odds 39)* — deferred: the intended cap
  is undecided, and a separate header bound is a contract change to state, not a bug to patch.
- [!] ⚡ **Locale sort recomputes allocated keys inside the comparator** *(2/5, odds 40)* — clear
  avoidable work. Deferred pending a benchmark of a realistic sort: the audit's own rule is to
  measure before restructuring, and the comparator's allocation is only visible at scale.
- [!] ⚡ **The chunked decoder copies each chunk** *(2/5, odds 41)* — deferred: a transient
  allocation whose cost depends on response size and chunk count, which nobody has profiled. Reopen
  with a profile, not with a reading.
- [!] 🐛 **The locale retry exponent caps at 16 doublings** *(2/5, odds 42)* — only wrong for a custom
  high retry cap. Deferred: document the edge in the configuration's doc; the code path is reachable
  only by an argument nobody passes today.
- [!] 🧱 **Wayland platform code is excluded from default workspace checks** *(2/5, odds 43)* — a
  coverage gap, not a code smell, and `seams.md` already owns the excluded-crate gate with its cost
  recorded (`riode-platform-wayland` no longer compiling). Deferred to that item so the fix is one
  gate, not two.
- [!] 🧱 **The runtime carries many unrelated subsystem fields** *(1/5, odds 46)* — deferred: the
  single-threaded lifecycle owner may be exactly the right shape, and the audit's own instruction is
  not to split it absent concrete change friction. Reopen when two changes keep colliding in one file.
- [!] 🧱 **Build-window begin/end pairing is imperative** *(2/5, odds 47)* — RAII would make an early
  return safe. Deferred: every call path and the nesting semantics have to be read first, and the
  audit does not establish that an early return is unpaired today.
- [!] ⚡ **The callback registry clones callbacks per post-layout run** *(2/5, odds 48)* — deferred
  until a frame profile shows it: the clone is per run, and "broad" is not a count.
- [!] ⚡ **Runtime scratch workspaces use take/restore** *(1/5, odds 49)* — plausible deliberate
  recursion avoidance. Deferred: benchmark and preserve; a rewrite would be a guess against an
  allocation the code avoids on purpose.
- [!] 🐛 **Signal values use `Any` and panic on a type mismatch** *(2/5, odds 50)* — deferred: the
  panic is a diagnostic of a broken invariant that encapsulation makes unreachable, so the cheap work
  is the message, not the representation. Reopen if one panic report arrives without a construction
  bug behind it.
- [!] ⚡ **Pass chains use `Arc<Vec<Box<dyn Pass>>>`** *(2/5, odds 51)* — deferred: uniformity and
  cheap clones may justify the indirection, and the audit's own caveat is "measure before redesign".
- [!] 🧱 **Scene chunk hashing depends on the construction path** *(2/5, odds 52)* — deferred behind
  `roadmap/odds.md`'s public-chunk item, which is the same invariant from the other door: make the
  hash-maintaining path the only path and this question answers itself.
- [!] 🧱 **Empty scene chunks carry zero bounds** *(1/5, odds 53)* — deferred: change only if zero
  bounds are observably ambiguous, which nobody has reported. A doc line is the whole fix if it is.
- [!] 🧱 **The scene buffer pool uses unexplained thresholds** *(1/5, odds 54)* — deferred: policy
  constants are not defects. Name them with their benchmark rationale when the pool is next touched.
- [!] 🧱 **DBus property helpers differ in error handling** *(2/5, odds 55)* — deferred: consolidate
  only if the semantics should match, which needs a decision about what each helper means. The
  duplicate is confusing, not wrong.
- [!] ⚡ **The write-behind queue has linear membership and removal** *(2/5, odds 56)* — deferred
  pending a benchmark of realistic pending sets; O(n) at n≈4 is not a cost.
- [!] ⚡ **Network rates compare interfaces quadratically** *(1/5, odds 57)* — same caveat: tiny n.
  Deferred behind the same benchmark rather than optimised on a shape.
- [!] 🧱 **Stable proc-macro whitespace recovery reparses its input** *(1/5, odds 58)* — deferred: a
  deliberate stable-toolchain workaround with a correspondence risk. Keep the gated tests and the
  fallback; revisit when the macro path changes.
- [!] 🧱 **Generated manifest metadata may obscure the authoritative manifest** *(1/5, odds 59)* —
  maintenance clarity, not proof of a wrong configuration. Deferred: verify the regeneration
  workflow before treating it as a source of truth question.
- [!] 🧱 **Tests and probes may obscure the production inventory** *(1/5, odds 60)* — deferred: a
  convention question, and co-location is usually the better default. Reopen only if a person
  misreads the inventory once, which is the evidence this claim lacks.
