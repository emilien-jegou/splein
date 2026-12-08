# Primitive extension example

This crate adds `<hello>` as a leaf `Primitive`, not as a `#[component]`.

- `hello.rs` defines its `HelloShape`, builder, `build()` entry point, and the
  only two public element properties: `name` and `birth_date`. `LeafElement`
  generates the shared leaf builder plumbing and per-property const parser
  entry points.
- `view.rs` uses the globally exported `view!` directly:
  `<hello name="John" birth-date="00-00-1990" />`.

For custom lowercase tags, string literals go through the generated associated
const parser before the builder setter. Other Rust expressions pass through to
the setter, which accepts numeric ages and reactive string signals.

Accepted static strings are `Nyo`, `MM-DD-YYYY`, and `00-00-YYYY`. They are
validated in a const context; date-of-birth ages are calculated when the
element is constructed. Numeric integral ages such as `28` and `28.0` are also
accepted. A `Signal` containing a string date is parsed again as it changes;
invalid dynamic values display that the age is unavailable.

The example no longer needs its own proc-macro crate.

Run from the repository root with:

```sh
cargo run --manifest-path examples/primitive/Cargo.toml
```
