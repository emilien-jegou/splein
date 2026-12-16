# riode-icons-hugeicons-macros

The `icon!` macro, the Hugeicons set it reads, and the nearest-name search an error prints. Use
[`riode-icons-hugeicons`](https://crates.io/crates/riode-icons-hugeicons) — `<Icon i="minus-sign" />`
is what a view writes; this crate is the machinery behind that spelling, and nothing here is meant to
be called directly except by the component above it.

## Why the set lives here

Expanding a proc macro is the only time a file can be read and still be part of the build. So the 4 497
icons sit beside the macro that reads them, and the runtime crate carries no markup it has no way to
look at. The expansion bakes the document into the call site (`&'static str`), which is why there is
nothing to load at startup — and why refreshing a file has to be an input of the build: `build.rs`
declares the directory, so replacing an icon recompiles this crate and every crate that named a mark.
`proc_macro::tracked::path` states the same per file, and cargo does not honour it yet.

## The three pieces

| Module | What it is |
| :-- | :-- |
| `lib.rs` | `icon!`: parse the literal, resolve it, read the file, rewrite the ink, emit the markup. |
| `catalog.rs` | the directory as a catalog — sorted names, the file a name means, and the sentence a miss deserves. |
| `lookup.rs` | the nearest-name search behind that sentence: four names at most, and silence below the floor. |

A generated `match` over 4 497 names would be a table to regenerate and a second source of truth beside
the assets, so the catalog is one `read_dir` per expansion instead: add a file and its name exists.

The one rewrite a document gets is its own ink — `#141B34` becomes `currentColor`, the value Hugeicons'
component data states for the same icon. Every coordinate, command, width and join is the vendor's.

## Tests

`lookup_tests.rs` holds the rule's cases, including the ones that must find nothing (`trash`,
`zzzzqqqq`), the refusal message a miss prints, the completeness gate over the shipped directory, and
the page the crate above documents itself with: every `i="…"` in that README has to resolve, and the
count it states has to be the count of files.

Icons: MIT (© 2025 Hugeicons), in `assets/`. Crate: OSL-3.0.
