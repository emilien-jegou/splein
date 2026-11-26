# The runtime contract: today and what it must become

> Verify against the code before implementing. This is the target shape, not a
> description of a seam that fully exists.

## What exists today

Three seams matter, and two of them are nearly the contract already.

### 1. Scene submission: `SceneChunk` / `SceneSink`

- `core/src/scene/chunk.rs` — `SceneChunk` is chunk-local, with `abs_origin` and
  `placement` hoisted so transform-only motion reuses lowered content. It
  carries a memoized `content_hash`.
- `core/src/scene/command.rs` — the `SceneCommand` vocabulary: `PushTransform`,
  `PushClip`, `BeginLayer`/`EndLayer`, `DrawImage`, `DrawSurface`, `DrawGlyphs`.
  Commands reference content through `Arc`: `ImageSource` (`Arc<Vec<u8>>`),
  `GlyphRun` (`Arc<GlyphRun>` → `FontRef` → `Arc<FontData>` bytes + coords),
  `LayerPaint` (surface chains).
- `core/src/scene/sink.rs` — `lower_chunk` is the *single* walk that turns a
  chunk into sink calls. Clip/layer state lives only in transitions, and the
  chunk base is `translate(abs_origin) * placement` (`chunk_base`).

Consequences for a remote boundary:

- The command stream is already replayable and placement-independent — good, this
  is a display list built like a wire format.
- Clips and layers are *transition-shaped* (`PushClip`/`PopClip`,
  `BeginLayer`/`EndLayer`) rather than absolute per command. A hosted renderer
  replaying chunks out of their original order must keep the same stack walk
  (`lower_chunk`), which it can, as long as every chunk arrives with its
  `inherited_clips` and base. **Flattening to absolute per-command state is an
  option, not a requirement**; measure before paying for it.
- Every content payload is an `Arc`: image bytes, font bytes, glyph runs, surface
  paints. This is exactly where process-local identity (`content_hash`) has to be
  replaced by `ResourceId`/`ContentHash` (see decisions D4).

### 2. Presentation: `Backend` / `Present`

- `core/src/app/runner/backend.rs` — the `Backend` trait and `Present` frame
  inputs (`frame_index`, `scene`, `damage`, `surface`, `damage_resolver`,
  `post_process`) are the existing "paint this into that" seam.
- `platforms/riode-platform-wayland/src/backend.rs` — a CPU/SHM backend with
  damage tiles, proving the seam admits a non-GPU-local implementation.

### 3. Version handshake: `hot_reload/abi.rs` + `contract.rs`

- FNV-1a derived ABI fingerprint, runtime sentinel address check, typed entry
  point resolution with typed errors. Reuse this pattern verbatim for the
  protocol handshake (`version`, `fingerprint`, `sentinel`), including refusal on
  drift.

## What must become true

A `Runtime` boundary **above** the renderer, expressed in semantic operations
only:

```text
trait Runtime {
    fn create_surface(&self, descriptor: SurfaceDescriptor) -> Result<SurfaceId>;
    fn submit(&self, transaction: SceneTransaction) -> Result<()>;
    fn register_resource(&self, resource: ResourceDescriptor) -> Result<ResourceId>;
    fn release_resource(&self, id: ResourceId);
}
```

This is illustrative, not final API. Constraints it must satisfy:

1. **No process-local GPU types.** A `Standalone` implementation may use borrowed
   data and `Arc`s; a `Hosted` implementation translates the same semantics to a
   protocol. Neither may leak its representation into the trait.
2. **Resources are registered, then referenced by id.** A `SceneTransaction` may
   not carry `Arc<Vec<u8>>` while `Hosted` exists; it carries identities that the
   runtime resolves. `Standalone` resolves them from an in-process registry with
   zero serialization.
3. **Lifetime is explicit.** The runtime owns resource lifetime once registered.
   A client disconnect drops its resources. A transaction referencing a released
   resource is a typed error, not a panic or a dangling read.
4. **Submission is asynchronous.** `submit` queues a transaction against a
   surface. Presentation cadence belongs to the runtime, never to the client.
5. **Back-pressure is a policy, not an error.** Per-surface queue limits and a
   documented drop/coalesce rule. A client that submits faster than the runtime
   presents must coalesce, not stall or grow without bound.
6. **Authorization is per session.** Every `ResourceId` and `SurfaceId` in a
   transaction is resolved against the submitting session. A foreign or stale id
   is a typed error; `DrawSurface` is a cross-client read and is checked like any
   other reference. Ids are unguessable *and* checked; neither is sufficient
   alone.
7. **Quotas are per client, not per process.** CPU resource bytes, GPU bytes,
   resource/surface/layer counts, transaction size and rate, shader compiles, and
   queue depth are bounded per session. Exceeding a bound is a typed error or a
   documented eviction, never a panic, an unbounded allocation, or a stalled
   frame loop.

The trust model behind those two rules — which components may run where, what
the renderer must authorize, and how untrusted code is confined — is in
[security.md](security.md). The contract carries *capabilities*; a component's
manifest says which ones it may request.

## What the contract deliberately does *not* cover

- **GPU resource creation.** `ImageSource`/`FontData` cross as CPU bytes; the
  runtime uploads them. External GPU buffers (decoded video) are out of scope
  until external import is scheduled (plan phase 8).
- **Input.** Routing, focus, and coordinate mapping are runtime-side concerns with
  their own contract; they are not part of scene submission but are per-surface
  state the runtime must own.
- **Composition ordering across surfaces.** Whether surfaces are flat or
  tree-structured is a runtime policy decision (popups, children, stacking). It
  is not expressible by a single `SceneChunk`, and it must be decided before
  `Hosted` is implemented.
- **Confidentiality of the scene stream.** A transaction is visible to the
  runtime and to anything that can read the transport. Encrypting or authenticating
  the transport is a separate concern from authorizing the operations; see
  [security.md](security.md).

## Interfaces to keep stable

| Concept | Current location | Contract role |
|---|---|---|
| Command vocabulary | `scene::command::SceneCommand` | Content of a scene transaction |
| Chunk framing | `scene::chunk::SceneChunk` | Transaction unit |
| Lowering walk | `scene::sink::lower_chunk` | Shared replay semantics |
| Frame inputs | `app::runner::backend::Present` | What "present" means |
| Handshake | `hot_reload::abi` / `contract` | Protocol identity and refusal |
| Semantic markers | `runtime::semantic_markers` | Benchmark-side remote-driving of scenes (hosted renderer smoke tests) |
