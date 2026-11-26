# Decisions

These are the decisions this project adopts. Each one names what it rules out,
so a later reader can tell whether the reasoning still holds.

## D1 — Two shipping modes: Standalone and Hosted

**Adopted.** `Standalone` (the app owns its renderer) and `Hosted` (the app
registers with an external renderer over async IPC) are the two first-class
execution modes. They share one scene and resource contract.

**Rules out:** a third shipping mode built around embedding. Embedding survives
only as an *implementation* of the same contract.

**Because:** hosted delivers the memory saving with OS-level containment and
native CPU; standalone keeps simple apps and the no-host-required case alive with
no new machinery.

## D2 — Embedded is a backend, not a deployment mode

**Adopted.** Embedded native and embedded WASM implement the runtime contract
in-process. Neither ships as a deployment mode now.

**Rules out:** building a WASM runtime, or a native component loader, before a
component exists that needs it.

**Because:** embedded solves neither a memory problem (it is only `N × E` better
than hosted, and hosted is already the floor for containment) nor a
containment problem that processes do not already solve. Its remaining value —
lowest memory for trusted, latency-critical chrome (decorations) — is real but
narrow and can be served by the same contract later.

## D3 — The runtime contract is process-independent from day one

**Adopted.** `Standalone` uses the contract through direct calls with borrowed
data and `Arc`s. `Hosted` translates the *same semantic operations* to a
protocol. No operation in the contract may require a process-local GPU object.

**Rules out:** implementing either mode against a wgpu type, a raw texture
handle, or any process-local pointer that the other mode cannot express.

**Because:** this is the difference between "add IPC later" and "rewrite for
IPC later". It costs one seam now.

## D4 — Two-level resource identity

**Adopted.**

- **`ResourceId`** — cheap, session-local handle used for subsequent operations.
- **`ContentHash`** — stable identity used for cross-application deduplication
  and pipeline caching.

Hashing happens on registration or modification of immutable resources, not on
every scene reference. `Arc`-identity memoization stays available
*application-side* as a local optimization.

**Rules out:** treating `Arc` pointer identity as a runtime-wide identity.

**Because:** current `content_hash` memoization is process-local
(`scene/chunk.rs`, `scene/command.rs`); across a boundary it must be replaced by
stable content addressing, and doing this in phase 3 avoids retrofitting every
later phase.

## D5 — The compositor is not a host

**Adopted.** Shell components load into a dedicated, restartable **shell host**
process. Compositor-owned window decorations are the only justified exception.

**Rules out:** loading third-party or shell dylibs into the compositor's address
space.

**Because:** a widget fault must not end the session; a blocking callback must
not stall compositing; shell code must not inherit compositor privileges. An ABI
fingerprint is compatibility, not isolation.

## D6 — `memfd` is gated behind a benchmark

**Adopted.** Unix sockets carry registration, lifecycle, input, and small scene
updates from the start. Shared memory (`memfd`, sealed, passed by `SCM_RIGHTS`)
is introduced for large payloads only when a benchmark shows copies or socket
overhead dominating.

**Rules out:** a scene representation that depends on shared memory.

**Because:** shared memory changes copy count, latency and throughput, not
resident memory or `R`. It is an optimization, and it is a large source of
complexity (synchronization, allocation, lifetime, cross-process safety).

## D7 — Containment is not security

**Adopted.** Hosted mode's process boundary is documented as a *reliability*
boundary. If hosted mode is used for untrusted code, confinement comes from
seccomp, Landlock, and namespaces (or WASM), planned together with the
transport.

**Rules out:** claiming that "it's in another process" is a security sandbox.

## D8 — Measure `R` and transaction sizes before going past phase 3

**Adopted.** Phases 4+ are gated on: (a) a PSS/USS breakdown that estimates the
shareable fraction `R`, and (b) per-component-class transaction size and
frequency.

**Rules out:** committing to remote renderer infrastructure on modelled memory
savings alone.

## D9 — Trust tiers decide where code runs, not the language it is written in

**Adopted.** Every component is deployed in one of four tiers: T0 in-process
native (core shell and compositor-owned decorations only), T1 native worker
process, T2 WASM in the shell host (first-party widgets), T3 a confined hosted
client process (third-party and untrusted code). Third-party code is never
embedded — not even as WASM — because neither embedded native nor embedded WASM
is equivalent to its own process. WASM inside a T3 client is optional depth
against parser and widget bugs, not the trust boundary. See
[security.md](security.md).

**Rules out:** running third-party code in the embedded runtime in any language;
and claiming that WASM turns an in-process placement into a process-equivalent
boundary.

**Because:** WASM contains guest memory faults but does not give a separate
address space, credentials, kernel-visible identity, or OOM boundary, and it
does not contain host bugs or host-import mistakes. The tiers govern how much
trust the shell places in its own components; untrusted code gets a process via
the hosted path.

## D10 — Renderer authorization and quotas are contract invariants

**Adopted.** The shared renderer is a multi-tenant service. Every operation
resolves ids against the submitting session (`ResourceId`/`SurfaceId` ownership,
including `DrawSurface`), stale and foreign references are typed errors, and
per-client quotas bound CPU bytes, GPU bytes, resource/surface counts, transaction
size and rate, shader compiles, and queue depth. Exceeding a quota is a typed
error or a documented eviction, never a panic, an unbounded allocation, or a
blocked frame loop.

**Rules out:** process-global resource tables with no per-session checks; a
`process_gpu_bytes` total used as if it were per-client accounting; and any
protocol operation that can name another client's resource.

**Because:** embedded mode shares caches, the device, and the queue inside one
address space. Sharing is the point, so cross-tenant authorization and resource
limits have to live in the renderer contract, not in a per-app process boundary.

## D11 — Untrusted content is decoded before it reaches the renderer

**Adopted.** Images, fonts, SVG, and video from an untrusted component are
decoded in that component's own process; the renderer receives validated,
bounded pixels and glyph runs. Trusted standalone apps may still decode in
process, but the renderer must then treat those bytes as hostile input: fuzz the
parsers, cap dimensions and decompressed bytes, and reject without panicking.
Glyph caches are keyed by font content hash, never by glyph id alone.

**Rules out:** an untrusted widget handing arbitrary encoded bytes to the
renderer's parsers; and silently mixing "decode in worker" and "decode in
renderer" for the same content class.

**Because:** parsers are the most likely memory-safety entry in a UI stack, and
the renderer is the process that must not be compromised. A decompression bomb is
a denial of service wherever it is decoded, so size limits apply on both sides of
the boundary.
