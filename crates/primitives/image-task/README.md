# riode-primitives-image-task

The one task spec the `<img>` macro registers and the runtime processor bakes.

Both halves of the asset pipeline need the same struct and the same `KIND`
string: `riode-primitives-macros` postcards an `ImageTask` into the bake journal
while `rustc` expands a view, and `riode-primitives` decodes that payload while
baking. They cannot depend on each other — the macro crate is a build-time
dependency of the runtime crate — so the spec lives here, in the one crate both
can reach. It sits inside `riode-primitives/` because that is whose task it is;
Maio learns its shape only through the `TaskProcessor` the runtime registers.

Licensed under OSL-3.0.
