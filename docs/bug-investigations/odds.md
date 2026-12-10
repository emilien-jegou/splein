# Oddities: “Is this an odd way to do things?” / “odd but original”

## Assessment and ranking

Scores are editorial triage, not proof. Tags use plain-English sentiment:
**positive** means a sound or clever choice; **slightly negative** means a
limited concern or context-dependent cost; **negative** means a meaningful
risk; **strongly negative** means a likely correctness, safety, or data-loss
issue; and **neutral** means unusual but not inherently better or worse.
Higher score magnitude means more important to preserve or investigate, not
greater certainty. Finding a source location is not the same as proving
behavior or impact; verify the cited code and call sites before filing fixes.
Ties are grouped by practical severity, not certainty.

### Negative / investigate first

1. **[strongly negative, 5/5] Store acknowledgement promises crash durability without syncing** — likely contract violation; crash/power loss can lose acknowledged writes. Confirm backend contract and target filesystems.
2. **[strongly negative, 5/5] Trash name check followed by replace-capable rename** — credible concurrent data-loss/clobber race. Confirm platform semantics and whether operations can race.
3. **[strongly negative, 5/5] FileView predictable shared temporary path** — concurrent writes can corrupt or publish the wrong contents. High-confidence fix candidate.
4. **[negative, 5/5] PAM conversation box leaked on startup failure** — concrete failure-path leak; bounded by child lifetime, but ownership fix is straightforward.
5. **[negative, 5/5] Storage reads turn all I/O failures into absence** — callers can misreport permission/device failures as missing data; likely correctness issue.
6. **[negative, 5/5] Wayland poll errors become idle timeouts** — permanent connection failure may leave a broken loop alive; distinguish EINTR and terminal errors.
7. **[negative, 5/5] Asset task marked in-flight before potentially panicking spawn** — can permanently suppress retries. Verify spawn panic behavior; use recoverable spawn plus marker cleanup.
8. **[negative, 4/5] Logind availability may remain false after successful live signals** — plausible observable state bug after initial snapshot failure; confirm semantics expected by consumers.
9. **[negative, 4/5] Unbounded process-output queue despite bounded display feed** — credible memory growth under noisy children; establish producer/consumer rates and desired loss policy.
10. **[negative, 4/5] JSON config watcher has no cancellation owner** — repeated config lifetimes may leave threads polling forever; verify config open/close patterns.
11. **[negative, 4/5] Renderer cache index rebasing uses unchecked arithmetic** — invariant breach can target wrong geometry; assess input bounds and add checked failure at trust boundary.
12. **[negative, 4/5] Artifact loader accepts bytes beyond declared payload** — weakens format validation and can hide malformed/concatenated input; decide whether extensions are allowed.
13. **[negative, 4/5] CLI unknown filter silently means “all”** — typo can produce misleading automation output; typed enum/rejection is appropriate.
14. **[slightly negative, 3/5] Task result downcast mismatch silently disappears** — invariant failure can leave async state stuck; report loudly even if ordinary construction prevents it.
15. **[negative, 4/5] PAM ignores descriptor-inheritance setup failure** — helper may start without its communication channel; check and clean up child on failure.
16. **[slightly negative, 3/5] PAM invalid C strings become empty strings** — bad config is silently transformed at FFI boundary; reject explicitly.
17. **[negative, 4/5] Public mutable scene chunks bypass hash-maintaining methods** — real invariant leak if callers mutate; check usage before changing API.
18. **[slightly negative, 3/5] Thread-local last-runtime makes Copy signals context-ambient** — surprising multi-engine behavior, though epoch checks and guard API mitigate it. Validate actual public usage.
19. **[slightly negative, 3/5] Manual disposal of Copy signals accepts abandoned slots** — potential long-lived memory/slot growth. Measure churn and audit owners; not automatically a leak bug for bounded scopes.
20. **[negative, 4/5] Runtime teardown intentionally forgets remaining closures** — significant lifecycle escape hatch, but may be safer than re-entrant destruction. Confirm leftovers are exceptional and tested.
21. **[slightly negative, 3/5] Observer unwind cleanup can be skipped on failed try-borrow** — plausible panic-recovery defect; verify borrow state at catch sites before asserting it occurs.
22. **[negative, 4/5] Worker pool has unbounded job queue** — bounded worker count does not bound memory/backlog; assess expected burst limits and backpressure policy.
23. **[slightly negative, 3/5] Pool startup fallback runs jobs synchronously** — surprising latency/thread-affinity change on resource pressure; potentially intentional availability behavior.
24. **[slightly negative, 3/5] DDC update spawns thread and enumerates monitors per setter** — likely poor interactive behavior and stale-write races; confirm call frequency and backend constraints.
25. **[slightly negative, 3/5] HTTP retry policy parses display strings** — brittle classification can change with wording; use typed status where possible.
26. **[slightly negative, 3/5] HTTP client discards invalid base URL** — configuration error can be hidden or deferred; validate at construction/call boundary.
27. **[slightly negative, 3/5] Asset identity hashes native path encoding** — cross-platform cache identity concern only if portable identity is promised; scope that contract first.
28. **[slightly negative, 3/5] Generic compiler hard-codes image artifact semantics** — true abstraction mismatch if non-image processors are intended; otherwise name/document it image-only.
29. **[slightly negative, 2/5] Empty platform roots paired with backend descriptions** — primarily misleading support claims, not runtime defect; document placeholder status and check release messaging.
30. **[slightly negative, 3/5] AT-SPI registration exposes only a partial surface** — staged implementation is valid, but capability claims must be explicit to avoid client incompatibility.
31. **[slightly negative, 1/5] Empty Android/macOS readmes imply backend completeness** — low-risk documentation issue; consolidate with platform-placeholder documentation rather than separate implementation work.
32. **[slightly negative, 2/5] Artifact writes sync file but not parent directory** — relevant only if power-loss durability is promised; align implementation and contract.
33. **[slightly negative, 3/5] DNS is not actually bounded by connect timeout** — blocking resolution may overrun budget; clarify promise or use cancellable resolver.
34. **[slightly negative, 3/5] TCP transport tries only first resolved address** — reliability issue on multi-address hosts; assess intended network scope.
35. **[negative, 4/5] Wayland unsafe `'static` surface target relies on external lifetime** — serious API hazard but may be imposed by wgpu; keep unsafe boundary narrow and verify every caller.
36. **[slightly negative, 2/5] Peak-level range is documented but not enforced** — validate only if producers are not already contractually constrained; avoid redundant clamping.
37. **[slightly negative, 2/5] “Ready” monitor can contain no usable metrics** — naming/API ambiguity; may be intentional event-readiness semantics.
38. **[slightly negative, 2/5] Audio peak API may yield zeros on current backend** — capability discoverability issue, not necessarily incorrect behavior; expose unsupported separately if callers need it.
39. **[slightly negative, 2/5] Response cap combines headers and body** — limits may behave unexpectedly; clarify intended cap and parse headers with a separate bound.
40. **[slightly negative, 2/5] Locale sort recomputes allocated keys in comparator** — clear avoidable work, but benchmark before changing.
41. **[slightly negative, 2/5] Chunked decoder copies each chunk** — plausible transient allocation cost; optimize only if response sizes/profiling justify complexity.
42. **[slightly negative, 2/5] Locale retry exponent caps at 16 doublings** — only wrong for custom high caps; test/document config edge.
43. **[slightly negative, 2/5] Wayland platform code excluded from default workspace checks** — coverage gap, not code smell; ensure CI/release checks explicitly build parked manifests.
44. **[neutral, 1/5] Platform stubs and shims are easy to confuse** — documentation/release clarity issue; distinguish intentionally empty backends from forwarding compatibility crates.
45. **[slightly negative, 1/5] PAM startup failure leak is bounded to helper process** — severity is lower than a host-process leak, but still worth fixing with item 4.
46. **[neutral, 1/5] Runtime has many unrelated subsystem fields** — plausible coupling concern, but the single-threaded lifecycle owner may be deliberate. Do not split absent concrete change friction.
47. **[slightly negative, 2/5] Build-window begin/end pairing is imperative** — RAII could improve early-return safety; inspect all call paths and nested semantics before redesign.
48. **[slightly negative, 2/5] Broad callback registry clones callbacks per post-layout run** — allocation concern only if callback counts or frame profile make it material.
49. **[neutral, 1/5] Runtime scratch workspaces use take/restore** — intentional recursion/allocation avoidance may be clever; benchmark and preserve if beneficial.
50. **[slightly negative, 2/5] Signal values use Any and panic on mismatch** — dynamic typing is the cost of heterogeneous slots; encapsulation makes the invariant plausible, so focus on diagnostics.
51. **[slightly negative, 2/5] Pass chains use `Arc<Vec<Box<dyn Pass>>>`** — representation has overhead, but uniformity and cheap clones may justify it; measure before redesign.
52. **[slightly negative, 2/5] Scene chunk hashing depends on construction path** — possible invariant complexity; verify hash consumers and make finalization explicit only if paths cause errors.
53. **[slightly negative, 1/5] Empty scene chunks use zero bounds** — special-case semantics deserve clarity; change only if zero bounds are observably ambiguous.
54. **[slightly negative, 1/5] Scene buffer pool uses unexplained thresholds** — policy constants are not defects by themselves; name them and retain benchmark rationale.
55. **[slightly negative, 2/5] DBus property helpers differ in error handling** — potentially confusing duplicate APIs; consolidate only if semantics truly should match.
56. **[slightly negative, 2/5] Write-behind queue has linear membership/removal** — O(n) behavior is real, but likely fine at small cardinality; benchmark realistic pending sets.
57. **[slightly negative, 1/5] Network rates compare interfaces quadratically** — same caveat: usually tiny n; optimize only for demonstrated scale.
58. **[neutral, 1/5] Stable proc-macro whitespace recovery reparses input** — clever stable-toolchain workaround with correspondence risk; retain gated tests and fallback coverage.
59. **[neutral, 1/5] Generated manifest metadata may obscure authoritative manifest** — verify regeneration workflow; this is maintenance clarity, not proof of wrong configuration.
60. **[neutral, 1/5] Tests/probes may obscure production inventory** — convention/documentation issue; co-location itself is often beneficial.

### Positive / preserve unless evidence says otherwise

1. **[positive, 5/5] Secret has validated text and CString forms with redacted Debug** — deliberate redundancy closes a real FFI and credential-logging hazard.
2. **[positive, 5/5] Remote image dimensions checked before and after decode** — strong defense against hostile compressed inputs.
3. **[positive, 5/5] Trash restore rereads and validates stored metadata** — treats editable on-disk records as untrusted and prevents overwrite.
4. **[positive, 5/5] Sleep inhibitors own shared file-descriptor leases** — Rust ownership models the kernel lock lifetime cleanly.
5. **[positive, 5/5] File watcher/pump/item registrations use explicit leases** — lifecycle tied to owners is a strong pattern (where cancellation is actually implemented).
6. **[positive, 5/5] HTTP framing uses explicit variants** — makes wire framing distinctions hard to confuse.
7. **[positive, 5/5] Wayland delegates protocol ownership to the host** — narrow seam avoids duplicating protocol machinery; unusual is not bad.
8. **[positive, 5/5] Image bake/load agree on premultiplied RGBA** — shared convention prevents double conversion and alpha bugs.
9. **[positive, 5/5] Compiler freshness checks source bytes and engine version** — catches both source edits and toolchain/engine changes.
10. **[positive, 5/5] Asset identity separates task identity from source freshness** — intentional stable IDs with refreshed artifacts are a coherent cache/journal model.
11. **[positive, 5/5] PAM isolates native library and conversation state in a helper process** — extra plumbing buys a meaningful crash/linkage boundary.
12. **[positive, 5/5] DBus ObjectManager merges partial updates** — matches protocol semantics and preserves unrelated cached properties.
13. **[positive, 5/5] Pump snapshots callbacks before invoking them** — permits safe reentrant registration without holding a mutable registry borrow.
14. **[positive, 5/5] Persistent keys use injective escaping** — avoids path traversal and lossy-name collisions.
15. **[positive, 5/5] Notification histories are bounded and tracked IDs replace in place** — explicit memory policy and identity behavior.
16. **[positive, 5/5] Field keeps editable text mounted beneath placeholder** — preserves selection/focus state rather than swapping stateful nodes.
17. **[positive, 5/5] Focus reachability derives from current geometry** — avoids a mirrored signal that could drift from layout.
18. **[positive, 5/5] AT-SPI conversion is pure and independently tested** — separates deterministic mapping from bus integration.
19. **[positive, 5/5] Wayland protocol copies have a synchronization test** — catches drift that Rust type checking cannot.
20. **[positive, 5/5] Asset compiler expansion lives in a normal support library** — makes macro logic testable and reusable outside proc-macro context.
21. **[positive, 4/5] Retained scenes use bounded chunks and only reclaim uniquely owned buffers** — clever ownership-aware reuse supports cache sharing.
22. **[positive, 4/5] Runtime task jobs carry run identity** — useful context propagation across worker threads.
23. **[positive, 4/5] Store distinguishes queued-but-not-persisted from success** — honest degraded-operation reporting; caller-thread fallback preserves writes.
24. **[positive, 4/5] Monitor separates reachability from first sample** — avoids carrying rate baselines across outages.
25. **[positive, 4/5] Hot reload validates runtime identity as well as ABI fingerprint** — extra check is justified if cross-runtime loading is possible.
26. **[positive, 4/5] MPRIS parsing tolerates common wire-type drift at the boundary** — pragmatic interoperability kept out of view logic.
27. **[positive, 4/5] UPower tracks each device by object path and removes it as a unit** — explicit ownership avoids hotplug lifecycle leaks.
28. **[positive, 4/5] Platform shims re-export backend APIs** — simple compatibility layer keeps downstream imports stable.
29. **[positive, 4/5] Locale normalization delegates BCP-47 grammar to a dedicated library** — small boundary adaptation, not a bespoke parser.
30. **[positive, 4/5] Frame coverage distinguishes structural defects from planner claims** — reports only what the renderer can actually prove.
31. **[positive, 4/5] Image task identity includes spec revision and parameters** — deliberate contract is pinned by tests.
32. **[positive, 4/5] Architecture lint and focused probes make constraints executable** — policy-heavy, but useful when it catches real boundary regressions.
33. **[positive, 3/5] Geometry passes have a semantic container** — domain distinction can clarify phase intent despite generic internals.
34. **[positive, 3/5] Scene vector capacity is pooled rather than always discarded** — reasonable allocation reuse with aliasing guard.
35. **[positive, 3/5] Translation-only chunk caching normalizes placement** — clever reuse without multiplying cache entries for translated geometry.
36. **[positive, 3/5] Image/task checks and protocol mapping have headless tests** — deterministic tests reduce dependency on live services/devices.

These scores cover all 35 entries in the “Most odd” and “Odd, potentially
costly” sections, plus all 36 numbered positive examples. Related duplicate
findings are intentionally cross-referenced rather than counted as separate
bugs. This ranking does not claim exhaustive repository coverage: the existing
review boundary below is still the correct statement of audit scope.

This is an evolving design-review inventory, not a claim that every file in the
repository has been exhaustively audited. Findings are anchored to source and
sorted from most concerning to least. “Odd” is not synonymous with “wrong”:
some entries describe deliberate tradeoffs that deserve explicit rationale.

## Most odd / strongest design questions

- **One runtime struct owns many unrelated subsystems** —
   `crates/core/riode-core/src/reactive/runtime.rs:83-243` stores signal graph
   state, observer/effect indexes, hook state, build/reload ownership, ticker
   registry, viewport, clipboard, motion handoff, geometry snapshots, post-layout
   work, and task channels. Its methods then span those domains. This concentrates
   lifecycle coordination but creates a large coupling surface: a change to
   unrelated frame services must understand the same runtime and borrow model.
   Consider whether subsystem state can be composed behind narrower owners while
   keeping the intentional single-threaded runtime boundary.

- **Thread-local “last active runtime” makes a `Copy` handle ambient** —
   `crates/core/riode-core/src/reactive/ambient.rs:16-25,46-80` keeps a stack for
   driven regions plus a separate weak pointer to the most recently created or
   guarded runtime for out-of-region access. The epoch checks fail loudly rather
   than silently crossing engines, which is good; nevertheless, which engine an
   ordinary `Signal::get()` resolves to depends on thread-local history. The
   approach is surprising for multi-engine setup/tests and requires the explicit
   `engine.guard(...)` escape hatch. Compare with handles that retain a runtime
   owner or APIs requiring an explicit context; the current choice is evidently
   optimized for cheap `Copy` handles.

- **Manual teardown of `Copy` signal slots, with leaks accepted by default** —
   `crates/core/riode-core/src/reactive/runtime.rs:801-827` says plain signal
   handles cannot dispose on drop because they are `Copy`; owners must explicitly
   dispose, and undisposed values are never reused. This is a real ownership
   tradeoff, not just an implementation detail. Audit high-churn signal creation
   sites for explicit disposal and document which owner is responsible. Stale
   generation checks prevent aliasing, but do not recover abandoned slots.

- **Intentional `mem::forget` during runtime destruction** —
   `runtime.rs:1136-1146` leaks any remaining recompute closures rather than
   dropping them, because their nested handle drops could re-enter a
   half-dropped runtime. The comment limits this to teardown leftovers, but
   “forget to avoid re-entrant destruction” is a significant lifecycle escape
   hatch. A future design could make teardown explicit/two-phase and drain
   registrations while the runtime is still valid. Confirm the leftover path is
   exceptional and covered by tests.

- **Explicit frame/build windows are paired by permissive imperative calls** —
   `runtime.rs:480-527` has `begin_build_window()` and `end_build_window(commit)`;
   unmatched closes are silently ignored, and nested closes defer semantics to
   the outermost call. The generation sweep is powerful, but callers must pair
   calls and pass a meaningful boolean. An RAII guard with explicit `commit()`
   / `abort()` could make early returns and panic paths safer and the outcome
   clearer.

- **Observer stack cleanup is distributed across unwind guards and try-borrows** —
   `runtime.rs:21-53,943-956` uses a guard, but its `Drop` only truncates if
   `try_borrow_mut()` succeeds. If the runtime is still borrowed while unwinding,
   cleanup is skipped, potentially leaving observer state behind. The comment
    identifies panic recovery as important; evaluate whether guard lifetime and
    borrow ownership guarantee the try-borrow succeeds at actual catch sites.

- **PAM conversation state leaks when `pam_start_confdir` fails** —
  `crates/toolkit/riode-toolkit-auth/src/pam_child.rs:159-181` converts a boxed
  `Conversation` to a raw pointer before starting PAM. On a nonzero start status,
  the function sends `StartFailed` and returns without reclaiming that pointer.
  The helper process is short-lived, limiting the leak's lifetime, but this is
  still a real ownership hole on a failure path. Reconstruct/drop the box on
  failure, while ensuring PAM did not retain the callback state.

- **File-store “durable acknowledgement” is stronger than its filesystem write path** —
  `crates/toolkit/riode-toolkit-store/src/backend.rs:15-18` defines `Ok` as
  surviving a crash, but `crates/toolkit/riode-toolkit-store/src/backend/files.rs:78-87`
  only writes a temp file and renames it; it does not sync the file or parent
  directory. Atomic visibility is not the same as power-loss durability. Either
  sync the data and directory as required by the contract or weaken/document the
  guarantee for this backend.

- **Trash name allocation and rename are not one no-clobber operation** —
  `crates/toolkit/riode-toolkit-xdg/src/trash.rs:79-99,196-218` checks
  `files/<name>.exists()` to select a free name, then later renames into that
  path. Concurrent trash operations can select the same name; on Unix a rename
  may replace the first file. Use an atomic no-replace rename or reserve names
  with exclusive creation before moving the source.

- **Storage reads collapse every I/O error into “key absent”** —
  `crates/toolkit/riode-toolkit-store/src/storage.rs:165-173` implements raw reads
  with `std::fs::read(...).ok()`. A permission error, transient device failure,
  or directory issue is indistinguishable from `NotFound` to typed callers, so
  they may report a default value or “missing” instead of a storage failure.
  Return a `Result<Option<_>>` at the storage boundary and let callers choose
  which errors are recoverable.

- **Wayland poll errors are treated as ordinary idle timeouts** —
  `crates/platforms/riode-platform-wayland/src/runner.rs:292-302` maps every
  non-positive `poll` result to `false`; it neither distinguishes `EINTR` from
  permanent descriptor errors nor reports `POLLERR`/`POLLHUP` explicitly.
  A broken descriptor can keep the loop alive doing periodic hot-reload work
  rather than exiting with the connection failure. Handle interruption and
  terminal poll conditions separately.

- **Placeholder platform readmes advertise backends without stating their stub status** —
  Android and macOS platform readmes currently say only “platform backend for the
  Aurora UI engine” (`crates/platforms/riode-platform-android/README.md:1-5`,
  `crates/platforms/riode-platform-macos/README.md:1-5`), although the inspected
  library roots are empty. This compounds the earlier workspace-exclusion
  ambiguity: a reader cannot tell whether support is implemented, experimental,
  or planned. Label the crates explicitly as placeholders until they build and
  present a surface.

- **Renderer cache rebase arithmetic can overflow or underflow silently** —
  `crates/engines/riode-engine-wgpu/src/cache/ops.rs:25-39,83-104` shifts
  frame-global `u32` vertex and bind indices with unchecked addition/subtraction.
  Correctness currently depends on buffer sizes and matching localization bases
  staying in range; a violated invariant can wrap in release builds and point a
  draw at unrelated geometry. Consider checked arithmetic with an invariant
  failure path, particularly at cache replay boundaries.

- **Platform crate roots are completely empty despite platform-specific package descriptions** —
  `crates/platforms/riode-platform-windows/src/lib.rs`,
  `.../riode-platform-android/src/lib.rs`, and
  `.../riode-platform-ios/src/lib.rs` contain no source lines; their manifests
  describe them as platform backends. Unlike a thin forwarding shim, these
  packages currently expose no implementation or API. Mark them as planned
  placeholders or exclude them from claims of supported targets.

- **Process output is bounded per line and in retained scrollback, but not while queued for pumping** —
  `crates/toolkit/riode-toolkit-io/src/process.rs:22-26,173-195` limits a record
  and caps the displayed feed, but each stdout/stderr reader emits every record
  into `riode-toolkit-common/src/bridge.rs:19-20,138-144`, whose `VecDeque` has
  no capacity. `pump()` drains at most 256 records per call, so a noisy child
  can outrun the frame loop and grow queued memory without bound even though the
  visible feed is bounded. Consider coalescing/drop policy or a bounded queue
  with explicit overflow signaling.

- **Artifact loading accepts trailing bytes after the declared payload** —
  `crates/maio/maio-compiler/src/artifact/mod.rs:174-191` checks that the
  declared payload fits, then copies only that prefix; it never requires the
  payload end to equal the file length. A truncated/extended or concatenated
  artifact can therefore be treated as valid while silently ignoring bytes.
  Require exact length (or explicitly version/document extension data).

- **Benchmark “per invocation” diagnostics are process-global cumulative counters** —
  `crates/riode-bench/src/store.rs:14-40,393-408` keeps operation counts in
  static atomics and prints the totals whenever any `BenchStore` drops. In a
  command that opens more than one store (or reopens after an error), later
  lines include prior store lifetimes, despite the comment describing the last
  line as the invocation’s full cost. Snapshot/reset counters per command or
  label the output as process-cumulative.

- **Accessibility registration presents a deliberately partial AT-SPI surface** —
  `crates/core/riode-a11y/src/socket.rs:38-49,76-122` registers the application
  and serves a custom `GetItems` snapshot, while `bridge.rs:31-37` explicitly
  notes that standard object properties/accessors and change wiring remain to
  be added. This is a useful staged seam, but registration can look like full
  AT-SPI support to clients that expect the standard accessible interfaces;
  document that limitation in the public capability contract.

- **Asset JIT deduplication inserts before an unchecked thread spawn** —
  `crates/core/riode-image-assets/src/loader.rs:103-111` inserts the ID in the
  process-wide `IN_FLIGHT` set, then calls `std::thread::spawn` without a
  recoverable spawn-error path. If thread creation panics, the ID is never
  removed and later requests permanently suppress retries. Use
  `thread::Builder::spawn` and remove the marker on failure (or guard the
  marker with an RAII lease).

- **Each JSON config starts an immortal polling thread with no disposal path** —
  `crates/toolkit/riode-toolkit-io/src/config.rs:86-107` spawns a thread that
  sleeps and checks the file every 500 ms forever. It captures the path, bridge
  sender, and pending slot, but no cancellation token tied to the `JsonConfig`
  owner; dropping the config therefore leaves the watcher and its bridge queue
  alive. Repeatedly opening/closing configs accumulates threads and file probes.
  Add a shared cancellation/drop lease and stop the loop when the last owner is
  disposed.

- **Atomic `FileView` writes share one predictable temp path per process and target** —
  `crates/toolkit/riode-toolkit-io/src/file_view.rs:111-130` names the temp
  file from the target basename and process ID, then opens it with
  `File::create` (not exclusive creation). Concurrent writes through cloned
  views can truncate/interleave the same temporary file and race its rename;
  one writer may publish the other's bytes or fail after the temp has moved.
  Add a per-write unique suffix and create the temp with `create_new`.

- **A failed initial logind enumeration leaves availability false even if live signals arrive** —
  `crates/toolkit/riode-toolkit-system/src/logind.rs:208-229` only emits
  `InitialSessions` (which marks availability) when `ListSessions` succeeds;
  on error it logs and proceeds to subscribe to manager signals. The
  `SessionNew` branch updates sessions but never availability, so a functioning
  signal stream can coexist indefinitely with `available == false`. Consider
  separating bus reachability from snapshot completeness or marking the head
  available when the signal subscription is established.

- **The “generic” asset compiler writes every processor result as an image artifact** —
  `crates/maio/maio-compiler/src/lib.rs:36-41,184-195` lets the registry
  dispatch by arbitrary task kind, but `TaskProcessor` returns only dimensions
  and bytes and `process_task` hard-codes `ArtifactKind::Image` and
  `AlphaKind::Premultiplied`. A registered shader/font processor would silently
  produce an image-tagged artifact with no way to declare its format semantics.
  Either make the compiler explicitly image-only or include artifact kind and
  alpha/opaque payload semantics in the processor result.

- **The CLI accepts arbitrary list-filter strings but silently treats unknown values as “all”** —
  `crates/maio/maio-cli/src/args.rs:57-66` stores the filter as an unrestricted
  `String`, while `runner.rs:78-85` only branches for `pending` and `completed`;
  every typo (for example `--filter completd`) therefore falls through and
  displays all tasks. Model the filter as a clap `ValueEnum` or reject unknown
  values explicitly so automation does not mistake an unfiltered result for a
  requested subset.

- **A “bounded worker pool” uses an unbounded job channel** —
  `crates/core/riode-core/src/reactive/task/pool.rs:17-20,28-32` calls this a
  bounded shared pool, but `mpsc::channel` is unbounded: worker count is capped,
  queued jobs are not. A burst of submissions can therefore accumulate arbitrary
  queued closures/results and memory. If unbounded queueing is intentional, rename
  the property as bounded concurrency; otherwise add backpressure or a queue limit
  with an explicit overload policy.

- **Worker-pool startup failure changes task execution onto the submitter thread** —
  `task/pool.rs:46-51,90-98` deliberately runs the job synchronously if no worker
  can start. This avoids dropping work, but changes `spawn_task`'s latency and
  thread-affinity behavior based on machine resource pressure. A UI event handler
  can unexpectedly execute expensive user work inline. Consider surfacing an
  execution-mode/error signal or documenting this as part of the task API.

- **Task result type mismatch is silently discarded** —
  `crates/core/riode-core/src/reactive/task.rs:99-105` uses `if let Ok(value) =
  value.downcast::<T>()` and otherwise drops the result without reporting an
  incident. The closure pairing should make mismatch impossible in normal use,
  but the `Any` boundary means it is still an invariant; fail loudly or record
  diagnostics instead of leaving the associated async state potentially stuck.

## Odd, potentially costly, or worth challenging

- **Retry policy classifies HTTP failures by their display string** —
  `crates/toolkit/riode-toolkit-query/src/retry.rs:91-102` retries every
  `HookError::Backend` except messages beginning with `"http 4"`. The comment
  describes status semantics, but the variant exposes only a message here, so
  wording changes or differently formatted status codes change retry behavior.
  Prefer a typed HTTP status/error category and make the policy match that type.

- **Wayland surface lifetime is represented as `'static` behind an unsafe API** —
  `crates/platforms/riode-platform-wayland/src/surface_target.rs:44-67`
  unsafely marks raw-pointer handles `Send + Sync` and returns
  `SurfaceTarget<'static>`, with safety depending on caller-owned display/surface
  outliving the created graphics surface. This may be required by wgpu's target
  API, but the lifetime guarantee is necessarily external and easy to violate.
  Keep the unsafe constructor narrow, preserve its safety docs at call sites, and
  consider a guard/owner wrapper if the platform API can express ownership.

- **Exponential backoff truncates the exponent at an arbitrary 16 doublings** —
  `crates/toolkit/riode-toolkit-query/src/retry.rs:23-31` caps the shift at 16,
  then applies the duration cap. With the default 200 ms base this is harmless
  because the cap is reached much earlier; for custom configurations with a
  large cap, delays plateau at `base * 2^16` without matching the documented
  “capped at cap” schedule. Use checked/saturating duration arithmetic that
  reaches the configured cap, or document the maximum exponent.

- **TCP transport tries only the first resolved address** —
  `crates/toolkit/riode-toolkit-net/src/transport.rs:84-105` calls
  `to_socket_addrs()`, takes `.next()`, then connects to that address. Hosts with
  multiple A/AAAA results may have a reachable later address but fail because the
  first is unavailable. Iterate addresses within the remaining connect budget
  (and preserve cancellation) or document the single-address policy.

- **Locale-aware sorting recomputes and allocates both keys inside the comparator** —
  `crates/toolkit/riode-toolkit-intl/src/formatting.rs:90-94` invokes a
  `Fn(&T) -> String` key extractor on every comparison. Sorting N elements may
  therefore allocate O(N log N) temporary strings, even if each key is stable.
  Decorate-sort-undecorate (compute each key once) would preserve the locale
  collation while reducing repeat work.

- **Network rates search the previous interface list linearly for every interface** —
  `crates/toolkit/riode-toolkit-monitor/src/head.rs:152-167` uses `find` for
  every later interface, making the comparison O(n²). Typical interface counts
  are small, so this is likely acceptable, but a keyed map would be clearer if
  monitoring virtual/container-heavy hosts is a target.

- **A “ready” monitor can publish default values for missing metrics** —
  `head.rs:97-118` marks availability ready on every `Sample`, even if `cpu`,
  `mem`, and `load` are all `None` and `net` is empty. The event comment says
  fields can be individually unreadable, so ready means “some sample event
  arrived,” not necessarily that any metric is usable. Either encode sample
  quality in readiness or make that narrower meaning explicit in the API/docs.

- **Several platform libraries are currently empty or forwarding-only** —
  `crates/platforms/riode-platform-windows/src/lib.rs` and the Android/iOS/macOS
  `src/lib.rs` files contain no implementation; `crates/shims/riode-wayland/src/lib.rs`
  only re-exports its platform crate. They may be deliberate placeholders or
  generated/build staging points, but package names and descriptions can suggest
  completed platform support. Mark them explicitly as stubs in crate docs/readmes
  and gate release claims on actual platform checks.

- **Asset identity hashes platform-native path encoding** —
  `crates/maio/maio-core/src/task.rs:64-78` feeds `OsStr::as_encoded_bytes()`
  into the content-addressed ID, while the path docs say journal paths should
  survive moving a checkout and be readable on a second machine (`:25-29`).
  Native path encodings/separators can differ across operating systems, making
  the same logical workspace-relative path hash differently. Normalize a
  workspace-relative path to a specified portable representation before hashing
  if cross-platform cache identity is intended.

- **The HTTP client silently discards an invalid base URL** —
  `crates/toolkit/riode-toolkit-net/src/client.rs:174-178` uses
  `and_then(|text| Url::parse(text).ok())`; an invalid configured base becomes
  `None`, which can defer failure or alter request interpretation instead of
  reporting a configuration error. Make `call` fallible, or validate at builder
  time and preserve the error for the first request.

- **DBus property helpers duplicate the same operation with different diagnostics** —
  `crates/toolkit/riode-toolkit-dbus/src/connection.rs:140-177` has
  `fetch_one` and `fetch_property`, both issuing `Properties.Get` and returning
  `Option<OwnedValue>`, but one logs proxy-construction errors while the other
  suppresses all errors. Consolidate them or give their distinct failure
  semantics explicit names/types.

- **Each DDC brightness update starts a fresh OS thread and re-enumerates displays** —
  `crates/toolkit/riode-toolkit-display/src/ddc.rs:46-67` handles every setter call
  by spawning a thread, enumerating all monitors, reading brightness, then writing.
  A slider emitting frequent updates can create a thread/I²C backlog, and older
  writes may race newer desired values. A per-monitor latest-value queue on a
  bounded backend worker would better match interactive control semantics.

- **Peak-level range is documented but not enforced at the head boundary** —
  `crates/toolkit/riode-toolkit-sound/src/peaks.rs:7-15,65-74` documents each
  channel as 0..=1 and stores backend-provided levels verbatim. If backends can
  report out-of-range, NaN, or inconsistent channel counts, consumers must
  defend themselves. Either validate/clamp here or clearly state the backend
  contract and test that each producer honors it.

- **The audio peaks API exists before the current backend can produce samples** —
  `peaks.rs:94-98` states that the CLI backend has no peak column and the native
  PipeWire backend is reserved. The observation-driven API is testable and
  backend-agnostic, but callers can subscribe successfully and receive only
  zeros indefinitely. Surface backend capability/availability separately so
  “no samples supported” is distinguishable from silence.

- **DNS resolution is described as inside the connect budget but cannot be timed out** —
  `crates/toolkit/riode-toolkit-net/src/transport.rs:80-96` starts the timer before
  `ToSocketAddrs`, then checks elapsed time after the blocking resolver returns.
  This enforces the remaining budget for the socket connect, but a stalled resolver
  can still exceed `Limits::connect` arbitrarily. The comment’s stated promise is
  stronger than the implementation. Use a cancellable/asynchronous resolver or
  document that DNS latency is only detected after completion.

- **Response buffering caps headers and body together as “max_body”** —
  `transport.rs:136` reads the whole wire response through `read_capped`, which
  rejects at `bytes.len() > limits.max_body` (`:174-195`), before body framing
  and decoding enforce the body limit separately. Large headers therefore consume
  body budget, while there is no distinct header-size limit. Separate bounded
  header parsing from body streaming/buffering and give the header cap its own
  name.

- **Chunked decoding temporarily holds each chunk twice** —
  `crates/toolkit/riode-toolkit-net/src/body.rs:99-125` allocates a `Vec` for
  each chunk, fills it, then copies it into the accumulated body. A response near
  the configured limit can incur substantial transient extra allocation/copy
  cost. Reading each chunk directly into a reserved body tail would avoid this;
  retain the current form if its simpler truncation/error accounting is preferred.

- **Write-behind queue maintains FIFO order with linear membership/removal** —
  `crates/toolkit/riode-toolkit-store/src/write.rs:25-32,53-61,79-92` stores
  ordered keys in a `Vec`, checks duplicates with `contains`, and removes
  acknowledged keys with `retain`. This gives deterministic first-enqueue order
  and simple partial-failure semantics, but enqueue/flush bookkeeping is O(n) per
  key and can become O(n²) over a large pending set. Consider an indexed queue if
  pending cardinality can grow materially.

- **Artifact writes sync the file but not necessarily its directory entry** —
  `crates/maio/maio-compiler/src/artifact/mod.rs:144-170` writes a sibling temp,
  calls `sync_all()` on the file, and atomically renames it. This is robust against
  partial files, but crash durability of the rename may also require syncing the
  parent directory on filesystems where that guarantee matters. Clarify whether
  “atomic replacement” or “survives power loss” is the contract.

- **Platform check coverage is easy to misread as present coverage** —
  `Cargo.toml:37-50` excludes platform crates, while
  `crates/platforms/riode-platform-wayland/src/backend.rs` contains an active
  `Backend` implementation. The exclusion is documented, but a developer seeing
  ordinary workspace commands pass could infer this code is built. Keep explicit
  CI jobs for platform manifests and report their status separately from workspace
  defaults.

- **Platform crates are deliberately excluded from the workspace default** —
   root `Cargo.toml:31-50,52-66` describes platform/shim crates as “parked” and
   excludes them so they keep independent dependency versions and lockfiles.
   This keeps the default build focused, but makes workspace-wide checks an
   incomplete proxy for whether shipped platform targets compile. The policy is
   documented unusually well; make sure CI or a release checklist separately
   exercises the parked manifests.

- **Stable proc-macro whitespace recovery reparses the input** —
   `crates/core/rstml/src/rawtext_stable_hack.rs:1-4` explains that the feature
   parses input twice on stable, then structurally matches the second parse back
   onto the first (`:33-48`). This is a pragmatic response to missing span
   information, and gracefully tolerates disagreement, but it makes syntax-tree
   correspondence and editor/compiler span behavior part of the macro contract.
   Keep the feature gated and ensure fallback spacing is tested for mismatched
   node shapes.

- **Hand-written internals appear to retain generated manifest metadata** —
    `crates/core/rstml/Cargo.toml:1-10` says the manifest is Cargo-normalized and
    directs maintainers to `Cargo.toml.orig`, but the repository also contains
    source edits in `crates/core/rstml/src/`. This may be intentional vendoring,
    yet it is easy to edit the wrong manifest or lose package configuration on
    regeneration. Confirm the authoritative manifest and record the regeneration
    workflow close to the crate.

- **Tight frame loop avoids recursion by carrying scratch workspaces in runtime** —
    `runtime.rs:125-130,1005-1056` retains a visited set and explicit stack across
    invalidation passes to avoid allocations and recursive depth. This is a
    sensible optimization, but it adds mutable scratch state and uses
    `mem::take`/restore to work around borrowing. The complexity should stay
    benchmark-backed; if the allocation saving is immaterial, local temporaries
    could be simpler.

- **Signal APIs use dynamic type erasure and panic on type mismatch** —
    `runtime.rs:70-73,764-798,978-982` stores values as `Box<dyn Any>` and
    downcasts at access time, with invariant failures expressed as panics. This
    permits heterogeneous arena slots and cheap typed handles, but pushes type
    correctness from compile time to runtime. Generational IDs catch stale slot
    reuse, not a handle/value type mismatch; keep constructors and IDs strongly
    encapsulated.

- **A broad callback registry is copied before every post-layout run** —
    `runtime.rs:404-416,1088-1094` clones every callback `Rc` into a fresh
    `Vec` each time so callbacks may re-enter the runtime safely. This is a clean
    borrow-safety boundary, but allocates proportional to the registered callback
    count per frame. If this path becomes hot, consider a reusable snapshot buffer
    or a registry representation with safe mutation semantics, after measuring.

- **PAM C-string conversion silently turns invalid configuration into empty strings** —
  `crates/toolkit/riode-toolkit-auth/src/pam_child.rs:167-177` uses
  `CString::new(text).unwrap_or_default()` for the service, user and config
  directory. An interior NUL is thus converted to an empty C string and sent to
  libpam rather than producing a clear start error. This resembles the password
  failure the `Secret` type was designed to prevent; validate these fields before
  entering FFI and return `StartFailed` on invalid input.

- **PAM child descriptor inheritance ignores `fcntl` failure** —
  `crates/toolkit/riode-toolkit-auth/src/pam_fork.rs:55-60` clears
  `FD_CLOEXEC` but discards the result. If the operation fails, the helper starts
  without its communication descriptor, and the parent only sees a later pipe
  failure. Check the return value and close/reap the spawned child on setup error.

- **`Arc<Vec<Box<dyn Pass>>>` for immutable pass chains** — `crates/core/riode-core/src/foundation/shape.rs:16-18`
   uses an `Arc` around a heap-allocated `Vec`, whose entries are individually
   boxed trait objects. This makes cloning cheap, but adds an allocation for the
   vector and typically one per pass, while `Arc`'s atomic sharing can be
   unnecessary if the UI-thread-only constraint is fundamental. The file itself
   documents that constraint in its `arc_with_non_send_sync` allowance. Compare
   this representation with the other phase chains and measure before changing
   it; the uniform representation may be intentional.

- **Content hashing split between construction paths** — `crates/core/riode-core/src/scene/scene.rs:41-52`
   memoizes a hash in `push_chunk` only if the chunk does not already have one,
   while comments distinguish rebased, ad-hoc, and replayed chunks. This is
   thoughtful caching, but means correctness and cost depend on how a chunk was
   produced. A single explicit “finalize/hash” boundary could make that invariant
   easier to reason about.

- **Empty scene chunks are created with zero bounds** — `scene.rs:55-65`
   lazily creates a chunk with `ResolvedRect::ZERO` when `Scene::push` is used.
   The API does not express that such a chunk is unbounded/unknown, so callers
   and downstream code must know this special construction path. Consider
   whether ad-hoc commands should require bounds or use an explicit variant.

- **Public mutable storage plus read-only slice façade** — `scene.rs:9-14`
   exposes `pub chunks: Vec<SceneChunk>` and also implements `Deref<Target =
   [SceneChunk]>`. The public vector permits mutation that bypasses methods such
   as `push_chunk` (including its hash invariant), while `Deref` already makes
   read access ergonomic. This is a leaky invariant boundary; private storage
   with explicit mutation methods would be safer.

- **Safety contract is partly represented as comments, partly as fallbacks** —
   `crates/core/riode-core/src/hot_reload/contract.rs:60-98` resolves ABI
   functions unsafely after checking a runtime sentinel and fingerprint, but
   optional window metadata silently falls back on any symbol-resolution error.
   The distinction between required contract symbols and optional metadata is
   reasonable, but a broad `unwrap_or_else` can hide errors beyond “symbol
   absent.” A typed optional-symbol helper/error match could make that policy
   explicit.

- **Pool silently discards small buffers** — `scene.rs:68-87` only reclaims
   uniquely owned buffers with at least eight commands and caps the pool at 32.
   These thresholds may be good empirically, but they are unexplained policy
   constants; they make allocation behavior harder to predict. Name/document
   them and preserve benchmark evidence for the cutoffs.

- **Tests and probes are extensive enough to obscure production inventory** —
   many source trees co-locate numerous `*_tests.rs` and `*_probe.rs` files (for
   example `riode-core/src/foundation/path/`). This keeps tests close to the
   implementation and probe names may signal deliberate investigation, but
   probes can be mistaken for supported behavior or production modules. A clear
   convention for temporary/permanent probes would help.

## Odd but original, and plausibly deliberate

1. **A display list split into retained bounded chunks** —
   `crates/core/riode-core/src/scene/scene.rs` represents a scene as chunks and
   reclaims only uniquely owned buffers. This is unusual compared with a single
   flat command vector, but it directly supports retained/shared work and avoids
   reusing memory still referenced by a cache.

2. **Pool capacities instead of clearing every allocation** — `scene.rs:68-87`
   reuses command-vector capacity while refusing to pool shared chunks. The
   ownership check (`Arc::get_mut`) makes the aliasing rule visible in code,
   rather than relying on a global lifetime assumption.

3. **Geometry passes have a distinct semantic container** —
   `crates/core/riode-core/src/foundation/shape.rs:10-14,62-66` describes shape
   passes as the source of geometry consumed by later phases. Keeping this
   distinction in the domain API can be valuable even though the underlying
   trait-object representation is generic.

4. **Hot reload validates the runtime identity as well as an ABI fingerprint** —
   `crates/core/riode-core/src/hot_reload/contract.rs:47-75` checks a host
   sentinel address before accepting a matching ABI version. This is a
   nonstandard defense against loading a component bound to a different runtime
   instance; the additional check is justified if that is a real failure mode.

5. **The codebase makes architectural constraints executable** — the workspace
   has dedicated lint/configuration and many focused tests/probes. That can look
   unusually policy-heavy, but it makes boundaries and DSL behavior reviewable
   rather than leaving them solely in contributor folklore.

6. **Secrets use a validated dual representation at the FFI boundary** —
   `crates/toolkit/riode-toolkit-auth/src/secret.rs:29-69,96-108` holds both
   NUL-free Rust text and its `CString` view, validates construction and
   deserialization, and redacts `Debug`. It is slightly redundant storage, but
   intentionally closes a real class of “invalid password becomes empty
   password” bugs and prevents accidental credential logging.

7. **Jobs carry run identity across worker threads** —
   `crates/core/riode-core/src/reactive/task/pool.rs:10-15,64-71` tags each job
   with the submitting engine run so asynchronous failures are attributed to the
   right engine. This is a subtle but useful context-propagation seam.

8. **HTTP framing is represented as a type, not a boolean or sentinel** —
   `crates/toolkit/riode-toolkit-net/src/body.rs:14-23,31-65` distinguishes
   fixed-length, chunked, and close-delimited bodies, and separately names
   already-decoded framing for transports that remove transfer coding. This
   prevents call sites from silently confusing raw-wire and decoded-body rules.

9. **Store durability is part of the backend acknowledgement contract** —
   `crates/toolkit/riode-toolkit-store/src/backend.rs:9-18` explicitly defines
   `Ok(())` as surviving a crash, and the write-behind layer only retires a key
   after that acknowledgement. This is stricter than a generic key/value trait,
   but makes retry/loss semantics explicit rather than implied.

10. **Wayland backend deliberately delegates the surface protocol to the host** —
    `crates/platforms/riode-platform-wayland/src/backend.rs:1-11,20-23` limits
    its role to engine presentation policy and lets the embedder own protocol
    objects and the actual surface. That narrow seam is unusual for a platform
    crate, but avoids duplicating renderer/presentation machinery per platform.

11. **Locale normalization delegates grammar instead of hand-parsing tags** —
    `crates/toolkit/riode-toolkit-intl/src/locale.rs:3-6,24-32,167-175` handles
    the POSIX separator/codeset boundary explicitly, then leaves BCP-47 parsing
    and canonicalization to `unic-langid`. That keeps locale grammar in a
    dedicated library while accommodating real shell environment values.

12. **Availability distinguishes source reachability from first usable sample** —
    `crates/toolkit/riode-toolkit-monitor/src/head.rs:97-129` tracks `available`
    and `ready` separately, and clears measurement baselines on `Gone` so a
    resumed CPU rate cannot span an outage. The two-state model is more nuanced
    than a single “connected” flag and directly avoids misleading rate data.

13. **Frame coverage distinguishes a structural defect from a damage-plan claim** —
    `crates/engines/riode-engine-wgpu/src/renderer/frame_coverage.rs:6-23,112-147`
    reports intermediate-target shortfall as a defect while treating stale
    frame-target reads as a claim the damage planner must uphold. This avoids
    asserting something the renderer cannot structurally prove and gives probes
    a targeted regression signal.

14. **Pump registrations are leased and snapshotted before callbacks run** —
    `crates/toolkit/riode-toolkit-common/src/pump.rs:29-67,88-105` hides
    registration IDs behind a drop lease, prunes dead runtime owners, and clones
    callbacks before invoking them so a callback can register another pump
    without borrowing the registry recursively. That is a notably careful
    lifecycle boundary for a host-driven plugin registry.

15. **Persistent key names are escaped injectively instead of sanitized lossy** —
    `crates/toolkit/riode-toolkit-store/src/backend/files.rs:42-75` percent
    encodes each non-safe UTF-8 byte and reverses the encoding when enumerating
    keys. This avoids both path traversal and collisions that would arise from
    replacing punctuation with a common placeholder.

16. **PAM runs out-of-process and loads the system library only in the helper** —
    `crates/toolkit/riode-toolkit-auth/src/pam_child.rs:9-16,117-135` keeps
    libpam out of the shell process and isolates abort-prone conversation state;
    `pam_fork.rs:11-36,49-94` owns helper teardown and reaping. This adds process
    plumbing, but confines a fragile native boundary and avoids linking PAM into
    the host application.

17. **ObjectManager updates merge partial DBus state instead of replacing snapshots** —
    `crates/toolkit/riode-toolkit-dbus/src/object_manager.rs:154-199` applies
    added interfaces and changed properties at the narrowest level, while
    invalidations remove only the named properties. This mirrors DBus's partial
    update semantics and avoids losing unrelated cached values.

18. **Trash restore treats recorded paths as untrusted input** —
    `crates/toolkit/riode-toolkit-xdg/src/trash.rs:112-138` takes an ID rather
    than trusting the caller-provided `TrashEntry.original_path`, rereads the
    on-disk record, validates the target, and refuses to overwrite an existing
    path. That is a useful security boundary for a format whose metadata is
    user-editable.

19. **MPRIS metadata parsing tolerates real-world wire-type drift** —
    `crates/toolkit/riode-toolkit-media/src/player.rs:63-97` accepts both the
    spec-shaped artist array and common single-string values, and both object
    path and string track IDs. This is a practical compatibility layer kept at
    the wire/domain boundary rather than infecting view code.

20. **UPower devices are tracked per object path and removed as a unit** —
    `crates/toolkit/riode-toolkit-power/src/power.rs:116-133,171-180` reuses a
    property group per device and clears it when the device disappears, avoiding
    one leaked collector/match rule per hot-plug cycle. The ownership is explicit
    in the `GroupSet` rather than hidden in view lifecycle.

21. **Field widgets keep the editable run mounted while the placeholder overlays it** —
    `crates/core/riode-widgets/src/field/mod.rs:130-153` preserves the editable
    run, caret, selection, and press target across empty/nonempty transitions;
    the placeholder is only a visual overlay. This avoids state loss and focus
    handoff glitches that a conditional swap between two text nodes could cause.

22. **Storage reports retained writes and degrades to inline flushing if thread creation fails** —
    `crates/toolkit/riode-toolkit-store/src/storage.rs:56-83,101-115,176-197`
    distinguishes “queued but not persisted” from success and falls back to
    caller-thread draining if the background flusher cannot start. This is a
    thoughtful availability tradeoff: it preserves writes and exposes degraded
    operation rather than silently accepting data it cannot carry.

23. **Focus reachability is queried from geometry instead of mirrored into another signal** —
    `crates/ui/riode-input/src/focus.rs:42-85` keeps the registry entry as client
    data and checks the `ElementRef`’s current rect when walking focus order.
    That avoids a second subscription/state machine that could drift from layout;
    it also makes headless testing possible without making the engine own
     accessibility/focus policy.

24. **Translation-only chunk caching normalizes placement instead of multiplying cache entries** —
    `crates/engines/riode-engine-wgpu/src/cache.rs:41-49,63-74,153-169,186-212`
    removes the base translation from both the key and stored vertices, then
    restores the live translation on replay. This lets moving content reuse its
    rasterized geometry while retaining exact scale and clip inputs in the key.

25. **Wayland protocol duplication is guarded by a source-level synchronization test** —
    `crates/platforms/riode-platform-wayland/tests/protocol_sync.rs:12-32,35-58`
    compares the crate’s XML copy against the plugin’s copy and checks that the
    generated client bind version matches the declared interface version. This
    catches two classes of wire drift that Rust type checking cannot see.

26. **Remote image decoding checks hostile dimensions before and after decode** —
    `crates/core/riode-image-assets/src/remote.rs:123-145,162-177` applies
    independent transfer-byte, dimension, and pixel-count limits, then rechecks
    the decoder’s actual dimensions before producing RGBA. The second check
    avoids trusting a compressed image header as the final authority.

27. **Accessibility snapshot conversion is pure and can be tested without a bus** —
    `crates/core/riode-a11y/src/bridge.rs:29-59,67-107` separates tree-to-AT-SPI
    mapping from D-Bus registration, with direct tests for depth-first ordering,
    role-name conversion, and child links. That keeps protocol-independent
    behavior deterministic in headless CI.

28. **Platform shims preserve backend APIs with a one-line public re-export** —
    `crates/shims/riode-{macos,android,windows,ios}/src/lib.rs` each re-export
    the matching platform crate wholesale. This keeps downstream imports stable
    while separating compatibility/package naming from the backend
    implementation; it is intentionally distinct from the currently empty
    backend roots noted above.

29. **Notification histories use bounded windows while tracked IDs implement replace-in-place semantics** —
    `crates/toolkit/riode-toolkit-notifications/src/server.rs:14-21,95-103`
    bounds both incoming and tracked feeds and removes an existing tracked ID
    before appending its replacement. The unit tests exercise both eviction and
    replacement, making memory policy and protocol identity visible at the
    model boundary.

30. **Tray-item watch lifetime is tied to the last item clone, not computed accessors** —
    `crates/toolkit/riode-toolkit-tray/src/item.rs:38-58,61-78` puts a shared
    `ItemWatch` lease around the property group and stops its watcher when the
    last `TrayItem` clone drops. The comments call out that computed accessors
    may be retained by the reactive runtime, so relying on their group clones
    would keep remote watches alive after unregistration.

31. **Sleep inhibitors are represented by owned file-descriptor leases** —
    `crates/toolkit/riode-toolkit-system/src/power.rs:90-97,132-139` wraps the
    logind-returned fd in `Arc<OwnedFd>`. Cloning a reactive inhibitor therefore
    shares one kernel lock, and the final clone's drop closes it; this encodes
    the protocol’s lifetime semantics in ordinary ownership rather than a
    separate explicit release call.

32. **Image baking and runtime loading converge on the same premultiplied RGBA convention** —
    `crates/core/riode-image-assets/src/raster.rs:34-46` premultiplies the
    processor output, while `loader.rs:64-75` converts only artifacts marked
    `Straight` and leaves `Premultiplied` bytes untouched. `pixels.rs:27-34`
    tests both partial-alpha scaling and fully transparent color clearing.
    This avoids double-premultiplication across the baked/runtime boundary.

33. **Compiler cache freshness is based on both source bytes and engine version** —
    `crates/maio/maio-compiler/src/lib.rs:155-176` hashes the actual source
    bytes and compares both that hash and the engine hash before reusing an
    artifact. The compiler regression test (`compiler_tests.rs:40-60`) verifies
    that the first compile is new and the second is reported fresh.

34. **Asset task identity intentionally excludes source content but includes spec revision and parameters** —
    `crates/maio/maio-core/tests/identity.rs:37-70` pins edits to the same ID,
    while paths, serialized parameters, and task-spec revisions produce distinct
    IDs. The store tests (`crates/maio/maio/tests/store.rs:58-108`) then verify
    that edits refresh one journal task and make only its artifact pending again.
    Identity and freshness are deliberately separate contracts, not an accidental
    omission from the hash.

35. **Proc-macro syntax is expanded in a normal library rather than buried in proc-macro context** —
    `crates/maio/maio-macros/src/lib.rs:15-20` is a thin `proc_macro` entry point
    that delegates to `maio-macro-support::expand_task_spec`; the support crate
    explicitly documents why it avoids `proc_macro` API surface
    (`maio-macro-support/src/lib.rs:3-8`). This keeps parsing/expansion logic
    callable from ordinary tests and reusable by other proc-macro crates.

## Review boundary

The first pass sampled core scene, pass-chain, and hot-reload code. This
continuation widened into the reactive runtime and signal/ambient-resolution
design, plus workspace configuration and targeted searches. It still did not
inspect every crate, generated asset, platform backend, or test. Treat these as
review prompts, not confirmed bugs; validate performance-related questions with
existing benchmarks before proposing changes.

Coverage checkpoint for this continuation: directly inspected the four platform
shim roots, the Maio CLI runner, image-asset loader and remote decoder/tests,
AT-SPI mapping/socket/tests, NetworkManager Wi-Fi helpers, benchmark store,
Wayland protocol synchronization test, WGPU scene fuzzer, and the two files
returned by `crates/**/assets/**/*` (the SVG test fixture and variable font).
This is a package-family sample, not a file-by-file inventory: generated outputs,
other tests and platform integrations still require separate review.

Additional pass: inspected toolkit IO JSON config and socket server plus their
file/socket tests, and notification model/server plus its hermetic tests.

Latest pass: additionally inspected `FileView`/bounded text reads and file tests,
tray watcher/item lifecycle and watcher tests, and image artifact loader tests.
The repository-wide extension scan found the docs/demo SVG/JPEG assets, core SVG
fixture, and elements variable font; later passes have now read all discovered
source assets, as detailed below.

This pass also inspected logind session/power sources and tests, plus four SVG
files from the demo assets. Subsequent asset follow-up has now read every file
returned by the source asset extension scan, including the JPEG, `docs/splein.png`,
all demo3 SVGs, all Hugeicons SVGs, the core SVG fixture, and variable font.
Generated build outputs and remaining package/test inventory are still open.

Asset follow-up: read the remaining three demo3 SVGs and three additional
Hugeicons SVGs (in addition to the prior four), the JPEG and docs PNG. Also
inspected the raster image processor, RGBA conversion, and baked-loader tests.

Compiler pass: inspected `maio-compiler/src/lib.rs`, its freshness regression
test, and artifact validation/write code. This does not cover every Maio crate
or CLI test.

Maio follow-up: inspected CLI argument/dispatch code, macro-support task/source/
dimension helpers and sizing tests, core identity tests, and store integration
tests. CLI parse/dispatch tests and the remaining Maio macro/workspace modules
remain unreviewed.

Focused gap closure: inspected the only Maio CLI source files and confirmed via
`glob` that `maio-cli` has no test files; inspected the remaining macro-support
workspace/register modules and the `maio-macros` derive entry point. The
macro-support crate has only the dimension integration test; there are no
`maio-macros/tests` files. CLI execution paths and workspace resolution/
registration still lack direct hermetic tests in the inspected tree.
