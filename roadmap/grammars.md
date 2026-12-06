# grammars.md — one grammar, one parser, many entry points

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

The DSL already owns a vocabulary that Rust code cannot reach. `shadow="0 8 {blur} #00000066"` is
understood by the compiler and by nothing else; from Rust the same value is `Shadow::blur(…)` with the
literal restated by hand. This file is about closing that gap once, in the place where the parsers
live, instead of per prop.

Where things stand: **every attribute grammar is build-time** (a typo is a compile error at the
literal, not a startup panic), and **the divergence item is closed** — all seven grammars that had
two implementations now have one, each pinned input-for-input against its `&str` twin (`gap`,
`colour`, `w`/`h`, `items`, `justify`/`content`, box spacing, `shadow`). **Twelve grammars are
documented as a call-site form**: `transition!`, `drag!`, `filter!` and `text_shadow!` from
`riode-elements-macros`, plus the `riode::grammar` names the facade re-exports — `fill`, `shadow`,
`stroke`, `outline`, `shape`, `mask`, `transform`, `sizing`. The rest are simple enough that a macro
would only rename them (see *Decisions that bind*).

What is left is the *audit* (no shorthand has been checked against the rule that earned it), the
migration of the grammars still written with hand-rolled splitting, the registry the call-site
macros have to read, the doc block each grammar item owes its reader, and the kit a third-party prop
would need to own a grammar of its own.

The parser kit and the compile-time grammar authoring surface are `roadmap/dsl.md`'s
`riode-macro-grammar` item, moved here because this file is what it exists for. `format!`-style
`{hole}` values stay in `roadmap/dsl.md` — they are a DSL feature that *consumes* this kit and
constrains it (see the position rule below). Signatures are `roadmap/signatures.md`.

## The spelling audit

- [ ] 🧭 **Every shorthand is audited against the API it replaces.** *(Owner's call, 2026-12-07:
  highest-priority item in this file.)* Eleven macros and twenty-odd attribute grammars landed in a
  short window, and none of them has been checked against the rule that earned them: a shorthand may
  not be **narrower** than the method it stands for, and it may not be a **hack** — a spelling that
  works for the example in its test and falls over on the second thing an author tries.

  The audit is one row per shorthand, and a row is only closed when all four hold:

  1. **Coverage** — every argument the Rust form takes has a word in the grammar, or the grammar
     says why not. `shadow="0 8 24 #00000066"` covers a drop shadow; does it cover `inset`, a
     spread, a layered stack, the bare-number elevation? A missing word is either added or written
     down as refused, with the reason.
  2. **Defaults** — the omitted word behaves like the method's default, not like a third thing.
     `transition="spring"` must mean what `Transition::snappy()` means.
  3. **Composition** — two shorthands on one element agree about the thing they both touch. This is
     where the hacks are: `p="10 20"` and `px={4}` fight through a precedence rank, `fill` and
     `shadow` fight through the stage order, `enter` and `transition` fight over the timing.
  4. **One obvious spelling** — an author who knows the Rust API can guess the string, and the error
     message for a wrong guess names the word they wanted.

  **Audited so far** — the spacing family, which is where the owner suspected an accident. The
  instrument is `riode-facade/tests/spacing_shorthand_probe.rs`: one test per criterion, asserting
  the attribute and the setter produce the same box, so a row cannot rot back into prose.

  | shorthand | the Rust form it replaces | verdict |
  | :-- | :-- | :-- |
  | `p`, `m` | `Padding`/`Margin`: `all`, `symmetric`, `sides` | all four arities covered; the rank (`all` < `axis` < `side`) survives composition in either write order; omitted means `ZERO` |
  | `px`/`py`/`pt`/`pb`/`pl`/`pr`, `mx`… | one `Px` number | **the asymmetry is a decision**: a one-axis name cannot take a four-sided value without ambiguity, and the four-sided spelling is `p`. Written down in the probe rather than left to be rediscovered |
  | `gap`, `gap_x`, `gap_y` | `Gap::Fixed` / `Gap::Split` | **failed criterion 4, fixed 2026-12-08**: the pair read as main/cross, so it flipped with the container's direction. It is physical now — rows first, then columns, like CSS and like `p` — and the direction is applied in one place (`Gap::along`) |
  | `fill` | `Paint::{Solid, Gradient, List}` | covered exactly: a colour, `linear-gradient(…)`, `radial-gradient(…)`, and the top-level-comma material list. **One note corrected**: `fill!("glass(12)")` was recorded as a compile error beside a working `Paint::glass(12.0)` — `Paint` has no `glass` variant at all (glass is its own primitive), so there was nothing to cover and nothing to fix |
  | `stroke`, `outline`, `shadow` | `StrokeProp::new`, `OutlineProp::new`, `Shadow::web_like` — each takes a `Color` | **failed criteria 1 and 4, fixed 2026-12-09**: the colour words were declared *per prop*, so `fill="white"` compiled and `stroke="1 white"` did not — `stroke` and `outline` additionally gated the colour on a leading `#`, and `shadow`'s grammar accepted any non-number token and then refused the word at expansion. The six words (`transparent`, `black`, `white`, `red`, `green`, `blue`) now live in the parser, once, and the three prop-level copies of the list are gone: a prop may still add a word, but the floor is the same everywhere. The refusal sentences name the words instead of only the hex form |
  | `transform` | `Transform::from_translation`/`from_scale`/`from_rotation_degrees` | **compiler panic, fixed 2026-12-09**: a one-number `translate` — CSS's `translate(tx)` — indexed the second number unconditionally, so `transform="translate 4"` *panicked the proc macro* instead of compiling or refusing. The y is `0` now, and a following op is not mistaken for it. Also fixed with it: a `px` suffix, which every other length in the DSL accepts (`p="10px"`, `stroke="1px white"`), was refused by this grammar and by `shape=`; both read numbers through one token reader, so they cannot diverge |
  | `sizing` (`w`/`h`) | `Size::{Fixed, Percent, Vw, Vh, Vmin, Vmax, Fit, Fill, Fold}` | passes all four: one word per variant, `fill`/`stretch` and `fold`/`fill-min` are the two spellings CSS has, a bare number is `Fixed` (the default), and the unit suffixes are the enum's own names |
  | `mask` | `Mask::new().union/intersect/subtract`, `MaskBox`/`MaskEllipse`/`MaskBand` (+`.feather`) | passes all four: three terms and three combinators, every constructor reachable including `feather`, and the refusal lists every form with its arguments |
  | `filter` | `ColorMatrix::{identity, brightness, saturate, grayscale, invert, contrast, hue_rotate}` + `compose` | passes all four: one word per constructor (7 of 7), `none` is `identity`, a comma list lowers to the same `compose` chain CSS means, and `hue-rotate 90deg` strips the CSS unit |
  | the `text:` namespace | the run's own attributes — `font-size`, `text_shadow`, `split`, … | **two holes, closed 2026-12-09**: `text:split=`/`text:mask=` had *no* grammar, so the one property in the namespace you could not spell was `text:split="words"` — a `cannot find split in syntax` compile error while `split={SplitGranularity::Words}` worked. They now read a word grammar, one word per variant plus the singular. And `<text text_shadow="…">` generated a bare `prop::<text_shadow>`, so the *marker struct* had to be imported to write an attribute; the path is absolute now, and the value is the same grammar the container's `text:text_shadow=` uses. The instrument is `src/group/text_props_tests.rs`, one test per door |
  | `enter`, `exit`, `from` | none — `Group::enter`/`exit`/`from` take `impl Into<String>`, so the grammar *is* the API | **failed criterion 1, fixed 2026-12-09**: three axes (`opacity`, `x`, `y`) could not say the one entrance an author reaches for after a fade — a box that pops in slightly small. `scale <factor>` is now a fourth axis, drawn about the box's own centre (never its corner), read by `enter=`, `exit=` and `from=` alike. A factor of zero or below is refused at the literal with the fix in the sentence. Composition passes: a phase with no `ease` rides the element's `transition=`, `ease` overrides it, and `from=` refuses the timing words outright, so there is one precedence rule and it is local to the declaration |

  - Why: a grammar that covers 80% of its method is worse than no grammar, because the 20% is
    discovered at the worst moment — in the middle of a view, by someone who now has to rewrite the
    element as a builder call. And an API family that grew one proposal at a time accumulates
    spellings that are *nearly* symmetric (`p` takes a box, `px` does not; `m` takes a box,
    `mx` does not) — the asymmetry has to be a decision, not an accident.
  - Where: the eleven macros in `riode-facade/src/lib.rs` (`grammar`), the attribute grammars in
    `riode-elements` (`group/syntax/*`, `text/syntax/*`), each `value_parser/*` that lowers them,
    and the builder shorthands in `group/shorthands.rs`. The output is a table in
    `docs/grammar-parity.md` (new) — one row per grammar, four columns for the four checks — plus
    the code changes each gap implies.
  - Gate: no row is blank; every gap is either fixed or carries its refusal; and the asymmetries
    already known are decided rather than discovered later. Four are named today:
    `p` takes a box and `px` does not; `m`/`mx` likewise; `enter`/`exit` timing versus the element's
    `transition=`; `shadow` layering versus `fill` stage order. A fifth was found by compiling
    (2026-12-07): **a text grammar reaches a container only through the `text:` prefix**, and
    `text_shadow` is asymmetric inside that rule — `<col text:text_shadow="…">` takes the string,
    while `<text text_shadow=…>` takes the value, and `text:split="word"` fails outright because
    `split` has an element prop with no grammar wrapper. Fix or refuse, but do not leave it.
  - Needs: nothing. It reads the tree that exists and writes down what it finds; each gap becomes its
    own item once the table exists, so this is the cheapest first slice of the whole file.

- [ ] 🧱 **The rest of the grammars move onto `riode-grammar`.** The layer exists: `crates/core/riode-grammar`
  has the kit (`text`: tokens with byte offsets, finite numbers, `300ms`/`0.3s`/bare durations,
  `key=value`, comma lists, keyword normalization) and two grammars written in it — `transition` and
  `drag`. Both consumers are wired: `Transition::parse`, `Spring::parse`, `Ease::parse` and
  `DragSpec::from_str` are now delegations, and `transition!`/`drag!` render the same `Spec` as
  tokens. What is left is the other grammars, which still carry two implementations each — the
  whitespace split appears **8 times** in `value_parser/` (`composite.rs:17`, `expand.rs:138`,
  `filter.rs:41`, `gap.rs:23`, `gradient.rs:47`, `layout.rs:59`, `shadow.rs:59,129`) and the
  `px`-or-bare-number stanza **6 times**.
  - Why: every grammar still written twice is a grammar that can drift, and the next item is the
    proof that they did.
  - Where: move the text half of each `value_parser/*.rs` into `riode-grammar`, leaving the
    token-emitting half and its `syn::Error`/`Span` in the macro crate; core's `FromStr` twins become
    `From<Spec>` impls plus the same specs. The order that pays first is `shadow`, `gap`, `paint`
    (the three the docs already quote).
  - Gate: `gap`, `shadow`, `size` and `place` each have exactly one implementation, a `cargo lint`
    boundary still keeps `riode-elements-macros` free of a core dependency, and each grammar's tests
    run from the grammar crate alone (`rustc --test crates/core/riode-grammar/src/lib.rs`, no cargo).
  - Needs: the position question the hole feature forces — a parser that only returns a value cannot
    splice `{blur}` mid-grammar, so the text layer has to report *where* each piece came from, not
    just what it parsed. `text::tokens` already returns `(offset, token)`, which is the shape that
    answer needs.

- [ ] 🧱 **The property→grammar inventory leaves the macro crate.** `GROUP_PROPERTIES` and
  `group_literal_property` (`macros/src/schema/group.rs:4,246`), `text_literal_prop` (`:179`) and
  `size_property` are the only places that know which prop uses which grammar, and they are read
  from exactly one spot (`engine/prop_value.rs:64,72`). Two consequences: a new call-site macro
  cannot consult them, and the prop crate's own `syntax/` tables repeat the mapping.
  - Why: this is the registry a `shadow!("…")` has to read, and the reason
    `roadmap/dsl.md`'s kit item declared it a precondition.
  - Where: `macros/src/schema/{group,values,spacing}.rs` → a table beside the prop declarations;
    consumers are `prop_value.rs:72`, `props_bundle.rs:148` (`#[grammar(...)]`) and the call-site
    wrappers.
  - Gate: adding a grammar to one file is enough — the `view!` path, the `#[grammar]` bundle path
    and the call-site macro all see it, asserted by a test that counts the registry against the
    wrappers.

## The call sites

- [ ] 🧱 **Every grammar-bearing item says how it is built.** The wrappers carry one line of doc, if
  that; the parsers carry the vocabulary and the error policy in a module comment nobody can reach
  from the call site. For the next reader — human or agent — the doc block on each public macro has
  to state: the grammar name, the exact accepted vocabulary, the error policy (span error at compile
  time, debug panic plus fallback at run time), the value type, where the parser lives, and what the
  Rust-side equivalent is.
  - Why: "which of these five functions is the real parser" is the question every change to a grammar
    starts with, and today it costs a grep across two crates.
  - Where: each wrapper in `riode-elements/src/{group,text}/syntax/`, each `pub` grammar item in
    `riode-facade/src/lib.rs:72`, and the new call-site macros.
  - Gate: `cargo doc` shows the vocabulary and the parser path on every grammar item, and a test
    walks the registry asserting none of them is undocumented.

- [ ] 🧭 **A user-authored grammar is a kit call, not a fork.** The public authoring surface behind
  all of this: `riode_grammar! { accent { coral | teal | slate } }` emits a dispatch macro that a
  prop bundle can name with `#[grammar(accent)]` — that path already resolves through the namespace
  (`macros/src/engine/props_bundle.rs:145`, single-segment names become `$syntax::#grammar::__prop!`),
  so the missing half is the kit those grammars are written in.
  - Why: without it, a third-party prop's string form means forking the value-parser crate, so no
    prop outside this repository can ever own a grammar — which is the same gap as `shadow!("…")`,
    one level up.
  - Where: a new crate holding the combinators private to `value_parser/{model,grammar}.rs` (colour
    spellings, number/unit, keyword tables, sequences, flags, passthrough) plus the
    `riode_grammar!` entry; clients are `::riode::grammar::{paint, shadow, stroke, outline, shape,
    mask, transform, blend, rounded}` (`riode-facade/src/lib.rs:72`) plus the bundle path above.
  - Gate: dogfooding — `grammar::shadow` is written in the kit and its span-aware errors still quote
    the offending segment; the kit depends only on `proc-macro2`/`syn`/`quote` and emits plain
    constructor expressions.
  - Needs: the inventory migration above, or there are two registries.

  ```rust
  // before — a third-party prop can only take Rust values; its string form is a fork
  <Card accent={Accent::Coral} />

  // after — the prop owns its grammar, and the literal reaches it
  riode_grammar! { accent { coral | teal | slate } }
  <Card accent="coral" />
  <Card accent={accent} />             // the Rust value still works: one prop, two spellings
  ```

## What would benefit

Every grammar gains the same two things — a documented call-site spelling and one parser — but the
value differs by where the literal appears today. The list, in order of how much code stops restating
what the compiler already knows:

| Grammar | Today from Rust | Gains |
| :-- | :-- | :-- |
| `shadow`, `text_shadow` | `Shadow::blur(…)` + `with_offset`/`with_color`; the glyph shadow had no Rust entry point | **`shadow!` and `text_shadow!` in**; layered shadows keep their layering. Still owes `Shadow::from_str` as the run-time twin, and a `GlyphShadow` one |
| `fill` / `paint` | `Paint::glass(12.0)`, `linear-gradient` unspellable | **`fill!` in** — the largest extraction, the whole gradient half. Still owes a `FromStr` twin for gradients |
| `filter` | `ColorMatrix::saturate(…)` per function, no chain form | **`filter!` in** — one composed matrix; still owes a `ColorMatrix` twin |
| `outline`, `stroke` | nothing | **`outline!`/`stroke!` in**; still owe their `FromStr` twins |
| `shape`, `mask`, `transform` | constructors per shape; no parser | **`shape!`/`mask!`/`transform!` in**; still owe their `FromStr` twins |
| `gap`, `place`, `items`, `justify`, `content` | `Gap::pair(…)`; six enum tables with no parser | the same words in a theme file as in a view |
| `size` (`w`/`h`), `ratio`, `cols` | `Size::from("100vw")` works, `view!` refuses it | one authority — `w="100vw"` compiles |
| `p`, `margin`, box spacing | one value only | `p="10 20"` becomes a real spelling |
| `enter`, `exit` | `ExitDeclaration::parse` — public, **run-time** (a typo panics in debug) | `enter!("opacity 0 y 20")` / `exit!` plus a `LITERAL` row on both props; `transition` already has the macro, the shared parser and the design pair |
| `axis`, `cursor`, `role`, `position`, `display`, `hit_test`, `layout_presence`, text `align`/`wrap`/`overflow`/`decoration` | no parser (nine enum tables, macro-only) | `cursor!("grab")`, `role!("button")` in the code that builds an element by hand |
| `color` | `Color::from("#abc")` works, `view!` refuses it | one hex grammar |
| text `lh`, `ls`, `split` | `LineHeight::from(…)`, `LetterSpacing::from(…)`, `SplitGranularity` — reachable, undocumented | the same three words in both places |

## Decisions that bind

- **Two spellings, one value.** Every grammar keeps its Rust form (a `FromStr`, a `From<&str>`, or a
  constructor) and gains a macro form; neither is deprecated, and the macro expands to the Rust form
  rather than to a second parser.
- **Build time is the point of the macro.** `x!("…")` is parsed during expansion, so a typo is a
  compile error naming the offset; the `FromStr` twin exists for strings that only exist at run time
  and is allowed to degrade (log, then a safe default). A call-site macro never takes a `&str`
  variable — that is what the twin is for.
- **No `_str` suffix.** Every one of these macros takes a literal, so a suffix distinguishing "string"
  from "not string" would distinguish nothing; the name of the macro is the name of the grammar
  (`shadow!`, `fill!`, `transition!`, `drag!`). `drag!` builds a spec and `use_drag!` builds the hook —
  the prefix says which, and neither needs a suffix.
- **Not a `const` evaluation.** The obvious alternative — emit `const { Transition::parse("…") }` so the
  user's crate evaluates it — is unavailable: these parsers do float arithmetic and `f32` operations are
  not const-evaluable on stable Rust. So the parse happens in the macro, calling the one syn-free parser
  crate that both the macro crate and core link — `crates/core/riode-grammar`, which depends on neither
  and names no value type of either, which is what keeps the dependency graph acyclic.
- **A typo is a compile error in exactly one place per grammar.** `transition=` is the counter-example
  to fix, not the pattern to copy: the prop is registered `BUILTIN`, so today the same vocabulary is
  checked at startup and panics in debug.
- **Compile-time errors are span errors, run-time errors are logs.** The macro crate is the only
  place that can name the offset in the author's literal; a `&str` parser returns `Result` and the
  caller chooses. That is why the text layer must not own diagnostics.
- **A grammar's vocabulary is stated once, in the wrapper's doc, and the parser cites it.** Two
  copies of a vocabulary is how `justify` ended up with tables of 14, 5 and 4 words.
- **Box spacing widens the setters, it does not add a prop** (owner's call, 2026-12-06). `p`, `m` and
  the twelve axis props take `impl Into<Padding>`; `f32` keeps satisfying the bound, so `p={12}` is
  untouched. A second `pad=` prop was refused: two spellings for one fact is what this file removes.
- **The literal grammar is the authority, and it learns what the runtime accepts** (owner's call,
  2026-12-06). `w="100vw"` starts compiling — the `size` grammar gains `vw`/`vh`/`vmin`/`vmax` and
  `fill-min` rather than `Size::from` losing them, because the twin exists for data that arrives
  later and cannot be stricter without moving a failure past the build.
- **A macro earns its name by shortening a grammar, not by renaming a value** (owner's call,
  2026-12-06). `shadow!("0 8 24 #00000066")`, `fill!("linear-gradient(…)")`, `stroke!("1 #fff")` earn
  one — several parts, an order, an optional tail. `cursor!("grab")` for `CursorIcon::Grab`,
  `rounded!("8")` for `8.0`, `display!("none")` for `Display::None` do not: they add a name and remove
  nothing, so those props stay spelled as their values and the enum tables stay attribute-only.
  Published macros: `fill`, `shadow`, `stroke`, `outline`, `shape`, `mask`, `transform`, `transition`,
  `drag`.
- **`transition=`, `enter=` and `exit=` become build-time props** (owner's call, 2026-12-06), which
  needs an `enter`/`exit` grammar in `riode-grammar` and a holed `transition="spring {stiffness}"`
  that still compiles.
- **A build-time grammar empties its lint rule.** Once a prop's attribute literal is parsed at
  expansion, the two spellings are one check and the rule would be asking for the longer one, so the
  `attribute-*` rule is retired with it. `transition=` did that to `attribute-transition`
  (2026-12-07); `fill`, `shadow`, `stroke` and `outline` had already done it to theirs, which is how
  five rules turned out to rest on a false premise. `enter`/`exit` keep theirs until they move.
- **One authority per grammar, and the fixture is the proof** (closed 2026-12-08). All seven
  grammars that had two implementations now have one, each pinned input-for-input against its
  `&str` twin: `gap`, `colour`, `w`/`h`, `items`, `justify`/`content`, box spacing, `shadow`. The
  refusal that stays is the deliberate one: `grid` keeps a compile-time-only path because a compile
  error beats a startup panic — the same rule the other seven follow.
- **Every spacing prop is physical** (owner's call, 2026-12-08: decide from what the author
  expects). `gap="8 16"` is CSS's `gap: 8px 16px` — rows first, then columns — in a `<row>` as much
  as in a `<col>`, and `p="10 20"` reads the same way one prop over. `justify`/`items` stay
  flow-relative, because those are `justify-content`/`align-items` and the mental model transfers;
  a *spacing* number that means something different depending on the container does not. The
  flow-relative reading survives in one place, `Gap::along(direction)`, which is what the layout
  passes ask.
- **No grammar gains a second meaning for a prop.** `axis` is a scroll axis; `dsl/axis.rs`'s
  `@hovered` vocabulary is a different concept that happens to share a word, and it keeps its own
  name.
