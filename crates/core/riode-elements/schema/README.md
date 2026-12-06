# riode-elements-schema

The `<g>` property table: one row per attribute a container accepts, with its category flags and
its setter.

It is its own crate because both sides need it and neither can host it: `view!` is a proc-macro
crate (`riode-elements-macros`), and a proc-macro crate cannot be a dependency of the runtime crate
that would otherwise own the table. The table names no type of either consumer, so it links into
both without a cycle — the same arrangement `riode-elements-tasks` uses for asset task specs.

What it answers: is this attribute a builtin, does it take a string grammar, may it be written
conditionally, does it state a flow or a viewport mode, does it name the axis, and what setter does
it lower to.
