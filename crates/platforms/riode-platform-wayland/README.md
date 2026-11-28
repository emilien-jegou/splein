# riode-platform-wayland

Wayland layer-shell overlay presentation backend for the riode UI engine.

Licensed under OSL-3.0.

**Status: mid-port.** The crate is excluded from the workspace (see the root `Cargo.toml`) because it
does not build yet. This file is the map of what is left, so the port does not have to be
rediscovered from the compiler each time.

## Why it does not build

The backend was written against the CPU rasterizer: `TinySkiaRenderer`, `HeadlessRaster` and
`TextContext` from `riode_shared::tiny_skia` / `riode_shared::text`. That engine is gone from the
tree, so the presentation path and the runner reference an interface nothing implements.

A second problem was found and fixed: commit `059148bd` (an unrelated glass/rim change) deleted 122
lines across this crate — function signatures, import blocks, and 41 lines of
`protocols/riode-item-v1.xml` — which left six of eight files syntactically invalid. They are
restored from `059148bd^`; the only edit kept from after that commit is the move of the damage
tiling rule to `riode_core::render::damage`.

## Target

Present through `riode-engine-wgpu`, taking the engine from the shared runtime image
(`riode_shared::wgpu`) — never by depending on `riode-engine-wgpu` directly, which would link a
second copy of every engine type into the same process. `WgpuContext::init_with_target` exists for
this: it takes any `wgpu::SurfaceTarget`, so a host that owns a `wl_surface` can get a swapchain
without a `winit` window.

## What changes, file by file

| File | Lines | What it needs |
| --- | --- | --- |
| `src/surface.rs` | 79 | **Nothing.** Protocol only: layer-surface creation, empty input region, configure handling. It survives the port. |
| `src/item_hints.rs` | 189 | **Nothing.** Protocol only (`riode-item-v1` hints). |
| `src/background_effect.rs` | 80 | **Nothing.** Protocol only (`ext-background-effect-v1`), and the tiling it advertises already comes from `riode_core::render::damage_tiles`. |
| `src/backend.rs` | 168 | The `Backend` impl. Replace `TinySkiaRenderer` with `WgpuRenderer`; `present` becomes `render_frame(scene, background, damage)` and the swapchain acquire/present moves into the engine, so the SHM pool, the `bytemuck` swizzle loop and `damage_buffer` advertising all go. `PresentReport.raster` maps to the engine's `encode_submit_cpu_ns`, `present` to the remainder. |
| `src/island_pool.rs` | 244 | **The design decision of the port.** Islands are separate buffers today: each is rasterized into its own SHM slot and attached as a subsurface. Under wgpu the choices are one swapchain for the whole overlay (islands become draws, and the "separate buffer" trick is lost) or a swapchain per island (real per-island surfaces, and N acquire/present per frame). Nothing else in the crate depends on which. |
| `src/island_layers.rs` | 263 | Falls out of the decision above: one layer surface per island exists so the compositor can blur/round each island itself. If islands stay separate surfaces, this file survives almost untouched; if not, it is deleted. |
| `src/runner.rs` | 952 | The overlay host: registry/seat/output/shm state, hot-reload dev loop, frame-callback pacing, `HeadlessRaster` + `extract_islands`. Replaces `HeadlessRaster` with the wgpu renderer and drops the SHM globals the CPU path needed (`delegate_shm`, `Shm`, `SlotPool`). |
| `src/lib.rs` | 22 | Re-export surface; follows the above. |

## What the port loses, on purpose

`damage_buffer` advertising. A wgpu surface texture has no damage region, so a swapchain-presented
overlay cannot tell the compositor which pixels changed — it repaints the whole surface. That is the
cost of moving off SHM, and it is why `damage_tiles` now lives in `riode-core::render` rather than
here: the rule stays available to a future presenter that does own its pixels (Android's
`Surface.setDamageRect`, DXGI dirty rects), without keeping a CPU rasterizer alive to use it today.

## Verifying

```bash
# Own lockfile and own target dir: it is excluded from the workspace.
CARGO_TARGET_DIR=/tmp/riode-check-wayland direnv exec . \
  cargo check --manifest-path crates/platforms/riode-platform-wayland/Cargo.toml
```

`rustfmt --check` on each file is a cheap parse gate — it is what caught the six mangled files.
