# Analysis: where each model wins, and corrections to bad arguments

This file records conclusions **and** the arguments that were examined and
rejected. The rejections matter as much as the conclusions: several plausible
objections to hosted mode turned out to be wrong, and several plausible
endorsements of embedding turned out to be overstated.

## Post-measurement corrections

Phase 1 made the renderer cost measurable. The corrections below supersede the
earlier assumptions; the full numbers are in [estimates.md](estimates.md).

- **`R` is ~80–96 MB PSS**, not the modelled 70 MB (mid). Of that, ~65 MB is
  wgpu instance/adapter/device initialization and ~13 MB is renderer resources.
- **The second process is cheaper than the first.** Two concurrent renderers
  measure ~175 MB PSS total, so the marginal `R` is ~79–93 MB, not 96 MB. Use the
  marginal value in `(N-1) × R`.
- **`USS` is an upper bound, not the eliminable amount.** A minimal app measures
  112 MB USS but only ~80 MB is renderer footprint; the rest is app state that
  hosting does not remove. The earlier claim that USS is "what embedding can
  eliminate" was wrong.
- **Use PSS, not RSS.** RSS (155 MB) counts ~49 MB of shared pages per process;
  steady-state PSS is ~128 MB. The "152 MB per component" baseline is an RSS
  number.
- **`I` is decisive and unmeasured.** Break-even is N=2; at `I`=10–20 MB/client
  the saving drops from ~65% to ~30–50%. A hosted client still runs the app
  runtime (`A`), so it is not free.
- **GPU is not the motivation.** Engine-owned GPU is 8 MB; driver VRAM and
  per-surface swapchains are separate and not reduced by sharing one device.
- **Memory does not choose hosted over embedded native.** Embedded native in one
  process shares the same `R` and avoids `I` entirely. Hosted is chosen for
  process containment; if memory were the only goal, embedded would be strictly
  better.

## What embedded native buys

- Lowest memory: `E = 0`, no serialization of scene submissions, direct access to
  borrowed data and `Arc`s.
- Zero submission overhead: components call the runtime like a library.
- Native libraries, threads, SIMD intrinsics, `mmap`, `io_uring`, direct D-Bus
  and session access.
- Simplest toolchain, debugging and profiling.

Cost: no containment. A fault in one component is a fault in the host. If the
host is the compositor, that is the session; if the host is a dedicated shell
host, it is the shell.

## What embedded sandboxed (WASM) buys

- Containment finer than a process: memory-safety faults trap as guest traps and
  corrupt only the instance's linear memory.
- Least privilege by construction: a component can only call explicitly imported
  host functions — no ambient filesystem, network, or `dlopen`.
- A stable, language-neutral component ABI. This is the property native dylibs
  cannot give: riode already carries an ABI fingerprint handshake
  (`hot_reload/abi.rs`, `hot_reload/contract.rs`) precisely because native ABI
  drift is a hazard. WASM makes that drift structurally impossible.

Cost: per-instance `E`, submission translation, a heavier toolchain, and
debugging a layer deeper.

### Which embeddings are *not* differentiators

Earlier drafts of this comparison listed these as WASM penalties. They are not
material:

- **Bounds checking.** Modern engines (Wasmtime/cranelift class) hoist and elide
  checks and use guard pages for the common `ptr + len < mem_size` case. The
  per-access tax is not the real cost; boundary crossings and instance overhead
  are.
- **GPU performance.** Identical: both submit to the same native renderer.
- **Context switches.** Neither model needs them; both are in-process.
- **Independent PID / OS-level crash containment.** Tied at zero. *Both* lose to
  native processes here — which is why the adopted plan keeps processes as the
  shipping model.

## What remote (hosted) rendering does and does not buy

### It does buy

- Independent process lifetimes for UI code, with OS-level fault containment.
- Centralized `R` — the same `(N-1) × R` saving as embedded.
- Native CPU performance for app logic, given an *asynchronous* protocol: the
  round trip happens on scene submission, not on every computation.
- A path to language-independent clients (a socket protocol is not a Rust ABI).

### It does not buy

- **A second rendering implementation.** Rejected argument. A remote renderer
  that *creates* all GPU resources and hands out `ResourceId` handles is one
  renderer, not two. Applications never need a wgpu device; they need a resource
  protocol:

  ```text
  enum ResourceCommand {
      CreateTexture(TextureId, TextureDescriptor),
      UploadTexture(TextureId, SharedMemoryRegion),
      CreateMaterial(MaterialId, ShaderDescriptor),
      ReleaseResource(ResourceId),
  }
  ```

  Offscreen layers can be renderer-managed entirely. DMA-BUF import is only
  needed for buffers produced *outside* the runtime (e.g. hardware-decoded
  video) — a separate, later concern.

- **Large extra memory over embedded.** Rejected argument. Embedded and hosted
  have broadly similar scaling; the difference is `I` per client plus the loss of
  `A`-adjacent sharing. That gap is real but second-order and needs measurement,
  not assertion.

### Where the real friction is

These survived scrutiny and are the engineering risk:

- **Shader trust.** Rejected as a *cache* problem — pipelines are
  content-addressable by `(shader_hash, layout_hash, render_state,
  target_format)`, so centralizing pipelines likely *improves* hit rates. The
  actual problems are validation, resource exhaustion, compile scheduling, and
  trust in arbitrary WGSL arriving over a boundary.
- **Identity.** `content_hash` memoization keys on process-local `Arc` identity.
  This is a valid concern and is solved by splitting identity — see
  [decisions.md](decisions.md#two-level-resource-identity).
- **Text.** Rejected as "apps lose layout control". There are three viable
  boundaries: (a) app sends text + style, host shapes *and* lays out; (b) app
  sends shaped glyph runs, host rasterizes; (c) app sends complete geometry, host
  only draws. riode already separates shaping from rasterization
  (`scene::glyph::{GlyphRun, FontRef}` is fully placed glyph geometry plus font
  bytes and variation coords), so **(b) is available today** and preserves
  app-side layout.
- **Latency.** Rejected as "every frame is a round trip". Only a *synchronous*
  protocol would do that. A retained renderer presents on its own schedule and
  receives scene changes asynchronously. The SceneChunk design — incremental,
  replayable chunks — is well suited to async updates.
- **Ordering and atomicity.** *Survives.* Async transactions introduce problems
  embedding does not have: two clients updating overlapping regions, frame
  ordering, and transactions referencing resources a client already released.
  These become protocol invariants instead of local invariants. It is an
  engineering cost, not a memory cost.

## The security correction

**Process containment is not security sandboxing.** Two processes under the same
uid can read each other's memory (subject to ptrace scope), signal each other,
talk on the same session bus, and read the same files. A segfault boundary is a
*reliability* boundary, not a *trust* boundary.

If hosted mode is used for untrusted code, confinement must come from:

- Linux **namespaces** (mount/pid/net/user),
- **seccomp** syscall filtering,
- **Landlock** filesystem access control,
- or WASM.

This is orthogonal to the execution model and must be planned *with* the
transport, not retrofitted after.

### WASM is guest isolation, not host isolation

The follow-on correction is subtler and matters more for the embedded desktop.
WASM in the shell host isolates the **guest** from the host; it does not reduce
the **host's** ambient authority. The host still owns the GPU device, the Wayland
connection, the environment, and every cache. An engine escape, a host-import bug,
or an unbounded allocation reaches all of it. So "widgets are WASM, therefore
embedding them is safe" is the same class of error as "it is another process,
therefore it is a sandbox".

The practical consequence is a tier model, not a boolean: first-party widgets may
run as WASM in the shell host because the risk being managed is *fallibility*
(a trap instead of a shell crash), while third-party components are not embedded
at all — they run as a **confined hosted client process**, with WASM inside only
as optional depth. Embedded is not equivalent to a process per untrusted
application, so it is not asked to be. The process-independent contract makes
that split a deployment choice rather than a new execution mode. Full detail,
including the shared-renderer authorization and quota model that embedded mode
needs regardless of tier, is in [security.md](security.md).

## The compositor correction

Embedding arbitrary dylibs in the compositor's address space risks: a segfault
ending the session, a blocking callback stalling compositing, memory corruption
reaching unrelated components, privilege inheritance, and hard hot-reload
lifetime management. An ABI fingerprint helps compatibility; it provides no
isolation.

A dedicated **shell host** captures the same `(N-1) × R` saving, keeps the
compositor alive when the shell dies, and is restartable. Compositor-owned
window decorations are the one justified exception.

## Rejected micro-optimizations

- **Font-serving daemon.** File-backed mmap already shares clean pages between
  processes. A daemon to share an 879 KB font is disproportionate. If anything,
  ensure the font is `include_bytes!`-free and mapped.
- **CPU-only SHM as the isolation fallback.** Isolation must not imply software
  rendering. An isolated app can keep its own renderer and submit buffers.
- **Persistent pipeline cache as a memory fix.** It is a *startup-latency* and
  compile-cost win; it does not eliminate live pipeline objects, so it does not
  reduce steady-state memory.
- **Cache trimming / lazy init / adaptive allocation.** These *are* worthwhile and
  are kept; see [plan.md](plan.md) phase 2.

## Comparative verdict

| Axis | Embedded native | Embedded WASM | Hosted (process + IPC) |
|---|---|---|---|
| Memory | Best (`E=0`) | Best `− N×E` | Slightly worse than embedded (no `A`-sharing) |
| Submission cost | None | Low–moderate | Moderate (async) |
| Fault containment | None | Guest-level | OS-level |
| Trust boundary | None | Guest→host only (capability-based); the host's own reach is unchanged | Only with seccomp/Landlock/namespaces |
| ABI stability | Fragile (fingerprint) | Stable, language-neutral | Stable at protocol level |
| Complexity | Low | Medium–high | Medium–high |

**Verdict:** hosted processes are the shipping model because OS-level
containment and native CPU are the requirements riode actually has; embedded
native is the low-memory/low-latency option for trusted, latency-critical shell
chrome; embedded WASM is guest isolation and does not make an in-process
placement process-equivalent. Third-party code therefore runs as a confined
hosted client, with WASM inside as depth, and the renderer still needs
per-client authorization and quotas either way. See
[security.md](security.md).
