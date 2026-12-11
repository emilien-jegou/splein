# riode-grammar

The text layer of Riode's build-time grammars: one parser per grammar, two consumers.

A `view!` attribute literal is checked while compiling, and the same value is
reachable from Rust through a `FromStr` twin. Those two paths used to be two
implementations — a token-emitting parser in `riode-elements-macros` and a
value parser in `riode-core` — and they drifted apart grammar by grammar.

This crate is the one implementation. It has no dependencies and names no value
type of either consumer, which is what lets both link it:

```
riode-grammar
   ├── riode-core             renders a Spec as a value (FromStr twins)
   └── riode-elements-macros  renders a Spec as tokens (transition!)
```

A `Spec` is the grammar's own record — `riode_grammar::transition::Spec`.
Neither consumer can own it: core's `Transition` is a signal adapter, and the
macro crate cannot see core at all.

Not every grammar is here. The kit (`text`, `colour`, `error`, `transition`,
`timeline`, `namespace`) is this crate's; a family whose value type belongs to
another crate lives there — `paint`, `shadow`, `stroke`, `mask`, `filter` and
`drag` are in `riode-primitives/grammar`, because the crate that resolves them
is the crate that should be able to grow them (`roadmap/crate.md`, C3).

Each parser returns `Result<Spec, Error>`, where the error carries the byte
offset it stopped at. The macro crate turns that into a span error naming the
literal; core's twins log it and degrade. Diagnostics belong to the caller, so
nothing here panics, allocates into a global, or formats prose nobody reads.
