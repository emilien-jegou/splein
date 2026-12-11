# riode-attribute-schema

The `<g>` property table: one row per attribute a container accepts, with its category flags and
its setter.

It is its own crate because both sides need it and neither can host it: `view!` is a proc-macro
crate (`riode-elements-macros`), and a proc-macro crate cannot be a dependency of the runtime crate
that would otherwise own the table. The table names no type of either consumer, so it links into
both without a cycle — the same arrangement `riode-elements-tasks` uses for asset task specs.

What it answers: is this attribute a builtin, does it take a string grammar, may it be written
conditionally, does it state a flow or a viewport mode, does it name the axis, and what setter does
it lower to.

Two of those answers are shapes rather than booleans, because the caller needs the shape:

- `group_grammar(name)` and `text_grammar(name)` answer with a `Grammar` (`Group`, `Sized`,
  `Text`), which carries the arity of the macro the literal lowers through. A size prop's `__prop!` takes the property's own name as well as its value, because one
  macro serves both axes; every other grammar takes just the literal. Stating that here is what lets
  the lowering pass stop asking by name and start matching on a shape.
- `size(name)` — the `w`/`h` vocabulary, which is not a table row because every tag speaks it,
  together with the conditional answer it owes.

A grammar change is therefore one edit, in this crate, and neither the macro crate nor a call-site
macro has to be told about it.
