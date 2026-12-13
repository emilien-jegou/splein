# editor.md — what an editor knows about `view!`, and what it still does not

**What landed (2026-12-21).** `crates/tools/riode-lsp` is a language server over stdio: `initialize`
advertises full sync, completion and hover; `didOpen`/`didChange`/`didClose` keep the buffers; and the
two requests answer from the vocabulary.

- **Completion** after `<` lists tags by prefix. Inside an element it lists that tag's attributes: the
  DSL's shared vocabulary, the flow vocabulary (`gap`, `justify`, `place`) only on a tag that states an
  axis, a component's declared arguments, and never one the element already writes. A namespaced
  prefix (`text:`) is offered, and typing the colon then completes the namespace's members.
- **Hover** explains a tag or an attribute: what it lowers to (`.set_gap()`), and for a component
  argument its type, default, required-ness and grammar. A half-typed name resolves when it can only
  be one thing; an ambiguous prefix (`ga` is `gap`, `gap-x`, `gap-y`) answers nothing rather than
  guessing.
- The vocabulary is `dsl-inventory.json` and `components-inventory.json` **compiled in** with
  `include_str!`. Not a runtime read: a server started in a project directory would otherwise have to
  find the riode checkout, and completing against last month's tables is worse than refusing. It also
  means a moved inventory is a build failure, not a silently degraded editor.

Two facts shaped it and still bound what comes next:

- **Positions are UTF-16 code units**, not bytes and not characters. A byte-counting server puts the
  menu one place off per accent and three per surrogate pair, which reads as "the editor is flaky".
- **The vocabulary is data, the types are not.** The inventory knows the DSL's props and a component's
  arguments because a gate generates it; nothing knows an app's own `Props` without asking the
  compiler.

## The architecture it should have had

**Re-read 2026-12-21, on the owner's instruction: no native concept, no rule that names a primitive.**
The server today has three of them, and they are the reason it cannot grow.

| Where | What it is | Why it is wrong |
| :-- | :-- | :-- |
| `vocabulary.rs:14,17` | `include_str!("../../../../dsl-inventory.json")` and the component inventory, compiled in | the crate says `publish = true` and reads two files *four directories above its own manifest*, so a packaged copy cannot build; and the snapshot is a copy of a table the macro already owns |
| `vocabulary.rs:34` | `Tag::states_axis` — `kinds.iter().any(\|k\| k == "axis-preset" \|\| k == "viewport")` | a hand-copied version of `props::FLOW`/`tags::AXIS_PRESET`. The macro decides which tags take `gap=`; the server decides it again, in a different crate, and the two can disagree |
| `complete.rs:28` | `detail: format!("{} · ", kinds.join())` and the tag/attribute cards | the *wording* of a hover is server-side prose about a table the schema could describe. Two vocabularies now need two documentation passes |

None of the three is a bug in a 2 000-line server. All three are the reason the next 2 000 lines cannot
be written: every new element, every new prop category and every value grammar would be an edit in the
macro's table **and** a matching edit in the server, with nothing failing when only one of them lands.

### The shape to build

1. **One vocabulary crate, linked by both halves.** `crates/primitives/vocabulary` (`riode-vocabulary`):
   the tag table, the property table, the size table, the namespace table, `route::Grammar`, and
   `inventory.rs`'s renderer — all of it `syn`-free today, which is why it can be a leaf. Its only
   dependency is `riode-grammar` (the word tables). `riode-macro-support` re-exports it as `schema`, so
   no call site changes, and `riode-lsp` depends on it and deletes both `include_str!`s. A table that
   moves is then a **compile error in the server**, not a stale snapshot.

2. **One predicate, three readers.** `vocabulary::accepts(tag, name) -> Verdict`, where the verdict says
   *the name is a prop of this tag*, *the name exists on another tag* (`gap=` is flow: `col`/`row`), or
   *no such name* — with the nearest spelling when one is close. The macro's lowering reads it to build
   its error message; the server reads it to complete and to diagnose; `inventory.rs` reads it to render
   the docs. `Tag::states_axis` and every other copy disappear, and "which props does this tag take" stops
   being a question two crates answer.

3. **Value grammars are data, not prose.** `cols="…"`, `justify="…"`, `w="…"`, `stroke="…"`, `mask="…"`
   already have parsers and word tables in `riode-grammar` (`place`, `track`, `sizing`, `stroke`,
   `mask`, `paint`, `filter`, `shadow`). The vocabulary carries, per property, the grammar id it routes
   to (`route::Grammar` already exists); the server asks
   `riode_grammar::<module>::WORDS` and offers them. It therefore cannot offer `justify="centre"` while
   the macro demands `center`, and a new keyword is one edit in one crate.

4. **Discovery, for the one thing that cannot be linked.** An app's own `#[component]` rows live in the
   app's crate, so they arrive out of band: `initializationOptions.vocabulary` (a list of paths) merged
   over the built-in tables, defaulting to `<workspace>/target/riode/vocabulary.json`, watched with
   `didChangeWatchedFiles`. The file is a build artifact the app opts into writing in one line. A tag the
   overlaid tables do not know stays **silent** — never diagnosed as unknown — so a missing artifact
   degrades to today's behaviour instead of lighting the editor up red.

5. **The scanner stays generic.** `scan.rs` already answers positions in `tag` / `attribute` / `value`
   terms and never a primitive's name. It needs one more variant (`Context::Value { tag, name, prefix }`)
   and nothing else.

### What the server must never learn

A useful test for every future edit: *would this line be wrong if a primitive were renamed?* If yes, it
belongs in `riode-vocabulary`. Concretely the server may know **categories** (`flow`, `viewport`, `pair`,
`gated`, `literal`) and **grammar ids**; it may not know `row`, `col`, `gap`, `scroll`, `text:`, or which
element has an axis. The one exception it already carries is deliberate and recorded below: a tag that
names a namespace speaks it bare (`<text fs=14>`), which is `namespace.rs`'s rule and moves with the
table.

## p1

- [ ] 🧱 **Extract `riode-vocabulary` and delete the snapshots** — the leaf crate, the re-export, and a
      server that links the tables instead of embedding two JSON files.
  - Why: it is the precondition for both items below, and it fixes a `publish = true` crate that cannot
    be packaged.
  - Where: `crates/primitives/macro-support/src/schema/` → `crates/primitives/vocabulary/`, plus
    `macro-support/src/lib.rs` (`pub use riode_vocabulary as schema;`) and `riode-lsp/src/vocabulary.rs`.
  - Gate: `cargo package -p riode-lsp --no-verify --allow-dirty` succeeds (it cannot today); the server's
    43 probes pass unchanged; one test asserts `Vocabulary::tags()` equals `schema::tags::TAGS`.

- [ ] 🧭 **One predicate for "does this tag take this name"** — `Verdict { Accepted(kind), Elsewhere(why),
      Unknown { nearest } }`, read by the macro, the server and the inventory renderer.
  - Why: `Tag::states_axis` is the copy that already drifted once (the bare-namespace rule), and every
    new prop category would add another.
  - Where: `riode-vocabulary` (the predicate), `primitives/src/group/props.rs` + the element macro's
    error paths (the reader), `riode-lsp/src/{complete,diagnose}.rs` (the second reader).
  - Gate: the macro's refusal message for `gap` on `<g>` and the server's hover text for `gap` on `<g>`
    come from one function; a probe asserts they name the same reason.

## p2

- [ ] 🧭 **An app's own components** — the overlay above, so `<Card />` completes with its declared
      arguments.
  - Why: the most-used tag in a real app is the app's own, and "no completion for that" is the first
    thing a user notices.
  - Where: `riode-lsp/src/vocabulary.rs` (a merged source), `initialize` options, and the export side in
    whichever crate the app already depends on.
  - Gate: a workspace with one component in the same crate and one in a dependency; both complete with
    their arguments; a tag in neither table stays silent.

- [ ] 🧭 **Value completion after `=`** — `cols="…"`, `justify="…"`, `w="…"`, `stroke="…"`.
  - Why: a size expression is the single hardest thing in this DSL to remember.
  - Where: `scan.rs` (one `Context::Value` variant) and a per-grammar `WORDS` table in `riode-grammar`.
  - Gate: at `cols="|"` the server offers the track keywords; at `justify="|"` the place words; at
    `w="|"` the size vocabulary — each read from the grammar crate, none spelled in the server.

## p3 — decided, recorded

- **No formatting.** A `view!` block is Rust after the macro has it, so `cargo fmt` already formats
  everything inside; a second formatter would fight it over brace and attribute layout, and the one
  thing it could add (one attribute per line) is a style nobody agreed on.
- **The server is a separate binary**, not a `riode lsp` subcommand: the façade is the app's
  dependency, and an editor tool has no business in it.
- **Silence over a guess.** An ambiguous hover answers nothing; an attribute the tag does not take is
  not offered; a value position answers no names until a grammar is known. Every one of those is a case
  where a plausible wrong answer costs more than no answer.
- **The scanner is not a parser.** It reads positions in a `view!` body and never builds a tree; a real
  parse would drift from the macro's own, and the macro is the thing that must agree with itself.
