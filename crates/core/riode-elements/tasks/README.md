# riode-elements-tasks

The task specs the element macros register and the runtime processors decode.

Both halves of the asset pipeline need the same struct and the same `KIND`
string: `riode-elements-macros` builds a payload while `rustc` expands a view,
and `riode-elements` decodes it while baking. They cannot depend on each other —
the macros crate is a build-time dependency of the runtime crate — so the spec
lives here, in the one crate both can reach.

Licensed under OSL-3.0.
