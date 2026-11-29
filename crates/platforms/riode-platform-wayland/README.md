# riode-platform-wayland

Wayland layer-shell overlay presentation backend for the riode UI engine.

Licensed under OSL-3.0.

**Status: ported.** The crate compiles clean (`cargo check`, zero errors, zero warnings) and
presents through the engine's swapchain. It is still excluded from the workspace — that is a
deliberate scoping decision, not a build failure; see *Why it is excluded* below.

## Shape of the port

One layer surface, one engine, one backend. A frame is `frame_flow::present_one` into
`WaylandBackend`, and the compositor gets it through the swapchain.

| File | Code lines | Responsibility |
| --- | --- | --- |
| `src/surface_target.rs` | 31 | The whole platform-specific surface story: `wl_surface` + `wl_display` → `wgpu::SurfaceTarget`. |
| `src/backend.rs` | 77 | The `Backend` impl over the engine's `WgpuRenderer`. Holds no rasterizer, SHM pool or swizzle. |
| `src/host.rs` | 213 | Host policy: engine, hot reload, frame pacing, hint uploads, pointer bridge. |
| `src/handlers.rs` | 195 | The protocol handlers (`Dispatch`, `CompositorHandler`, `LayerShellHandler`, seat/pointer). |
| `src/runner.rs` | 202 | `overlay_run`: connection, globals, surface, GPU init, event loop. |
| `src/surface.rs` | 90 | Layer-surface creation (fullscreen overlay / bottom dock) and click-through toggling. |
| `src/item_hints.rs` | 65 | `riode-item-v1` client plumbing (stage channel, shape hint). |
| `src/background_effect.rs` | 54 | `ext-background-effect-v1` client plumbing (blur regions). |

The island model is gone from the port: `island_pool.rs` and `island_layers.rs` are deleted. They
existed because islands were separate SHM buffers attached as subsurfaces, and because a
per-island layer surface was the workaround for `ext-background-effect-v1` regions being dropped on
layer *subsurface* surfaces on Hyprland 0.56.2. Under wgpu the overlay is one swapchain.

## Where the glass channel stands

The wire is protocol v4 and carries **stages**, not materials: `set_stage` takes a complete WGSL
module (the client's own composed program), the module's uniform block, the `ElementGeo` lanes, the
parent snapshot's device rect and ratio, and which snapshot the module reads. The plugin compiles
each module and binds what it declares, so the compositor needs no theory of glass — or of blur, or
of shadow — and this crate interprets nothing it forwards.

Today this crate uploads:

- the **blur region** (`ext-background-effect-v1`), live and correct;
- the **shape hint** (`set_shape`), live and correct.

It also uploads the **stage stack**, when the app declared one: `OverlayConfig::backdrop` is a
`LayerPaint`, `src/stage.rs` composes it with the engine's own composer (`compose_group`,
`write_group_uniforms`, `ElementGeoFrame::lanes`) into one stage per fusion group, and
`upload_surface_hints` sends the whole stack on each configure. `None` — a plain overlay — keeps the
compositor's fallback, and the plugin keeps its Gaussian.

Only the paint's **composite** chain rides the wire. Its surface phase is this surface's own content,
which the compositor already has; what it cannot know is the effect over the backdrop. Two
conventions follow, and they are the plugin's binding contract: `content` is the previous stage's
output (transparent for the first), and `backdrop` is the parent snapshot, blurred at the widest
sigma any pass in that stage asks for.

The retired material requests are accepted and ignored, and `set_effect`'s `EffectCtx` ABI is
superseded rather than removed, for the same reason: a protocol version may only add.

## The surface target, which is the only unsafe seam

`WgpuContext::init_with_target` takes any `wgpu::SurfaceTarget`, so the host turns its `wl_surface`
into one and hands the resulting renderer to `WaylandBackend::new`. Four things the compiler
settled, worth keeping because each one is a trap:

- The `wayland-client` **`system` backend is required, not preferred**: wgpu builds a swapchain
  from the C `wl_surface`/`wl_display` pointers, and only that backend exposes them
  (`ObjectId::as_ptr`). The pure-Rust backend has no `as_ptr` at all, so this is a compile error,
  not a silent misbehaviour.
- `HasWindowHandle`/`HasDisplayHandle` are **safe** traits in `raw-window-handle` 0.6 — only the
  constructors are unsafe — so the impls are plain, and the `SAFETY` note belongs on the function.
- The traits are not implemented for `RawWindowHandle`/`RawDisplayHandle`, so a newtype over the
  pair is needed rather than a cast, and wgpu boxes its handle as
  `dyn DisplayAndWindowHandle + Send + Sync`: the newtype needs both, which a raw pointer is
  neither of. The borrow is what makes it sound.
- `wgpu::rwh` is a **partial** re-export with no wayland module; the crate depends on
  `raw-window-handle` 0.6 directly, the same line wgpu resolved, so the traits are one trait.

## What the port loses, on purpose

`damage_buffer` advertising. A wgpu surface texture has no damage region, so a swapchain-presented
overlay cannot tell the compositor which pixels changed — it repaints the whole surface. That is
the cost of moving off SHM, and it is why the tiling rule lives in `riode-core::render` rather than
here: it stays available to a future presenter that does own its pixels (Android's
`Surface.setDamageRect`, DXGI dirty rects), without keeping a CPU rasterizer alive to use it today.

## Why it is excluded

The crate is excluded from the root workspace (`Cargo.toml`, `exclude`) because it pins its own
`smithay-client-toolkit` 0.18 / `wayland-client` 0.31 pair and needs the `system` backend feature,
and because nothing in the live tree consumes it: the desktop and dock apps that did are in
`keep_dont_delete/`. Un-parking it is a decision about those apps, not about this crate.

Its protocol-only files (`item_hints.rs`, `background_effect.rs`) are the part worth keeping in sync
with the plugin: `protocols/riode-item-v1.xml` is byte-identical to
`plugins/hyprland-plugin-riode/protocols/riode-item-v1.xml`.

## Verifying

```bash
# Own lockfile and own target dir: it is excluded from the workspace.
CARGO_TARGET_DIR=/tmp/riode-check-wayland direnv exec . \
  env CARGO_HOME=$HOME/.cargo \
  cargo check --manifest-path crates/platforms/riode-platform-wayland/Cargo.toml
```

`cargo lint` does not see this crate (it is excluded), so the check above plus a clean warning list
is the gate. Run it with `CARGO_HOME` pinned to the developer's home — see the root `AGENTS.md`.
