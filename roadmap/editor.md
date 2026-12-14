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
- The vocabulary is **linked**, not copied: `riode-vocabulary`'s tables are the same ones the `view!`
  macro lowers through, so a spelling the macro refuses cannot be offered. Components arrive as a
  document the workspace writes (`<root>/target/riode/vocabulary.json`), because an app's
  `#[component]` rows live in the app's crate and a language server never runs it.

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

- [x] 🧭 **One predicate for "does this tag take this name"** — done 2026-12-22.
      `riode_vocabulary::accepts(tag, name) -> Verdict { Accepted, Elsewhere(Mismatch), Unknown }`,
      and `Mismatch::reason(tag, name)` is the one sentence. Three readers, one string: the macro
      prefixes `view!: `, the hover wraps it in a card, the diagnostic prints it bare — so the answer
      to "`gap` on `<g>`" is byte-identical in a compile error, a card and an underline.
  - It is honest about its scope: the flow/axis family is what drifted, and that is what it judges.
    `Unknown` is *not* a refusal — a component's argument, `on:click` and an element's own field are
    all outside the tables — which is why the macro ignores it and only the editor's nearest-spelling
    message uses it. `<video>` joined `leaf_owned` while this landed, or its own `fit` would have
    been "unknown" to its own tag.
  - Gate: `accepts_tests` pins the three refusals and the silence; `complete_tests` and
    `diagnose_tests` assert their text *is* `Mismatch::reason`, not a paraphrase of it.

- [x] 🧱 **Extract `riode-vocabulary` and delete the snapshots** — done 2026-12-22. The tables, the
      lookups, the grammar routes and the inventory renderer live in `crates/primitives/vocabulary`;
      `riode-macro-support` is down to hole scanning and runtime paths; the server reads the tables and
      has no `include_str!` and no `Tag::states_axis` left.
  - What it cost: the crate is a leaf on `riode-grammar` alone, so an editor links a table and no
    proc-macro toolchain. 42 call sites say `riode_vocabulary::` rather than a re-export alias, and the
    flag-to-word maps (`tags::kinds`, `props::kinds`, `NamespaceDecl::members`) are read by the document
    renderer and the server alike, so a category is spelled once.
  - Gate: `cargo package --list -p riode-lsp` ships only its own `src/` — nothing above the manifest is
    read any more. (`cargo package --no-verify` cannot pass while `riode-vocabulary` is unpublished: the
    rewrite of a path dependency to a registry version needs the registry. The `--list` gate is the
    property that was actually broken.)

## p2

- [x] 🧭 **An app's own components** — done 2026-12-22, the read half. `initialize` takes
      `initializationOptions.vocabulary` (a list of artifact paths) and otherwise looks in
      `<root>/target/riode/vocabulary.json`; the artifact is the shape `components_inventory.rs` renders,
      so there is one format. `workspace/didChangeWatchedFiles` rebuilds rather than merges, because an
      artifact can lose a component as easily as gain one. A missing or malformed file declares nothing
      and says nothing: opting in is the normal case to be absent from.
  - **The write half landed 2026-12-22**: `riode::dsl::vocabulary_artifact` — `render(&[Entry])`,
    `write_to(path, &[Entry])` and `write(&[Entry])` for the server's default location. This
    repository's own inventory test now renders through it, which is the proof the format has one
    author rather than two renderings that happen to agree; the committed bytes did not change.
    `80ComponentReference.mdx` teaches it as one call in the app's own build.
  - Gate: a workspace artifact completes its tag and its arguments and never the children slot
    (`server_tests.rs`); a percent-escaped root is decoded (`workspace_tests.rs`).

- [x] 🧭 **Value completion after `=`** — done 2026-12-22 for the three closed vocabularies the DSL
      leans on hardest: `cols`/`rows`/`auto-*` (`track::KEYWORDS`), `justify`/`items`/`place` and their
      `self-` twins (`place::ALIGNMENTS`/`DISTRIBUTIONS`), and `w`/`h` (`sizing::KEYWORDS`). The words
      are the grammar crate's own constants and each one is proven parseable by
      `every_declared_keyword_parses`, so a suggestion cannot be a spelling the parser refuses.
  - Two things the scanner learned while it was there: a value is its own `Context::Value`, and a `{…}`
    block is Rust — the server says nothing inside one rather than offering attribute names at the
    compiler's cursor.
  - Still open: the *other* closed vocabularies (a stroke, a mask, a filter, a transition), which live in
    `riode-primitives-grammar` rather than the kit and are not reachable from this crate yet. A value
    whose vocabulary is not closed (a length, a colour) offers nothing, on purpose.
  - Gate: `cols="fi|` offers the track words and not `fold`; `justify="ce|` offers exactly `center`; a
    hover mid-value names the attribute and its words (`complete_tests.rs`, `server_tests.rs`).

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

## p4 — still open

- [ ] 🧱 **The container's own size bounds are declared, not tabulated** — `min-w`, `max-w`, `min-h` and
  `max-h` are real setters that `02Group`, `21AutoGrid`, `74Styling` and `layout/min_size.rs` all rely
  on, and the props record declares them (`group/props.rs`), so the macro accepts them — but no row in
  `riode-vocabulary`'s `GROUP_PROPERTIES` names them, so completion never offers them and `accepts`
  calls them unknown. A page can therefore teach a spelling the editor marks as a mistake.
  - Why: the server's whole promise is that "a spelling the macro refuses cannot be offered". The
    inverse has to hold too, or the two disagree in the other direction and the editor is the one that
    looks wrong.
  - Where: `crates/primitives/vocabulary/src/props/table.rs` (`GROUP_PROPERTIES`), against
    `crates/primitives/src/group/props.rs`; the size row's WRITE path is `Size::clamp`
    (`foundation/sizing.rs`), which is what `w=clamp(240, "fill", 480)` already lowers to.
  - Gate: a probe that walks every setter the group's props record declares and asserts each has a
    vocabulary row, so the next one added cannot be forgotten; plus completion offering `min-w` inside
    a `<g>`.
