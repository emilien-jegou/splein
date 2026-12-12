# maio-macros

The derive half of the `maio` macro layer.

```rust
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize, maio_macros::TaskSpec)]
#[task(kind = "image:rasterize", version = 1)]
pub struct ImageTask {
    pub width: u32,
    pub height: u32,
}
```

`kind` names the journal record and selects the processor; `version` is folded
into the asset identity, so bumping it invalidates exactly the artifacts this
task kind produced. `version` defaults to 1.

This crate is a facade: a proc-macro crate cannot export anything but macros,
so [`maio-macro-support`](../maio-macro-support) holds the logic and the
resolution, probing and registration functions a consumer's own proc macro
calls at expansion time.

The generated impl references `::maio_core::TaskSpec`, so the deriving crate
must depend on `maio-core` under that name.

Licensed under Apache-2.0.
