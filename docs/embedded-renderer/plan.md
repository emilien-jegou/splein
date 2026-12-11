# Implementation plan

Ordered, gated, and deliberately front-loaded with the cheapest work and the
measurement that decides everything after phase 3.

Phases 1–2 are useful **regardless of which model ships**, which is why they come
first. Phase 3 is the load-bearing seam. Phases 4+ are only worth starting once
the phase-1 measurement and the phase-3 transaction benchmark say they are.

## Phase 1 — Measure (Immediate)

**Goal:** replace modelled numbers with observed ones.

1. **PSS/USS reader.** The benchmark used to sample only `VmRSS`
   (`riode-bench/src/recorder.rs::process_rss_bytes` via `/proc/self/status`).
   Added `riode-bench/src/memory.rs`: `Pss`, `Private_Clean`/`Private_Dirty` and
   `Rss` from `/proc/self/smaps_rollup`, falling back to `VmRSS` on kernels
   without the rollup. PSS is the headline number; USS is what embedding/hosting
   can actually eliminate. **Done** (confirmed present on this kernel).
2. **PSS/USS series in the summary and `show` output.** Added
   `process_pss_bytes`/`process_uss_bytes` counters beside `process_rss_bytes`,
   `proportional_*`/`unique_*` fields on `ProcessMemorySummary`, and peak-PSS /
   end-USS lines in `riode-bench show`. The docs are updated in
   `docs/benchmark/built-in-metrics.md`. **Done.**
3. **Standalone-vs-embedded delta → solves for `R`.** Add a benchmark scenario
   that runs `N` UI instances (a) as separate processes and (b) inside one host.
   `R ≈ (Σ standalone USS − host USS) / (N − 1)`.
   Note: with `N` instances in one process, most of `A` is also shared, so this
   yields `R + A` rather than `R` alone. To isolate `R`, run the embedded host
   with *distinct* UIs (different content, no shared scene fragments) and subtract
   the app-state delta from the separate-process run.
4. **GPU allocation visibility.** Added engine-owned byte accounting in
   `riode-engine-wgpu/src/report.rs`: RAII `GpuAllocation` bookings feed a
   process-wide `process_gpu_bytes()` total, wgpu registry counts track object
   leaks, and `BackendStartupPhaseTiming::allocated_bytes` attributes the
   renderer's pipeline and resource phases. The benchmark exposes
   `system.process_gpu_bytes` and the two
   `system.startup_renderer_*_gpu_bytes` metrics. The resolved `wgpu-core`
   exposes counts but no byte API, so bytes are a manual sum of riode-owned
   textures and buffers — driver heaps and padding are not included (PSS still
   sees them). **Done**, with that limitation documented in
   [measurement.md](measurement.md).

**Gate G1:** a PSS/USS breakdown of a 1-app and an N-app scenario, with an `R`
estimate and an error bound. **If `R` is small, phases 4+ are not justified** and
the project stops at phase 2 + 3.

## Phase 2 — Cut what is paid per process anyway (Immediate)

These help every model and are safe independently:

- **Cache trimming / lazy init / adaptive sizing** — idle and occluded image,
  atlas, and intermediate-texture caches release; scroll scratch and window
  textures size adaptively instead of at maximum. Use the existing elasticity
  seams, and treat this as a *requirement of the runtime*, not an optimization
  to be forgotten when a component is embedded.
- **Persistent pipeline cache** — on disk keyed by adapter + driver + WGSL
  content hash. A startup-latency and compile-cost win; do **not** count it as a
  steady-state memory reduction.
- **Font mapping check** — ensure the embedded `inter-var.ttf` is file-backed so
  clean pages share between processes. Do **not** add a font-serving daemon.

**Deliverable:** lower standalone RSS/PSS, measured, with no behavioural change.

## Phase 3 — Multi-surface runtime with process-independent identity (High)

The load-bearing seam. Do this even if nothing else proceeds.

1. **Runtime above the renderer.** One `Runtime` implementation in the host owning
   a shared device, per-surface swapchains, atlases, and caches, servicing N
   surfaces. See [contract.md](contract.md).
2. **`ResourceId` / `ContentHash` split (decision D4).** Registration returns a
   session-local `ResourceId`; immutable content carries a stable `ContentHash`
   used for dedup and pipeline keys. `Arc` identity memoization stays
   application-side.
3. **Transaction encoding.** Define the wire shape for a `SceneTransaction`
   (surface id, chunk set with `inherited_clips` and base, resource references by
   id, damage). Keep `lower_chunk` as the single replay walk.
4. **Lifetime and back-pressure semantics.** Resource release on disconnect;
   typed error on stale reference; documented per-surface coalesce/drop policy.
5. **Input routing on the runtime side.** Focus, coordinate mapping to the
   client's logical space, per-surface state.

**Gate G2:** transaction-size and frequency benchmark per component class
(clock / dock / reactive list / image-heavy), plus a copy-count budget. This
decides whether `memfd` is needed (D6) and whether the encoding is fast enough for
async hosted mode.

## Phase 4 — Generalize `devkit_run` into a multi-component host (High)

`riode-devkit/src/host.rs::devkit_run` already owns the window, renderer, and a
`BuildRunner`. Generalize it into a host that:

- registers N components via the runtime contract (phase 3),
- reuses the `hot_reload/abi.rs` + `contract.rs` handshake for protocol identity,
- keeps standalone as the default when no host is running.

**Deliverable:** two UIs in one host, one device, both interactive, with the
same contract a hosted client would use.

## Phase 5 — Independent scene/resource identities across processes (High)

Formalize phase 3's identities into the serialized form and version them with
the handshake. Map `DrawImage` / `DrawGlyphs` / `DrawSurface` payloads to
`ResourceId`s at submission. Decide and document whether text crosses as shaped
`GlyphRun`s (option b in [analysis.md](analysis.md)) or as complete geometry —
option b is available today and preserves app-side layout.

## Phase 6 — Dedicated shell host (High)

A process separate from the compositor that loads shell components (dock,
widgets, launcher) using **embedded native** runtime calls. Restartable; a crash
loses chrome, not the session. Compositor-owned decorations are the only
exception (decision D5).

**Deliverable:** shell survives a widget segfault; compositor untouched.

## Phase 6.5 — Isolation baseline for the embedded desktop (High)

Embedded native is the fastest mode and the least isolated one; the desktop is
expected to use it, so its security baseline is load-bearing rather than "phase 9
if needed". The model and the reasoning are in [security.md](security.md); the
work is:

1. **Trust manifest.** Component registration declares a tier (T0–T3) and the
   capabilities it requests (surfaces, clipboard, network, filesystem roots,
   shader compiles, resource budget). The runtime refuses undeclared use.
2. **Renderer authorization and quotas (D10).** Per-session ownership checks on
   every id, including `DrawSurface`; typed errors for stale/foreign references;
   per-client CPU/GPU byte, resource, surface, transaction-rate, and compile
   budgets, with documented eviction.
3. **Shell-host hardening.** Minimal environment, no network, no session bus, no
   `DISPLAY`, `dumpable=0`, Landlock (read-only assets, one writable state dir),
   cgroup and rlimits. This is the process holding the GPU and the compositor
   connection, so its blast radius is the session.
4. **Third-party client confinement (hosted).** Third-party components are
   hosted clients in their own process — namespaces, a seccomp allowlist,
   Landlock, cgroup v2 limits (`memory.max`/`high`, `pids.max`,
   `memory.oom.group`), one process per trust domain. They pay `A + S + I`, not a
   share of `R`. Nothing third-party runs in the shell host.
5. **WASM import audit.** For first-party T2 guests and for optional WASM inside
   T3 clients: closed import set, validated arguments, allocation bounds,
   fuel/epoch interruption, trap-safe transactions, engine update policy.
6. **Hostile-component fixture.** A `riode-bench` component that attempts every
   forbidden action (host file, socket, session bus, foreign surface/resource,
   oversized transaction, shader bomb, OOM) and asserts denial, plus fault
   injection for kill/OOM/hang.

**Gate G3:** the hostile-component suite passes; the compositor and shell host
survive a widget kill, OOM, and GPU-hang; no forbidden capability is reachable
from a T1 worker or T3 client; and no third-party component executes in the shell
host.

## Phase 7 — Async IPC transport (Later)

Unix socket framing + handshake, then the async transaction protocol from the
phase-3 encoding. `Standalone` and `Hosted` are the same trait with different
transports. Only after G1 and G2 justify it.

## Phase 8 — Shared memory for large payloads (As needed)

`memfd` (sealed, `SCM_RIGHTS`) for large images and oversized scene chunks, behind
a size threshold, transparent to the contract. Gated on a benchmark showing copy
or socket overhead dominating (D6).

## Phase 9 — External GPU import / sandboxed execution (As needed)

- DMA-BUF import for externally produced GPU buffers (decoded video).
- WASM client implementation of the runtime contract for untrusted third-party
  widgets, with capability-based host imports (hosted-client confinement is
  phase 6.5; this phase adds the WASM guest form inside those clients).
- seccomp/Landlock/namespaces for hosted clients that need a real trust boundary
  (decision D7). Worker confinement is phase 6.5; the hosted transport needs the
  same supervisor applied at connect time.

## Summary table

| Phase | Work | Priority | Gate |
|---|---|---|---|
| 1 | PSS/USS measurement (`memory.rs`), `R` estimate, GPU visibility | Immediate | decision gate |
| 2 | Idle caches, adaptive sizes, pipeline cache, font mapping | Immediate | — |
| 3 | Multi-surface runtime + `ResourceId`/`ContentHash` + input/lifetime | High | — |
| 4 | Generalize `devkit_run` into multi-component host | High | G1, G2 |
| 5 | Cross-process scene/resource identities | High | — |
| 6 | Dedicated shell host (embedded native) | High | — |
| 6.5 | Trust tiers, renderer authorization/quotas, worker confinement, hostile-component suite | High | G3 |
| 7 | Async IPC transport | Later | G1, G2 |
| 8 | `memfd` behind a threshold | As needed | benchmark |
| 9 | DMA-BUF import, WASM clients, seccomp/Landlock | As needed | — |
