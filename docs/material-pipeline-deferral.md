# The deferred present — how a material compile stays off the frame

A material's first use used to stall the frame that drew it: `create_render_pipeline`
costs ~13 ms per composition signature in this harness (11–13 ms marginal, linear in
signatures), against a 16.6 ms frame budget. The composition is not the cost (15 µs for
one pass, 82 µs for six), the draw is not the cost, and the disk pipeline cache only takes
~40 % off a cold one. The compile has to happen somewhere else, and the only somewhere else
is another thread.

## Why no second scene

The obvious shape — compile frame N+1's materials while frame N is on screen — needs frame
N+1's scene early, i.e. two scenes and one vsync of input latency on *every* frame. That
price is not owed.

`app/runner/frame_flow.rs::present_one` already knows how to present nothing: a frame whose
passes panicked skips its present, because the canvas is persistent and still holds the
previous frame. A frame whose materials are not resident uses the same door. The canvas
keeps the pixels the display already shows, the compile lands meanwhile, and the changed UI
appears one vsync later.

Latency is unchanged, which is the part worth stating: a 13 ms compile inside a 16.6 ms
budget misses the vsync anyway, so a stalled frame's pixels also land at the next vsync. The
deferral pays what the stall already paid and keeps the rest of the app at cadence. Above
60 Hz the stall cannot be paid at all (13 ms > 8.3 ms) and the deferral is the only option
left.

## Where the discovery happens

At the miss, not by walking the scene. Enumerating a scene's materials means reproducing the
batch planner's walk to reach the `(paint, phase, group, fusion)` tuples a draw needs — a
second copy of the frame's planning, kept in step by hand. The miss is already known exactly
where it happens, with the composed WGSL and every flag in hand.

```
MaterialPipelineCache::get_or_create(spec) -> Option<Rc<MaterialPipelineEntry>>
```

- `Some(entry)` — resident, or just landed and stitched (see below).
- `None` — the pipeline is in flight. The draw returns early; the cache has set `deferred`.

On a miss the cache composes (µs), hands a `Request` to one compile thread and records the
signature in an in-flight set, so a second frame cannot enqueue the same signature twice.

## Two halves with two owners

The pipeline and the bind group *layouts* are a pure function of the device and the composed
WGSL, so a thread with nothing but the device handle can build them:

```rust
compile_material(device, wgsl, uniform_size, target_format, needs_capture,
                 needs_accumulated, replace, cache) -> CompiledMaterial
```

The bind groups pin the renderer's ring buffers and are only correct on the thread that owns
them, so they are stitched in when a draw claims the result:

```rust
material_entry(device, geo_buf, uniform_buf, uniform_size, parts) -> MaterialPipelineEntry
```

That split is also why the `Rc` the cache hands out never crosses a thread, which was the
"jank-free delivery" obstacle the first plan named.

## The one new word in the backend vocabulary

```rust
pub enum PresentOutcome {
    Presented(PresentReport),
    Deferred,
}
```

`Deferred` is not a `BackendError`: errors are filed as incidents and shown in the console,
and a warm-up frame that kept the previous pixels is the system working. A backend answers it
when it painted nothing — here, when `encode_scene` dropped its command encoder **unsubmitted**
because a draw got `None`.

`present_one` answers it by calling `Engine::defer_present()`:

- the flag `present_deferred` is set for this frame (cleared at the next frame start, so it
  belongs to the frame that reported it);
- the **whole viewport** is re-banked as damage, not the frame's own rects: a backend that gave
  up mid-frame may already have painted part of its canvas, and the only region sure to cover
  what it touched is all of it. This is the trade the panic path already makes.

`drive_frame` folds `engine.present_deferred()` into `wants_redraw`, so the loop comes
straight back for the frame that is owed.

## What never defers

`may_defer` is `present_view.is_some()`. An offscreen render (`render_scene_offscreen`,
`render_scene_offscreen_counted`, the readback path, every engine test) has no previous frame
to leave on screen and its caller asked for pixels, so it compiles inline exactly as before
and its counters stay exact.

## Two things that bit

- **The compile thread is joined, not detached.** Detached, it holds an `Arc<Device>` and can
  outlive the device: the engine's lib tests went 109 green and then died with SIGSEGV at
  process exit. `Prewarm::drop` closes the channel and waits.
- **An effect request carries its own `replace`.** The material map is keyed by
  `signature ^ replace`; the effect map is keyed by signature alone, so the blend arm has to
  travel with the request rather than be inferred from the key.

## What a steady state looks like

After warmup no frame answers `Deferred`. During warmup, only frames whose scene uses a
signature that is neither resident nor in flight defer, and only once per signature per
process — later runs are covered by the disk pipeline cache. `frame_trace` emits
`encode.deferred` and `present.deferred` when it happens.
