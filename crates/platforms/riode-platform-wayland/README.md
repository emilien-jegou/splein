# riode-platform-wayland

Wayland layer-shell overlay presentation backend for the riode UI engine.

Licensed under OSL-3.0.

**Status: a workspace member.** The crate compiles, its 19 unit probes and 2 protocol probes pass,
and `cargo lint` — which could not see it while it was excluded — now holds it to the same rules as
every other crate: the 250-code-line budget, the responsibility headers, the Clippy ratchet.

That last part is what the exclusion cost. In the six weeks this crate sat outside the workspace its
README came to name a file that no longer exists (`surface_target.rs` is `foreign_surface.rs`) and to
omit six that do, because nothing read it.

## Shape of the port

One layer surface, one engine, one backend. A frame is `frame_flow::present_one` into
`WaylandBackend`, and the compositor gets it through the swapchain.

| File | Lines | Responsibility |
| --- | --: | --- |
| `lib.rs` | 45 | The allow-list an embedder names: the boot, the surface factories, the protocol glue. |
| `runner.rs` | 392 | `overlay_run`: connection, globals, surface, GPU init, hot reload, the loop. |
| `host.rs` | 391 | Host policy: the protocol objects, one session per output, hot reload, hint uploads. |
| `handlers.rs` | 380 | The protocol handlers (`Dispatch`, `CompositorHandler`, `LayerShellHandler`, seat, pointer). |
| `session.rs` | 249 | One presented surface: its layer, its engine, its swapchain and its frame pace. |
| `stage.rs` | 193 | `ComposedStage`: one paint composed into the stages the compositor draws. |
| `item_hints.rs` | 178 | `riode-item-v1` client plumbing (stage channel, shape hint). |
| `surface.rs` | 144 | Layer-surface creation — fullscreen overlay, bottom dock (`BottomSpec`) — and click-through. |
| `backend.rs` | 135 | The `Backend` impl over the engine's `WgpuRenderer`. Holds no rasterizer, SHM pool or swizzle. |
| `open.rs` | 120 | Opens one monitor's surface: its layer, swapchain, engine and glass objects. |
| `poll.rs` | 106 | What one wait on the compositor's descriptor decided, and what the loop owes each answer. |
| `background_effect.rs` | 91 | `ext-background-effect-v1` client plumbing (blur regions). |
| `px.rs` | 91 | The two conversions a protocol call needs and Rust will not do silently. |
| `foreign_surface.rs` | 84 | Turns a caller-owned `wl_surface` into the handle pair the engine takes. |
| `drag_out.rs` | 81 | Carrying a drag out of a layer surface: the `wl_data_source`, and the drag in flight. |
| `drag_out_tests.rs` | 61 | Proof that a drag's payload reaches the receiver's pipe. |
| `reload.rs` | 58 | The hot-reload image as an engine root: the placeholder, the factory, adoption. |
| `tests/protocol_sync.rs` | 59 | Guards the scanned protocol against the copy the plugin ships. |

The island model is gone from the port: `island_pool.rs` and `island_layers.rs` are deleted. They
existed because islands were separate SHM buffers attached as subsurfaces, and because a per-island
layer surface was the workaround for `ext-background-effect-v1` regions being dropped on layer
*subsurface* surfaces on Hyprland 0.56.2. Under wgpu the overlay is one swapchain.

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

## Why it was excluded, and why it is not any more

It was parked because it pinned its own `smithay-client-toolkit` 0.18 / `wayland-client` 0.31 pair
with the `system` feature, and because the apps that consumed it had moved to `keep_dont_delete/`.

Both halves are answered now. The pins are in the root manifest's `[workspace.dependencies]` and the
crate inherits them; the `Cargo.lock` it used to write for itself is deleted.

Being a member cost the graph **two** crates, and it is worth stating rather than rounding to zero:
`smithay-client-toolkit` and `wayland-client` were already resolved through `winit`, but this crate's
feature set also pulls `xkbcommon` 0.7 — the keyboard keymap binding, which nothing else in the
workspace used — and a second `memmap2` at 0.8 beside the 0.9 the font stack takes.

What is **still open** (`roadmap/platforms.md`, p1) is the other half of the port: the host is not yet
written over core's `Host` / `HostLoop` / `Surface` seam, so it still boots through `overlay_run` and
still depends on `riode-devkit`, where the seam's version of the same host would link `riode-core` and
`riode-engine-wgpu` and let core own the loop, the pacing and the hot-reload supervisor.

Its protocol-only files (`item_hints.rs`, `background_effect.rs`) are the part worth keeping in sync
with the plugin: `protocols/riode-item-v1.xml` is byte-identical to
`plugins/hyprland-plugin-riode/protocols/riode-item-v1.xml`, and `tests/protocol_sync.rs` fails when
it is not.

## Verifying

```bash
# A workspace member: the ordinary commands, from the root. Run them through `direnv exec .` with
# `CARGO_HOME` pinned to the developer's home — see the root `AGENTS.md`.
cargo check -p riode-platform-wayland
cargo test  -p riode-platform-wayland     # 19 unit probes + 2 protocol probes
cargo lint                                # the commit gate, which now sees this crate
```
