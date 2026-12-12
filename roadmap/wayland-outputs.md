# wayland-outputs.md — one surface per monitor

The layer-shell backend used to bind **one** surface, on `output_state.outputs().next()`, so an
overlay appeared on whichever monitor the compositor listed first and nowhere else.

The shape it took is a **session per output**: one layer surface, one engine, one swapchain, one frame
pace, one set of glass hints — owned together in `SurfaceSession`, keyed by the surface the protocol
events name (`wl_surface.id()`), and routed by that key. Everything in the crate already took the
output as an argument; what was single-valued was the *host*, not the surface.

Two facts decided the design and still constrain what comes next:

- **Events arrive per surface.** `configure` hands a `&LayerSurface`, `frame` a `&WlSurface`, the
  pointer a `&WlSurface` and a position local to it. One host owning N sessions has to look up by
  that surface, so the map's key is the proxy id: hashable, unique, and never reused while the object
  lives. A session's pointer coordinates are therefore already in its own engine's space.
- **Layout state cannot be shared.** A surface is laid out for its own viewport, so each session owns
  its engine and its reactive runtime; hot reload swaps the root into all of them. What is shared is
  exactly the app: connection, protocol states, config, supervisor.

What the parked gate proves is that the crate compiles (`./scripts/check-parked.sh`, `--all-targets`).
What nobody has seen is two compositors' worth of screens: the visual verdict is the owner's.

## p2

- [ ] 🧱 **One device per surface** — every surface builds its own `WgpuContext`, so three monitors
      hold three adapters, three devices, three pipeline caches and three glyph atlases for one font.
      Correct, and the reason three screens cost three devices. The cheap half is naming the cost in
      the boot log; the real half is splitting `WgpuContext` into "the device" and "the surface it
      presents into", so N swapchains share one device.
  - Why: an overlay on a four-monitor desktop holds four glyph atlases to draw one font.
  - Where: `crates/engines/riode-engine-wgpu/src/context.rs` for the split; `open.rs` for the caller.
  - Gate: resident memory measured with one surface and with three, on the same tree.
  - Needs: the split is an engine change of its own; not while the per-output host is new.

- [ ] 🧱 **An output chosen by name** — `OutputPolicy` says every output or the first. A shell that
      pins a bar to `DP-1`, or to whichever output sits at `(0, 0)`, cannot say so. `OutputState::info`
      already reports `name` and `logical_position`, and the surface-open path already logs the name.
  - Why: "the primary monitor" is a real request, and the names are in the protocol the host already
    reads.
  - Where: `runner.rs` (`OutputPolicy`), `host.rs` (`wants_surface`).
  - Gate: two outputs, a policy naming one, one surface opened.
  - Needs: a decision on what "primary" means — the compositor does not say, so it is the output at
    `(0, 0)` or a connector name the app spells.
