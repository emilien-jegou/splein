# The options and the cost model

## The four candidate execution models

Every model below shares some set of renderer resources. They differ in *where
the boundary is* and *what crosses it*.

| Model | Renderer lives in | UI code lives in | Boundary crossing |
|---|---|---|---|
| **Standalone** | the app's own process | same process | none |
| **Embedded native** | the host process (shell host) | same host process, as a native module | none (direct calls) |
| **Embedded sandboxed** | the host process | same host process, inside a WASM instance | guest/host calls |
| **Hosted (remote)** | a separate renderer host process | the app's process | async IPC |

Historically a fifth variant was floated — loading UI modules straight into
**the compositor** — and rejected; see [decisions.md](decisions.md#the-compositor-is-not-a-host).

## Vocabulary

- **`R`** — runtime/renderer: wgpu device, pipelines, glyph atlas, image cache,
  shaping cache, presentation machinery. The part that is wasteful to duplicate.
- **`A`** — application state: scene graph, layouts, logic, app-owned caches. Must
  never be shared; two apps that share state are not two apps.
- **`S`** — surface resources: swapchain/framebuffer, window-sized intermediate
  textures, scroll scratch. Per window, necessarily.
- **`E`** — sandbox overhead: engine structures plus per-instance linear memory.
  Zero for native, non-zero for WASM.

## The first-principles model

For `N` components:

```
Standalone:        M = N(R + A + S)
Embedded:          M = R + N(A + S)          # native: E = 0
Embedded sandboxed:M = R + N(A + S + E)
Hosted:            M = R + N(A + S + I)      # I = IPC/client runtime overhead
```

Two results fall out immediately and both matter:

1. **Sharing saves `(N-1) × R`.** That is the entire prize, and every model that
   centralizes the renderer captures it identically.
2. **Embedded native vs embedded sandboxed differ only by `N × E`.**
   Embedded native is the memory floor; the sandbox is a small, linear premium
   on top of it — a handful of MB per component, not a category change.

Hosted mode adds `I` per client, *and* cannot centralize the `A`-adjacent caches
(font shaping, icon caches, shared `Arc` scene fragments) that live in the
renderer's address space in the embedded case, because those would then have to
cross the boundary. This is why hosted is *not* a memory optimization over
embedded — see [analysis.md](analysis.md#what-remote-rendering-does-and-does-not-buy).

The model is a **memory** model only. Sharing `R` also concentrates risk: one
address space, one set of caches, one device queue. Which components may share
that space is a trust decision made by the tiers in
[security.md](security.md). Third-party code is not offered a tier that shares
it: it uses the hosted path, so it pays `I` and gets a real process boundary.
Embedded native is the floor for memory but not the default for untrusted code.

## What is genuinely not shareable

- **`S`** — window-sized textures cannot disappear. A hosted or embedded renderer
  still needs a framebuffer and scratch per surface. These are the irreducible
  cost of having a window.
- **`A`** — per-app state. Not a candidate for sharing, and not the problem.

So the maximum theoretical saving is bounded by `(N-1) × R`, never by the whole
`N × 152 MB`. How much of the 152 MB is `R` is the measurement that decides
everything past phase 3.

## Why the transport is secondary

`memfd`, Unix sockets, and shared-memory ring buffers all move the same
`SceneTransaction` payloads. None of them change `R`, `A`, or `S`. They change
**copy count, latency, and throughput** — i.e. how cheaply `I` is paid — and
therefore belong *behind* the runtime contract, not inside it. Shared memory is
a good optimization and a bad foundation.
