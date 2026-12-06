# riode-grammar-macros

`riode_grammar!` — declare a keyword grammar once, get the build-time dispatch macro a prop bundle
names and the `parse_<name>` function a `&str` reader calls. One table, two doors, no second parser.

```rust
riode_grammar! {
    /// The accent words a card accepts.
    pub accent: Accent {
        "coral" => Accent::Coral,
        "teal" => Accent::Teal,
    }
}
```

The kit carries the no-parser case: a word table. A grammar with a shape — several words, an order,
an optional tail — needs a parser a proc macro can call, which is `riode-grammar`'s modules plus a
renderer (`roadmap/dsl.md`, `riode-macro-grammar`).
