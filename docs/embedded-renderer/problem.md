# The problem: per-process renderer cost

## What prompted this

A minimum riode application sits at roughly **152 MB RSS**. A compositor that
adds a titlebar, a dock, and a few widgets multiplies that figure by the number
of components, because each component is a process that brought its own copy of
everything. The question: can riode stop paying for a renderer per component
without giving up independent process lifetimes?

## What is actually per-process

From reading the crates, a standalone riode process pays for:

| Cost | Where | Shared? |
|---|---|---|
| wgpu `Device`/`Queue` + driver heaps | `crates/engines/riode-engine-wgpu/src/renderer/init.rs` | No — one device per process |
| Swapchain + window-sized intermediate textures, scroll scratch | renderer init / scene pass | No — per surface |
| Dynamically compiled material/effect pipelines (~65 KB WGSL total, compiled at startup) | `crates/engines/riode-engine-wgpu/src/renderer/`, `crates/core/riode-primitives/src/primitives/*` | No — compiled per process |
| Glyph atlas + raster cache | engine | No |
| Image cache (RGBA8 `Arc<Vec<u8>>` uploads, see `scene/image.rs`) | engine | No |
| Embedded default font `inter-var.ttf` (879 KB) | `crates/core/riode-elements/src/text/` | *Already shareable* — file-backed clean pages are shared by the kernel |
| Scene graph, layout, shaping caches, app logic | core + app | No, and rightly so |

Two observations that matter for everything downstream:

- The **display list is already transport-shaped.** `scene::SceneChunk` is a
  bounded, chunk-local command stream with `abs_origin` and `placement` hoisted
  out, a memoized `content_hash`, and a single lowering walk
  (`scene::sink::lower_chunk`). It is a naturally serializable, replayable
  scene representation.
- The **presentation seam already exists.** `app::runner::backend::{Backend,
  Present}` abstracts "paint this scene into this surface", and the Wayland SHM
  backend proves a non-local, CPU-side sink is viable.

So the architecture is unusually close to supporting a shared renderer. The
work is not "invent a display list"; it is "make the ownership and identity
semantics of the existing one process-independent."

## Why RSS is the wrong number

RSS counts shared pages once per process. Two processes mapping the same
file-backed font, the same shared library, or (later) the same `memfd` each
report those pages in their RSS, so summing RSS across processes
**double-counts** every shared page and makes any sharing proposal look worse
than it is.

Use:

- **PSS** (proportional set size): shared pages divided among mappers. Summing PSS
  across processes approximates true physical use. This is the headline number.
- **USS** (unique set size): private pages only. This is what a process costs
  regardless of sharing, and therefore is an upper bound on what embedded/hosted
  execution can eliminate — **not the eliminable amount itself**. USS also
  contains the app's own state (`A`), which must stay per-app, and private clean
  pages that may be shared with the page cache. Measured on a minimal app, ~112 MB
  USS breaks down into ~86 MB private clean and ~25 MB private dirty; the
  removable renderer share is ~80 MB, not the whole USS. See
  [estimates.md](estimates.md).

The existing benchmark reports `process_memory.*` from `VmRSS`
(`crates/riode-bench/src/recorder.rs::process_rss_bytes`); phase 1 added a PSS/USS
reader and measured the split. See [plan.md](plan.md) phase 1 and
[estimates.md](estimates.md).

## The question this document set answers

Not "can we share a renderer" — yes. Not "how much memory will we save" — that
needs measurement. The real question is:

> **Which execution model, and which boundary, lets riode share rendering
> infrastructure without compromising process independence, and what is the
> smallest amount of work that keeps every remaining option open?**
