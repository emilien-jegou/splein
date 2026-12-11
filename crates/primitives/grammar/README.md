# riode-primitives-grammar

The spelling families the paint vocabulary owns: `paint`, `shadow`, `stroke`,
`mask`, `filter`, `drag`.

A `view!` literal is checked while compiling, and the same value is reachable
from Rust through a `FromStr` twin. One parser serves both, and it lives here
because the crate that *resolves* these families is `riode-primitives`: adding
a `hue-rotate` word to `filter` is then an edit to the filter's own crate, not
to a rung that only reads it.

```
riode-grammar            the kit: text, colour, error, transition, timeline, namespace
   └── riode-primitives-grammar   paint, shadow, stroke, mask, filter, drag
          ├── riode-primitives            renders a Spec as a value (FromStr twins)
          └── riode-elements-macros       renders a Spec as tokens (fill="…", mask="…")
```

Each parser returns `Result<Spec, Error>`, where the error carries the byte
offset it stopped at. The macro crate turns that into a span error naming the
literal; the runtime twin logs it and degrades. Diagnostics belong to the
caller, so nothing here panics or formats prose nobody reads.
