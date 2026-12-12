# maio-macro-support

Expansion-time half of the `maio` macro layer, as a plain library so both a
derive crate and any consumer's own proc-macro crate can call it.

A proc-macro crate cannot export anything but macros, which is why the logic
lives here and `maio-macros` is a three-line facade. Everything in this crate
is pure: it resolves paths, reads and hashes source bytes, applies the single
dimension policy, and appends a task to `.maiodb`. It emits no diagnostics and
touches no `proc_macro` API, so a caller owns spans, warnings and build
dependency tracking.

```rust
use maio_macro_support::{fit_within, read_asset, register_task, resolve_asset};

let path = resolve_asset("assets/logo.svg")?;
let asset = read_asset(path)?;
let (w, h) = fit_within((orig_w, orig_h), (None, None));
let registration = register_task(&asset, &ImageTask { width: w, height: h }, span)?;
```

Licensed under Apache-2.0.
