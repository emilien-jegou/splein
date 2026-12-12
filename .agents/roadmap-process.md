# The roadmap convention

How planned work is recorded in this repository. Read this before writing, editing or closing a
roadmap file, and before claiming that a feature is done.

## One file per feature, named for the feature

`roadmap/<feature>.md` holds the remaining work for exactly one feature: `scroll.md`,
`never-crash.md`, `glass-renderer.md`. The filename is the feature, never a category and never a
catch-all. **There is no `roadmap.md`** — a file that covers everything is a file nobody can close,
"is it done?" stops having an answer, and every edit has to be read by whoever owns an unrelated
part of it. If a new plan spans two features, write two files.

`roadmap/status.md` is the one exception in name, and it is still one feature: the ledger. It is the
only file that knows about the others.

## A roadmap file lists what is left

Landed work does not stay in the file as a section, a struck-through table or a "what landed"
narrative. When an item is done:

1. The user-facing behaviour is documented in `documentation/` (the Astro site). That is the durable
   record, and it is written once.
2. The *how* is the git log.
3. The item is deleted from the roadmap file, and the feature's row in `status.md` is updated in the
   same commit.

The history of a plan is not worth the reading cost. Keep only what a person needs to *do* what
remains, plus the design decisions that still constrain it (a rejected alternative with its reason
is load-bearing; the story of how it was chosen is not).

## Page work is queued, not carried by each feature

A feature file holds code, tests and gates. It does **not** hold its own documentation item: when a
feature lands — or when it is planned far enough that its spelling is settled, even if the code has
not moved — the page work is added to `roadmap/documentation.md` under *Queued from features*, with
the feature's filename in the item.

Two reasons. A page is written once for every feature that touched it: the hooks sweep, the prop
sweep and the `on:` migration all end on `01ViewMacro.mdx` and `63Hooks.mdx`, and three feature files
each scheduling their own visit writes that page three times. And a docs sweep is the last thing a
feature does, so tying it to the feature's own gate parks the feature open on work that has no code
left in it.

So: settle the spelling in the feature file, queue the page in `documentation.md`, and let the queue
be read as one job. The feature's gate names the spelling being true in the tree; the queue item's
gate names the page. Deleting the queue item is what makes the page's promise "done".

## Item format

```
- [ ] <tag> **<task>** — what it is, 1-3 sentences, concrete.
  - Why: what breaks or stays impossible without it.
  - Where: `path` / `module` names.
  - Gate: the test, probe, measurement or observation that proves it done.
  - Needs: a dependency or decision, only when real.
```

An item that comes from an investigation document also names it, as a bracketed id right after the
emoji tag: `- [ ] 🧱 [adversarial/A07] **…**`. The bracket is a cross-reference, not a second
category — the emoji still says what kind of work it is. It exists so the two directions stay
greppable: from the finding to the work that answers it (`grep -rn '\[adversarial/A07\]' roadmap/`),
and from the item back to the argument behind it. A finding that landed leaves with its commit; the
bracket is what a reader who opens the investigation document can use to find out that it did.

`<tag>` is the item's one emoji tag — the category of work it is, not its subject. The eight tags
and the rule for choosing one are in `roadmap/status.md` under *Tags*; read them before adding an
item, because a mis-tagged item is filed where nobody looking for that kind of work will find it.

An item that adds public surface — a constructor, a hook, a builder door, a method — names the caller
that is **not** a test. Test ergonomics is never the reason: if the only caller is a test, the door is
`pub(crate)` and the test moves in-crate, because public API is a promise to every app written after it
and a suite is not an app. A door added for a test is how an API gets shaped by whatever made the test
convenient that week.

`Why` is what stops the item being dropped by the next person. `Gate` is what makes "done" a fact
rather than an opinion: a named test, a measurement, or — for anything visual — the developer's eye.

### Items are grouped by priority

A file orders its items under `## p1`, `## p2`, `## p3` headings, and the group is the priority — there
is no per-item priority line to drift out of step with the order. `p1` is "an app author meets this
today": a spelling that misleads, a capability that is expected and absent, an error naming the wrong
thing. `p2` is a shape that is wrong and whose fix is larger. `p3` is worth doing with nothing blocked on
it. Within a group, the order is the order to work in.

### An item that changes the DSL carries a before/after snippet

If an item changes what an app author writes — a tag, a prop, a hook, a component signature, an
error message — the item ends with a fenced `rust` block showing *today's* spelling and the proposed
one. Indent the fence two spaces so it stays inside the item.

````
  ```rust
  // before — what the author must write today, and what it costs
  <g shadow={Shadow::blur(blur.get())} />

  // after — the proposed spelling
  <g shadow="0 8 {blur} #00000066" />
  ```
````

Rules for the snippet: `before` is real code that compiles today (verify the spelling in the tree or
in `documentation/`); `after` is the proposal, not a sketch of an idea; keep it under about ten lines
and delete everything that does not show the difference. When the code is already correct and only
the behaviour changes — a box that lands right and paints wrong — the two blocks are identical and
the difference lives in the comment, which is the honest way to say "the spelling does not change,
the frame does".

An item about internals — an allocator, a renderer pass, a lint rule, a capability surface nobody
writes in a view — carries no snippet. Do not invent DSL surface to fill the template.

## Flags

| Flag | Means |
| :--- | :--- |
| `[ ]` | open, nobody has landed it |
| `[!]` | deferred, with the reason on the item. A deferral without a reason is a bug in the file. |
| `[?]` | a completion claim that could not be confirmed against the tree |
| `[PENDING]` | open, and waiting on an owner decision the item names. Not a deferral: the work is wanted, the question is not the agent's to answer. An item marked `[PENDING]` states the options and what each costs, so the answer is a choice rather than a briefing. |

**There is no `[~]`.** It used to mean "the code is in, a human still owes the visual check", and it
was retired (owner's call, 2026-12-07) because it turned the roadmap into a list of things only one
person could close: an item parked there forever, blocking nothing and reminding nobody. Landed work
is verified *before* the item leaves the file, in this order:

1. **Assert what is assertable.** A behaviour that can be pinned by a test is pinned by a test — a
   probe over the compiled scene, the draw-call payload, the uniforms, the geometry — and the test
   name goes in the documentation page that teaches the feature.
2. **Document what is left to the eye.** Where a claim genuinely needs a frame on screen (a shader's
   output, a seam under a glyph, a band welded to a scroll offset), the page states what *is*
   verified headless and what a human should confirm, in one sentence. The owner re-reads the page
   and checks an app; that is a fact about the documentation, not a roadmap item.
3. **Delete the item.** Nothing stays in the roadmap as a note to self about a verification.

The agent never writes "verified" about pixels it has not seen, and never claims a visual check it
did not perform — it writes down what the test asserts and what nobody has looked at.

`[?]` exists because plans lie. Before deleting a completion claim — from a source plan or from a
previous agent's report — check the tree: grep for the named test, module or symbol. Cheap checks
only, no builds. If you cannot confirm it, keep the task and mark it `[?]` with one line saying what
is unverified. An item that is wrongly deleted is invisible forever; an item that is wrongly kept
costs one reading.

## Size

Sixty to two hundred and fifty *plan* lines per file: count every line that is not inside a fenced
block, and ignore the blocks. A file that outgrows it is holding two features (split by domain:
`audit.md` / `audit-defensive.md`, `glass.md` / `glass-renderer.md`) or a feature with a
settled half (split off the deferred surface: `dsl.md` / `dsl-deferred.md`). Splits are named for what
they hold.

Snippets are excluded because they are reference, not plan. The before/after block exists so an item
can be judged without opening the tree, and the item is the same task whether it carries eight example
lines or none; counting them would make the budget a reason to delete the example, which is the part
that makes the item actionable. The prose around it still has to earn its place, so the cap keeps
biting — `animation.md` needed a real split at 278 prose lines while sitting at 427 total.

## Keeping the ledger true

Every edit to a feature file updates that feature's row in `roadmap/status.md`: the three counts, the
`P` rank when the ordering moves, and the `Now` line when the feature's state changed. `Now` is one
sentence about what is actually left — the long per-row history the table used to carry is `git log`'s
job, and a ledger that argues with the code is worse than a short one.

The priority is a numbered ladder under four tiers, decided by what the framework *is*: a wrong frame
or a wrong box first, then an instrument or a spelling every later item depends on, then fidelity whose
cost is known, then housekeeping and whatever is blocked on a person. The order is the owner's call and
is re-argued when the top item closes, not left as a fossil — an open count is never the ordering.

A feature is deleted from the folder and from the table only when it owes nothing: zero open items
**and** no live prose. Files whose work is prose rather than flags (`justify.md`, `crate.md`) stay in
the table with zeros, and their `Now` line is what says they are live.

## Git

The repository ignores everything by default (`.gitignore` starts with `*`) and un-ignores by path. A
new roadmap file needs its own `!roadmap/<name>.md` — or rely on the folder rules already present —
or it will silently stay untracked.

## Provenance

The roadmap was consolidated on 2026-12-05 from sixteen root-level plan and research documents plus
`audit/` and `agent-roadmap/`. Their originals were moved to `keep_dont_delete/archive/` rather than
deleted, so a claim that seems hollow can still be traced to the argument behind it.
