# riode-render-contract

The paint contract a rasterizer compiles: pass groups, their WGSL, the capture chain.

A paint is a chain of passes. Turning that chain into modules, uniform blocks, bind-group
layouts, draw counts and a capture pyramid is a decision about the chain's *shape* — which pass
needs a texture, where a group closes, how a group lands — and never about which paints exist.

The stages live in `riode-primitives` and each carries its own body
(`riode::foundation::Pass::body`), so this crate names no stage:

```text
riode-core ── riode-render-contract ── riode-engine-wgpu
      └──────── riode-primitives ──────────────┘
```

An engine depends on the contract; an application depends on the stage library. Replacing the
library is a dependency change, not a fork.
