# Security and isolation for embedded execution

> **AI RESEARCH — NOT REFERENCE.** Written by an AI agent on 2026-11-25. No
> enforcement code exists yet: this is the target model, not a description of the
> tree. Verify kernel/ABI claims on the deployment baseline before relying on
> them. It extends [decisions.md](decisions.md) D7 and is the companion to
> [contract.md](contract.md): that file says *what crosses the boundary*, this one
> says *what the boundary is allowed to do*.

## 1. The starting point: embedded has no isolation

Embedded native runs component code in the shell host's address space, with the
host's ambient authority: the renderer, the Wayland connection, the environment,
open file descriptors, the session bus. A pointer bug is not contained; it is a
bug in the shell. That is the cost side of the `E = 0` memory advantage and it
does not go away because the code is first-party.

Embedded WASM is often described as "embedded native plus a sandbox". That is
only half true, and the missing half is the dangerous one. The guest is isolated
*from the host*; the host is not isolated from anything. An escape, an engine
bug, or a mistake in a host import yields the host process — renderer, Wayland
socket, environment and all — not a small worker with its own rights. **WASM
protects the host from the guest far better than it protects the host from
itself.**

So "proper isolation" for a desktop that ships embedded rendering is not one
mechanism. It is four layers, each answering a different question:

| Layer | Question it answers | Mechanism |
|---|---|---|
| **Trust classification** | Whose code is this, and what may it ask for? | signed/declared capability manifest, per-component grants |
| **Address-space separation** | Can a bug corrupt or crash other components? | WASM instance per trust domain, and/or a process |
| **OS confinement** | What can this process reach outside itself? | namespaces, seccomp, Landlock, cgroups, rlimits |
| **Runtime authorization** | What may this client do to *shared renderer state*? | per-session ids, ownership checks, quotas, policy |

The first three are standard sandboxing. The fourth is specific to a shared
renderer: embedded mode creates a multi-tenant service inside one process, and
that service needs an authorization model even when every tenant is "trusted",
because tenants are fallible and resources are shared. Section 6 covers it; it is
the part most easily forgotten.

The blunt rule that follows: **the process holding the GPU and the compositor
connection must never run code you would not already run natively.** WASM inside
that process is a robustness measure, not a trust boundary against the host.

The second rule is the one that keeps the first from turning into wishful
thinking: **third-party code is an application-level trust class, not a widget
tier.** If a component needs the isolation of its own confined process, it gets a
process. There is no in-process arrangement — native, WASM, or both — that is
equivalent to that, so the design does not try to build one.

## 2. Threat model

### What is being protected

| Asset | Why it matters | Primary threat |
|---|---|---|
| Session availability | the desktop must not die because a widget did | OOM, GPU hang, panic, blocking callback |
| Other applications' pixels | screen capture of unrelated windows | readback, `DrawSurface`, DMA-BUF reuse |
| Input and focus integrity | keylogging, click-jacking, focus theft | grabs, synthetic input, unclipped surfaces |
| Clipboard and drag-and-drop | carries passwords and tokens | ambient Wayland/D-Bus access |
| User files and secrets | SSH keys, wallet, config, browser profile | ambient filesystem/env/agent sockets |
| Shell chrome integrity | a widget must not impersonate or cover the session UI | z-order, popup, override-redirect |
| GPU/driver integrity | a driver bug is a kernel bug | untrusted shaders, imported buffers |
| Update and plugin supply chain | a theme is code in most shells | unsigned native modules, cache poisoning |

### Who the adversary is

Ordered by likelihood, not by drama:

1. **A buggy trusted component.** This is the common case by orders of
   magnitude. Rust removes memory unsafety from first-party code, not
   `unwrap()` on a malformed image, an unbounded cache, an infinite layout loop,
   or a panic in a callback.
2. **Untrusted content inside a trusted component.** Images, fonts, SVG, video,
   themes, and remote data feed parsers that are memory-unsafe in practice.
3. **A malicious third-party widget or theme.** Downloaded, not written by the
   shell authors.
4. **A compromised dependency.** The image/font/WASM/wgpu stacks are the real
   attack surface; section 9.
5. **A local same-uid attacker.** Only relevant if the desktop claims to isolate
   users from each other's processes; embedded mode does not.

Note what is *not* on the list: a remote attacker who already has code execution
in the shell host. At that point the isolation model has failed; the goal is to
make that state require more than one bug.

### What embedded mode changes

In standalone mode each app owns its process; the process boundary is at least a
*reliability* boundary and, with confinement, a trust boundary. In embedded mode
many components share one address space and one renderer. The consequences:

- One component's panic is the host's panic unless it is trapped (WASM) or
  supervised (process).
- One component's resource growth is every component's OOM.
- One component's bug can read the renderer's caches, which may contain another
  client's decoded images, glyph runs, and surface textures.
- A shared device means shared GPU memory, shared pipeline caches, and shared
  queue — three new cross-client channels that standalone apps do not share at
  this granularity.

None of these are arguments against embedded mode. They are the reason it needs
explicit rules instead of an implicit "it's all trusted".

## 3. Isolation tiers

Classify every component into exactly one tier. The tier is a property of the
*deployment*, not of the source language: the same Rust crate can run as T0 in a
first-party shell or as T3 in its own process when it is downloaded from
elsewhere.

| Tier | Where it runs | Mechanisms | Stops | Does not stop | Cost |
|---|---|---|---|---|---|
| **T0 — in-process native** | shell host | code review, `#![forbid(unsafe_code)]` where possible, panic strategy | nothing at runtime | bugs, malice, OOM, hangs | `E = 0` |
| **T1 — native worker process** | own process | rlimits, `no_new_privs`, dumpable=0, Landlock, namespaces, cgroup | panics, OOM, most file/network reach | kernel/driver bugs; side channels; a same-uid attacker with ptrace rights (reduced, not eliminated) | marginal `R` if it renders; `I` if it submits |
| **T2 — WASM in host** | shell host, guest instance | engine isolation, capability imports, fuel/epoch, memory cap | guest memory corruption, runaway loops (with fuel) | host bugs, import-logic bugs, resource growth in the host, side channels | `E` per instance |
| **T3 — confined client process (hosted)** | own process, never the shell host | T1 confinement + the runtime contract over a transport; WASM inside is optional depth | everything T1 stops, plus a real address-space boundary | kernel/driver bugs, side channels, shared-GPU DoS | `A + S + I` |

**Adopted mapping:**

- **T0:** compositor-owned decorations (decision D5's one exception) and the
  smallest possible core shell. No third-party code, ever.
- **T1:** first-party native shell services that need real threads, `mmap`,
  D-Bus, or latency T0 cannot tolerate — but only after the T0 review bar.
- **T2:** first-party widgets. The reason is **fallibility, not malice**: a
  widget bug traps instead of taking the shell down. Cheap, one shared address
  space, no process `R` per widget.
- **T3 / third-party:** **not an embedded tier.** Third-party widgets and
  untrusted applications both land here: a hosted client in its own confined
  process. WASM inside that process is optional defense-in-depth for parser and
  widget code; it is not the boundary and it is not a reason to embed the
  component.

**Third-party is a trust class, not a widget tier.** Nothing in this document
makes it safe to run third-party code in the shell host. If the requirement is
"isolated like its own process", the answer is a process — the hosted path
already provides one, and it is already a shipping mode (D1).

Three rules that keep the tiers honest:

1. **A tier is only as strong as its weakest layer.** T2 with a
   `read_any_file(path)` import is T0 with extra steps. The import list is the
   real privilege set.
2. **Group by trust domain, not by component.** A process per widget re-pays the
   marginal renderer cost (~79–93 MB PSS, see [estimates.md](estimates.md)) and
   defeats the memory argument. One process per *trust domain* (e.g. all widgets
   from one publisher) with one WASM instance per component inside it is the
   workable shape.
3. **Do not emulate a process boundary in-process.** WASM contains guest memory
   corruption; it does not give a separate address space, separate credentials,
   a separate kernel-visible identity, or an OOM boundary. When the requirement
   is any of those, use the hosted path. A sandbox that exists only to avoid
   paying for a process is the wrong trade for untrusted code.

## 4. WASM: what it buys and what it does not

### It buys

- **Memory safety at instruction granularity.** A wild write in guest code can
  only reach the instance's linear memory; the engine traps. This is the single
  biggest availability win for a shell full of widgets.
- **No ambient authority by construction.** The guest can call exactly the host
  functions it was given and touch exactly the memory it was given. There is no
  `dlopen`, no `open`, no `getenv` unless exported.
- **A stable, language-neutral ABI.** No native ABI fingerprint drift (riode's
  `hot_reload/abi.rs` exists precisely because that drift is real). This is a
  compatibility property, not a security property.
- **Deterministic-ish failure.** Traps are catchable; the host can drop the
  instance and keep running.

### It does not buy

- **Protection from the host's own bugs.** All of the renderer, the protocol
  decoder, and the host imports are native code outside the sandbox.
- **Protection from the engine.** A Wasmtime/Cranelift bug is a host bug. Keep
  the engine updated; treat its CVE feed as a release blocker for the shell.
- **Resource safety.** A guest can allocate up to its memory cap, submit
  transactions forever, and request expensive work. Fuel/epoch interruption and
  `StoreLimits` are mandatory, not optional. See section 6 for quotas.
- **A stable address-space boundary.** It is in the same process. If the host
  import layer has a bug, "guest isolation" does not limit the blast radius.
- **Side-channel isolation.** Shared caches, timing, and GPU memory remain
  observable (section 6).
- **A substitute for OS confinement.** If the host is confined badly, guest
  isolation does not help the user.

### Rules for the host-import surface

The import list *is* the permission model. Keep it a closed, reviewed set:

- **No handles.** Never pass a GPU object, a raw fd, or a pointer into a guest.
  Pass opaque `ResourceId`/`SurfaceId` values that the host resolves and
  authorizes.
- **No path strings.** If a widget needs a file, the host opens it under its own
  policy and passes a bounded byte buffer, or preopens a per-widget directory via
  WASI and nothing else.
- **Validate every length, index, and enum.** The engine guarantees the guest
  cannot write host memory; it does not guarantee the guest's *arguments* make
  sense. Bounds-check counts before allocating.
- **Bound every allocation.** A `submit_scene(len)` that trusts `len` is a
  one-line OOM. Enforce max transaction size, max resource size, max glyph run
  length, max surfaces.
- **No blocking callbacks.** A host import that waits on the renderer or a socket
  lets one guest stall the frame loop. Queue and return `WouldBlock`.
- **Trap-safe transactions.** If a guest traps mid-`submit`, the host must not
  keep a half-built scene. Stage the transaction; commit on success.
- **Per-instance state.** Do not let two instances share a mutable host object
  through an import without the same authorization checks as two clients.

Implementation hygiene: keep the import layer small, keep it free of `unsafe`
where the engine API allows it, and fuzz it with arbitrary argument combinations —
it is the part an attacker actually controls.

## 5. OS confinement

This is what turns a process boundary into a trust boundary. It applies to T1
workers and T3 hosted clients. Use all of it; each layer covers a different
mistake.

### 5.1 Namespaces and privilege

- **User namespace** gives an unprivileged process a private uid/gid map and the
  ability to create the other namespaces without root. Availability varies:
  distros and LSM policy can disable unprivileged user namespaces. Probe at
  startup and *fail closed* (refuse to run untrusted code) rather than silently
  dropping to T0.
- **Mount namespace** with a read-only root, `tmpfs` for `/tmp` and `/run`, and
  no host `/home` bind unless the widget asked for a specific directory.
- **PID namespace** hides other processes and lets you kill the whole tree. It
  must be created by a supervisor before the workload execs; a process cannot
  join a PID namespace after it starts.
- **Network namespace** with no interfaces by default. A widget that needs the
  network gets a proxy, not a route.
- **IPC/UTS namespaces** to keep SysV/POSIX IPC and hostnames from becoming
  channels.
- **`no_new_privs`** set before exec so setuid/file capabilities cannot raise
  privilege.
- **`PR_SET_DUMPABLE=0`** on the worker so same-uid processes cannot read its
  memory via `/proc/<pid>/mem`; rely on Yama `ptrace_scope` as a second layer,
  not the only one.

The practical implementation is a small supervisor: it creates namespaces,
applies rlimits/cgroups/Landlock/seccomp, then execs the worker. On a systemd
desktop, `systemd-run --user` with sandboxing properties is an acceptable
shortcut for T1; do not hand-roll namespace setup if the platform already does it
correctly.

### 5.2 seccomp

- Filters are **per-thread** and **irreversible**. Apply before spawning threads,
  or use `SECCOMP_FILTER_FLAG_TSYNC`. After the filter is installed it cannot be
  relaxed.
- seccomp can inspect the syscall number and register arguments, **not memory
  pointed to by those arguments**. It can therefore allow/deny `ioctl`, but it
  cannot meaningfully validate a DRM ioctl struct. This is the structural reason
  a GPU fd must never be in an untrusted process: syscall filtering cannot make
  a driver interface safe.
- Default-deny with an allowlist, and choose the failure action deliberately:
  `ERRNO` for recoverable probes, `KILL_PROCESS` for anything that indicates
  exploit behaviour. Do not use `TRAP` (it delivers a signal the guest may
  handle) unless you mean it.
- `SECCOMP_RET_USER_NOTIF` (a supervisor decides each call) is powerful but adds
  a TOCTOU/race surface and a new blocking dependency; avoid it in the first
  iteration.
- Keep the filter **per tier**, not per component. A WASM worker's filter
  includes what the engine needs: `mmap`/`mprotect`/`memfd_create` for JIT
  (W^X), `futex`, `read`/`write` on its control fd. A native renderer has a much
  larger, driver-shaped set; if the renderer is trusted, prefer Landlock and
  namespaces over a tight seccomp profile that will break Mesa on the next
  update.

### 5.3 Landlock

- Landlock is a **filesystem capability model**: rules are added before
  restriction, inherited by children, and cannot be widened afterwards. Apply it
  before loading or exec'ing untrusted code, and note that it constrains *future*
  opens — already-open fds keep their access.
- Because it is filesystem-only (plus, on newer kernels, some network/ioctl and
  signal/socket scoping), it pairs naturally with a capability design: hide the
  filesystem entirely, then pass the one directory or socket fd the component is
  allowed to use via `SCM_RIGHTS`.
- ABI levels matter and differ by kernel: filesystem (5.13), `REFER` (5.19),
  `TRUNCATE` (6.2), TCP bind/connect (6.7), device `ioctl` (6.10), and scoping of
  abstract sockets/signals (6.12). Query the ABI at runtime. If the kernel is too
  old for the rule you need, **refuse the untrusted tier**; do not silently
  continue with weaker confinement.
- Landlock cannot express "this file but read-only except this subdirectory" the
  way a human expects; model the layout so the rule set is simple (one writable
  state dir, read-only assets, no home).

### 5.4 cgroups and rlimits

This is the layer that most often saves the session, because the most likely
desktop failure is resource exhaustion, not exploitation.

- **cgroup v2**: `memory.max` (hard), `memory.high` (throttle first, so the
  component gets a chance to shed caches), `pids.max`, `cpu.max`,
  `io.max` if it does I/O. Set `memory.oom.group=1` so the kernel kills the whole
  worker on OOM instead of one unlucky thread.
- **rlimits** as a cheap floor for setups without delegation:
  `RLIMIT_AS`, `RLIMIT_NOFILE`, `RLIMIT_NPROC`, `RLIMIT_CORE=0`,
  `RLIMIT_FSIZE`.
- **GPU memory is not covered by `memory.max`.** Driver allocations and VRAM are
  not charged to the cgroup. This is why renderer-level byte accounting and
  per-client quotas (section 6) are mandatory, not a nice-to-have. The
  `process_gpu_bytes` counter added in phase 1 is the seed of that accounting.

### 5.5 Wayland, X11, D-Bus, env

These are the ambient capabilities that make process isolation meaningless if
left in place:

| Surface | Default for a worker | Rule |
|---|---|---|
| `WAYLAND_DISPLAY` | **not set** | Untrusted components never get a compositor socket. They submit scenes to the renderer. If one must have its own window, give it a per-surface connection and use `wp_security_context_v1` so the compositor can tag and constrain it. |
| `DISPLAY` (X11/XWayland) | **not set** | X11 has no client isolation: any client can read every window and inject input. A confined component must never get an X connection. |
| Session D-Bus | **not connected** | Use `xdg-dbus-proxy` with an allowlist, or a private bus. The session bus reaches systemd user services, portals, and notification daemons. |
| `SSH_AUTH_SOCK`, GPG agent, keyring | **not inherited** | These are credentials, not conveniences. |
| `XDG_*` dirs, `$HOME`, `PWD` | **empty/tmpfs** | A widget writing `~/.config/autostart` is persistence. |
| `/dev/dri`, `/dev/input`, `/dev/uinput` | **absent** | GPU and input devices belong to the renderer/compositor only. |
| Environment generally | **allowlist** | Start from an empty env; add `LANG`, `TZ`, `RUST_BACKTRACE` in debug only. Never inherit tokens. |
| Network | **none** | Proxy with explicit grants if a widget genuinely needs it. |
| Logging | **no scene content** | Logs are a leak path; do not print resource bytes, clipboard, or text runs. |

A useful acceptance test is "the hostile component that tries each of these must
fail, and the failure must be observable in the test suite" (section 11).

## 6. The shared renderer is a new attack surface

This is the part embedded mode adds that standalone apps do not have. The
renderer is a multi-tenant service: many clients, one device, one set of caches,
one queue. Treat every client — including T2 widgets — as a tenant with a
capability set, not as a function call.

### 6.1 Authorization, not just identity

Decision D4 makes `ResourceId` session-local. That is necessary but not
sufficient: **every operation must be checked against the calling session's
ownership.**

- A `DrawImage`, `DrawGlyphs`, or `DrawSurface` must resolve only resources and
  surfaces owned by the submitting client. `DrawSurface` is a cross-client read
  primitive if ids are guessable or global — this is the most direct way for a
  widget to sample another app's pixels.
- Ids should be unguessable (per-session counter + session salt, or a
  slot-map with a generation) *and* checked. Unguessable alone is not an
  authorization model.
- A stale or foreign reference is a typed error. Never a panic, never a silent
  draw of whatever now occupies the slot (generation counters prevent ABA).
- Resource release on disconnect must be immediate and complete; a leaked
  resource is both a memory bug and a capability that outlives its owner.

### 6.2 Quotas are part of the contract

Per client/trust domain, with explicit failure semantics:

- bytes of CPU-side resource state (images, font blobs, glyph runs),
- GPU bytes (textures, buffers) — billed by the owner of the texture, as in the
  phase-1 accounting,
- number of live resources, surfaces, layers, and glyph atlas pages,
- scene transaction size and submission rate, queue depth, and damage churn,
- shader compilations per interval and total compile time,
- file descriptors and threads.

On exceed: reject with a typed error, or evict under a documented LRU policy.
Never block the frame loop, never allocate unboundedly, never panic. Because
sharing is the whole point, these counters must be *per tenant* even though the
device is global; `process_gpu_bytes()` alone is not enough.

### 6.3 Cross-client memory reuse

- Reusing a freed texture for another client can expose the previous client's
  pixels. WebGPU's spec-mandated zero-initialization is a real defense when all
  allocation goes through wgpu; do not rely on it silently. State the policy,
  test it, and never bypass it with raw handles or imported buffers.
- Readback must be scoped to the client's own surface. A global screenshot is a
  portal-mediated, user-consented action, not a renderer API.
- DMA-BUF import (plan phase 9) bypasses the allocator entirely: imported
  buffers are untrusted bytes and may alias memory the importer should not see.
  Validate format/modifier/size, and treat the producer as its own trust domain.

### 6.4 Deduplication is an oracle

`ContentHash` dedup across clients tells client B whether client A holds a
resource: registration succeeds cheaply, or timing shifts, or the resource count
does not move. For high-entropy files this is a weak leak; for low-entropy
content (a known screenshot, a password-manager icon, a document template) it is
a confirmation oracle.

- Dedup **within a trust domain**, not across all clients by default.
- Do not expose an existence/`has_hash` API. Compute hashes host-side on
  registration; never let a client query arbitrary hashes.
- If cross-domain dedup is kept for memory reasons, make it non-observable:
  fixed-cost registration, no per-resource success/failure that depends on the
  other tenant.

### 6.5 Shaders and the pipeline cache

Shaders are code. Even valid WGSL reaches a driver compiler with a long history
of bugs.

- Validate with naga/wgpu and enforce limits per client: entry point count,
  binding count, workgroup size, texture dimensions, loop/instruction budget.
  Do not rely on adapter limits alone; they are per-device, not per-tenant.
- Cap compile time and concurrency; a compile storm is a denial of service on
  every other client. Consider a watchdog that can abandon a compile.
- The persistent pipeline cache is a **shared write target**. Key it by a
  content hash of the validated shader + layout + render state + target format,
  and never let a lower-trust client choose or write the key for a
  higher-trust one. Prefer a cache per trust domain, or entries the renderer
  revalidates before use. A poisoned cache entry is code injection without a
  memory-safety bug.
- A GPU hang or device loss must be survivable: detect, reset the device,
  recreate surfaces, and drop the offending client's work. One client's shader
  must not take down the compositor (which is another reason the renderer is not
  the compositor).

### 6.6 Decoders: decide who parses untrusted bytes

Images, fonts, SVG, and video are the highest-frequency memory-safety surface in
any UI toolkit. Two valid placements:

1. **Decode in the component's own process** (preferred for untrusted content:
   the T3 hosted client, or a confined helper it spawns). The renderer receives
   validated, bounded pixels. A parser bug is the client's bug.
2. **Decode in the renderer** (convenient, used today for trusted apps). Then the
   renderer is parsing attacker-controlled bytes and must be treated as a
   hostile-input parser: fuzz it, cap dimensions and decompressed size before
   allocation, reject on error, and never `unwrap()`.

Do not mix them silently. A widget that hands the renderer a 100 000 × 100 000
PNG header is a decompression bomb regardless of which side decodes; enforce
dimension and byte limits at the protocol edge.

Fonts deserve their own note: shaping and rasterization parse complex,
attacker-supplied tables. Key glyph caches by `(font_content_hash, glyph_id,
variation_coords)`, never by glyph id alone, or one client's font can render as
another's — an integrity bug and an information leak about private font data.

### 6.7 Input, focus, clipboard, and presentation integrity

- Input is routed by the runtime to the owning surface only. A component must not
  be able to synthesize events for another surface; if synthetic input is ever
  needed, it is a privileged capability granted per trust domain.
- Grabs (pointer/keyboard/popup) are capabilities with a lifetime. Restrict them
  to the component's own surface tree, make them revocable, and never let a
  widget grab input outside its own geometry without user-visible consent.
- Focus stealing and override-redirect/popup abuse are how widgets impersonate
  the shell. Z-order and decorations are runtime policy; a client requests, the
  runtime decides.
- Clipboard and drag-and-drop are cross-application data flows. Grant them
  explicitly, per component, and route through the compositor/portal so the user
  can see who is reading.
- Clipping is enforced by the renderer, not requested from the widget. A widget
  that draws outside its surface must be clipped, not trusted.
- Global shortcuts go through the portal; a widget that can register a global
  accelerator can phish the whole session.

### 6.8 Protocol robustness

The wire format is attacker-controlled input from a lower-trust process.

- Fuzz the decoder; enforce bounds on every count, length, and nesting depth
  before allocating. `postcard` length prefixes are not a size limit.
- No panics on malformed input; no `unwrap`/`expect` on decoded fields; a
  malformed transaction is a typed close of that session.
- Version and refuse on drift (the existing `hot_reload/abi.rs` pattern). No
  downgrade negotiation that can disable a check.
- Bound decode memory relative to the declared transaction size, not to a
  global budget alone.

## 7. Deployment shape for the desktop

The shape that satisfies the tiers without inventing a new mode:

```
compositor process            (no UI code, no shared device; D5)
  └─ shell host process       (trusted only: T0/T1)
       ├─ renderer / device   (one R, one GPU fd, no network, minimal env)
       └─ core shell widgets  (T0 native, reviewed)

third-party / untrusted       (hosted clients, one process per trust domain)
  └─ confined client process  (T3: A + S + I, no R)
       ├─ runtime client      (scene contract over the transport)
       └─ WASM instances      (optional depth, one per widget)
```

- The **compositor** never loads components. A widget fault cannot end the
  session; a renderer fault cannot end the compositor.
- The **shell host** owns the renderer and the GPU fd. It is the highest-value
  process in the system: no network, no user files, no session bus, no
  `DISPLAY`, `dumpable=0`, and only the Wayland connection it needs. Harden it
  even though it is "trusted", because it is the blast radius.
- **Third-party components are hosted clients**, not workers inside the shell
  host. They speak the same runtime contract as any client (decision D3 pays for
  itself here), run in their own confined process, and pay `A + S + I` rather
  than a share of `R`. WASM inside that process is depth against parser and
  widget bugs, not the reason it is safe.
- **First-party widgets** may remain T2 in the shell host. The distinction is
  not "trusted vs not" in the abstract: it is that a first-party widget's worst
  realistic outcome is a bug, and a third party's is a hostile actor.
- **Untrusted apps** stay standalone or hosted. Embedded tiers are for shell
  chrome, not for general applications.

Two consequences worth stating plainly:

1. **This is not "all in one process".** Embedded describes where the renderer
   lives relative to the shell components, not a requirement that untrusted code
   share it. The process-independent contract makes the split cheap, and the
   hosted path is the answer for anything that needs a real boundary.
2. **Isolation costs memory, so tier by risk.** A process per widget re-pays
   `R`; WASM per widget costs `E`; one hosted process per trust domain pays
   `A + S + I` once for the domain and no `R`. This is the security counterpart
   to the memory model in [estimates.md](estimates.md).

## 8. Hot reload, code loading, and the compositor

- **Loading native code is arbitrary code execution, by definition.** A hash or
  signature proves *what* the code is and that it was not modified; it does not
  make it safe. Do not present integrity as isolation.
- **Hot reload is a development feature.** It must be compiled out of release
  builds, or gated behind a runtime flag that refuses non-development paths and
  is not settable by a component. A reload path that reads a file and maps it
  into the shell host is a permanent backdoor if it ships.
- **The ABI fingerprint is compatibility, not security.** It prevents loading the
  wrong build, not a hostile one.
- **The compositor exception stays a fixed, audited list** (compositor-owned
  decorations, decision D5). Every addition to that list is a new way to take
  down the session; review it as such, not as a feature.
- **Theme and plugin directories are trust decisions.** A theme with a native
  module is a T1 component at best. A theme with assets only should not be able
  to load code at all; if it can, that is the vulnerability.

## 9. Supply chain

The isolation model is only as good as the code inside the sandbox boundary and
the code implementing it:

- **Parsers** (`image`, font shaping/rasterization, SVG, video) are the most
  likely memory-safety entry. Fuzz them, cap their inputs, prefer pure-Rust
  implementations where the perf cost is acceptable, and keep them updated.
- **The WASM engine** is a security-critical dependency. Pin it, track its
  advisories as release blockers, and prefer a maintained engine over a
  hand-rolled interpreter. A JIT needs executable memory; keep W^X and do not
  add a writable-executable mapping for convenience.
- **wgpu and the driver** are the other boundary. A device loss must be
  recoverable (section 6.5), and the renderer must not be reachable by untrusted
  code except through the validated contract.
- **Reproducible builds and signing** protect the update channel; they do not
  replace confinement. Both are needed: signing says who wrote it, confinement
  limits what it can do when it is malicious or compromised.

## 10. What to build, and in what order

Security work that depends on the transport must be planned with it, not
retrofitted (D7). The order that matches the phases:

1. **Now — classification and contract invariants** (phase 3/5):
   trust tiers in the component manifest; `ResourceId` ownership checks on every
   operation, including `DrawSurface`; typed errors for stale/foreign ids;
   per-client quota counters alongside the phase-1 GPU accounting.
2. **Now — protocol hardening** (phase 3/7): bounded decoding, fuzzing, no
   panics, refuse on version drift.
3. **Shell host hardening** (phase 6): minimal env, no network, no session bus,
   `dumpable=0`, Landlock read-only assets + one writable state dir, cgroup and
   rlimits. This is the process that must not be compromised.
4. **Third-party client confinement** (phase 6.5/7): third-party components are
   hosted clients in their own confined process — namespaces, seccomp allowlist,
   cgroup limits, capability manifest, one process per trust domain. WASM inside
   is optional depth. Nothing third-party runs in the shell host.
5. **WASM import audit** (phase 9): close the import set, bound every argument,
   fuel/epoch/limits, trap-safe transactions, engine update policy.
6. **Malicious-component fixture** in `riode-bench`: a component that tries each
   forbidden action (read a file, open a socket, reach another surface, submit
   an oversized transaction, request a foreign `ResourceId`, compile a shader
   bomb) and asserts that each is denied. This is the regression test for the
   whole document.
7. **Decoder work** (phase 2/9): decide per content type who decodes; fuzz;
   enforce dimension/byte limits.

Gate for the embedded desktop: items 1, 2, 3, 5, 6, and 7 for every embedded
component, plus item 4 for every third-party component, and a documented
residual-risk list (section 12). No third-party component is embedded.

## 11. Verification: what "isolated" must mean in tests

A security property that is not tested is a comment. The suite should include:

- **Negative capability tests:** the fixture attempts every row of the
  ambient-authority table and the authorization rules, and each attempt fails
  with the expected typed error.
- **Escape checklist:** a worker cannot `open` a host path, `connect` a socket,
  see `/proc` of another process, read the compositor env, or draw into another
  surface.
- **Resource tests:** a client that exceeds each quota is rejected or evicted;
  the session keeps rendering; no panic; the memory high-water mark returns.
- **Fault injection:** kill the shell host (session survives), kill a worker
  (shell survives, chrome remains), hang a GPU compile (watchdog fires, other
  clients keep presenting), OOM a worker (cgroup kills the group, not a thread).
- **Malformed-input fuzzing:** protocol decoder and every parser on the
  untrusted path.
- **A/B audit of the import list:** every host import is grepped and reviewed;
  no fd, pointer, or path type crosses into a guest.
- **Kernel-ABI probe:** Landlock/seccomp/userns availability is checked and the
  untrusted tier refuses to run (not silently downgrades) when absent.

## 12. Residual risk

State these explicitly so nobody mistakes the tiers for immunity:

- **Kernel, driver, and firmware bugs.** A GPU or DRM bug is reachable from the
  renderer, which is why the renderer is minimal and separate from the
  compositor. seccomp cannot make a driver ioctl safe.
- **WASM engine bugs.** A JIT escape or a miscompilation is a host compromise;
  the engine is part of the trusted computing base.
- **Host-import and protocol bugs.** The boundary is only as strong as the code
  behind it; that code is native, reviewed, and fuzzed, not magical.
- **Shared-GPU denial of service and side channels.** Memory reuse, compile
  timing, cache occupancy, and frame timing are observable across tenants.
  Mitigations reduce but do not eliminate them.
- **Supply chain.** A compromised dependency ships with the trusted code.
- **Physical and same-user attackers.** Not in scope for embedded tiers; a
  same-uid attacker with ptrace rights is outside this model (hence
  `dumpable=0` and Yama as mitigations, not guarantees).
- **The trusted path itself.** T0 code and the renderer are, by construction,
  outside the sandbox. Their correctness is the load-bearing assumption.

The honest summary: embedded mode can be made **robust** — one widget's bug does
not take the session down — and its trusted tiers are a reasonable place for
first-party chrome. It cannot be made equivalent to a separate process per
untrusted application, so the design does not try: **third-party code is not
embedded at all; it is a confined hosted client.** The tiers govern how much
trust the shell places in its own components; they never upgrade untrusted code.
