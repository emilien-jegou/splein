# riode-platform-wayland

Wayland layer-shell overlay presentation backend for the riode UI engine.

Licensed under OSL-3.0.

**Status: mid-port.** The crate is excluded from the workspace (see the root `Cargo.toml`) because it
does not build yet. This file is the map of what is left, so the port does not have to be
rediscovered from the compiler each time.

## Why it does not build

**Measured, `--message-format=short`, 23 errors as of this note (was 32).** `backend.rs` is
ported and reports none: it presents through the engine's `WgpuRenderer::render_frame`, which is now
`pub` for exactly this reason, and holds no rasterizer, SHM pool or swizzle of its own. The protocol group is
gone: `ext::background_effect` is what `wayland-protocols` provides from 0.32 on, and the crate pins
`wayland-protocols = "0.32"` while `smithay-client-toolkit` stays at 0.18 (which pulls 0.31 for
itself — two versions coexist deliberately; they never exchange a protocol type). Nothing else in the
crate changed for that. Bumping `smithay-client-toolkit` to 0.21 instead was tried and **rejected on
measurement**: it fixes `CompositorHandler::surface_enter`/`surface_leave` (2 errors) and breaks the
six `delegate_*` imports, for 42 errors net — so the version question is settled until the port is
done, and the two trait methods stay errors for now.

What is left is the port proper, and it is a rewrite rather than a re-plumb:

| Group | Errors | What it is |
| --- | --- | --- |
| `riode_shared::tiny_skia` / `internal::{group,text}` | 3 | The CPU rasterizer and its text host, all of what is left in `runner.rs` — `backend.rs` and `surface_target.rs` are done. |
| `scene::Island`, `extract_islands` | 9 | The island model the runner drives. `island_pool.rs` / `island_layers.rs` exist for it, and the island question below decides whether they survive at all. |
| `hot_reload::{DevLoop, DevLoopConfig, blocking_hot_build, host_sentinel_address, companion_set}` | 3 | The old dev loop. Today's lives in `riode::hot_reload` (`CargoRunner`, `DylibReloader`, `LoaderContract`) and `riode_shared::host::devkit_run` is the winit-shaped entry to copy. |
| `foundation::{Radius, effect::EffectStack, pack_glass_wire}`, `Engine::load_font` | 6 | Renamed or removed types; each needs its current equivalent found, not guessed. |
| `CompositorHandler::surface_enter`/`surface_leave` | 2 | Present in sctk 0.21, absent in 0.18. Reopen with the sctk bump that fixes the delegates. |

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

## The surface target, which is the only unsafe seam

`WgpuContext::init_with_target` takes any `wgpu::SurfaceTarget`, so the embedder turns its
`wl_surface` into one and hands the resulting renderer to `WaylandBackend::new`. Two facts about that,
both verified against the crates in the lockfile rather than guessed:

It is written and compiles (`src/surface_target.rs`, no errors). Four things the compiler settled,
worth keeping because each one is a trap:

- `HasWindowHandle`/`HasDisplayHandle` are **safe** traits in `raw-window-handle` 0.6 — only the
  constructors are unsafe — so the impls are plain, and the `SAFETY` note belongs on the function.
- The trait is not implemented for `RawWindowHandle`/`RawDisplayHandle`, so a newtype over the pair is
  needed rather than a cast, and wgpu boxes its handle as `dyn DisplayAndWindowHandle + Send + Sync`:
  the newtype needs both, which a raw pointer is neither of. The borrow is what makes it sound.
- `wgpu::rwh` is a **partial** re-export with no wayland module; the crate depends on
  `raw-window-handle` 0.6 directly, the same line wgpu resolved, so the traits are one trait.
- The handle types are `WaylandWindowHandle`/`WaylandDisplayHandle` at the crate root (`::new(NonNull)`),
  not a `::wayland` module, and only `window` takes the surface: the display goes in once.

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
