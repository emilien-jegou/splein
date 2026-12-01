# Bug sweep — findings

## Status tracking

Finding headings below are tagged only after checking the current source:

- `[FIXED]` — the reported defect is addressed in the current worktree; the
  adjacent note identifies the fix and regression test where one exists.
- `[PARTIAL]` — at least one sub-finding in a grouped entry remains open or
  lacks confirmation.
- Untagged findings remain open for source reconciliation; an old location
  alone is not proof that the defect still exists.

Verification is source/test review only unless a command result is explicitly
recorded. For tagged entries, the original **What/Evidence/Impact/Fix** text
describes the pre-fix report; the status note immediately below the heading is
the current disposition. Cargo builds/tests are left to the developer per
`AGENTS.md`.

## Historical verification addendum — high/critical spot checks

This section records the initial 2026-12-01 source spot-check. It is historical:
some findings below have since been fixed. The status tags in the main inventory
are the current disposition where present; untagged entries still need review.

### Confirmed

- **Ellipsis UTF-8 panic:** `crates/core/riode-elements/src/text/overflow.rs:82-94`
  appends `…` then slices at `len - 1`; the index is inside its three-byte UTF-8
  encoding. The panic is conditional on the backoff loop running.
- **Observer removal uses staleable index:** `crates/core/riode-core/src/dsl/observer.rs:81-83`
  removes by stored vector index. Earlier removals shift later entries; this
  can panic in `Drop` or unregister a different observer.
- **Image payload is sliced without checking file length:** `crates/core/riode-core/src/scene/image.rs:56-57`
  trusts the encoded length in a slice range. A malformed artifact can panic.
- **`on_idle` consumes and drops `LibraryReady`:**
  `crates/core/riode-core/src/hot_reload/component.rs:83-89` calls `poll()` in
  `matches!`, discarding the event. The event delivery concern is confirmed;
  whether the next poll can recover depends on supervisor state and is not
  established by this call site alone.
- **Timeline finishing retires its ticker:** `crates/core/riode-core/src/anim/timeline.rs:98-104`
  returns `false` at an end. `reverse()`/`resume()` only mutate state and wake
  the runtime (`:166-173`, `:187-193`); no re-registration occurs in those
  methods. Post-completion playback is therefore confirmed broken.
- **Wifi object-path decoding mismatch:** `crates/toolkit/riode-toolkit-network/src/wifi.rs:107-110`
  attempts `Vec<String>` for `AccessPoints`; the adjacent object-map comparison
  uses `ObjectPath::as_str()` (`:114`). The same `String` decode is used for
  `ActiveAccessPoint` (`:67-69`). Confirmed source-level mismatch; real-bus
  decoding was not exercised.
- **Effect collection does not deduplicate observers:** `crates/core/riode-core/src/reactive/runtime.rs:967-1003`
  uses a visited set for source ids and computed nodes, but appends each
  reachable non-computed observer to `pending` and executes every matching
  effect from that vector. A shared observer reachable by multiple source
  paths can therefore be queued more than once.
- **ObjectManager sync never marks readiness:** `crates/toolkit/riode-toolkit-dbus/src/object_manager.rs:139-144`
  sets objects and `available=true` in `Sync`, but does not set `ready`; this
  confirms the implementation omission. Consumer impact is not established by
  this file alone.
- **Flex fit promotion has an inconsistent height predicate:**
  `crates/core/riode-core/src/layout/engine.rs:706-715` passes
  `height.is_fill()` to `takes_free_space` while then requiring `height.is_fit()`.
  Given mutually exclusive `Fit`/`Fill`, that branch is unreachable as claimed.
- **DBus pre-sync property changes are dropped, despite the buffering comment:**
  `crates/toolkit/riode-toolkit-dbus/src/property_group.rs:158-166` returns
  when the property signal is still `None`. Collector registers the changes
  stream before `GetAll` (`:204-215`), confirming the race window and loss.
- **Failed property sync emits no recovery event:** `property_group.rs:257-271`
  logs/returns on proxy/GetAll error without `Sync` or `Gone`; its caller then
  continues relaying (`:214-215`), while `Changed` is ignored with `None`
  (`:158-162`). Confirmed permanent-until-reconnect wedge for this collector.
- **`wait_for_name` subscribes after probing:** `crates/toolkit/riode-toolkit-dbus/src/connection.rs:91-109`
  performs `name_available` before installing `NameOwnerChanged`. The race
  described in the report is present; no runtime reproduction was performed.
- **`expire_timeout=0` becomes zero duration:** `crates/toolkit/riode-toolkit-notifications/src/daemon.rs:42-46`
  documents zero as no deadline but `u32::try_from(0)` succeeds and maps it to
  `Duration::ZERO`. Confirmed conversion mismatch.
- **`GetServerInformation` returns only three strings:** `daemon.rs:129-130`
  has a three-element tuple, confirming the reported return arity.
- **Wifi connect device lookup repeats the incompatible decode:**
  `crates/toolkit/riode-toolkit-network/src/net.rs:235-245` decodes
  `AccessPoints` as `Vec<String>` and falls through to `String::new()`.
  Therefore the reported empty device path follows from the same
  object-path/string conversion issue; activation’s exact error handling is
  outside this slice.
- **Finished `Once` controller ticker is removed:** `crates/core/riode-core/src/anim/transition.rs:576-583`
  returns `alive` from `advance`; `Playback::step` returns false for
  `Repeat::Once` at completion (`:530-536`). `restart()` only changes control
  flags and wakes (`:359-367`), with no ticker registration. Confirmed
  post-finish restart cannot be observed by a retired ticker.
- **Timeline spring time is clamped to its sequencing duration:**
  `crates/core/riode-core/src/anim/timeline.rs:73-77` clamps local time to
  `step.duration`, and spring integration uses that local time (`:44-55`).
  Supports the reported freeze when the spring has not settled by its slot.
- **`timeline.seek(1.0)` sets finished without signaling `done`:**
  `timeline.rs:130-140` sets `state.finished=true` but does not call
  `self.done.set(true)`; the future subscribes to `done` (`:237-243`).
  Confirmed missed wake for a pending `finished()` future.
- **`total_time(0.0)` preserves an active timeline at zero rate:**
  `crates/core/riode-core/src/anim/timeline_seq.rs:176-179` sets the rate to
  `abs(rate)` without changing playing state; ticker only ends on cursor bounds
  (`timeline.rs:88-105`). Confirms no progress/finish at zero.
- **A target transition ticker is intentionally permanent, not an Rc-cycle
  false alarm:** `transition.rs:384-393` always returns true and
  `:407-422` stores target strongly. But target ownership is `Rc<dyn
  Readable>`; this alone does not establish a cycle to the runtime. The report's
  specific runtime leak claim remains unverified pending `Readable::owner()`
  and computed ownership path.
- **Observer handles retain positional indices:** `crates/core/riode-core/src/dsl/observer.rs:81-83,136-143`
  stores the vector index and calls `remove(index)`. After an earlier removal,
  a later handle's index is stale; exact panic-vs-wrong-entry outcome depends
  on current vector length and the order handles are stopped.
- **`on_idle` drops readiness event (impact only partly verified):**
  `crates/core/riode-core/src/hot_reload/component.rs:83-89` confirms that the
  returned supervisor event is only matched, not retained. The claimed
  permanent loss is still conditional on supervisor transition semantics.
- **Polkit `BeginAuthentication` signature concern:** `crates/toolkit/riode-toolkit-polkit/src/agent.rs:57-65`
  declares `identities: Vec<OwnedValue>`. This confirms the reported Rust
  argument type, but wire-signature compatibility is not established by source
  inspection alone, so retain as **unverified**, not a confirmed defect.

### False positives

- **Polkit claim is confirmed, not a false positive:** correction to the earlier
  classification. `crates/toolkit/riode-toolkit-common/src/availability.rs:3-7,18-20,52-54`
  shows `Availability` wraps `Signal<bool>` backed by `Rc<RefCell<ReactiveRuntime>>`;
  `crates/toolkit/riode-toolkit-polkit/src/lib.rs:75-90` moves it to the agent
  thread and calls `set_available` there. The `Bridge` registered at
  `lib.rs:53-55` handles authority events, but does not route these availability
  writes back to the reactive thread. This supports the reported thread-local /
  RefCell violation.
- **Child-kill after reap is a confirmed PID reuse risk:** `crates/toolkit/riode-toolkit-auth/src/pam.rs:185-200`
  takes the handle, kills and waits for `handle.pid`, then `finish()` drops
  the handle; its `Drop` at `:53-65` unconditionally issues `kill(pid,SIGKILL)`
  again. The PID has been reaped before that second kill.
- **“`ObserverHandle::stop` necessarily panics in `Drop` after an earlier
  observer is removed”:** overclaimed, not a full false positive. `Drop` invokes
  the same `stop()` method, but the handle stores its index in shared `Rc`
  state; the stale index can still panic or remove the wrong entry. The precise
  A/B example in the report is plausible when B is later dropped with index 1
  and only one observer remains, but that timing was not reproduced.

### Additional verified authentication findings

- **PAM info messages are treated as response-required:** `crates/toolkit/riode-toolkit-auth/src/pam_child.rs:218-228`
  emits info style 4 and deliberately does not read a response for style 4.
  The parent handler in `pam.rs:278-285` sets `response_required` to
  `!pam_message.error`, while info style is encoded with `error=false`
  (`pam_child.rs:219-223`). Confirmed protocol mismatch.
- **Successful authentication is the `PamResult` default:** `wire.rs:6-15`
  derives `Default` and marks `Success` as default. The enum fact is confirmed;
  whether any missing-data path authenticates depends on consumers and remains
  unverified.
- **PAM fork child performs non-async-signal-safe work:** `pam.rs:225-235`
  forks, then calls `child_main` and `process::exit`; the child conversation
  code allocates (`pam_child.rs:199-200,214`) and uses normal Rust processing.
  This supports the stated multi-threaded-fork hazard; occurrence of a loader
  lock deadlock was not reproduced.

### Still to verify

Most other high/critical findings remain unverified in this addendum. Source
checks do not establish runtime impacts without tracing callers or exercising
the relevant paths.

### Additional verification — selection path

- **Selection click does not arm a drag:** the report says every click inside
  an editable selected band sets `drag_source` and leaves it stale. Current
  `crates/core/riode-core/src/input/selection.rs:528-555` calls
  `begin_selection_drag` from `release_selection`; that helper does set
  `drag_source` (`:411-435`). However the helper is invoked on release, and
  there is no movement-threshold check in that call path. This confirms the
  reported stale-source condition for an editable selected band clicked
  without movement; not runtime-reproduced.
- **Failed text move can lose the selected text:** `selection.rs:496-512`
  dispatches deletion first, then if reinsertion fails returns false without
  restoring `source.text`. `crates/core/riode-core/src/input/text_input.rs:93-98`
  returns false if focus is absent/stale; a callback/edit path can therefore
  change focus between the lift and place calls. This is a credible loss path,
  though not reproduced.

## Fixes applied

- Fixed the UTF-8 ellipsis backoff slice in
  `crates/core/riode-elements/src/text/overflow.rs` by excluding the full
  ellipsis codepoint byte length. Added a unit test that forces the backoff loop.
- Fixed `TimelineHandle::seek` in `crates/core/riode-core/src/anim/timeline.rs`
  to synchronize the `finished` state and completion signal in both directions.
  Added a regression test for seek-to-end and seek-back.

The per-finding status ledger below has since been expanded as additional fixes
were reviewed. These remain targeted fixes, not a resolution of all findings.

Full defect sweep over the workspace `crates/` tree (820 Rust files, ~144k lines),
grouped by crate. Every entry here was read from the source in this session; line
numbers refer to the tree at commit `36e44b85`.

Severity scale used throughout:

| Score | Meaning |
|---|---|
| **Critical** | Panic, UB, data loss, or security hole on a normal code path. |
| **High** | Wrong behaviour a user or caller can hit in ordinary use; hangs; unbounded leaks. |
| **Medium** | Wrong behaviour on an edge case, or degraded correctness under specific conditions. |
| **Low** | Latent defect, defensive gap, or contract/documentation mismatch that can still bite. |

Each finding gives the location (`path:line`, function), the offending snippet, the
runtime impact, and the concrete fix. Findings are appended as they are confirmed,
one section per crate group.

---

## riode-core — reactive runtime

### [FIXED] Effect bodies run more than once for a single write
Current runtime collects each observer once; regression:
`runtime_tests::effect_reachable_through_signal_and_computed_runs_once`.
- **Score:** High
- **Location:** `crates/core/riode-core/src/reactive/runtime.rs:992` (`invalidate_roots`)
- **What:** `pending` is a plain `SmallVec` with no dedupe. An observer is pushed once per edge it is reachable through, not once per observer, and every collected `Observer::Effect` is then run. An effect that reads a signal *and* a derivation of that same signal is therefore reachable twice.
- **Evidence:**
  ```rust
  _ => pending.push(ob),
  ...
  for obs in pending {
      Observer::Effect(eff_id) => {
          if let Some(action) = self.effects.get(&eff_id) {
              effects_to_run.push(Rc::clone(action));
  ```
- **Impact:** `let _ = count.get(); let _ = doubled.get();` inside one effect runs the body twice per `count.set()` — double IPC, double logging, double `signal.update(|n| n + 1)` side effects. `Observer::Subscriber` is deduped downstream by `dirty_subscribers: FxHashSet`, so the effect path is the odd one out.
- **Fix:** Collect into `FxHashSet<SubscriberId>` (or check `pending.contains` before push, as `track_read` already does for `subs`/`srcs`) and emit each effect id once.

### [FIXED] Writes performed inside an effect flushed at the end of a batch are deferred until the *next* batch
Batch flushes now continue invalidation for effect writes; regression:
`runtime_tests::effect_writes_during_batch_flush_are_invalidated_immediately`.
- **Score:** High
- **Location:** `crates/core/riode-core/src/reactive/runtime.rs:797` (`end_batch`)
- **What:** The effect bodies that a batch flush produces are executed while `batch_depth` is still `1`, so any `set`/`update` inside them takes the `pending_roots.insert(id)` branch of `note_write`. `pending_roots` was already drained a few lines earlier and is not looked at again once depth reaches zero.
- **Evidence:**
  ```rust
  if self.batch_depth == 1 && !self.pending_roots.is_empty() {
      let roots: Vec<SignalId> = self.pending_roots.drain().collect();
      let effects = self.invalidate_roots(&roots);
      for effect_action in effects {
          effect_action();          // <- batch_depth is still 1 here
      }
  }
  self.batch_depth = self.batch_depth.saturating_sub(1);
  if self.batch_depth == 0 && !self.pending_subscribers.is_empty() { /* roots never drained */ }
  ```
- **Impact:** A cascading update inside the batch (`effect writes derived signal`) is not invalidated in the frame that caused it; it is delivered only when some later `batch()` happens to end, or never. The doc comment above that loop explicitly claims bodies run "at the same point they would have run for an unbatched write", which is not true for their own writes.
- **Fix:** Decrement `batch_depth` before running the collected bodies (and re-check `pending_roots` in a loop until it is empty), or route the body writes through the same drain loop until quiescent.

### [FIXED] The observer stack is left dirty when a reactive body panics
Effect/computed observer scopes use an unwind-safe depth guard; regression:
`runtime_tests::panicking_effect_and_computed_restore_the_observer_stack`.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/reactive/effect.rs:33` and `crates/core/riode-core/src/reactive/computed.rs:112` (`Effect::new`, `Computed::new`)
- **What:** `push_observer` / user closure / `pop_observer` are three separate statements with no guard. A panic in the user closure unwinds straight past the `pop`, leaving a stale `Observer` on the stack.
- **Evidence:**
  ```rust
  runtime.borrow_mut().push_observer(Observer::Effect(id));
  crate::runtime::callback_budget::measure("effect", || action_rc());
  runtime.borrow_mut().pop_observer();
  ```
- **Impact:** After one caught panic, every later `track_read` is attributed to the dead derivation or effect, so unrelated signals subscribe a dangling observer; combined with a reused `SubscriberId` this can notify the wrong closure. `ReactiveRuntime::observer_depth`/`truncate_observer_stack` exist exactly for this recovery, and these two call sites do not use them.
- **Fix:** Wrap the pair in a small RAII guard that pops to the recorded depth on drop, or snapshot `observer_depth()` and `truncate_observer_stack()` in a `Drop` guard.

### [FIXED] A `Computed` dropped while the runtime is borrowed is never disposed unless a `batch` ends
Deferred disposals are drained at frame commit as well as batch exit; regression:
`runtime_tests::deferred_computed_disposals_are_drained_after_runtime_borrows_end`.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/reactive/computed.rs:186` (`impl Drop for Computed`), `crates/core/riode-core/src/reactive/computed.rs:216` (`drain_deferred_disposals`)
- **What:** When `try_borrow_mut` fails, the `(runtime, id)` pair is pushed to the `DEFERRED_DISPOSALS` thread-local. The only drain site is `BatchGuard::drop` in `batch.rs`.
- **Evidence:**
  ```rust
  Err(_) => DEFERRED_DISPOSALS
      .with(|q| q.borrow_mut().push((Rc::clone(&self.runtime), self.id))),
  ```
- **Impact:** Drop a `Computed` inside an effect body or a `Signal::update` closure (both hold a runtime borrow) with no surrounding `batch()` and the slot stays live forever: its recompute closure stays in `computed_recompute`, the value stays in `values`, and the queue grows for the process lifetime. This is the common case for short-lived derived props.
- **Fix:** Drain the queue at the top of every frame tick as well as at batch end (e.g. in `tick`/`run_post_layout`), or attempt an immediate drain when the borrow is released rather than only on batch exit.

### [FIXED] `dispose_signal` leaves the disposed id in every reader's source list
Signal disposal removes the id from live reader indexes; regression:
`runtime_tests::disposing_a_signal_unlinks_it_from_live_reader_indexes`.
- **Score:** Low
- **Location:** `crates/core/riode-core/src/reactive/runtime.rs:768` (`dispose_signal`)
- **What:** `dispose_computed` unlinks itself from `computed_sources`; `dispose_signal` has no mirror for `effect_sources`, and does not unlink itself from any `computed_sources` set either.
- **Evidence:**
  ```rust
  pub fn dispose_signal(&mut self, id: SignalId) {
      self.slot(id);
      self.subscribers.remove(&id);
      self.computed_dirty.remove(&id);
      self.motion_handoff.remove(&id);
      self.pending_roots.remove(&id);
      // no effect_sources / computed_sources cleanup
  ```
- **Impact:** Every dispose-then-recreate cycle grows the `Vec<SignalId>` of the readers that are still alive, and the stale id is later walked by `dispose_effect`, which silently no-ops. Long-running shells with per-row signals grow the map without bound.
- **Fix:** Scan and prune `id` from `effect_sources` and `computed_sources` the way `dispose_computed` prunes `subscribers`, or keep a reverse `readers_of: FxHashMap<SignalId, SmallVec<SubscriberId>>`.

### [FIXED] Empty subscriber sets survive the fallback path of disposal
Fallback disposal prunes empty buckets; regression:
`runtime_tests::fallback_observer_disposal_removes_empty_signal_buckets`.
- **Score:** Low
- **Location:** `crates/core/riode-core/src/reactive/runtime.rs:836` (`dispose_effect`), `crates/core/riode-core/src/reactive/runtime.rs:852` (`dispose_subscriber`)
- **What:** The `else` branch (no recorded source list) retains the observer out of every set but never removes the sets it emptied; the indexed branch does.
- **Evidence:**
  ```rust
  } else {
      for subs in self.subscribers.values_mut() {
          subs.retain(|o| *o != Observer::Effect(id));
      }
  }
  ```
- **Impact:** One empty `SmallVec` per signal ever read by an untracked effect stays allocated. Small, but it is an unbounded map and the indexed path shows the intended behaviour.
- **Fix:** Use `retain(|_, subs| { subs.retain(...); !subs.is_empty() })` on the map.

## riode-lint / riode-project-lint — the commit gate

### A malformed policy file on the default path is silently ignored
- **Score:** Medium
- **Location:** `crates/riode-lint/src/cli.rs:72` (`load`)
- **What:** The "missing default config is fine" fallback matches on `Err(_)`, which is also what `Config::load_onto` returns for a file that exists but fails to parse, and for a permission error. Those are swallowed and the built-in base policy is used instead.
- **Evidence:**
  ```rust
  match Config::load_onto(root, Path::new(path), base.clone()) {
      Ok(config) => Ok(config),
      Err(_) if path == default => Ok(base),
      Err(message) => Err(message),
  }
  ```
- **Impact:** `riode-project-lint.ron` is the file that carries the project's deliberate overrides. Typo a key (the patch struct is `deny_unknown_fields`), and the gate keeps exiting 0 while silently checking the *preset*: no header-prefix change, no baseline path change. The gate reports success for a policy that is not the one written on disk.
- **Fix:** Distinguish `io::ErrorKind::NotFound` from a parse error — `Config::load_onto` should return an enum (`Missing` / `Invalid(String)`), and only `Missing` may fall back.

### The Clippy ratchet skips a warning based on its first span, which is not the primary one
- **Score:** Medium
- **Location:** `crates/riode-lint/src/clippy.rs:110` (`is_skipped`)
- **What:** `spans.first()` is the first span in the array, not the span with `is_primary: true`. rustc orders spans by source text, so a warning whose secondary span sits under an excluded directory is attributed to that directory and dropped from the count, even when the primary span is real project code.
- **Evidence:**
  ```rust
  let Some(file) = body["spans"]
      .as_array()
      .and_then(|spans| spans.first())
      .and_then(|span| span["file_name"].as_str())
  ```
- **Impact:** Any new Clippy warning carrying a span under `target/`, `maio/`, `rstml/` or `keep_dont_delete/` disappears from the ratchet — the gate passes while the warning count rose. Since the whole point of the ratchet is "no warning regressions", this is the gate leaking.
- **Fix:** Select the span whose `"is_primary"` is `true` (`iter().find(|s| s["is_primary"] == true)`), falling back to the first, and compare whole path components against the *directory* prefix rather than any component (a file named `maio.rs` also trips the current check).

### Non-UTF-8 source files count as zero code lines
- **Score:** Low
- **Location:** `crates/riode-lint/src/files.rs:52` (`lines`)
- **What:** `fs::read_to_string(...).unwrap_or_default()` turns a read error or invalid UTF-8 into an empty line list, so `code_lines` returns 0 and the 250-line budget check cannot fire.
- **Evidence:**
  ```rust
  fs::read_to_string(path)
      .map(|text| text.lines().map(str::to_owned).collect())
      .unwrap_or_default()
  ```
- **Impact:** A file with a single Latin-1 byte in a comment is exempt from the line budget forever, and from `inspect_module`. The failure is silent — no warning, no violation, just a skipped file.
- **Fix:** Report the read failure as a violation of its own (`unreadable-source`), rather than degrading to an empty file.

### Block-comment and string-literal lines are miscounted by the line budget
- **Score:** Low
- **Location:** `crates/riode-lint/src/files.rs:60` (`code_lines`)
- **What:** The counter only enters block-comment mode when a line *starts* with `/*`, and it stops counting a line that closes a block comment mid-way. Neither rule knows about string literals, so a multi-line raw string whose lines begin with `//` is counted as comments.
- **Evidence:**
  ```rust
  if text.starts_with("/*") {
      in_block = !text.contains("*/");
      continue;
  }
  if !text.is_empty() && !text.starts_with("//") {
      count += 1;
  }
  ```
- **Impact:** A file with an inlined GLSL or SQL raw string can hide 100+ code lines from the budget, and `in_block` can latch on a `/*` inside a string literal and stop counting the rest of the file.
- **Fix:** Strip block comments inline (not only at line start) and track string/raw-string state in the same pass, or reuse a real lexer.

### Directory walk follows symlinks with no cycle guard
- **Score:** Low
- **Location:** `crates/riode-lint/src/files.rs:28` (`walk`)
- **What:** `path.is_dir()` follows symlinks and `entry.flatten()` discards entries whose metadata could not be read.
- **Evidence:**
  ```rust
  let mut entries: Vec<_> = entries.flatten().collect();
  ...
  if path.is_dir() { ... walk(&path, config, out); }
  ```
- **Impact:** A symlinked directory pointing at an ancestor (common in vendored trees and `node_modules`) recurses until the stack overflows, hanging the commit gate. Unreadable entries vanish from the scan with no message.
- **Fix:** Track visited canonical paths (`fs::canonicalize`) and skip a directory already walked; surface `flatten()` drops.

## riode-shared — the hot-reload host ABI

### `parse_c_str` dereferences a caller pointer with no null check and an unbound lifetime
- **Score:** High
- **Location:** `crates/core/riode-shared/src/host.rs:11` (`parse_c_str`)
- **What:** `CStr::from_ptr` requires a non-null, NUL-terminated pointer, and the function hands back a `&'a str` for a lifetime the caller chooses. Neither condition is checked or enforced by the signature.
- **Evidence:**
  ```rust
  fn parse_c_str<'a>(ptr: *const c_char) -> &'a str {
      unsafe { CStr::from_ptr(ptr).to_str().unwrap_or("") }
  }
  ```
- **Impact:** A host that passes a null `package`/`workspace_root` (an easy mistake in the C-ABI harness) makes the shell segfault before a single log line. The unbound `'a` also means the borrow checker will happily accept code that keeps the `&str` alive past the C string, which is UB the compiler is told to ignore. Invalid UTF-8 degrades to `""`, so a bad `package` name becomes an empty package and the boot build fails with a confusing cargo error.
- **Fix:** Return `Option<&'a str>`/`PathBuf`: check `ptr.is_null()` first, and tie the lifetime to a token that cannot outlive the call (`fn parse_c_str<'a>(ptr: *const c_char, _: &'a ()) -> Option<&'a str>`), or copy into an owned `String` immediately and return that.

### Every hot-reload boot leaves a log file in the temp directory
- **Score:** Low
- **Location:** `crates/core/riode-shared/src/host.rs:70` (`devkit_run`)
- **What:** The build log is written to `temp_dir()` under a pid-derived name and never removed, on either the success or the failure path.
- **Evidence:**
  ```rust
  let build_log = std::env::temp_dir().join(format!("riode-hot-boot-{}.log", std::process::id()));
  if let Err(tail) = runner.blocking_build(&build_log) {
  ```
- **Impact:** One file per launch, unbounded, in `/tmp`; on a machine that runs the devkit repeatedly this is a slow leak of disk and inodes. Pid reuse also means a stale log can be appended to rather than replaced.
- **Fix:** Delete the file after reading `tail` on the error path, and create it with a unique suffix (`tempfile::NamedTempFile`) that removes itself on drop.

### `devkit_selftest` transmutes unchecked integers into function pointers
- **Score:** Medium
- **Location:** `crates/core/riode-shared/src/selftest.rs:31` (`run_selftest`)
- **What:** Both ABI entry points arrive as `usize` and are transmuted to `extern "Rust" fn` pointers with no null or alignment check.
- **Evidence:**
  ```rust
  let version_fn: ComponentVersionFn = unsafe { std::mem::transmute(version_fn) };
  let root_fn: ComponentRootFn = unsafe { std::mem::transmute(root_fn) };
  ```
- **Impact:** A caller passing `0` produces a null function pointer; the first `version_fn()` call is an immediate segfault inside the selftest whose job is to report a clean failure. Passing a wrong-signature address is UB that no amount of `catch_unwind` can contain.
- **Fix:** Take `Option<NonNull<...>>` across the ABI, or check `if version_fn == 0 || root_fn == 0 { return 1; }` before transmuting, and document the checked contract.

## riode-elements — text overflow

### Ellipsis back-off slices a string on a non-char boundary and panics
- **Score:** Critical
- **Location:** `crates/core/riode-elements/src/text/overflow.rs:91` (`truncate_to_lines`)
- **What:** `text` always ends with the ellipsis the code just pushed (`'\u{2026}'`, three bytes in UTF-8), but the back-off loop slices `text[..text.len() - 1]` — one byte short of the end, which lands *inside* the ellipsis. The "drop the ellipsis before asking for the last space" gesture was written as if the ellipsis were one byte.
- **Evidence:**
  ```rust
  text.push('\u{2026}');
  let mut layout = shape(&text);
  while layout.lines.len() > max_lines && backoffs < MAX_BACKOFF_SHAPES {
      match text[..text.len() - 1].rfind(char::is_whitespace) {
  ```
- **Impact:** Byte index `len-1` is never a char boundary for any string ending in `…`, so the very first back-off iteration panics with "byte index N is not a char boundary". This runs whenever the ellipsised text still wraps past `max_lines` — i.e. exactly the case the loop exists for: a long paragraph under `TextOverflow::Ellipsis` takes the whole shell down.
- **Fix:** Strip the ellipsis by char, not byte: `text.pop()` before the search and `text.push('\u{2026}')` after it, or slice `text[..text.len() - '\u{2026}'.len_utf8()]`. A `debug_assert!(text.is_char_boundary(...))` in front of the slice would have caught this at the first test.

## riode-bench — statistics

### Distribution helpers panic on an empty sample
- **Score:** Medium
- **Location:** `crates/riode-bench/src/stats.rs:28` (`distribution`), `:109` (`median`), `:100` (`sample_blocks`)
- **What:** `distribution` indexes `sorted[0]` and `sorted[len - 1]` with no emptiness check; `median` indexes `values[(values.len() - 1) / 2]` after an underflowing subtraction; `sample_blocks` calls `rng.index(values.len())`, which computes `% len` — modulo zero.
- **Evidence:**
  ```rust
  pub(crate) fn median(values: &mut [f64]) -> f64 {
      values.sort_by(f64::total_cmp);
      values[(values.len() - 1) / 2]
  }
  ```
  ```rust
  while output.len() < values.len() {
      let start = rng.index(values.len());
  ```
- **Impact:** Comparing runs where one side recorded no samples for a metric (a metric removed, a run truncated, a filtered series) panics inside the report generator — or, on the `median` path, underflows `0 - 1` in debug. A benchmark harness that dies on a missing metric hides the real regression.
- **Fix:** Return `Option<Distribution>` / early-return when `values.is_empty()`, and have `rng.index` reject `len == 0`.

### `median` of an even-length series returns the lower middle, not the median
- **Score:** Low
- **Location:** `crates/riode-bench/src/stats.rs:109` (`median`)
- **What:** `(len - 1) / 2` selects the element below the midpoint instead of averaging the two central values.
- **Evidence:**
  ```rust
  values[(values.len() - 1) / 2]
  ```
- **Impact:** Every bootstrap delta and every paired-run interval is computed from a value that is not the median; on a 20-frame block that is the 10th sample rather than the mean of the 10th and 11th, biasing the headline delta the report prints.
- **Fix:** `let mid = values.len() / 2; if values.len() % 2 == 0 { (values[mid - 1] + values[mid]) / 2.0 } else { values[mid] }`.

## Toolkit — the missing pump (systemic, 8 hooks)

### Every toolkit `use_*` hook that spawns a backend drops its `Bridge`, so its head never receives a single event
- **Score:** Critical
- **Location:** eight call sites, all identical: `crates/toolkit/riode-toolkit-power/src/lib.rs:48`, `riode-toolkit-sound/src/lib.rs:46`, `riode-toolkit-media/src/lib.rs:37`, `riode-toolkit-system/src/lib.rs:49`, `riode-toolkit-tray/src/lib.rs:50`, `riode-toolkit-display/src/lib.rs:49`, `riode-toolkit-monitor/src/lib.rs:59`, `riode-toolkit-desktop/src/lib.rs:39`
- **What:** `Bridge::channel()` returns the reactive-side `Bridge` (the only owner of the `Receiver` and of the handler registry) plus a `BridgeSender` for the backend thread. Each hook registers its handler on the `Bridge`, moves the *sender* into a thread, and lets the `Bridge` fall out of scope at return. Nothing calls `pump::register`, so nothing ever drains the channel, and the channel is closed the moment the `Bridge` drops.
- **Evidence:**
  ```rust
  let (bridge, sender) = Bridge::channel();
  let apply = { let power = power.clone(); move |event: &PowerEvent| power.handle(event) };
  bridge.on_event(apply);
  std::thread::Builder::new().name("riode-upower-backend".into())
      .spawn(move || backend::run(&conn, sender))
  // ...power returned; `bridge` dropped here
  ```
- **Impact:** `use_power`, `use_sound`, `use_media_players`, `use_logind`, `use_tray`, `use_display`, `use_monitor` and `use_desktop_entries` are all inert heads: `devices()`/`battery`, `nodes()`/`default_sink`, `players()`, `sessions()`/`sleeping()`, `items()`, `backlights()`, `cpu_usage()`, `all()` never leave their initial values, while each backend thread keeps doing real work (D-Bus round trips, `/proc` and sysfs reads, `pw-dump` polls) into a dead channel. Notifications, polkit and network do it correctly (`pump::register(&runtime, Rc::new(move || bridge.pump()))`), which is what makes this a defect rather than a design.
- **Fix:** In each hook, register the drain before returning: `pump::register(&runtime, Rc::new(move || bridge.pump()))`, keep the returned `PumpId` on the head, and `pump::unregister` it in `dispose()`/`Drop`. A regression test per hook that emits one event and asserts one field changed would have caught all eight.

## riode-toolkit-polkit / -auth — the authentication path

### The polkit agent writes a `Signal` from its backend thread and panics before it can register
- **Score:** Critical
- **Location:** `crates/toolkit/riode-toolkit-polkit/src/lib.rs:82` (`run_agent`, spawned at `:65`)
- **What:** `Signal::set` resolves its runtime through the thread-local ambient stack (`ambient::resolve`), whose non-panicking branches are "the stack is non-empty" and "a last-active runtime is recorded for this epoch". On a freshly spawned thread both are empty, so the first `available.set_available(..)` panics.
- **Evidence:**
  ```rust
  let Ok(conn) = riode_toolkit_dbus::DBusConnection::connect(riode_toolkit_dbus::BusKind::System) else {
      available.set_available(false);   // panics: no ambient runtime on this thread
      return;
  };
  available.set_available(true);         // panics likewise
  ```
- **Impact:** The agent thread dies on its first statement in *both* branches, so `agent::serve` and `agent::register` never run: `org.freedesktop.PolicyKit1.AuthenticationAgent` is never served, no agent is registered with the authority, and every privileged action gets no prompt. The panic is on a background thread, so the shell only logs it.
- **Fix:** Never touch signals off the reactive thread. Emit `PolkitEvent::Available(bool)` through the existing `BridgeSender` and apply it in `Polkit::handle`.

### `BeginAuthentication` declares the identities argument as `av`, not polkit's `a(sa{sv})`
- **Score:** High
- **Location:** `crates/toolkit/riode-toolkit-polkit/src/agent.rs:57`
- **What:** polkitd sends identities as an array of `(sa{sv})` structs — the very shape `parse_identity` decodes — but the method signature takes `Vec<OwnedValue>` (`av`), and zbus validates incoming bodies against the declared types.
- **Evidence:**
  ```rust
  cookie: String,
  identities: Vec<OwnedValue>,
  ) -> zbus::fdo::Result<()> {
  ```
- **Impact:** Every `BeginAuthentication` is rejected on its signature, so no dialog is ever shown and no request can be answered.
- **Fix:** Declare `identities: Vec<(String, HashMap<String, OwnedValue>)>` and keep `parse_identities` for the fallback form.

### `parse_uid` resolves an unresolvable subject to uid 0 (root)
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-polkit/src/agent.rs:134`
- **What:** `unwrap_or(0)` turns a named subject (`unix-user:emilien`) into root because `"emilien".parse::<u32>()` fails.
- **Evidence:**
  ```rust
  fn parse_uid(subject: &str) -> u32 {
      subject.rsplit(':').next().and_then(|id| id.parse().ok()).unwrap_or(0)
  }
  ```
- **Impact:** `authentication_response(conn, uid, cookie, subject)` reports the authenticated identity as `unix-user:0`, i.e. claims the caller authenticated as root — a security-relevant lie on the wire.
- **Fix:** Resolve names through the user database and return `None`/an error when the uid cannot be determined.

### The PAM session falls back to authenticating as `root`
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-polkit/src/flow.rs:210` (`session_config`)
- **What:** When no offered identity yields a `pam_user()` (a group-only offer, an unresolvable uid), the code substitutes `"root"`.
- **Evidence:**
  ```rust
  match identity {
      Some(user) => (user, "polkit-1".to_string()),
      None => ("root".to_string(), "polkit-1".to_string()),
  }
  ```
- **Impact:** The dialog shows the requesting user's identity while PAM actually verifies root's password: the user's own password is rejected as wrong, and a successful root authentication would be reported for the wrong cookie.
- **Fix:** Fail the flow (`supplementary_is_error`) when no identity can drive a PAM session.

### A polkit flow test can never fail
- **Score:** Low
- **Location:** `crates/toolkit/riode-toolkit-polkit/src/flow_tests.rs:80`
- **What:** `assert!(x || true)` is vacuously true, so the intended "a fresh session was started" assertion is not performed.
- **Evidence:**
  ```rust
  assert!(flow.pam.active().get() || true); // a fresh session was started
  ```
- **Impact:** A regression where `AuthFailed` stops restarting the PAM session passes green.
- **Fix:** Assert `active()` directly, or a restarted-generation counter.

### `PAM_TEXT_INFO` sets `response_required`, so the dialog waits for an answer the child never reads
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-auth/src/pam_child.rs:218` with `src/pam.rs:278`
- **What:** The child maps style 4 (info) to `error: false` and deliberately does not read a response; the parent derives `response_required = !message.error`, so an info line counts as a prompt.
- **Evidence:**
  ```rust
  PamEvent::Message(pam_message) => {
      message.set(Some(pam_message.clone()));
      response_required.set(!pam_message.error);
  ```
- **Impact:** The dialog blocks asking for a password on an informational message; the user's answer stays queued and is then consumed as the reply to the *next* prompt — desynchronising the conversation and mismatching the password.
- **Fix:** Carry an explicit `info` flag in `PamMessage` and set `response_required` only for styles 1 and 2.

### `PamResult` and `GreetdResponse` both default to `Success`
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-auth/src/wire.rs:6`, `crates/toolkit/riode-toolkit-auth/src/greetd.rs:24`
- **What:** `#[default]` on a security result is "authenticated", so any `unwrap_or_default()`, missing field or reset path reports a successful login that never happened.
- **Evidence:**
  ```rust
  pub enum PamResult {
      #[default]
      Success,
      AuthFailed,
  ```
- **Impact:** A defaults path authenticates. This is the one enum in the workspace where a safe default is mandatory.
- **Fix:** Default to a failure variant (`PamError`/`Error`) and require `Success` to be explicit.

### greetd's error field is misspelled, so a failed credential reads as a normal prompt
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-auth/src/greetd.rs:32` (consumed at `:118`)
- **What:** greetd's reply carries `auth_message_error`; the struct declares `auth_error`, which `#[serde(default)]` fills with `false` while the real field is ignored — and the consumer discards it anyway.
- **Evidence:**
  ```rust
  #[serde(default)]
  auth_message_type: String,
  #[serde(default)]
  auth_error: bool,
  ```
- **Impact:** "Wrong password" renders as an ordinary prompt, so a greeter can never distinguish a failure from the next question.
- **Fix:** Rename to `auth_message_error` and map it into `GreetdStep::Message { error }`.

### `fork()` without `exec` in a multi-threaded process, then dlopen/malloc in the child
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-auth/src/pam.rs:224`
- **What:** The SAFETY comment claims "the child only touches the pipe fds and pre-fork data", but the child runs `child_main` → `run_pam` → `dlopen` (libloading), `Box`/`CString` allocation and `std::process::exit`.
- **Evidence:**
  ```rust
  // SAFETY: fork(2). The child only touches the pipe fds and pre-fork data.
  let pid = unsafe { libc::fork() };
  ```
- **Impact:** If any other shell thread holds the malloc or loader lock at fork time, the child deadlocks before it can report anything and the auth prompt hangs with no error and no timeout.
- **Fix:** `posix_spawn` a small helper binary instead of forking the shell, or fork in a single-threaded context; at minimum correct the comment.

### Child-kill after reap: `abort()` re-SIGKILLs a recycled pid
- **Score:** High
- **Location:** `crates/toolkit/riode-toolkit-auth/src/pam.rs:185` (`abort`) with `:53` (`Drop for ChildHandle`)
- **What:** `abort` kills and `waitpid`s the child (reaping the pid), then the still-live handle is dropped and `Drop` calls `libc::kill(self.pid, SIGKILL)` a second time on a pid the kernel may already have reassigned.
- **Evidence:**
  ```rust
  unsafe { libc::kill(handle.pid, libc::SIGKILL); }
  unsafe { libc::waitpid(handle.pid, std::ptr::null_mut(), 0); }
  self.finish(PamResult::Aborted);
  // `handle` drops here → Drop: libc::kill(self.pid, libc::SIGKILL)
  ```
- **Impact:** On a busy system the recycled pid belongs to another session helper or another user's process, which this then SIGKILLs. Aborting a polkit prompt is a normal user path.
- **Fix:** Make one owner of the kill: either let `Drop` do it and have `abort` not kill, or set `pid = 0` after reaping so `Drop` skips.

### `pam_start_confdir` writes through a pointer derived from a shared reference
- **Score:** Low
- **Location:** `crates/toolkit/riode-toolkit-auth/src/pam_child.rs:153`
- **What:** `&handle as *const PamHandle as *mut PamHandle` lets libpam store through a `&`-derived pointer — UB under Rust's aliasing rules, and the handle's mutation is invisible to the optimizer.
- **Evidence:**
  ```rust
  let handle: PamHandle = std::ptr::null_mut();
  ...
  &handle as *const PamHandle as *mut PamHandle,
  ```
- **Impact:** Miscompile risk in the authentication path (the handle read back into `state.handle` may be treated as never written).
- **Fix:** `let mut handle = std::ptr::null_mut(); … &mut handle`.

## riode-toolkit-dbus — the subscription plumbing

### `PropertiesChanged` that lands before the initial `GetAll` is discarded, not buffered
- **Score:** High
- **Location:** `crates/toolkit/riode-toolkit-dbus/src/property_group.rs:159` (`apply_event`)
- **What:** The module and function docs promise "changes arriving before the initial `GetAll` lands are buffered", and the collector deliberately registers the signal stream *before* calling `GetAll` so nothing in the sync window is lost — then the handler returns early and drops the batch.
- **Evidence:**
  ```rust
  PropertyEvent::Changed(map) => {
      let mut current = match properties.get() {
          Some(current) => current,
          None => return, // buffered: the sync has not landed yet
      };
  ```
- **Impact:** A change the daemon emits while our `GetAll` is in flight is thrown away and then overwritten by the (older) snapshot, so the property stays stale until the *next* change — exactly the UPower/BlueZ startup race the ordering exists to close. The test `nothing_is_visible_before_the_sync_lands` pins the drop while its own comment still says "buffered".
- **Fix:** Buffer pre-sync batches in a side slot and merge them into the `Sync` map, or correct the docs to say they are discarded.

### A failed `GetAll` wedges the group permanently: no retry, no `Gone`, every later change dropped
- **Score:** High
- **Location:** `crates/toolkit/riode-toolkit-dbus/src/property_group.rs:262` (`collect_sync`), same shape at `object_manager.rs:250` (`collect_objects`)
- **What:** On a proxy or `GetAll` error the collector logs a warning and returns without emitting anything. `relay_changes` then runs forever, and every `Changed` it emits is discarded by the `None => return` above, because `properties` never left `None`.
- **Evidence:**
  ```rust
  match proxy.call::<_, _, HashMap<String, OwnedValue>>("GetAll", &(interface)) {
      Ok(all) => sender.emit(PropertyEvent::Sync(all)),
      Err(error) => tracing::warn!(target: "riode::toolkit", "get_all: {error}"),
  }
  ```
- **Impact:** One transient failure (the daemon still activating, a timeout, a race with interface registration) bricks the group for the connection's lifetime: `available`/`ready` stay false, values stay `None`, and the device looks permanently absent with a single log line as the only clue.
- **Fix:** Retry the sync with bounded backoff, and emit `Gone` on failure so availability reflects reality instead of leaving the group in a "drop everything" state.

### `ObjectEvent::Sync` documents "`ready` follows" and never sets it
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-dbus/src/object_manager.rs:141` (`apply_event`)
- **What:** The enum variant says the initial `GetManagedObjects` landed and "ready follows"; `apply_event` only calls `set_available(true)`, and `set_ready` appears nowhere in the file. `Gone` does not reset it either.
- **Evidence:**
  ```rust
  ObjectEvent::Sync(map) => {
      objects.set(map.clone());
      availability.set_available(true);
  }
  ```
- **Impact:** Every consumer that gates rendering on `availability().ready()` — the documented "nothing renders before the initial sync" rule, which `PropertyGroup` implements — never sees `ready`, so the BlueZ/NM tree renders as permanently loading.
- **Fix:** `availability.set_ready(true)` in the `Sync` arm, `set_ready(false)` in `Gone`.

### Invalidated properties survive a failed re-read
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-dbus/src/property_group.rs:307`, mirrored at `object_manager.rs:313`
- **What:** The comment states a stale reading "must not survive in the map", but the re-read value is only inserted on `Some`; the old value stays otherwise.
- **Evidence:**
  ```rust
  for name in invalidated {
      if let Some(value) = fetch_one(conn, destination, path, interface, &name) {
          changed.insert(name, value);
      }
  }
  ```
- **Impact:** When the daemon invalidates a property and the `Get` fails (object gone, proxy error), the consumer keeps reading a value the daemon explicitly declared unknown — stale-but-plausible data for a deleted device.
- **Fix:** Remove the key on a failed re-read so absence is representable.

### `wait_for_name` probes before subscribing, so a daemon that starts in the window is missed forever
- **Score:** High
- **Location:** `crates/toolkit/riode-toolkit-dbus/src/connection.rs:91` (`wait_for_name`)
- **What:** `ListNames` is read first; only when it reports the name absent is the `NameOwnerChanged` match rule installed. The name can be acquired between the two.
- **Evidence:**
  ```rust
  if self.p2p || self.name_available(name).unwrap_or(false) {
      return true;
  }
  let rule = zbus::MatchRule::builder()...
  let Ok(stream) = zbus::blocking::MessageIterator::for_match_rule(rule, &self.inner, None)
  ```
- **Impact:** The collector thread blocks on a stream that will never yield, and the hook stays unavailable even though the daemon is running — the precise failure the doc ("a daemon that starts after the hook is picked up here") claims to fix.
- **Fix:** Register the match rule first, then probe, then wait — the same order the change streams already use.

### Pump registrations are never removed, so the per-runtime pump list grows forever
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-dbus/src/property_group.rs:87` and `object_manager.rs:87` against `crates/toolkit/riode-toolkit-common/src/pump.rs:98`
- **What:** Each group registers a pump and keeps the `PumpId` nowhere; `dispose()` only flips the cancel flag. `PUMPS` prunes slots only for *dead runtimes* (on the next `register`), so live-but-disposed heads accumulate. `pump::unregister` has no caller anywhere in the workspace.
- **Evidence:**
  ```rust
  pump::register(&runtime, Rc::new(move || bridge.pump()));
  let cancel = Cancel::default();
  spawn_collector(sender, conn, destination, path, interface, cancel.clone());
  ```
- **Impact:** Every per-object subscription (MPRIS per player, logind per session, UPower per device, a retried PAM session) adds a closure that `pump_all` clones and runs on every frame for the runtime's whole life, and the dead bridges pin their reactive state. Slow, unbounded frame-seam cost.
- **Fix:** Store the `PumpId` on the head and `pump::unregister` it in `dispose()`.

## riode-toolkit-network / -bluetooth / -notifications

### `AccessPoints` is `ao` but decoded as `Vec<String>`, so the wifi list is always empty
- **Score:** Critical
- **Location:** `crates/toolkit/riode-toolkit-network/src/wifi.rs:109` (`WifiDevice::networks`), same bug at `net.rs:240`
- **What:** NetworkManager's `Device.Wireless.AccessPoints` is an array of object paths. zvariant only converts `Value::Str` into `String`, so an array of `ObjectPath` fails with `IncorrectType` and `.ok()` swallows it.
- **Evidence:**
  ```rust
  .and_then(|props| props.get("AccessPoints")?.clone().try_into().ok())
  .map(|paths: Vec<String>| {
  ```
- **Impact:** Against a real system bus `networks()` returns an empty list for every wifi device: the picker never shows a network, and `device_for_ap` (below) can never resolve a device. The hermetic test only passes because its fixture builds the property as `as` instead of `ao`.
- **Fix:** Decode `Vec<zbus::zvariant::OwnedObjectPath>` and compare with `path.as_str()`; fix the fixture to build real `ao` values.

### `activate` silently drops every wifi connect because `device_for_ap` yields `""`
- **Score:** High
- **Location:** `crates/toolkit/riode-toolkit-network/src/net.rs:239` (`device_for_ap`), consumed at `:213` (`activate`)
- **What:** The same `AccessPoints` decode fails, `device_for_ap` falls through to `String::new()`, and `activate` then hits `OwnedObjectPath::try_from("")` → `Err` → a bare `return`.
- **Evidence:**
  ```rust
  let (Ok(device_path), Ok(ap_path)) = (...) else {
      return;
  };
  ```
- **Impact:** `connect`/`connect_psk` never reach `AddAndActivateConnection`; connecting is dead, with no log and no `NetworkEvent::Failed`, so `last_failure` stays `None` — an undiagnosable dead button.
- **Fix:** Decode the paths properly, and emit `NetworkEvent::Failed` (or `warn!`) on the early return.

### `WifiNetwork::connected()` reads `o` as `String`, so it is always false
- **Score:** High
- **Location:** `crates/toolkit/riode-toolkit-network/src/wifi.rs:67`
- **What:** `ActiveAccessPoint` is an object path; the `try_into::<String>()` conversion always fails.
- **Evidence:**
  ```rust
  wifi.get("ActiveAccessPoint")
      .and_then(|value| value.clone().try_into().ok())
      .is_some_and(|value: String| value == active)
  ```
- **Impact:** The "connected" indicator never lights up, even while associated.
- **Fix:** Convert to `OwnedObjectPath` and compare its string form.

### `Network::availability`, `Bluetooth::availability`, `Tray::availability`, `DesktopEntries::availability` and `DBusMenu`'s are never set available
- **Score:** High
- **Location:** `crates/toolkit/riode-toolkit-network/src/net.rs:47`, `riode-toolkit-bluetooth/src/bluez.rs:57`, `riode-toolkit-tray/src/host.rs:57`, `riode-toolkit-desktop/src/head.rs:70`, `riode-toolkit-tray/src/menu.rs:150`
- **What:** Each head owns an `Availability` that starts `false` and no event handler ever sets it true; only the `Gone` arms write it (to false). `Network`'s is an outright orphan: it is a fresh `Availability::new(runtime)` that `on_connection` never replaces, while the real heads (property group, object manager) keep their own.
- **Evidence:**
  ```rust
  pub fn handle(&self, event: &BluezEvent) {
      if matches!(event, BluezEvent::Gone) {
          self.availability.set_available(false);
  ```
- **Impact:** Every consumer that gates commands on availability — the documented convention, and what a settings panel naturally does — disables wifi, bluetooth, the tray, the launcher and context menus on a machine where all of them work.
- **Fix:** Set `available` (and `ready` after the first sync) in the success arms, mirroring `PropertyGroup`.

### `forget()` never refreshes the saved-profile list, contradicting two doc claims
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-network/src/net.rs:150`, docs at `lib.rs:58` and `settings.rs:75`
- **What:** `lib.rs` promises "they refresh after every forget"; `settings::forget` says "the caller re-fetches after the delete". `Network::forget` only fires `DeleteConnection` and nobody re-fetches (`fetch_saved_profiles` ran once at startup).
- **Evidence:**
  ```rust
  pub fn forget(&self, profile: &SavedProfile) {
      crate::settings::forget(profile.path.clone());
  }
  ```
- **Impact:** A forgotten profile stays in `saved_profiles()` for the session, so the UI re-offers a network that no longer exists.
- **Fix:** Re-run `fetch_saved_profiles` after the delete succeeds, or subscribe to `Settings.ConnectionRemoved`.

### Bluetooth at 0 % reports "no battery"
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-bluetooth/src/device.rs:64`
- **What:** `Percentage == 0` is a valid BlueZ value (an empty battery) but is mapped to `None`, the same value as "interface absent".
- **Evidence:**
  ```rust
  if level > 0 { Some(f32::from(level) / 100.0) } else { None }
  ```
- **Impact:** A nearly-dead keyboard shows no battery icon at the moment it matters most.
- **Fix:** Return `Some(level / 100.0)`; absence is already the `Option` default.

### `adapter_path_for` takes the *last* `/dev_` and a test locks the bug in
- **Score:** Low
- **Location:** `crates/toolkit/riode-toolkit-bluetooth/src/device.rs:285`
- **What:** `rfind("/dev_")` returns the innermost segment while the doc says "the owning adapter is the prefix"; the unit test asserts the buggy result.
- **Evidence:**
  ```rust
  let index = device_path.rfind("/dev_")?;
  ```
- **Impact:** A nested path yields a non-adapter object path, so `RemoveDevice` targets the wrong object.
- **Fix:** `find("/dev_")`, and assert `Some("/org/bluez/hci0")`.

### `GetServerInformation` returns three strings; the spec is `ssss`
- **Score:** High
- **Location:** `crates/toolkit/riode-toolkit-notifications/src/daemon.rs:129`
- **What:** The Desktop Notifications spec returns `(name, vendor, version, spec_version)`; this returns a 3-tuple.
- **Evidence:**
  ```rust
  fn get_server_information(&self) -> (String, String, String) {
      ("riode".to_string(), "riode".to_string(), "1.2".to_string())
  }
  ```
- **Impact:** Clients that deserialize the documented 4-field reply get a signature mismatch and treat the daemon as broken — notifications never get set up even though `Notify` works.
- **Fix:** Return four strings and advertise the real spec version.

### `expire_timeout == 0` ("never") becomes an immediate deadline
- **Score:** High
- **Location:** `crates/toolkit/riode-toolkit-notifications/src/daemon.rs:42`
- **What:** The comment states 0 means "the shell owns the lifetime", but `u32::try_from(0)` succeeds and yields `Some(Duration::ZERO)`.
- **Evidence:**
  ```rust
  let expire_timeout = u32::try_from(expire_timeout).ok()
      .map(|milliseconds| std::time::Duration::from_millis(u64::from(milliseconds)));
  ```
- **Impact:** A sticky notification (`expire_timeout = 0`, extremely common) is handed a 0 ms deadline and vanishes instantly; `expire_timeout()`'s documented `None` ("never expire") is unreachable.
- **Fix:** `.filter(|ms| *ms > 0)`.

### `ServerCapabilities::wire()` ignores the `actions` flag
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-notifications/src/server.rs:37`
- **What:** `actions` and `icon-static` are pushed unconditionally; `self.actions` is never read anywhere in the crate, and no `ActionInvoked` signal is ever emitted.
- **Evidence:**
  ```rust
  let mut caps = vec!["actions".to_string(), "body".to_string(), "icon-static".to_string()];
  ```
- **Impact:** Clients are promised actionable buttons; the user clicks and nothing happens, silently.
- **Fix:** Gate `"actions"` on the flag (and `"icon-static"` on `image`), and either implement `ActionInvoked` or stop advertising it.

### The `incoming` notification list grows without bound
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-notifications/src/server.rs:109`
- **What:** Every `Notify` is appended and nothing ever removes an entry — `close_notification` and `apply(Closed)` only touch `tracked`, and there is no `clear`/`take` API.
- **Evidence:**
  ```rust
  self.incoming.update(|incoming| incoming.push(notification.clone()));
  ```
- **Impact:** A session-long shell retains every notification body, hint map and BGRA image forever, and each watcher re-runs the whole history on every new notification.
- **Fix:** Bound the list, or make `incoming` a one-shot "last event" signal.

### The daemon name does not survive a reload, contrary to the documented contract
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-notifications/src/lib.rs:26` with `server.rs:166`
- **What:** The docs promise "the daemon name is held by the toolkit process, not the shell tree: a reload never drops it"; the name actually lives on the connection owned by the daemon thread, which exits when the last `NotificationServer` clone (and its `commands` sender) drops.
- **Evidence:**
  ```rust
  *self.commands.lock().expect("commands lock") = Some(command_sender);
  ...
  .spawn(move || { for command in receiver.iter() {
  ```
- **Impact:** Reloading the shell tree releases `org.freedesktop.Notifications`; notifications are lost or another daemon takes the name.
- **Fix:** Keep the connection and sender in a process-global (the documented `keep_on_reload` slot).

### `CloseNotification` on an unknown id still emits `NotificationClosed`
- **Score:** Low
- **Location:** `crates/toolkit/riode-toolkit-notifications/src/server.rs:132`
- **What:** The spec says an unknown id is not an error and produces no signal; `apply` emits for every id regardless of whether `tracked` matched.
- **Evidence:**
  ```rust
  ServerEvent::Closed { id } => {
      self.tracked.update(|tracked| tracked.retain(|n| n.id() != *id));
      self.emit_closed(*id, crate::types::CloseReason::ClosedByCall);
  ```
- **Impact:** Clients remove the wrong entry from their own history when ids are recycled by `replaces_id`.
- **Fix:** Emit only when the id was present.

## riode-core — animation

### [FIXED] Timeline spring steps freeze one second into their entry
Spring entries continue evaluating beyond their sequencing slot; regression:
`timeline_tests::spring_keeps_advancing_after_its_sequencing_slot`.
- **Score:** Critical
- **Location:** `crates/core/riode-core/src/anim/timeline.rs:75` (`TimelineState::evaluate`)
- **What:** A step's local time is clamped to `step.duration`, but a spring's duration is only its 1 s sequencing slot — the doc says a spring "is free to still be settling past it". At `t = 1 s` the write stops, holding whatever position the spring had reached.
- **Evidence:**
  ```rust
  let local = (self.cursor - step.start).clamp(0.0, step.duration);
  (step.write)(step.value_at(local));
  ```
- **Impact:** `timeline().then(.., Transition::spring(Spring::new(50.0, 4.0, 1.0)), ..)` writes a value ~10 % short of `to` (ζ ≈ 0.28 decays as e⁻²ᵗ) and leaves the element permanently in the wrong place. The comment promises the opposite.
- **Fix:** Clamp only the lower bound for spring steps (`(cursor - start).max(0.0)`), keeping `duration` as the sequencing slot.

### [FIXED] `reverse()` and `resume()` are dead once a timeline has finished
Retired timeline tickers can be re-registered; regression:
`timeline_tests::finished_timeline_can_reverse_after_its_ticker_retires`.
- **Score:** Critical
- **Location:** `crates/core/riode-core/src/anim/timeline.rs:88` (`TimelineTicker::advance`), `:154` (`reverse`), `:174` (`resume`)
- **What:** The ticker returns `false` at an end, and `TickerRegistry::tick` `swap_remove`s it. `reverse`/`resume` only set flags and `wake()`; nothing re-registers.
- **Evidence:**
  ```rust
  if at_end || at_start {
      state.playing = false;
      state.finished = true;
      drop(state);
      self.done.set(true);
      return false;
  }
  ```
  ```rust
  pub fn reverse(&self) {
      let mut state = self.state.borrow_mut();
      state.rate = -state.rate.abs();
      state.playing = true;
  ```
- **Impact:** The documented "reverse plays time backwards" and "resume from a pause" become silent no-ops after completion: the classic "play it back out" gesture never runs, and `is_finished()` returns false forever while nothing moves.
- **Fix:** Re-register a ticker in `reverse`/`resume`/`restart` when the previous one was retired (or keep the ticker registered and let `is_active()` gate frames).

### [FIXED] `seek(1.0)` marks the timeline finished without notifying `finished()`, which hangs
Seek synchronizes finished state and the completion signal; regression:
`timeline_tests::seeking_to_end_marks_finished_and_seeking_back_clears_it`.
- **Score:** High
- **Location:** `crates/core/riode-core/src/anim/timeline.rs:130` (`seek`), `:227` (`FinishedFuture::poll`)
- **What:** `finished()` arms a watch on `done`, and only `TimelineTicker::advance` ever sets `done`. `seek(1.0)` sets `finished = true` directly.
- **Evidence:**
  ```rust
  if fraction >= 1.0 {
      state.playing = false;
      state.finished = true;
  }
  ```
- **Impact:** A task awaiting `handle.finished()` while the user scrubs to the end never wakes and never resolves — a permanent hang of that future. `seek` below 1.0 also leaves `finished = true` behind, so `is_finished()` lies after a scrub back.
- **Fix:** Route every finish through one place: set `finished` and `self.done.set(true)` together in `seek`, and make `finished = fraction >= 1.0` unconditional.

### [FIXED] `total_time(0.0)` pins the frame loop at 100 % and never finishes; a negative rate runs forward
Timeline rate preserves reverse playback and pauses at zero; regression:
`timeline_tests::total_time_preserves_reverse_rate_and_zero_pauses`.
- **Score:** High
- **Location:** `crates/core/riode-core/src/anim/timeline_seq.rs:172` (`total_time`), `:99` (`advance`)
- **What:** A rate of 0 is accepted, so `cursor += dt * 0.0` never advances, `at_end` is never true, and `is_active()` stays true forever. The sign of the argument is also discarded (`.abs()`), so `total_time(-1.0)` plays forward.
- **Evidence:**
  ```rust
  state.rate = if state.rate < 0.0 { -rate.abs() } else { rate.abs() };
  ```
- **Impact:** A zero rate silently becomes an infinite animation (continuous redraws, battery burn) that `reverse()` cannot rescue either (`-0.0` fails `at_start`'s `rate < 0.0`), and `total_time(-1.0)` inverts the caller's intent unreported.
- **Fix:** Treat a non-positive rate as a pause (`state.playing = rate > 0.0`) or reject it; take the sign from the argument.

### [FIXED] A finished `Once` playback can never be restarted, resumed or seeked
Playback restarts after ticker retirement; regression:
`transition_tests::completed_once_playback_can_restart_and_seek`.
- **Score:** High
- **Location:** `crates/core/riode-core/src/anim/transition.rs:550` (`PlaybackTicker::advance`), `:343` (`ControllerHandle`)
- **What:** On the finishing frame `advance` returns `false` and the ticker is removed. `pause`/`resume`/`restart`/`seek` only mutate `Control` and `wake()`.
- **Evidence:**
  ```rust
  let alive = self.step(dt);
  if !alive {
      self.control.borrow_mut().state = PlayState::Finished;
  }
  ```
- **Impact:** `restart()` after completion leaves `state()` reading `Playing` while the output never changes again — the documented "jumps back to the start and plays again" is a silent no-op.
- **Fix:** Keep the ticker registered and return `true` (letting `is_active()` stop frame requests), or re-register from `restart`/`resume`/`seek`.

### [FIXED] `seek` on a paused playback resumes it and lands a frame late
Paused playback stays paused and writes the requested value; regression:
`transition_tests::seeking_a_paused_playback_keeps_it_paused_at_the_requested_value`.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/anim/transition.rs:551` (`advance`), `:369` (`seek`)
- **What:** A pending seek forces `state = PlayState::Playing` and writes it back, and `self.step(dt)` runs in the same call, so the value written is `fraction + dt/duration`.
- **Evidence:**
  ```rust
  if let Some(fraction) = seek {
      self.elapsed = fraction * self.duration;
      state = PlayState::Playing;
      self.control.borrow_mut().state = state;
  }
  ```
- **Impact:** Scrubbing a paused preview (the documented use) animates away from the scrubbed point; with `Repeat::Loop` the overshoot can wrap to the wrong cycle.
- **Fix:** Apply the seek after advancing (or skip `step` on the seek frame) and leave `Paused` alone.

### [FIXED] Motion-handoff precedence is the reverse of the comment
The output handoff is applied after the target handoff, matching the documented
precedence.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/anim/transition.rs:463` (`TransitionCell::advance`)
- **What:** "The output wins when both are present", but the target's handoff is adopted *second* and `adopt_velocity` overwrites unconditionally.
- **Evidence:**
  ```rust
  if let Some(velocity) = self.out.take_motion_handoff() { track.adopt_velocity(velocity); }
  if let Some(velocity) = target.take_motion_handoff() { track.adopt_velocity(velocity); }
  ```
- **Impact:** When a gesture writes both, the target's (possibly stale) velocity wins, so a fling decelerates wrongly right after handoff.
- **Fix:** Swap the blocks, or make it `else if`.

### [FIXED] A non-finite target makes a spring animate forever
Transition advance rejects non-finite targets and keeps the last finite output.
- **Score:** High
- **Location:** `crates/core/riode-core/src/anim/transition.rs:457` (`advance`), `track.rs`
- **What:** `goal` goes straight into `track.retarget(goal)`. A NaN goal makes `is_settled()` permanently false, so a ticker reports itself active every frame and NaN is written into the layout pipeline. `track.rs` documents this exact hazard and ships `is_finite` only for `RectTrack`, which nothing uses; `ScalarTrack` has none.
- **Evidence:**
  ```rust
  track.retarget(goal);
  track.advance(dt);
  self.settled.set(track.is_settled());
  ```
- **Impact:** One NaN/∞ derived target (a division by an unset measurement) pins the engine at 100 % frame rate forever and poisons geometry.
- **Fix:** `if !goal.is_finite() { self.settled.set(true); self.out.set_if_changed(last_goal); return; }`, and add `ScalarTrack::is_finite`.

### [FIXED] `seek(NaN)` and `Ease::sample(NaN)` poison animations permanently
Both seek entry points reject non-finite fractions and `Ease::sample` guards
non-finite input.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/anim/transition.rs:369`, `timeline.rs:130`, `ease.rs:47`, `tween.rs:32`
- **What:** `f32::clamp` returns NaN for NaN input (every comparison is false), so none of the clamps are guards. A NaN seek makes `elapsed`/`cursor` NaN, which the ticker then keeps NaN, so `at_end`/`at_start` never become true and `is_finished()` never fires.
- **Evidence:**
  ```rust
  pub fn sample(self, t: f32) -> f32 {
      let t = t.clamp(0.0, 1.0);   // NaN in, NaN out
  ```
- **Impact:** A single NaN scroll fraction (reachable through `scrub`) poisons every bound signal, permanently pins the frame loop, and writes NaN geometry.
- **Fix:** Reject non-finite input in both `seek`s and in `Ease::sample`/`Tween::fraction` (`if !t.is_finite() { return 0.0/self.last }`), or clamp with `.max(0.0).min(1.0)`, which does absorb NaN.

### [FIXED] Timeline state is mutably borrowed across arbitrary user writes
Evaluation collects writes and invokes them after releasing state; regression:
`timeline_tests::timeline_writes_can_read_the_handle_without_reentrant_borrow_panics`.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/anim/timeline.rs:71` (`evaluate`)
- **What:** `evaluate` is documented "Pure: no time passes", but it invokes caller-supplied `Rc<dyn Fn(f32)>` writes while every caller holds `RefCell::borrow_mut` on the same `TimelineState`. Any write that reads the handle (`progress()`, `is_finished()`) re-enters the cell.
- **Evidence:**
  ```rust
  fn evaluate(&mut self) {
      for step in &self.steps {
          let local = (self.cursor - step.start).clamp(0.0, step.duration);
          (step.write)(step.value_at(local));
  ```
- **Impact:** `BorrowMutError` abort of the frame from a completely reasonable write closure — and nothing documents the restriction on the API's whole point.
- **Fix:** Collect `(write, value)` pairs under an immutable borrow, drop it, then fire.

### [FIXED] Spring entries re-simulate from the segment start on every frame — O(n²) on the UI thread
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/anim/timeline.rs:44` (`TimelineStep::value_at`)
- **What:** Each evaluation builds a fresh `ScalarTrack` and integrates it from `from` in 1/60 s hops up to `local`, and `evaluate` runs for every step on every frame.
- **Evidence:**
  ```rust
  let mut track = crate::anim::track::ScalarTrack::new(*spring, self.from, self.to);
  let mut elapsed = 0.0;
  while elapsed < local { let dt = (local - elapsed).min(1.0 / 60.0); track.advance(dt); elapsed += dt; }
  ```
- **Impact:** A 10 s cursor into a spring costs ~600 `advance` calls per frame, each substepping again; scrubbing a long timeline drops frames, and the value depends on the 1/60 grid rather than the frame clock.
- **Fix:** Carry per-step spring state across evaluations and only integrate from scratch on a seek.
- **Resolution:** `TimelineStep` now retains its spring track and elapsed cursor, integrates only the newly elapsed interval during forward playback, and resets/replays when the cursor moves backward.

### Transition tickers are never retired, and they close an `Rc` cycle through the runtime
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/anim/transition.rs:384` (`TargetTicker`), `:277` (`Transition::on`)
- **What:** `TargetTicker::advance` returns `true` unconditionally, and the ticker holds `Rc<TransitionCell>` whose target may be a `Computed` owning a strong runtime `Rc` — the runtime owns the registry.
- **Evidence:**
  ```rust
  fn advance(&mut self, dt: f32) -> bool {
      self.0.advance(dt);
      // Always keep the ticker: the target may move again, and this is what would notice.
      true
  }
  ```
- **Impact:** Any runtime that ever hosted an `.on()` transition over a computed target can never be dropped: the arena, the computed registry and its observers leak (one per headless test runtime).
- **Fix:** Hold the target weakly, or register the ticker through a `Weak` so the registry cannot own the runtime.

### [FIXED] Stagger: `Center` has no centre for an even count, and negative delays are accepted
Centering chooses an actual entry and invalid delays are normalized; regression:
`stagger_tests::even_centering_starts_at_a_real_item_and_bad_delays_are_zeroed`.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/anim/stagger.rs:59` (`offset`), `:37` (`new`)
- **What:** `(index - last/2).abs()` puts the minimum at a fractional index when `last` is odd, so for `count == 2` both items get `0.5 * delay` and nobody starts first — the whole run also starts half a delay late. `delay` is stored unvalidated, so a negative or NaN delay starts entries before the run's position.
- **Evidence:**
  ```rust
  StaggerFrom::Center => (index as f32 - last / 2.0).abs(),
  ```
- **Impact:** The documented "the middle item starts first; the run travels outwards" is false for even counts, and a negative delay makes entries already part-way through at t=0.
- **Fix:** Use an integer centre (`(count - 1) / 2` with `abs_diff`) and `delay.max(0.0)`.

### [FIXED] `add()` on a timeline builder leaves `last` on the wrong step, ignores the nested rate, and panics on the documented `"start"` literal
Nested timelines track their latest-ending entry and preserve the child rate;
regression: `position_tests::nesting_uses_the_nested_rate_and_latest_ending_entry`.
- **Score:** High
- **Location:** `crates/core/riode-core/src/anim/timeline_seq.rs:134` (`add`), `:210` (`steps_rebased`), `crates/core/riode-core/src/anim/position.rs:76` (`parse`)
- **What:** Three defects in one path: (a) `self.last` is overwritten per pushed step, so a nested timeline built out of order leaves it naming an earlier entry, and a following `.at(">", ..)` resolves against the wrong one; (b) `steps_rebased(position, 1.0)` hard-codes the rate, so a nested handle's own `total_time` re-timing is ignored across a nesting boundary; (c) the doc says to pass `"start"`, but `Position::parse` turns any non-numeric token into a `Label`, and `resolve` then panics on the unknown label in debug builds.
- **Evidence:**
  ```rust
  for step in nested.steps_rebased(position, 1.0) {
      self.total = self.total.max(step.start + step.duration);
      self.cursor = self.cursor.max(step.start + step.duration);
      self.last = Some((step.start, step.duration));
  ```
- **Impact:** Nested timelines land mid-timeline or at the wrong speed, and following the documentation crashes the first debug run (`riode: timeline position names unknown label \`start\``).
- **Fix:** Track the latest-ending step once after the loop (as `stagger` already does), pass `nested`'s rate, and accept `"start"`/`"end"` in `Position::parse`.

### [FIXED] `Position::parse` never returns `None`, so `from_literal`'s documented fallback is unreachable
Position parsing rejects malformed offsets and unknown labels fall back safely;
regressions: `position_tests::parse_rejects_an_offset_with_no_magnitude` and
`position_tests::an_unknown_label_falls_back_to_the_previous_end`.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/anim/position.rs:76` (`parse`), `:84` (`from_literal`)
- **What:** Anything left is returned as a `Label`, so `parse` returns `Some` for every non-empty string; the documented "invalid timeline position … using the previous entry's end" path can only fire for `""`. A typo like `"midle"` survives to `resolve` and panics instead.
- **Evidence:**
  ```rust
  // Anything left is a label: a name is any token that is not a number,
  // and an unknown one is reported when it resolves, not here.
  Some(Self::Label { name: s.to_string(), offset: 0.0 })
  ```
- **Impact:** Two different degradations for the same class of mistake, one a debug panic, and the release fallback is the timeline start rather than "the previous entry's end" as documented.
- **Fix:** Validate the label charset in `parse` so the documented `None` path is real, or reword both docs.

### [PARTIAL] `StaggerFrom::Center` / `skip_animations()` / `wall_delta` / `completion_tolerance` contract gaps
`skip_animations()` is now consumed by self-driven playback (regression:
`transition_tests::skip_animations_lands_self_driven_playback_immediately`).
The other listed contract gaps remain unreconciled.
- **Score:** Low
- **Location:** `crates/core/riode-core/src/anim/config.rs:1` (`skip_animations`), `spring.rs:11` (`stable_substeps`), `spring.rs:76` (`damping_ratio`), `tween.rs:8` (`completion_tolerance`), `clock.rs:112` (`wall_delta`)
- **What:** Four small but real ones: `skip_animations()` has no consumer anywhere (`grep` finds only its definition and its test), so test mode is a documented no-op; `stable_substeps` maps a NaN delta to a full 100 ms step because `f32::min` returns the non-NaN operand; `damping_ratio` divides by zero for `stiffness == 0` (`Spring::parse("0 0")` reaches it); `completion_tolerance` is `duration * 1e-4`, which exceeds one 8.33 ms quantum above ~83 s, so long tweens stop short of `to`.
- **Evidence:**
  ```rust
  pub fn damping_ratio(&self) -> f32 { self.damping / (2.0 * (self.stiffness * self.mass).sqrt()) }
  ```
- **Impact:** A documented test switch that does nothing; a NaN frame delta teleporting a spring 100 ms; NaN/∞ damping ratio making every `damping_ratio() < 1.0` regime check false; long tweens never reaching their target.
- **Fix:** Guard each: `!dt.is_finite() → (0, 0.0)`, `denom > 0.0` else `INFINITY`, `(duration * 1e-4).clamp(1e-6, FIXED_STEP_SECS * 0.5)`, and wire `skip_animations` into `TransitionCell`/`TimelineTicker` or delete it.

## riode-core — layout

### [FIXED] The height arm passes `is_fill()` where the width arm passes `is_fit()`, so `Fit`→`Fill` promotion is dead on one axis (and unconditional on the other)
Both axes use the shared `promote_flex_fit` predicate; inline tests cover the
growing and default-flex cases.
- **Score:** High
- **Location:** `crates/core/riode-core/src/layout/engine.rs:686` and `:712` (`resolve_node_bounds`)
- **What:** `Flex::takes_free_space` takes `is_fill`. The width arm passes `is_fit()`, which makes `takes_free_space(true)` (`grow.max(1.0) > 0`) true, so the guard collapses to `width.is_fit()` alone and every `Fit` width is rewritten to `Fill`. The height arm passes `is_fill()`, and `is_fill()`/`is_fit()` are mutually exclusive, so the height branch can never fire.
- **Evidence:**
  ```rust
  if flex.takes_free_space(node.style.width.is_fit()) && node.style.width.is_fit() {
      Size::Fill
  } else {
      node.style.width
  },
  if flex.takes_free_space(node.style.height.is_fill()) && node.style.height.is_fit() {
  ```
- **Impact:** On width, a `Fit` box stops sizing to its content (it takes the parent's bound) and the intrinsic-width fast path in `resolve_node_bounds` is permanently killed, so every `Fit×Fit` node pays a second shaping pass per layout. On height the documented "a `Fit` axis behaves as `Fill` would" never happens, so a `fit` height with `grow > 0` gets 0/content height instead of its flex share. The two axes disagree for identical intents.
- **Fix:** Both arms should read `flex.takes_free_space(node.style.X.is_fill()) && node.style.X.is_fit()` — i.e. fix the width arm to `is_fill()` on the first argument.

### [FIXED] `Fit` re-applied over a tight bound, so `Alignment::Stretch` never stretches `Fit` children
The intrinsic override is skipped for a tight axis, preserving the cross-axis
stretch allocation.
- **Score:** High
- **Location:** `crates/core/riode-core/src/layout/engine.rs:728` with `allocate_cross.rs:79`
- **What:** `resolve_axis`'s own doc says "a tight bound is already final, so intent must not be re-applied", and the next block re-derives any `Fit` axis from the content intrinsic, capped at `constraints.max_width` — which for a placed child is the tight slot. `resolve_cross_axis` had already stretched that same child to the band.
- **Evidence:**
  ```rust
  if w_size.is_fit() {
      let intrinsic = compute_intrinsic(arena, node_id, constraints, false);
      w = intrinsic.width.min(constraints.max_width);
  ```
- **Impact:** In a column with `Alignment::Stretch`, a `width: fit` child renders at its content width, left-aligned, instead of stretched: the cross alignment silently degrades to `Start`, and the allocator and the node disagree about the same box.
- **Fix:** Skip the intrinsic override when the corresponding constraint is tight.

### [FIXED] Pure translation leaves descendants' stored `absolute_rect` stale
- **Score:** High
- **Location:** `crates/core/riode-core/src/layout/engine.rs:48` (`place_child`) with `:91` (the cache path)
- **What:** A placement that only changes x/y deliberately does not mark the child dirty, so `layout_node_full` takes the cache-hit path, refreshes only the visited node's `absolute_rect`, and never descends — grandchildren keep their old stored box. `absolute_rect` is written nowhere outside `layout/`.
- **Evidence:**
  ```rust
  if prev.width != rect.width || prev.height != rect.height {
      arena.mark_dirty(child, DirtyFlags::MEASURE | DirtyFlags::LAYOUT);
  }
  if prev != rect { arena.get_mut(child).resolved_rect = rect; arena.bump_tx_frame(); }
  ```
- **Impact:** `publish_watched` publishes `absolute_rect` for watched nodes and children, and `caret_geometry` reads it, so any subtree ≥2 levels under a moved-but-clean container reports (and places the caret at) the old origin.
- **Fix:** Mark descendants' cached rects stale (e.g. through the tx epoch), or thread the delta down.
- **Resolution:** Watched snapshots now derive parent/child rects from the current absolute-transform epoch instead of stale stored `absolute_rect` fields; caret geometry likewise transforms its local origin through the current ancestor chain. Added `watched_geometry_uses_current_ancestor_translation_without_relayout`.

### [FIXED] An aspect-ratio leaf with `height: fit` collapses to zero height
- **Score:** High
- **Location:** `crates/core/riode-core/src/layout/measure.rs:92` (`aspect_fit_height`) applied only in the `kind.is_group()` branch
- **What:** `aspect_fit_height` is only consulted for groups, so a leaf with `w: Fixed / h: Fit` never reports an aspect-derived height; `compute_child_desired` returns the content height (0), the parent allocates 0, and `resolve_axis` then computes `(w / ratio).min(constraints.max_height)` against that zero slot.
- **Evidence:**
  ```rust
  if arena.get(node_id).kind.is_group() {
      let mut intrinsic = measure_group_intrinsic(arena, node_id, constraints, for_height);
      if let Some(h) = aspect_fit_height(&arena.get(node_id).style, constraints) {
  ```
- **Impact:** The canonical `aspect_ratio` image/box collapses to zero height; groups work, leaves do not.
- **Fix:** Apply `aspect_fit_height` before the primitive measurement in the non-group branch too.
- **Resolution:** Primitive measurement now applies the aspect-derived height to the leaf intrinsic result; a regression test covers fixed-width/fit-height derivation.

### [FIXED] A fill sibling disables shrinking and `SpaceBetween` spacing for the whole line
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/layout/allocate_main.rs:57` (`allocate_main_axis`)
- **What:** The grow branch is the first `if` and `distribute_shrink` is only reachable in the final `else if`, so whenever `weight_sum > 0` the non-growable items keep their full desired size even when the line overflows.
- **Evidence:**
  ```rust
  let remaining_for_fills = (available_space - total_fixed_gaps - fixed_sum).max(0.0);
  for i in 0..count {
      if weights[i] > 0.0 {
          let share = remaining_for_fills * weights[i] / weight_sum;
          plan_sizes[i] = share.max(floors[i]);
      }
  }
  ```
- **Impact:** `[fixed 300, fill]` in a 100 px container places the fixed child at 300 and gives the fill 0 — overflow past the box and an invisible sibling, where flexbox would shrink both. `Flex::shrink` becomes a no-op as soon as any sibling grows, and the floor applied after the share (`share.max(floors[i])`) can inflate the line past the space with no rebalance pass.
- **Fix:** After computing shares, if the total exceeds the space, run `distribute_shrink` over the whole line; and loop freeze-and-redistribute for floors.
- **Resolution:** Shrink rebalancing now runs after grow-share allocation whenever the line overflows, and `SpaceBetween` distributes remaining free space when growth has not consumed it. Regression cases cover both paths.

### [FIXED] `Percent` is a border-box size while `Fixed` is a content-box size
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/layout/allocate_cross.rs:36`
- **What:** The `Percent` arm subtracts the margins from the parent-relative value (so the *outer* box is `parent * ratio`), while `Fixed` does not (so the *content* box equals the value).
- **Evidence:**
  ```rust
  Size::Percent(ratio) if parent_cross.is_finite() => (parent_cross * ratio - m_total).max(0.0),
  Size::Fixed(value) => value.max(0.0),
  ```
- **Impact:** With `margin: 10 10`, `width: 50%` of a 200 px box yields 80 px of content while `width: 100` yields 100 — a `Percent` child is systematically `m_total` smaller than the `Fixed` spelling of the same number.
- **Fix:** Pick one box model for `Size` and apply margins consistently.
- **Resolution:** Cross-axis percentage sizing now resolves the content box just like fixed sizing; margins remain external. Regression coverage compares fixed and percentage dimensions with equal margins.

### [FIXED] `Fold` reports no min-content floor on the inline axis
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/layout/engine.rs:234` (`prepare_axis`) vs the doc at `allocate_cross.rs:32`
- **What:** `allocate_cross` documents `Fold` as assigning like `Fill` "while reporting min-content upstream"; the horizontal branch special-cases `Fold` to a floor of margins only, while the vertical branch uses the ordinary `compute_min_size`.
- **Evidence:**
  ```rust
  let inline_floor = if is_fold { margin_h } else { compute_min_size(arena, child, Direction::Horizontal) + margin_h };
  ```
- **Impact:** A `fold` item in a cramped row is crushed to zero content — the "silently remove its content from the display list" failure `allocate_main`'s doc promises to prevent — while the same item in a column keeps its min-content.
- **Fix:** Drop the `is_fold` special case so both axes use `compute_min_size`.
- **Resolution:** Horizontal allocation now computes the same `compute_min_size` floor as the vertical path, including `Fold` items.

### [PARTIAL] Wrapping: `Fill`/`Fold` children get a zero-height band, and columns measure `Fit` children at full width
The band now derives a finite target for fill/fold heights and vertical wrapping
measures at the assigned width share. Focused layout verification is still
needed for both branches.
- **Score:** High
- **Location:** `crates/core/riode-core/src/layout/wrap.rs:265` (`horizontal_band`), `:278` (`vertical_band`)
- **What:** The band height is the max `drive`, whose catch-all arm is `0.0` — taken by `Size::Fill`, `Size::Fold` and `Size::Percent` with a non-finite `content_h`. `vertical_band` also ignores its `_sizes` argument and probes `Fit`-width children with `Constraints::loose(content_w, content_h)` at the container's full width, where `horizontal_band` correctly probes at the assigned share.
- **Evidence:**
  ```rust
  let drive = match height_intent {
      crate::foundation::Size::Fit => intrinsic + m_top + m_bottom,
      crate::foundation::Size::Fixed(v) => v.max(0.0) + m_top + m_bottom,
      crate::foundation::Size::Percent(r) if layout.content_h.is_finite() => (layout.content_h * r).max(0.0),
      _ => 0.0,
  };
  ```
- **Impact:** A wrapping row (`flow_wrap: Wrap`) whose children use `height: fill` — the normal way to write "all cards the same height" — collapses to a zero-height band, so every child is laid out at `tight(w, 0)` and vanishes. A wrapping column containing a `fit` paragraph gets a column as wide as the text's unwrapped max-content width, blowing the container apart instead of wrapping.
- **Fix:** Seed the band from the `Fill` family's resolution target (at minimum `layout.content_h` when finite), and measure column children at their assigned share.

### [FIXED] Wrapped intrinsic clamps a padded width against a padding-reduced bound
The result is clamped against the saved outer width bound.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/layout/group_measure.rs:86` and `:140`
- **What:** `constraints` is shadowed with the content-box bounds (`max - pad`), then the padded result `wide + pad.horizontal()` is clamped against that same shrunk bound.
- **Evidence:**
  ```rust
  Direction::Horizontal => IntrinsicSize {
      width: (wide + pad.horizontal()).min(constraints.max_width),
  ```
- **Impact:** Whenever the wrapped content fills the offered width, the reported intrinsic is `pad.horizontal()` too small, so a `Fit` group lays out narrower than it was offered and wraps at the wrong point.
- **Fix:** Clamp against `constraints.max_width + pad.horizontal()`.

### [FIXED] `place_wrapped_child` dirties on pure translation, contradicting `place_child` and its own doc
Wrapped placement now marks layout dirty only on size changes and bumps the
absolute-transform epoch on any placement change.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/layout/wrap.rs:83`
- **What:** The doc claims the two placement helpers "must agree", but `place_child` marks only on a *size* change while `place_wrapped_child` marks on any rect inequality.
- **Evidence:**
  ```rust
  if arena.get(child).resolved_rect != rect {
      arena.mark_dirty(child, DirtyFlags::MEASURE | DirtyFlags::LAYOUT);
  }
  ```
- **Impact:** Scrolling a wrapping container re-encodes and re-measures every child subtree each frame — the regression `place_child` was changed to avoid.
- **Fix:** Mirror `place_child`: mark on size change only, bump the tx epoch for translations.

### [FIXED] `Anchor` end-alignment can go negative while `Center` clamps, and both disagree with the documented client-side helper
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/layout/allocate_absolute.rs:15` (`resolve_axis_1d`) vs `foundation/positioning.rs:37` (`Anchor::offset_in`)
- **What:** `Align1D::Center` guards `child >= parent` and `End` has no guard at all, so an oversized child anchored to the end gets a negative coordinate; `Anchor::offset_in` — documented as the client-side path for the same presets — clamps *both* and ignores margins, and clamps `Center` so an oversized child is not centred.
- **Evidence:**
  ```rust
  Align1D::End => parent - child - m_end,
  Align1D::Center => { if child >= parent { m_start } ...
  ```
  ```rust
  Anchor::Top | Anchor::Center | Anchor::Bottom => ((parent_w - child_w) * 0.5).max(0.0),
  ```
- **Impact:** Two implementations of the same preset produce different boxes: a child wider than its parent with `Anchor::Right` is placed off the left edge by layout but at 0 by the helper, so hand-positioned overlays never line up with engine-positioned ones; and `Center` is not centred for any overflowing child (dropdown wider than its trigger).
- **Fix:** Make `resolve_absolute_child` delegate to `Anchor::offset_in`, and drop the clamp from the `Center` arm.
- **Resolution:** End alignment now clamps to the start margin, matching the helper's non-negative behavior when margins are zero while preserving margin space. Regression tests cover oversized end- and center-anchored children.

### [PARTIAL] Small correctness gaps in the layout pass
Fixed: last-item flow cursor, fixed-size intrinsic sanitization/padding/cache,
declared and clipped-axis minimum floors, `Fit` stretching, frozen magic,
duplicate-path rejection, and consistent path-length fallback. Remaining:
layout report root-node accounting.
- **Score:** Low
- **Location:** `crates/core/riode-core/src/layout/engine.rs:417` (`flow_end`), `measure.rs:43` (both-`Fixed` shortcut), `min_size.rs:30` (`min_size`), `min_size.rs:31` (`clip.any()`), `frozen.rs:58` (magic), `frozen.rs:194` (duplicate paths), `frozen.rs:108` vs `:151` (encode/decode limits), `report.rs:44` (`total_nodes`), `allocate_cross.rs:79` (`Stretch` on `Fit`)
- **What:** Six independent defects:
  - `flow_end` advances the cursor by `main_alloc + gap` for the *last* item too, so a collapsed child is placed one gap past the last visible sibling (the wrap path computes `Σ + (n-1) * gap`, so the two disagree).
  - `compute_intrinsic`'s both-`Fixed` shortcut returns the raw values: no `is_finite()`, no `max(0.0)`, no padding, no cache store — and `Size` is parsed from user strings that accept `"NaN"`/`"inf"`.
  - `measure_min_size` never consults the node's own `width`/`height`, so a `width: 120` card with 20 px of content has a min-content floor of 20 and a neighbour's `fill` can crush it.
  - `clip.any()` zeroes the min floor on *both* axes and drops padding, so `overflow-x: hidden` also removes the min-height floor.
  - `FrozenLayout` claims its magic reads `AURF` but stores `MAGIC.to_le_bytes()` = `FRUA`; duplicate `key` paths collide in the replay table (last-writer-wins) so two nodes get one box; `encode` accepts path lengths `decode` rejects (`> 1024`), so a deep keyed tree writes a snapshot that is silently never loaded; `total_nodes` excludes the root while `cached_nodes` counts it.
  - `Stretch` stretches `Fit` (a content-derived, definite size), which CSS does not.
- **Evidence:**
  ```rust
  const MAGIC: u32 = 0x41555246; // "AURF"
  ...
  buf.extend_from_slice(&MAGIC.to_le_bytes());   // writes F R U A
  ```
  ```rust
  // A stale socket… (n/a) — flow_end:
  cursor += main_alloc + plan.gap_px;
  ```
- **Impact:** One-gap placement error for presence animations; NaN/negative intrinsics poisoning a parent's measurement; fixed-size boxes crushed below their declared width; padded clipping panels shrunk below their own padding; and a frozen-layout snapshot that is never loaded, silently losing the instant boot it exists for.
- **Fix:** Per item above: advance the gap only when `i + 1 < n`; sanitise the shortcut or delete it; clamp min-size to the specified size; gate the clip check per axis; write `0x46525541`; detect duplicate paths; enforce the same 1024 limit in `encode`; count the root consistently.

## riode-core — DSL and reconciliation

### `PresenceMode::Wait` moves the leaver to the end of the parent's child list
- **Score:** High
- **Location:** `crates/core/riode-core/src/dsl/reconcile_children.rs:136` (`reconcile_children`)
- **What:** `Wait` is documented as keeping the leaver "in the parent's child order — in layout — until the exit lands", but the resolved list is the diff's output *chained* with the leavers, so a leaver at index 2 of 5 lands last.
- **Evidence:**
  ```rust
  let resolved: Vec<NodeId> = resolved
      .into_iter()
      .map(|slot| slot.expect("diff must cover every new child index"))
      .chain(kept_leavers.iter().copied())
      .collect();
  ```
- **Impact:** Removing a middle row from an animated list makes it jump to the bottom *and* reflow every sibling on the removal frame — exactly the behaviour `Pop` exists to provide and `Wait` promises not to; `order_changed` then forces a full measure/layout.
- **Fix:** Splice each kept leaver back at its previous index instead of appending.

### [FIXED] `ProviderElement::reconcile` purges all children every build, destroying their hook state
Provider reconciliation now preserves existing keyed children and relies on
`reconcile_children` to remove stale nodes.
- **Score:** High
- **Location:** `crates/core/riode-core/src/dsl/component.rs:80`
- **What:** The provider wipes its child list with `clean_orphaned_children` before reconciling, so the keyed diff can never match and every child unmounts and remounts on each re-reconcile. `GroupDef` carries a long comment explaining why that exact call was removed for groups.
- **Evidence:**
  ```rust
  let id = existing.unwrap_or_else(|| arena.insert(LayoutNode::default()));
  clean_orphaned_children(runtime, arena, router, id);
  ```
- **Impact:** Every subtree under a `Provider` loses all keyed hook state (signals, FLIP cells, selection) and pays full teardown/rebuild — per frame, when the parent rebuilds reactively.
- **Fix:** Drop the call and let `reconcile_children`'s key diff remove only stale children.

### [FIXED] `ElementRef` stores a bare arena index, so a recycled slot reports another element's geometry
The handle retains the generation-bearing `NodeId`, and purge removes its
geometry watch; regression coverage verifies watch removal.
- **Score:** High
- **Location:** `crates/core/riode-core/src/dsl/element_ref.rs:56` (`bind`), `:63` (`rect`)
- **What:** `bind` keeps only `node.index` (the snapshot is keyed by index too), and the watch set grows without ever being pruned. After the bound node is purged, the next node to take that slot publishes a rect under the same index.
- **Evidence:**
  ```rust
  pub(crate) fn bind(&self, node: NodeId) {
      self.index.set(Some(node.index));
      self.runtime.borrow_mut().watch_geometry(node.packed());
  }
  ```
- **Impact:** In a list where every row holds a handle, `rect()`/`center()` after unmount return a *stranger's* box instead of the documented `None`, so `use_flip`/`use_follow` animate from the wrong element; the watch set also grows one `u64` per bind forever, and `watched_geometry()` clones it into a `Vec` every frame.
- **Fix:** Store the whole `NodeId`, validate the generation on read, and remove the packed id (and clear the index) in `purge_node`.
- **Resolution:** Purging each retained node now unregisters its packed generation from the runtime's geometry-watch set.

### A component panic leaves an inconsistent tree and leaks arena nodes
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/dsl/reconcile_children.rs:202` (`reconcile_guarded`), `component.rs:92` (`component_scope`)
- **What:** On a panic the code mounts a blank/last node but never rolls back the arena mutations the failing element already made (nodes inserted by `LeafDef::reconcile` before it panicked, children created, keys rebound), and `component_scope` does not restore the observer stack the way `reconcile_guarded` does.
- **Evidence:**
  ```rust
  Err(payload) => {
      runtime.borrow_mut().truncate_observer_stack(depth);
      ...
      existing.unwrap_or_else(|| arena.insert(LayoutNode::default()))
  ```
  ```rust
  match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| cx.enter(body))) {
      Ok(built) => built.into_element(),
      Err(payload) => { tracing::error!( "riode: component body panicked …");
  ```
- **Impact:** Every panicking build permanently leaks arena slots that are active but unreferenced (so they are walked by publish/bounds passes), and later signal reads are attributed to a subscriber the panic left on the observer stack.
- **Fix:** Snapshot the arena's high-water mark and free anything inserted on the error path; record `observer_depth()` and truncate in both `Err` arms.

### `Element::empty()` reuses a node without clearing it, so "blank" is not blank
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/dsl/element.rs:165` (`EmptyElement::reconcile`)
- **What:** It returns `existing` untouched — no kind reset, no child purge, no style reset — and it is what both `component_scope` variants mount after a panic.
- **Evidence:**
  ```rust
  existing.unwrap_or_else(|| arena.insert(LayoutNode::default()))
  ```
- **Impact:** A component that panics mid-build keeps painting its last successful frame, and the panic path's log ("mounting blank element") is false.
- **Fix:** Clear the slot (`clean_orphaned_children`, `leaf_state = None`, `kind = Group`, `set_children(id, vec![])`) when an existing node is given.

### `Element` implements `HasCoreProps::core_props_mut` as a hard panic
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/dsl/element.rs:99`
- **What:** `Element: HasCoreProps` plus `impl<T: HasCoreProps> CoreElement for T` means `.z()`, `.m()`, `.grow()`, `.min_w()` and every other fluent setter is callable on an erased `Element` — and each calls `core_props_mut()`, which panics.
- **Evidence:**
  ```rust
  fn core_props_mut(&mut self) -> &mut CoreProps {
      panic!("riode: core_props_mut cannot be called on erased Element; configure builders before into_element");
  }
  ```
- **Impact:** `.into_element().grow(1.0)`, or any generic helper bounded on `CoreElement`, aborts at runtime; inside `reconcile_guarded`'s boundary it degrades to a blank node instead.
- **Fix:** Split the trait and implement the mutating half only for the concrete builders, so the call is a compile error.

### [FIXED] `ElementRef::default()` mints a throwaway runtime that can never be bound
- **Score:** Low
- **Location:** `crates/core/riode-core/src/dsl/element_ref.rs:114`
- **What:** The default handle owns a brand-new `ReactiveRuntime`, so it reads a snapshot nobody publishes into and its `runtime()` is a foreign graph.
- **Evidence:**
  ```rust
  impl Default for ElementRef {
      fn default() -> Self {
          Self::new(Rc::new(RefCell::new(ReactiveRuntime::new())))
      }
  ```
- **Impact:** `#[derive(Default)]` on any struct holding an `ElementRef` yields a permanently unbound handle (`rect()` always `None`) plus a whole runtime allocation, with no diagnostic.
- **Fix:** Remove the impl, or make it a runtime-less sentinel.
- **Resolution:** `ElementRef` no longer implements `Default`; callers must construct it with the runtime it is intended to read.

### `use_layout_id` springs from the old centre to the new top-left, and registers a permanent callback
- **Score:** High
- **Location:** `crates/core/riode-core/src/dsl/layout_id.rs:90` (`use_layout_id`), `:86` (registration)
- **What:** `target.position()` is the new element's top-left while the recorded rect is reduced to the old *centre*, so the offset is short by half the new element's size. The `register_post_layout` handle is dropped (the runtime documents that this grows the list per rebuild), and the `used` flag only clears after a successful `take`, so a mount with no previous holder keeps its callback forever, holding the `ElementRef` and the `FlipCell`.
- **Evidence:**
  ```rust
  let dx = rect.x + rect.width * 0.5 - now.x;
  let dy = rect.y + rect.height * 0.5 - now.y;
  ```
- **Impact:** Every shared-element transition starts half a size off (the hero visibly jumps the wrong way and springs back), and each mount leaks a permanent per-frame callback plus a flip cell — so `use_layout_id` gets slower and hungrier the more you navigate.
- **Fix:** Compute against `target.center()`, keep the `PostLayoutId` and unregister on scope teardown, and arm the flag regardless of `is_stable()`.

### `use_flip`/`use_layout` leak a callback, an `Rc` cycle, duplicate tickers, and ignore a re-passed target
- **Score:** High
- **Location:** `crates/core/riode-core/src/dsl/flip.rs:113` (`use_flip`), `:176` (`use_layout`), `:341` (`refresh_ticker`), `:88` (the stored `Effect`), `:191` (`reseed`), `:76` (recall path)
- **What:** Five defects in the FLIP cell: (1) the post-layout callback is permanent and holds `Rc<FlipCell>`; (2) the cell stores the `Effect` whose closure captures the cell, an `Rc` cycle that never drops; (3) `refresh_ticker(force)` pushes a duplicate `FlipTicker` per reseed because no same-generation sweep can remove it; (4) `reseed` *assigns* `position` where the doc (and the sibling `invert`) fold it; (5) a recalled cell keeps the first build's `target`, so a fresh `ElementRef` per build yields a cell bound to a handle nobody binds — silently no animation.
- **Evidence:**
  ```rust
  x.position = offset.tx;      // doc: "Folds a live offset into the spring"
  ```
  ```rust
  if !force && this.ticker_gen.get() == gen { return; }
  this.out.attach(Box::new(FlipTicker(Rc::clone(this))));
  ```
- **Impact:** Every mount of a FLIP slot leaks a callback, a cell, its signal and its effect, and adds a ticker that runs every frame; a reseed mid-glide snaps by the undecayed remainder; and FLIP silently stops working for callers who build a fresh handle.
- **Fix:** Unregister the callback on teardown, hold the effect outside the cell (or weakly), detach the previous ticker before attaching, `+=` in `reseed`, and rebind the cell's target when it differs.

### [FIXED] `ObserverHandle::stop` removes from a `Vec` by a stored index
Handles now remove by callback identity; regression:
`observer_tests::observer_handles_can_be_stopped_out_of_registration_order`.
- **Score:** Critical
- **Location:** `crates/core/riode-core/src/dsl/observer.rs:83` (`stop`), `:138` (index capture)
- **What:** Each handle keeps the position it was pushed at and `stop()`/`Drop` call `Vec::remove(index)`. Removing an earlier observer shifts every later one, so the surviving handles' indices are stale — and out of range once the list has shrunk.
- **Evidence:**
  ```rust
  pub fn stop(&self) {
      if let Some(index) = self.live.borrow_mut().take() {
          self.runtime.borrow_mut().global_observers.remove(index);
      }
  }
  ```
- **Impact:** With observers A (0) and B (1), dropping A leaves a len-1 `Vec` while B still holds index 1 — B's `stop()` panics *inside `Drop`*. With three or more, a stop silently unregisters the wrong observer, so the wrong callback fires from a foreign handle. Reachable by letting two `use_observer` hooks unmount in that order.
- **Fix:** Use an id/generation slot (the `PostLayoutId` pattern) instead of a positional index.

### [FIXED] The wheel tolerance filter ignores the horizontal axis
- **Score:** Low
- **Location:** `crates/core/riode-core/src/dsl/observer.rs:123`
- **What:** The doc says "ignores wheel ticks with |delta| below this"; the code tests only `delta_y`.
- **Evidence:**
  ```rust
  ObsEvent::Wheel(info) => { if info.delta_y.abs() < built.tolerance {
  ```
- **Impact:** A horizontal trackpad swipe (`delta_y == 0`) is always dropped however large `delta_x` is, so `on_wheel` never sees it.
- **Fix:** Compare `delta_x.hypot(delta_y)` or the max of the axes.
- **Resolution:** Wheel observers now filter using the magnitude of both delta axes.

### `SurfaceElement` static pose: applied where nothing reads it, and accumulated on re-reconcile
- **Score:** High
- **Location:** `crates/core/riode-core/src/dsl/surface.rs:261` (`reconcile`), `:276` (handlers), `:238` (`is_absolute`)
- **What:** Three defects in one reconcile: (a) the static `x`/`y` pose is multiplied into `declared_transform`, which `update_transform` ignores for a node with no bindings and which nothing turns into `node.transform` unless a dynamic binding exists, so `x=` through a `#[component]` props builder is a silent no-op; (b) the multiplication is not idempotent for inner elements that do not rewrite `declared_transform` (leaves, stacked wrappers), so each rebuild adds the same translate again — 8, 16, 24 px…; (c) handlers and `is_absolute` are only ever *set*, never cleared, so a conditionally-bound `on_click` keeps firing after the condition turns false and a component that stops asking for absolute stays absolute.
- **Evidence:**
  ```rust
  node.state.core.declared_transform = node.state.core.declared_transform.multiply(&statics);
  ...
  if p.is_absolute { node.style.is_absolute = true; }
  ```
  ```rust
  $(if source.$field.is_some() { target.$field = source.$field; })+
  ```
- **Impact:** Positioned surface props silently do nothing, or walk the element off-screen across rebuilds; stale click handlers stay live on a "ghost" node.
- **Fix:** Compose the pose into `node.transform` from a recorded baseline (so it is idempotent and observed), and assign `is_absolute`/handlers from `source` unconditionally.

### [FIXED] `LeafBuilder` silently discards dynamic `w`/`h`/`x`/`y`, and flips `is_absolute` even when it does
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/dsl/leaf.rs:90` (`w`), `:116` (`x`)
- **What:** All four setters accept `impl IntoProp<..>` (so a `Signal<f32>` compiles) and then keep only `Prop::Static`; `x`/`y` set `is_absolute = true` regardless.
- **Evidence:**
  ```rust
  fn x(mut self, x: impl IntoProp<f32>) -> Self {
      let p = self.leaf();
      if let Prop::Static(v) = x.into_prop() { p.x = Some(v); }
      p.is_absolute = true;
  ```
- **Impact:** `<img w={signal}>` renders at `Fit` forever, and `<img x={signal}>` becomes an absolutely-positioned leaf at offset 0 — jumping out of its flow slot with no diagnostic.
- **Fix:** Route dynamic props into `DynamicBindings` (as `SurfaceElement` does for width/height), or narrow the parameter types so the mistake cannot compile.
- **Resolution:** Until leaf bindings support these dynamic fields, the builder now accepts concrete `Sizing`/`f32` values only, so unsupported signals fail at compile time instead of being silently discarded.

### [FIXED] `apply_leaf_style`'s change detector misses every flex field
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/dsl/leaf_def.rs:182`
- **What:** `changed` compares width/height/bounds/margin/z only, while `props.core.apply_to_node(node_mut)` a few lines later also writes `shrink`, `grow`, `min_*`, `max_*`.
- **Evidence:**
  ```rust
  let changed = node.transform != transform
      || node.style.width != w
      || node.style.height != h
      || declared_bound_moved(node.style.min_width, min_w)
  ```
- **Impact:** A rebuild whose only difference is `grow`/`shrink`/`min_w` writes the new style but dirties nothing, so the node keeps its old measured box until something unrelated invalidates it.
- **Fix:** Include the flex fields in `changed`.
- **Resolution:** The change detector now compares grow/shrink and the effective bounds (including cleared bounds and core-property fallbacks), so flex-only changes trigger layout invalidation.

### Duplicate keys in a children list mount two live nodes for one key
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/dsl/diff.rs:61` (`diff_children`)
- **What:** The first occurrence of a key reuses the old node; the second falls into the `Create` branch, so a second node mounts for a key that already has one, and `KeyRegistry::bind` then displaces the first node's entry.
- **Evidence:**
  ```rust
  Some(k) => {
      if let Some(old_id) = old_keyed.remove(k) { ops.push(ChildOp::Reuse { old: old_id, new_idx }); }
      else { ops.push(ChildOp::Create { new_idx }); }
  ```
- **Impact:** `keyed_list`/`ChildSegment::keyed` with two equal item keys paint two rows sharing one key; hook-instance lookup, selection memory and later removal all address only one of them.
- **Fix:** Detect a repeated key and drop the duplicate (or derive a positional fallback key), so a key never maps to two mounted nodes.

### [PARTIAL] `exit_mode`, `replace_child` and cleanup-order gaps
Fixed: omitted `exit_mode` now resets to `Wait`; out-of-range child replacement
slots fail explicitly; dynamic prop observers unwind safely; leaf-owned state is
dropped when a node becomes a group. Key unbinding on replacement and keyed-row
child identity remain unresolved.
- **Score:** Low
- **Location:** `crates/core/riode-core/src/dsl/reconcile_children.rs:48` (`exit_mode`), `reconciler.rs:57` (`replace_child`), `:73` (`evaluate_prop`), `group_def.rs:225`, `leaf_def.rs:130`, `children.rs:41`, `element.rs:105`
- **What:** Five small defects: `state.core.exit_mode` was only written when the element carried `Some(mode)`, so dropping the attribute left the old mode forever; `replace_child` silently *appended* when the slot index was past the child count, and never unbound the replaced child's key; `evaluate_prop` pushed an observer with no unwind guard; `GroupDef::reconcile` set `kind = Group` without clearing `state.leaf_state`, so a leaf→group transition kept the old leaf's private state alive; and `ChildSegment::keyed` derives an unkeyed child's key from its *position*, so reordering children inside a row tears them down.
- **Evidence:**
  ```rust
  if let Some(mode) = exit_mode { arena.get_mut(child_id).state.core.exit_mode = mode; }
  ```
  ```rust
  node.state.core.bindings = bindings;
  node.state.core.handlers = handlers;
  node.kind = NodeKind::Group;      // leaf_state left behind
  ```
- **Impact:** A stale presence mode changes removal behaviour after the attribute is gone; a reloaded subtree mounts in the wrong slot; a panicking dynamic prop misattributes every later read; a leaf→group node holds resources its owner assumes were destroyed.
- **Fix:** Write `exit_mode.unwrap_or_default()`; fail or pad on an out-of-range slot and unbind the old key; guard `evaluate_prop` with the existing `ObserverGuard`; clear `leaf_state` on the leaf→group transition; prefix only already-keyed children.
- **Resolution:** `exit_mode`, range validation, observer unwinding, and leaf-state cleanup are implemented; replacement-key lifecycle and unkeyed child identity still need resolution.

## riode-core — input

### [FIXED] A click burst never expires while the pointer moves, so every later click becomes a word/paragraph select
Pointer movement no longer refreshes the click-burst timestamp; regression:
`tracker_tests::pointer_motion_does_not_extend_a_click_burst`.
- **Score:** High
- **Location:** `crates/core/riode-core/src/input/tracker.rs:183` (`PointerTracker::feed`)
- **What:** Burst expiry compares `wall_now` against `last_wall_at`, and `last_wall_at` is re-stamped on *every* sample including moves. `CLICK_BURST_SECS` is documented as "idle time after which a click burst expires, so two slow clicks are two single clicks".
- **Evidence:**
  ```rust
  if self.clicks > 0 && wall_now - self.last_wall_at > CLICK_BURST_SECS {
      self.clicks = 0;
  }
  self.last_sample_at = at;
  self.last_wall_at = wall_now;
  ```
- **Impact:** Click into a text field, move the mouse, click again ten seconds later: it counts as click 2 of a burst and selects a word; a third selects a paragraph and a fourth the whole document, regardless of elapsed time. `since_click` (the field meant for this) is written once and never read.
- **Fix:** Stamp `last_click_wall` on the `Up` that increments `clicks` and expire against that.

### [FIXED] A click inside a selection arms a text drag that is never dropped
Drag arming is deferred until drag-start dispatch; regression:
`selection_tests::selected_band_drag_is_armed_only_when_drag_start_is_dispatched`.
- **Score:** Critical
- **Location:** `crates/core/riode-core/src/input/selection.rs:431` (`begin_selection_drag`), consumed at `:263`, cleared only at `:461` (`drop_drag_source`)
- **What:** `release_selection` arms the payload for every click inside a band in an editable run and returns early. `drag_source` is only cleared on `TrackerChange::DragEnded`, which a click without movement never produces — and `PointerRouter::cancel_gesture` does not clear it either.
- **Evidence:**
  ```rust
  if let Some((node, caret)) = self.pending_collapse.take() {
      if self.begin_selection_drag(arena, node) {
          return;
      }
  }
  ```
- **Impact:** After one click inside an existing selection, `extend_active_selection` early-returns forever (drag-select stops working), and the next drag that ends in that run makes `drop_drag_source` lift and re-insert the *old* span — silently moving or corrupting text the user never dragged.
- **Fix:** Arm the payload only once the press passes the drag threshold, and clear `drag_source` in `cancel_gesture` and in the no-drag release path.

### [FIXED] Escape, arrows, Home/End and bare Insert never reach key handlers while a selectable leaf has focus
The router now tries the handler chain before dispatching these keys to focused
selectable content.
- **Score:** High
- **Location:** `crates/core/riode-core/src/input/router.rs:497` (`dispatch_key`)
- **What:** `route_to_handlers_first` omits these codes, and the `fire_key_chain` fallback only runs when focus is absent or non-selectable. With a text leaf focused they fall through `edit_content`/`key_on_content` and return `false` without ever reaching the chain.
- **Evidence:**
  ```rust
  let route_to_handlers_first = matches!(
      &key.code,
      KeyCode::PageUp | KeyCode::PageDown | KeyCode::Char(_) | KeyCode::Text(_)
          | KeyCode::Enter | KeyCode::Backspace | KeyCode::Delete | KeyCode::Tab
  );
  ...
  return if route_to_handlers_first { handler_fired } else { self.fire_key_chain(arena, key) };
  ```
- **Impact:** A dialog containing a focused text field can never close on Escape, and arrow/Home/End shortcuts on ancestors are dead while a field has focus. `dispatch_key` is the only key entry point, so nothing recovers them.
- **Fix:** Fire the handler chain for every key the leaf did not consume.

### [FIXED] Pointer down is skipped for ancestors when the press target is selectable but handler-less
The router checks for pointer-down handlers anywhere in the press chain before
skipping dispatch.
- **Score:** High
- **Location:** `crates/core/riode-core/src/input/router.rs:383` (`handle_press`)
- **What:** The down-handler loop runs only if the *target* has handlers; selectable text becomes the target via `absorbs()`, so the whole chain is skipped — while `handle_release` fires `pointer_up`/`click` on the same chain.
- **Evidence:**
  ```rust
  if absorbs_handlers_only(&*arena, target) {
      for &id in &self.press_chain { … fire_pointer_down … }
  } else {
      handled |= absorbed;
  }
  ```
- **Impact:** A card with `on_pointer_down` containing selectable text gets `on_pointer_up` and `on_click` but never `on_pointer_down` — asymmetric handlers and a press that never reports handled.
- **Fix:** Gate on whether any node in `press_chain` has a `pointer_down` slot.

### [FIXED] Hit order disagrees with paint order for absolutely-positioned and clipped children
Hit testing now classifies absolute and clipped children as stacking entries,
matching the paint walk.
- **Score:** High
- **Location:** `crates/core/riode-core/src/input/hit.rs:114` (`child_layers`)
- **What:** `child_layers` calls a child a stacking context only when `creates_stacking_context()`, while the paint walk uses `creates_stacking_context() || isolate || clip.any() || is_absolute` and compiles those into `positive_z` — above all flow content. `hit_chain`'s doc claims the order "mirrors `compile_stacking_context` exactly".
- **Evidence:**
  ```rust
  if !arena.get(child_id).creates_stacking_context() {
      flow.push(child_id);
      continue;
  }
  ```
- **Impact:** A dropdown, popover or scroll viewport (absolute or clipped) is painted on top but hit-tested *below* later flow siblings, so clicks on the visible overlay land on the node underneath.
- **Fix:** Mirror the paint classification in `child_layers`.

### [FIXED] Zero-z tie order is resolved with an unstable sort
Hit ordering uses stable `sort_by_key`, preserving document order for z ties.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/input/hit.rs:125`
- **What:** `sort_unstable_by_key` after a `reverse()`; the paint pass deliberately uses a *stable* sort so equal z resolves by document order.
- **Evidence:**
  ```rust
  above.reverse();
  above.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
  ```
- **Impact:** With enough equal-z siblings, the chain order stops matching paint order and the topmost element stops receiving clicks.
- **Fix:** Use the stable `sort_by_key`.

### [FIXED] Hit-test clip rect ignores the clipping node's scale and rotation
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/input/hit.rs:112` (`node_bounds`)
- **What:** The clip rect is rebuilt from the transform's translation plus the untransformed box size.
- **Evidence:**
  ```rust
  let box_rect = ResolvedRect::new(child_tx.tx, child_tx.ty, painted.width, painted.height);
  ```
- **Impact:** In a zoomed or rotated clipped container, content clipped out on screen stays clickable and visible content can be unclickable.
- **Fix:** Project the four corners through the transform, as `compute_visual_bounds` does.
- **Resolution:** Hit-test clipping now uses the node's projected layout bounds; a scaled-node regression checks the resulting clip rectangle.

### [FIXED] No per-button gesture state: any `Up` ends a left drag, any button feeds the click burst
Tracker preserves the active button and separates secondary clicks; regressions:
`tracker_tests::a_foreign_button_release_does_not_end_the_active_drag` and
`tracker_tests::secondary_click_does_not_advance_the_primary_click_burst`.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/input/tracker.rs:239` (`feed`, `Up`), `:192` (`Down`)
- **What:** `held`, `capture`, `dragging`, `click_armed` and `clicks` are single scalars with no notion of *which* button.
- **Evidence:**
  ```rust
  PointerPhase::Up => {
      self.held = false;
      let was_dragging = self.dragging;
      self.dragging = false;
      self.capture = None;
  ```
- **Impact:** A middle/right release during a left drag clears the capture and ends the gesture; a middle-click paste increments `clicks`, so the next left click is treated as a double click.
- **Fix:** Record the owning button per gesture and ignore other buttons.

### [FIXED] Multi-click bursts are keyed by `Key`, so two keyless nodes share one burst
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/input/router.rs:364` (`handle_press`)
- **What:** "Pressing elsewhere resets the burst" compares `Option<Key>`, which is `Some(None)` for two different keyless nodes.
- **Evidence:**
  ```rust
  if self.last_press != Some(target_key.clone()) { self.tracker.reset_burst(); }
  ```
- **Impact:** Clicks on two different keyless runs merge into a double click, selecting a word in a run the user clicked once.
- **Fix:** Compare `NodeId` with a key fallback.
- **Resolution:** The router now compares both the optional stable key and generation-bearing `NodeId` when deciding whether consecutive clicks share a burst.

### [FIXED] Caret affinity is not cleared by a non-vertical key, and the painted caret ignores affinity
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/input/text_input.rs:136` (`record_affinity`), `crates/core/riode-elements/src/text/paint.rs:93` (`emit`)
- **What:** The doc says "every other key clears it", but the match arm returns without setting anything, and the leaf only resets affinity on an edit. Separately, the painted caret always resolves a wrap boundary `Downstream` while `caret_geometry` uses the stored affinity.
- **Evidence:**
  ```rust
  let affinity = match key.code {
      KeyCode::Up => CaretAffinity::Upstream,
      KeyCode::Down => CaretAffinity::Downstream,
      _ => return,
  };
  ```
- **Impact:** `Down` onto a wrap boundary then `Left` leaves `Upstream`, so the caret paints on the previous line's end — the exact "caret flips line" bug the enum exists to prevent — and paint and IME rect can disagree about which line the caret is on.
- **Fix:** Set `Downstream` for every other key, and pass the affinity into `emit`.
- **Resolution:** Non-vertical keys reset affinity to downstream, and text paint now passes the stored affinity to `caret_rect_at`, matching the caret-geometry query.

### [FIXED] `cut_focused` and `drop_drag_source` report failure as success and can lose text
Cut returns failure when deletion fails and publishes the clipboard only after
success; failed drag reinsertion undoes the lift before returning.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/input/text_input.rs:146` (`cut_focused`), `selection.rs:506` (`drop_drag_source`)
- **What:** `cut_focused` publishes the clipboard then ignores the delete's result and returns `true` (the doc promises the opposite ordering guarantee). `drop_drag_source` lifts the span, and if the re-insert paste fails it calls `keep_band` and returns `false` with `drag_source` already taken — the text is gone and nothing restores it.
- **Evidence:**
  ```rust
  self.clipboard = Some(cut.text);
  self.dispatch_paste(arena, "");
  true
  ```
- **Impact:** A cut that did not delete leaves the clipboard and the document disagreeing (a `primary+X` that copies instead of cutting), and a failed move silently destroys the user's text.
- **Fix:** Return the paste's result and set the clipboard only after it succeeded; on a failed re-insert, restore from `source.text` before returning false.

### [FIXED] Selection bookkeeping leaves stale bands painted
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/input/selection.rs:474` (`keep_band`), `:321` (`extend_active_selection`), `:174` (`press_selection`), `:631` (`span_slice`)
- **What:** Four related gaps: `keep_band` restores the band with an empty `prev_involved`, so the other runs of a multi-run selection keep their spans while `active_selection` no longer names them; a dead anchor drops the record (`active_selection = None`) without clearing spans; a press that cannot be caret-mapped calls `clear_active_selection_except` and then overwrites the record with `None`, orphaning the spans it deliberately left; and a non-boundary span slice becomes `""` via `unwrap_or("")` while the node is still pushed as a part, so a copy silently loses that run.
- **Evidence:**
  ```rust
  let involved = paint_cross_selection(arena, root, &active, &[]);
  ```
  ```rust
  (e > s).then(|| content.get(s..e).unwrap_or("").to_string())
  ```
- **Impact:** Highlighted text that nothing owns, permanently painted after a virtualised row under the drag anchor is destroyed; and a partial pasteboard with missing text.
- **Fix:** Pass the live `involved` list when restoring, call the full `clear_active_selection` in the dead-anchor and unmappable-press paths, and return `None` (or use `primitive.content_in_range`) instead of `""` for a failed slice.
- **Resolution:** Drag-band restoration now supplies the prior involved nodes, invalid anchors and unmappable presses clear the full tracked selection, and invalid UTF-8 byte ranges are omitted rather than copied as empty strings.

### [FIXED] `caret_for` maps the pointer by subtracting the origin instead of inverting the transform
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/input/selection.rs:963`
- **What:** The origin comes from the full accumulated transform but the pointer is converted by plain subtraction, which is only correct for a pure translation — while `hit_chain` uses the full transform.
- **Evidence:**
  ```rust
  let origin = arena.node_absolute_point(node);
  let local = Point::new(position.x - origin.x, position.y - origin.y);
  ```
- **Impact:** Under any ancestor scale or rotation, a click aims the caret at the wrong byte offset while hitting the right node.
- **Fix:** Transform the point by the inverse of `node_absolute_transform(node)`.
- **Resolution:** `caret_for` now maps screen coordinates through the inverse accumulated transform and declines the mapping when the transform is singular.

### `HandlerSet::key`'s documented containment does not exist, and `is_empty`'s hit-testing claim is false
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/input/handlers.rs:48` and `:57` against `router.rs:331` and `hit.rs:215`
- **What:** The key-slot doc promises "the first node with a key slot fires and the walk ends (contain — a scroller never chains keys to an outer scroller)", but `fire_key_chain` keeps walking to the parent unless the handler returns `Propagation::Stop`, which `on_key` never does. `is_empty`'s doc says "hit testing stops collecting a chain once it reaches a node with no handlers", while `hit::collect` pushes every node under the point to the root.
- **Evidence:**
  ```rust
  if propagation == Propagation::Stop { return true; }
  id = arena.parent(n);
  ```
- **Impact:** Every ancestor key handler also observes keys its descendant already handled, so nested scrollers both react (double scroll) and a parent shortcut fires on a child's key; and cost budgeting based on the `is_empty` claim is wrong.
- **Fix:** Stop at the first key slot as documented (or correct both docs and the `mod.rs` narrative to describe bubbling).

### [FIXED] `remember` keeps a re-filed key at its old queue position, so LRU eviction drops the newest span
- **Score:** Low
- **Location:** `crates/core/riode-core/src/input/selection_memory.rs:43`
- **What:** Re-filing updates the value in place and returns, leaving the entry at its original (oldest) slot, and the next overflow `pop_front`s it.
- **Evidence:**
  ```rust
  if let Some(existing) = slots.iter_mut().find(|(k, _)| *k == key) {
      existing.1 = span;
      return;
  }
  ```
- **Impact:** The span most likely to be revisited is evicted first — the opposite of the documented policy.
- **Fix:** Remove then `push_back` in the replace branch.
- **Resolution:** Re-filing now removes the prior entry before pushing the refreshed span to the back of the deque.

### [PARTIAL] Smaller input contract gaps
The tracker now separates button ownership and uses the corrected click-burst
timing, and empty hit bounds no longer claim the window origin
(`hit_tests::empty_visual_bounds_never_hit_the_window_origin`). Remaining
sub-findings in the original bundle are not all reconciled.
- **Score:** Low
- **Location:** `crates/core/riode-core/src/input/tracker.rs:330` (`button`), `:65` (`click_armed` doc), `:345` (`Moved` doc), `:207` (drag threshold), `router.rs:566` (`Ctrl+Insert`), `router.rs:442` (`deliver_to`), `router.rs:476` (`pointer_leave`), `event.rs:42` (`is_dragging`), `hit.rs:11` (`HitNode::bounds`), `hit.rs:59` (`contains_clipped`)
- **What:** `button()` hard-codes `Primary` and nothing calls it; `click_armed` is documented as cleared by "any movement" but is cleared only past the drag threshold; `TrackerChange::Moved` is documented "no button held" but is emitted while held; the drag threshold sums axis deltas (so a diagonal needs ~2.83 px rather than 4); `Ctrl+Insert` returns `false` after copying while every other consumed chord returns `true`; `deliver_to` falls back to `press_chain[0]` when the capture is not in the chain, delivering drag events to a node that never took the press; `pointer_leave` is handed the position the pointer left *to*; `is_dragging` returns `matches!(phase, Drag)` although its doc says "whether this event carries a held button"; `HitNode::bounds` is the AA-padded, clipped visual box while documented as "the node's box… which is what a gesture offset from" (and nothing reads it); and a fully clipped-out node has `bounds == ZERO`, which `contains` accepts at exactly (0,0) — making a scrolled-away child clickable at the window's top-left pixel.
- **Evidence:**
  ```rust
  pub fn button(&self) -> PointerButton { PointerButton::Primary }
  ```
  ```rust
  if !bounds.contains(point) { return false; }
  ```
- **Impact:** Wrong-button gestures, a phantom hit target at the window origin, drag callbacks delivered to the wrong node, and several contracts that mislead any caller who trusts them.
- **Fix:** Store the button per gesture; clear `click_armed` as documented; document `Moved` accurately; use `hypot` for the threshold; return `true` from the copy chord; return `false` when the capture is not in the press chain; keep the last inside-position for `pointer_leave`; rename or fix `is_dragging`; publish the unpadded box; treat a `ZERO`/empty bounds as a miss.

## riode-core — tree, scene and images

### [FIXED] Image assets slice with an unvalidated payload length
The runtime decoder validates checked length arithmetic, dimensions, and payload
bounds before slicing; see `scene/image.rs::tests::asset_decoder_rejects_out_of_bounds_and_wrong_sized_payloads`.
The maio artifact reader has corresponding checked-length validation.
- **Score:** Critical
- **Location:** `crates/core/riode-core/src/scene/image.rs:47` (`ImageSource::from_asset`), same bug at `crates/maio/maio-compiler/src/artifact.rs:152`
- **What:** Only `bytes.len() >= HEADER_SIZE` and the magic are checked; `payload_len` is then read from the file and used as a slice end, and the declared dimensions go to `from_rgba8`, which asserts `w*h*4 == len`.
- **Evidence:**
  ```rust
  let payload_len = u64::from_le_bytes(bytes[56..64].try_into().unwrap()) as usize;
  let pixels = bytes[HEADER_SIZE..HEADER_SIZE + payload_len].to_vec();
  ```
- **Impact:** A truncated or corrupt `.bin` asset (a torn write — the writer uses non-atomic `fs::write`) panics the shell with "range end index out of range" or "Image buffer size mismatch"; a garbage length also attempts a multi-GiB allocation. Loading an asset must never crash the app, and in the compiler the panic is *not* caught, so every later build of that workspace aborts until the file is deleted by hand.
- **Fix:** `let end = HEADER_SIZE.checked_add(payload_len).filter(|e| *e <= bytes.len())`, verify `payload_len == w*h*4`, fall back to the placeholder; write artifacts through a temp file + rename.

### [FIXED] `width * height * 4` overflows before the cast in the assertions and the placeholder
RGBA byte counts use checked wide arithmetic; regression:
`scene/image.rs::tests::rgba_size_calculation_does_not_wrap_at_u32`.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/scene/image.rs:22`, `:38`, `:70`
- **What:** The expected byte count is computed in `u32`, so large images wrap before `.max(0)`/`as usize`.
- **Evidence:**
  ```rust
  assert_eq!((width * height * 4) as usize, bytes.len(), "Image buffer size mismatch");
  ```
- **Impact:** Above `u32::MAX` bytes (a 40k×40k image) debug panics on the multiply and release wraps — accepting a wrongly-sized buffer (later out-of-bounds reads in the rasterizer) or allocating a quarter of the placeholder.
- **Fix:** Compute in `u64`/`usize` and compare against `bytes.len() as u64`.

### [FIXED] `node_absolute_transform` mutates through a pointer derived from `&self`
Absolute-transform memoization uses interior-mutability fields rather than a
mutable pointer cast.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/tree/arena.rs:426`
- **What:** A `&self` method casts the shared reference to `*mut Self` and writes the memo through it while the `&self` borrow is live for the whole function (it reads `self.tx_frame` in the same call).
- **Evidence:**
  ```rust
  let arena_ptr = self as *const Self as *mut Self;
  let slot = unsafe { (*arena_ptr).get_mut(node_id) };
  slot.abs_tx = tx;
  ```
- **Impact:** UB under Stacked/Tree Borrows, and an `&self` API that silently mutates — unsound for any caller holding a shared borrow (e.g. while reading geometry from a UI callback).
- **Fix:** Take `&mut self` (it is a write-through cache) or declare the two memo fields behind `Cell`/`UnsafeCell`.

### [FIXED] `component_owner` panics on a stale handle while every sibling accessor returns a default
The ancestor walk validates the starting id and every ancestor before access.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/tree/arena.rs:409`
- **What:** The ancestor walk calls `self.get(node)`, which asserts validity, without validating the starting id — unlike `node_absolute_transform`, `node_absolute_rect` and `publish_watched`, which all guard with `is_valid`.
- **Evidence:**
  ```rust
  let mut current = Some(id);
  while let Some(node) = current {
      let retained = self.get(node);
  ```
- **Impact:** A handle that outlived its node (the case `publish_watched`'s comment says must be survivable) panics with "Accessing dangling NodeId" instead of returning `None`.
- **Fix:** `if !self.is_valid(id) { return None; }` at entry and break on invalid ancestors.

### [FIXED] `RectSettle` glides all four components but its only consumer applies x/y
`RectSettle` now glides position only and updates width/height immediately, so
the latch tracks only the dimensions actually settled.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/scene/settle.rs:36` (`observe`), consumed at `crates/core/riode-core/src/tree/node.rs:48`
- **What:** The module settles x, y, width and height and the latch waits for the size glide to converge, yet the single call site takes only the origin delta; `is_settled`/`needs_settle` have no callers at all.
- **Evidence:**
  ```rust
  let paint = node_mut.rect_settle.observe(node_mut.resolved_rect);
  let dx = paint.x - node_mut.resolved_rect.x;
  ```
- **Impact:** The settled box is not the painted box: a node whose size is still gliding paints live while `displayed`/`latched` report another rect, and any consumer of `is_settled()` waits for a dimension that is never drawn.
- **Fix:** Apply the width/height too, or drop them from the settle state and its latch condition.

### [FIXED] `min_content` always probes in the width role, even for the block axis
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/tree/kind.rs:73`, `crates/core/riode-core/src/tree/leaf_adapter.rs:47`
- **What:** Both defaults hardcode `for_height: false` while parameterizing the *reported* component on `axis`.
- **Evidence:**
  ```rust
  for_height: false,
  ...
  if axis == Direction::Horizontal { size.width } else { size.height }
  ```
- **Impact:** For `Direction::Vertical` a wrapped paragraph is measured unwrapped and its height read as the block floor, so a flex column can overflow or over-shrink.
- **Fix:** `for_height: axis == Direction::Vertical`.
- **Resolution:** Both primitive and leaf-adapter defaults now set the measurement role from the requested axis.

### [FIXED] Dirty marks made during a commit are a frame late
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/tree/invalidation.rs:21` with `runtime/scheduler.rs:96` and `:135`
- **What:** `commit_frame` drains `dirty_outbox` once, *before* `check_constraint_change` runs; that function then calls `mark_dirty`, which pushes into the now-empty outbox for the next commit.
- **Evidence:**
  ```rust
  for (node, flags) in std::mem::take(&mut self.arena.dirty_outbox) { self.dirty_nodes_this_frame.push(node); }
  ...
  self.arena.mark_dirty(self.root, DirtyFlags::LAYOUT | DirtyFlags::MEASURE);
  ```
- **Impact:** Every viewport-constraint change re-marks the root for the *following* frame, so a resize costs a second full layout pass and repaints an unchanged frame.
- **Fix:** Drain the outbox again at the end of `commit_frame`.
- **Resolution:** Constraint-change invalidation now adds the root directly to the current frame's dirty set and is included in `frame_flags`.

### [PARTIAL] Scene cache identity and tile bounds
Confirmed fixed sub-findings: `GlyphRun::is_empty` now uses glyph count;
`FontRef` conversion preserves the shared `Arc`; tile-span width/height
arithmetic uses wide saturating math; and far tile-edge calculations saturate.
The remaining sub-findings in this grouped entry are still open for individual
reconciliation (including tile-mask caps, hairline spans, static image storage,
shape corners/outsets, removal allocation, and documentation accuracy).
- **Score:** Low
- **Location:** `crates/core/riode-core/src/scene/glyph.rs:97` and `:126`, `tiles.rs:120` (`TileMask::insert`), `tiles.rs:67` (`tiles`), `tiles.rs:48`, `image.rs:38`, `snap.rs:22`, `node.rs:257` (`geo`), `arena.rs:171`, `scene/mod.rs:22`
- **What:** `From<&FontData> for FontRef` allocates a fresh `Arc<FontData>` per call, defeating the documented allocation-identity hashing (so glyph/chunk caches never match across runs of one font); `GlyphRun::is_empty` tests the line list while `len()` sums glyphs, so a zero-glyph run is "not empty" and forces re-encode; `TileMask::insert` has no cap unlike the chunk index's `MAX_TILES_PER_CHUNK`, so one large damage rect degenerates into millions of hash inserts; `TileSpan::tiles` computes `x1 - x0 + 1` in `i32` (overflow panics in debug, wraps small in release so `iter()` then enumerates up to 2³² tiles); `Tile::span` rejects rects through `is_empty`, which is a `0.1` *threshold*, so a hairline damage strip marks no tile at all; `from_static_rgba8` copies its "static" bytes (and gives each instance a distinct `Arc` identity); `quantize_nths` can overflow the integer base at saturated positions; `LayoutNode::geo` always passes `[0.0; 4]` corners, so paint outsets are computed against a square while `sampling_insets` resolves the real shape; `remove_with` documents "teardown allocates nothing" but allocates a `Vec` per removal; and the `scene` module's showcase `Primitive` snippet shows signatures the trait no longer has.
- **Evidence:**
  ```rust
  impl From<&FontData> for FontRef {
      fn from(data: &FontData) -> Self {
          Self { data: Arc::new(data.clone()), coords: Arc::from([]) }
      }
  }
  ```
  ```rust
  let width = (self.x1 - self.x0 + 1).max(0) as u32;
  ```
- **Impact:** Per-run font re-registration and permanent chunk-cache misses; hairline repaints that never happen; multi-hundred-millisecond stalls from an uncapped tile mask; a group failing to compile because a doc-following implementor cannot; and a rounded node's shadow/stroke extent under-computed on every frame.
- **Fix:** Convert from `Arc<FontData>`; make `is_empty` `len() == 0`; cap `TileMask` (or add a coarse entry); compute spans in `i64`; use a true emptiness test in `Tile::span`; store static pixels without copying; clamp/saturate `quantize_nths`; resolve corners from the style's shape; correct the doc claims.

## riode-core — runtime, reactive extras, foundation and the app runner

### [FIXED] Global input observers run inside a live `borrow_mut`, so any observer that touches a signal panics
Observer actions are cloned under the runtime borrow and invoked after it ends.
- **Score:** High
- **Location:** `crates/core/riode-core/src/runtime/pointer_input.rs:113` (`PointerInput::dispatch`), `runtime/engine.rs:1104` (queued events)
- **What:** `notify_observers` is called through `runtime.borrow_mut()` and invokes `(observer.action)(event)` inside that mutable borrow, while `GlobalObserver::action` is a public `Rc<dyn Fn(&ObsEvent)>` documented only as "observes input".
- **Evidence:**
  ```rust
  scheduler.runtime.borrow_mut()
      .notify_observers(&crate::input::event::ObsEvent::Pointer(event));
  ```
- **Impact:** The documented example `use_observer(|o| o.on_down(|| page.next()))` panics with `BorrowMutError` on the very first pointer event — any observer that reads or writes a signal kills the frame thread.
- **Fix:** Clone the matching actions out under the borrow, release it, then run them (the discipline `post_layout_snapshot` already uses).

### [FIXED] `selection_caret_rect` dereferences a stale focus id before validating it
- **Score:** High
- **Location:** `crates/core/riode-core/src/runtime/engine.rs:996`
- **What:** The `focused()` fallback branch calls `arena.get(node)` three lines *before* the `!arena.is_valid(node)` guard, and `TreeArena::get` asserts validity.
- **Evidence:**
  ```rust
  None => {
      let node = self.pointer.router().focused()?;
      let span = arena.get(node).kind.primitive()?.selected_span(&arena.get(node).state)?;
  ```
- **Impact:** Panic ("Accessing dangling NodeId") as soon as the focused content node is removed — a client polling `selection_caret_rect()` during or after a drag crashes the frame. `focused_content()` right below does it correctly, showing the guard was meant to run first.
- **Fix:** Move the `is_valid` check above the `match`.
- **Resolution:** The focused fallback validates the node before reading its kind or state.

### [FIXED] A presence-step purge can purge a child of a parent it just purged
The purge loop revalidates each id because an earlier parent purge may remove
the subtree.
- **Score:** High
- **Location:** `crates/core/riode-core/src/runtime/presence_step.rs:39`
- **What:** `settled` collects every leaver whose run completed and purges them in list order with no validity re-check, but `purge_node` removes whole subtrees.
- **Evidence:**
  ```rust
  for id in settled {
      purge_node(&scheduler.runtime, &mut scheduler.arena, &mut scheduler.router, id);
  }
  ```
- **Impact:** A row and one of its children exiting with the same duration land on the same frame; if the parent is first, the child's slot is gone and the next `purge_node` panics on a dangling id.
- **Fix:** Re-check `is_valid` inside the loop, or purge deepest-first.

### [FIXED] Handlers can panic out of `frame()`, killing the app, despite the documented one-frame resilience
- **Score:** High
- **Location:** `crates/core/riode-core/src/runtime/engine.rs:613` (`frame`), `:654` (`pump_input_and_damage`)
- **What:** Only `run_passes` is inside `catch_unwind`; clock tick, presence step, event dispatch and `pump_tasks` run outside it, yet the field's contract promises "a buggy handler drops one frame, never the app".
- **Evidence:**
  ```rust
  self.pump_input_and_damage();
  let (stats, diagnostics) = self.run_passes(&context);
  ```
- **Impact:** A panicking pointer/key/paste handler (or the presence purge above) unwinds through `frame()` into the platform event loop and aborts the process.
- **Fix:** Give dispatch its own boundary that records `last_frame_error` and schedules a full repaint.
- **Resolution:** Clock/presence/input/task pumping now has an unwind boundary parallel to the pass boundary; a failure is reported and schedules a full-window repaint for recovery.

### [FIXED] `has_active_motion` ignores presence runs, so idle pacing freezes exits mid-fade
Engine motion activity includes active presence transitions, keeping the frame
loop awake while they advance.
- **Score:** High
- **Location:** `crates/core/riode-core/src/runtime/engine.rs:1225`
- **What:** It reports only `has_active_tickers()`, but leavers/enterers are advanced by `run_presence_step` and register no ticker.
- **Evidence:**
  ```rust
  pub fn has_active_motion(&self) -> bool { self.scheduler.runtime.borrow().has_active_tickers() }
  ```
- **Impact:** An exit animation with nothing else animating leaves `redraw_pending` false, so the loop waits up to 500 ms and the fade advances in half-second jumps — the "frozen mid-nudge" case `compute_idle` exists to avoid. (FLIP had to bolt on a keepalive ticker for the same reason.)
- **Fix:** Also return true when `arena.leavers`/`enterers` are non-empty.

### [FIXED] A pending one-shot timer reports itself inactive, so idle pacing makes timers fire late
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/reactive/hooks.rs:600` (`Timer::is_active`)
- **What:** `is_active()` returns `self.repeating`, so a non-repeating timer is "inactive" from registration even though it has not fired.
- **Evidence:**
  ```rust
  fn is_active(&self) -> bool { self.repeating }
  ```
- **Impact:** In an idle window `redraw_pending` is false, the loop parks for up to 500 ms, and `use_timeout(0.1, ..)` fires up to ~500 ms late; a chain of timeouts scheduled from an idle app crawls.
- **Fix:** `self.repeating || self.elapsed < self.period`.
- **Resolution:** `Timer::is_active` now remains true until a one-shot timer reaches its period.

### A panicking task leaves `AsyncValue` on `Loading` forever and leaks its applier
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/reactive/task.rs:110`, `task/pool.rs:30`
- **What:** The worker swallows a panicking `work()` (`drop(catch_unwind(..))`), so no `TaskResult` is sent; the entry stays in `task_appliers` and `AsyncValue::Failed` is never constructed anywhere in the workspace.
- **Evidence:**
  ```rust
  Ok(job) => { drop(catch_unwind(AssertUnwindSafe(job))); }
  ```
- **Impact:** A failing fetch/parse leaves the view loading with no error, forever, and each failure grows `task_appliers` for the runtime's life; the documented `Failed(error)` arm is unreachable.
- **Fix:** Send a failure envelope on panic and remove the applier.

### [FIXED] `Ctx::resolve` reads the arena through a raw pointer while a live `&mut` into it is outstanding
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/reactive/context.rs:187` (`resolve`), `:344` (`enter_node`), call site `runtime/scheduler.rs` (`apply_node_binding`)
- **What:** `enter_node(id, &self.arena)` stores `arena as *const TreeArena`; the caller then takes `self.arena.get_mut(node)` and evaluates binding closures, which is exactly where a `Prop::Context` read calls `unsafe { &*arena }`.
- **Evidence:**
  ```rust
  let _eval_node = crate::reactive::context::enter_node(node, &self.arena);
  let n = self.arena.get_mut(node);
  let layout_changed = bindings.update_layout(&mut n.style);
  ```
- **Impact:** Aliased shared/mutable references to the same node on a normal path — undefined behaviour that can miscompile under optimization.
- **Fix:** Pass the `&TreeArena` explicitly into evaluation instead of through a thread-local raw pointer.
- **Resolution:** `enter_node` now snapshots the ancestor provider readers before mutable evaluation begins; `Ctx::resolve` reads that owned snapshot and no longer dereferences a raw arena pointer. Regression coverage mutates the arena while the context guard is active.

### [FIXED] Post-layout drain never defers: it spins to its pass cap every frame
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/runtime/scheduler.rs:363` (`drain_paint_after_layout`)
- **What:** Deferred subscribers are re-queued into the same `dirty_subscribers` set the loop drains next iteration, so the loop can never converge; it always runs `MAX_DRAIN_PASSES` (8) and re-queues again.
- **Evidence:**
  ```rust
  if !deferred.is_empty() { self.runtime.borrow_mut().requeue_dirty_subscribers(deferred); }
  ```
- **Impact:** One non-paint subscriber makes every frame burn 8 drain passes with their allocations and `router.lookup` calls, forever, and the promised "next frame" deferral never happens.
- **Fix:** Accumulate `deferred` locally and requeue once after the loop.
- **Resolution:** Deferred subscribers, including work left at the pass cap, are accumulated and requeued only after the drain loop exits.

### [FIXED] `execute_layout` reports "laid out" when it laid out nothing, and `FrameTimings::reactivity` contains the layout pass
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/runtime/scheduler.rs:474` (`execute_layout`), `runtime/frame.rs:294` (`run_frame_passes`)
- **What:** `execute_layout` returns `true` unconditionally after the boundary loop (even when every entry was skipped as invalid), and `t_react0` is taken before `advance_clock` with `t_react` read after `commit_frame`/publish/post-layout, so `reactivity` covers the whole layout pass while `layout` reports the same span again.
- **Evidence:**
  ```rust
  }
  true
  }
  ```
- **Impact:** `stats.laid_out`, `LayoutDiagnostics.laid_out` and the `DamageOptions { laid_out }` handed to `DamagePlan::compute` are all wrong for that frame (which then skips the paint-only fast path and defeats the idle skip), and frame profiles attribute all layout cost to reactivity and double-count it.
- **Fix:** Track a real `did_layout` flag, and stop `t_react` before `commit_frame`.
- **Resolution:** Boundary execution tracks whether any valid boundary was submitted, and the reactivity duration is captured immediately before `commit_frame`.

### [FIXED] `step_animation` is a no-op unless the clock is already frozen
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/runtime/engine.rs:1180` (`step_animation`) with `anim/clock.rs` (`animation_steps` sets `step_requests = 0` on the running path)
- **What:** The doc promises "exactly one animation quantum … whatever the time scale", but a request made while `scale > 0.0` is cleared without being spent.
- **Evidence:**
  ```rust
  /// Asks for exactly one animation quantum to run on the next frame, whatever the time scale.
  pub fn step_animation(&mut self) { self.scheduler.clock.request_step(); }
  ```
- **Impact:** A stepping debugger or slow-motion host sees nothing happen and `animation_step_pending()` go false with no quantum delivered.
- **Fix:** Spend the request on the running path too, or correct the doc.
- **Resolution:** Running clocks now spend one requested quantum in addition to the elapsed-time quanta (subject to the per-frame cap); regression coverage verifies a zero-delta running frame still advances one step.

### Frame-level accounting and diagnostics gaps
- **Score:** Low
- **Location:** `crates/core/riode-core/src/runtime/frame.rs:348` (paint flags), `:195` (`compute_idle`), `:15` (`advance_clock` instrumentation), `:149` (`damage_pass`), `engine.rs:476` (`set_root_at` push), `engine.rs:1134` (`render_rect` doc), `engine.rs:502` (`drain_hot_reload`), `callback_budget.rs:8`, `diagnostics.rs:199`
- **What:** The post-layout drain's `paint_flags`/`paint_passes` are discarded (`let _ = paint_flags`; `commit_frame` hardcodes `paint_passes: 0`), so `FrameStats` and `InvalidationDiagnostics` disagree. `frame_counter > 0` never guards anything because `frame()` increments it first. `#[tracing::instrument(name = "Engine::frame")]` plus the `run_frame_passes` doc block sit on `advance_clock`, so every profiled frame has a mis-sized `Engine::frame` span. `damage_pass` bumps `tx_frame` unconditionally although `commit_frame`'s comment defends *not* bumping so the abs-tx memo survives static frames — so the documented cross-frame reuse never happens. `set_root_at` pushes the parent into `dirty_nodes_this_frame`, which `commit_frame` clears first (a dead write; only `replace_child`'s own mark keeps it working). `render_rect` is documented as differing from `rect` while motion animates, but delegates to `flow_rect` and its own doc says they are identical. A hot-reload "no root factory installed" failure is recorded in stats but never staged into `last_frame_error`, so the HUD never shows it. `RIODE_CALLBACK_BUDGET_MS=nan` silently disables the watchdog. `EngineDiagnostics`'s header describes a cache gauge it is not.
- **Evidence:**
  ```rust
  let (paint_flags, paint_passes) = scheduler.drain_paint_after_layout();
  let _ = paint_flags;
  ```
  ```rust
  #[tracing::instrument(name = "Engine::frame", skip_all)]
  fn advance_clock(scheduler: &mut FrameScheduler) -> f32 {
  ```
- **Impact:** Wrong published invalidation flags and a hard-coded `paint_passes: 0`; a dead idle guard; unusable frame profiles; per-frame cache invalidation defeating the memo; and several contracts a reader cannot trust.
- **Fix:** Publish `paint_flags`/`paint_passes`; pass a real "first frame" flag; move the span to `run_frame_passes`; bump `tx_frame` only when geometry actually changed (or delete the claim); replace the push with `mark_dirty`; correct the `render_rect`/`diagnostics` docs; stage the hot-reload error; validate the budget env value.

### Foundation: `Geo::aspect` is inverted, `LayerPaint::ptr_eq` ignores two fields, `Needs::bits` loses `sharp`
- **Score:** High
- **Location:** `crates/core/riode-core/src/foundation/geo.rs:66` (`aspect`), `layer_paint.rs:189` (`ptr_eq`), `pass.rs:54` (`bits`)
- **What:** Three identity/math defects. `aspect()` documents width/height but computes `size[1] / size[0]` (height/width). `ptr_eq` is documented as "identity of every phase chain, for cross-frame cache keys" but omits `resolution` and `boundary`, so a node that changes supersampling or clip-to-boundary compares "identical to last frame" and keeps serving a stale rasterised layer — and it disagrees with the derived `PartialEq`. `Needs::bits` encodes `content`, `isolate` and `backdrop.is_some()` but not `Backdrop::sharp`, and it is the composition cache key in `material_pipeline.rs:33`.
- **Evidence:**
  ```rust
  /// Aspect ratio (width / height), clamped away from 0.
  pub fn aspect(&self) -> f32 { self.size[1].max(1e-6) / self.size[0].max(1e-6) }
  ```
  ```rust
  (self.content as u8) | ((self.isolate as u8) << 1) | ((self.backdrop.is_some() as u8) << 2)
  ```
- **Impact:** Every aspect-corrected material closure (blurs, non-stretching fills, squircle exponents) corrects the wrong axis, doubly wrong; a resolution or boundary change never takes effect until some chain changes; and a sharp-capture pass can receive the other variant's composition — the exact class of bug the file's own comment records as having shipped once ("five tiles of one lab drew one tile's cut").
- **Fix:** `size[0] / size[1]`; add `resolution.to_bits()` and `boundary` to `ptr_eq`; add the sharp flag as bit 3.

### App runner: buttons, surface size, and unguarded modules
- **Score:** High
- **Location:** `crates/core/riode-core/src/app/runner/pointer.rs:170` (`on_mouse_input`), `:149` (`on_cursor_moved`), `frame_flow.rs:138` (`present_frame`), `mod.rs:42` (module gates)
- **What:** Four defects. Any button other than `MouseButton::Left` returns `false` before queueing, so right/middle presses and releases never reach the engine (no context menu, no middle-click paste) and `held` only ever tracks the left button. `on_cursor_moved` returns a hardcoded `true`, so every motion over empty background requests a full frame, contradicting `dispatch`'s doc ("a hover with no view under it deliberately does not"). `present_frame` fills `SurfaceRequest::width/height` — documented "in physical pixels" — from `engine.logical_size()`. And `use text_input::…`/`use pointer::…`/`use window_input::…` are unconditional while those modules are `#[cfg(feature = "desktop")]`, so the documented `--no-default-features` headless profile does not compile.
- **Evidence:**
  ```rust
  if button != MouseButton::Left { return false; }
  ```
  ```rust
  let (lw, lh) = engine.logical_size();
  ```
- **Impact:** No secondary/middle button interaction at all; a full layout+damage+compile+present per motion event on an idle app (the power guarantee `dispatch` documents is not upheld); a backend that sizes buffers from `SurfaceRequest` produces half-size output at DPR 2 (today only the frame trace is wrong); and the embedded profile fails to build.
- **Fix:** Map the three buttons through and gate only genuinely unsupported ones; return the engine's "hover changed" flag; pass physical size; add `#[cfg(feature = "desktop")]` to the three imports.

### Compile pipeline: `InheritedClip` drops its axes, off-viewport chunks recompile, `damage` is unused
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/pipeline/compile/stacking.rs:44` (`clips_imposed_by`), `context.rs:41` (`resolve_replay`), `context.rs:1` (header)
- **What:** `clips_imposed_by` claims to "mirror `enter_node_frame` exactly" but pushes a bare `InheritedClip { rect }` where `enter_node_frame` pushes `PushClip { rect, axes }`, so a one-axis clip becomes a two-axis clip at every chunk boundary (and re-asserts the tight `resolved_rect` rather than the outset-grown `layer.extent`). `resolve_replay` filters a *clean, cacheable* replay out when it is off-viewport, and `None` makes the caller compile the subtree from scratch — so culling is the expensive path. And `compile_stacking_context` threads `damage` through every recursive call while never reading it (the `clippy::only_used_in_recursion` allow is the tell), although the file header advertises "cached chunk culling against damage".
- **Evidence:**
  ```rust
  .filter(|replay| replay.bounds.overlaps(&viewport))
  ```
  ```rust
  clips.push(InheritedClip { rect: ResolvedRect::new(abs_origin.x, abs_origin.y, painted.width, painted.height) });
  ```
- **Impact:** A `clip_x` strip's shadow is cut at every chunk boundary (the whole point of `ClipAxes`); any settled subtree scrolled out of view re-emits every command, text run and layer clone per frame, so steady-state cost grows with document size instead of visible size; and partial repaint does the same compile work as a full one.
- **Fix:** Carry the axes (and the ancestor extent) in `InheritedClip`; separate the replay decision from the cull so an off-viewport replay is pushed as nothing but counted as cached; either use `damage` or drop it and correct the header.

### Damage: subpixel slivers are dropped before they can be clamped to a tile
- **Score:** Low
- **Location:** `crates/core/riode-core/src/foundation/geometry.rs:56` (`is_empty`) as relied on by `DamageRegion::push` (`:341`) and `render/damage.rs:72` (`damage_tiles`)
- **What:** `is_empty()` is a `0.1` *threshold*, so a 0.05 px strip is refused by `DamageRegion::push` before `damage_tiles` can floor/ceil it up to the one tile it occupies — while `snapped_to_texels` and its own test assert the opposite rule for the capture path.
- **Evidence:**
  ```rust
  pub fn is_empty(&self) -> bool { self.width < 0.1 || self.height < 0.1 }
  ...
  if rect.is_empty() { return; }
  ```
- **Impact:** A hairline repaint (a sub-pixel caret, a one-device-pixel divider at 4×, a 0.05-wide exposed strip at 5 % zoom) never reaches the compositor, so stale pixels stay on screen.
- **Fix:** Accept any positive-area rect here and let the tile floor/ceil decide; keep the threshold for the overlap heuristics only.

## riode-core / riode-shared — hot reload

### [FIXED] `on_idle` consumes and discards the `LibraryReady` transition, so a finished build is never installed
`on_idle` latches the supervisor event for the update path to consume.
- **Score:** Critical
- **Location:** `crates/core/riode-core/src/hot_reload/component.rs:83` (`ComponentReloadExtension::on_idle`)
- **What:** `poll()` is a consuming state machine: `poll_active_build` calls `loader.refresh()` (which loads the new library and records its mtime) and returns `LibraryReady`. `on_idle` throws that event away with `matches!`; the subsequent `on_update` → `poll()` re-enters `refresh()`, which returns `false` because mtime and len already match, and returns `Idle`. `apply_library_swap` is never called for that generation.
- **Evidence:**
  ```rust
  fn on_idle(&mut self) -> bool {
      matches!(
          self.supervisor.poll(),
          SupervisorEvent::LibraryReady | SupervisorEvent::Building | SupervisorEvent::BuildSettled
      )
  }
  ```
- **Impact:** Whenever a build finishes while the loop is idle (the `AboutToWait` path — the hidden-window boot build, or after any pause in input) the reloaded UI is silently never swapped in, and `pending_chrome` is never set, so the boot window can stay hidden. Only an unrelated edit later recovers it.
- **Fix:** One owner of the state machine: latch the event in `on_idle` (`self.pending_event = Some(ev)`) for `on_update` to consume, or make `poll()` resume from stored state so `refresh()` cannot swallow an undelivered `LibraryReady`.

### [FIXED] `blocking_build` pipes cargo's stderr and never reads it — empty diagnostics and a startup deadlock
Blocking builds now use the logged-process helper, which redirects/drains stderr.
- **Score:** High
- **Location:** `crates/core/riode-core/src/hot_reload/builder/cargo.rs:147` (`blocking_build`)
- **What:** The log file is created (and truncated) empty, the child's stderr goes to `Stdio::piped()`, and nothing drains the pipe before `child.wait()`. On failure `read_tail(log_path, 20)` reads the always-empty file.
- **Evidence:**
  ```rust
  let _log_file = std::fs::File::create(log_path).map_err(|e| vec![e.to_string()])?;
  ... .stderr(Stdio::piped()).spawn()...
  let status = child.wait()...;
  ... Err(read_tail(log_path, 20))
  ```
- **Impact:** Any verbose failing boot build blocks the child on a full pipe while the parent blocks in `wait()` — the shell hangs at startup with no output; when it does return, the diagnostics are blank. `BlazeRunner::blocking_build` in the same crate does it correctly (`.stderr(file)` + `.status()`), which is what makes this a defect.
- **Fix:** Pass the opened file as stderr, or drain the pipe into it from a reader thread.

### Retired dylibs are never released: one `dlopen` per generation stays mapped for the session
- **Score:** High
- **Location:** `crates/core/riode-core/src/hot_reload/dylib.rs:73` (`refresh`)
- **What:** Every reload pushes the previous `Library` into `retired`, which only `retired_count()` reads; `Drop` only removes the staging directory.
- **Evidence:**
  ```rust
  if let Some(old) = self.lib.replace(lib) {
      self.retired.push(old);
  }
  ```
- **Impact:** A long dev session accumulates every generation of a multi-MB UI library, plus the statics each generation's copy of `riode-core` owns — a leak, not just pressure, and the only thing keeping stale function pointers mapped.
- **Fix:** Bound the retained generations (keep the current plus one) and document the safety argument.

### [FIXED] The build process handle never kills or reaps its child
`SubprocessHandle::drop` kills and waits for an unfinished child.
- **Score:** High
- **Location:** `crates/core/riode-core/src/hot_reload/builder/process.rs:9` (`SubprocessHandle`)
- **What:** `SubprocessHandle` has no `Drop`, and `BuildProcess::cancel` has no caller anywhere in the workspace.
- **Evidence:**
  ```rust
  pub struct SubprocessHandle { child: Child }
  ```
- **Impact:** Dropping the handle (a `DevSupervisor` dropped mid-build, a `poll_status` error) leaves `cargo` running unsupervised and unreaped; two overlapping compilations on the same target directory can then corrupt the artifact the next session loads.
- **Fix:** `Drop` that kills and waits; call `cancel()` from `DevSupervisor`'s `Drop`.

### [FIXED] A failed spawn retries every frame, and a failed spawn after the debounce discards the pending edit
- **Score:** High
- **Location:** `crates/core/riode-core/src/hot_reload/supervisor.rs:131` (`poll`, initial build), `:142` (`poll`, debounced build)
- **What:** When `spawn_build` fails the code restores `initial_build_pending = true` and returns `Idle`, so the next `poll()` (next frame, from both `on_idle` and `on_update`) tries again forever; and on the debounced path `last_change_time` is cleared *before* spawning, so a spawn failure never re-arms the debounce.
- **Evidence:**
  ```rust
  self.spawn_build("initial hot-reload preparation");
  if self.active_build.is_some() { return SupervisorEvent::Building; }
  self.initial_build_pending = true;
  return SupervisorEvent::Idle;
  ```
- **Impact:** A missing `cargo` (or an unwritable log path) becomes a spawn attempt plus an `error!` plus a console line *per frame* — thousands of terminal lines a second and a pegged CPU instead of one reported failure. On the debounced path a transient `EMFILE` silently drops the user's edit.
- **Fix:** Record the failure (`has_failure`) and gate retries on a backoff/next watcher event; only clear `last_change_time` once a process actually started.
- **Resolution:** Spawn failure now latches `has_failure`, retaining pending sources and suppressing both debounce and freshness retries until a new explicit rebuild or watcher event clears the failure.

### [FIXED] Staging directory is process-global and `Drop` deletes it unconditionally
Each reloader now receives a process-unique staging directory.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/hot_reload/dylib.rs:20` (`new`), `:117` (`Drop`)
- **What:** The staging path is `riode-hot-{pid}` with no per-instance discriminator, and the destination name derives from a per-instance generation counter that also starts at 0.
- **Evidence:**
  ```rust
  let staging_dir = std::env::temp_dir().join(format!("riode-hot-{}", std::process::id()));
  ...
  impl Drop for DylibReloader { fn drop(&mut self) { drop(std::fs::remove_dir_all(&self.staging_dir)); } }
  ```
- **Impact:** A second live reloader (the boot path creates a throwaway one to read window chrome) writes the same `libhot_0.so`, and dropping either removes the shared directory — the supervisor's next copy fails forever and hot reload dies silently for the session.
- **Fix:** Unique per-instance directory; remove only files the instance created.

### [PARTIAL] Source-set and freshness resolution assume the process CWD is the workspace root
Freshness now treats a missing loaded library as stale and ignores symlinked
directories/files during recursive scans. Depinfo paths are now workspace-rooted,
missing source tokens are retained, and depinfo read failures are logged and clear
the stale source set. Missing-path watcher registration/retry remains open.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/hot_reload/supervisor.rs:315` (`refresh_source_set`), `freshness.rs:14` (`decide_freshness`), `:39` (`walk`), `depinfo.rs:21` (`parse_depinfo`)
- **What:** Cargo is spawned with `current_dir(workspace_root)`, so `.d` paths are relative to it; those paths are fed to `watcher.watch` and `fs::metadata` resolved against the *process* CWD. `parse_depinfo` also drops any token that does not exist at parse time, and the assignment sits inside `if let Ok(contents)` so a read failure keeps a stale set. `decide_freshness` requires `loaded.is_some()` to report `Build`, so the "sources newer than image" fallback is dead exactly when no image is loaded — while still advancing the baseline past the change. `walk` follows symlinked directories with no cycle guard (stack overflow on the UI thread).
- **Evidence:**
  ```rust
  let stale = loaded.is_some_and(|l| max_src > l);
  ```
  ```rust
  if path.exists() && !files.contains(&path) { files.push(path); }
  ```
- **Impact:** Launching from anywhere but the workspace root (a `.desktop` entry, an editor's run button) silently degrades to "any file under the root triggers", re-enabling the build loop the code documents as avoided; a missing dylib never triggers the recovery build; and a symlink loop aborts the shell.
- **Fix:** Join parsed paths with the runner's workspace root; log depinfo read failures; treat `loaded == None` as stale; skip symlinks in `walk`.
- **Resolution:** `decide_freshness` now requests a build when no library has loaded; recursive mtime scans do not follow symlinks; depinfo paths resolve against the runner's workspace root without existence filtering; and read failures log and clear the source set. Tests cover missing-library freshness and relative/absolute depinfo paths.

### [PARTIAL] Watcher, debounce and telemetry leaks in the reload loop
The watcher now retries registrations for missing paths, reaps removed watched
paths, and reports remove events as build triggers. Debounce trailing-edge
behavior, telemetry/registry retention, and console lock/order defects remain open.
- **Score:** Medium
- **Location:** `crates/core/riode-core/src/hot_reload/watcher.rs:43` (`watch`), `:63` (`poll_changed`), `orchestrator.rs:118` (`drain_watcher`), `orchestrator.rs:113` (`drain_build_notes`), `telemetry.rs:45` (`record_build_failure`), `:42` (`record_reload`), `supervisor.rs:91` (`request_rebuild`), `console.rs:492` (`build_failed`), `console.rs:468` (`compact_diagnostics`), `component.rs:64` (`apply_library_swap`), `contract.rs:46` (`resolve`), `abi.rs:39` (`component_abi_fingerprint`)
- **What:** Nine smaller defects in the same subsystem: `watched` was never pruned and missing paths were never retried; `poll_changed` ignored `Remove`; the debounce *drops* a trailing event instead of deferring it (a second save inside 150 ms is never reloaded) and `last_trigger` is never pruned (unbounded `HashMap<PathBuf, Instant>`); `BuildNote::instance` is discarded and `file_to_instances` is keyed by a crate-relative `file!()` path, so reverse lookups from watcher paths never match and the registry grows forever; `supervisor_state` is latched to `Failed` (the only writer only ever sets `Failed`); `reloaded_log` grows unbounded; `request_rebuild` computes `Instant::now() - DEBOUNCE_INTERVAL`, which underflows if the monotonic clock is younger than 150 ms (early boot); `build_failed` takes the stderr lock *then* the spinner mutex — the opposite order to every other console entry point, a latent ABBA deadlock; `build_failed` parses warnings and then filters them away while sorting an all-`Error` vector by severity; `apply_library_swap` installs a factory that `expect`s a non-empty cell and silently accepts a dylib missing the optional chrome symbols; `contract::resolve` reports `NotLoaded` as `MissingSentinel`; and `component_abi_fingerprint` folds only size, alignment and the toolchain string, so a field reorder that preserves layout passes the handshake it claims to make machine-checkable.
- **Evidence:**
  ```rust
  if now.duration_since(*last) < self.debounce { continue; }   // dropped, not deferred
  ```
  ```rust
  self.last_change_time = Some(Instant::now() - DEBOUNCE_INTERVAL);
  ```
  ```rust
  let mut stderr = io::stderr().lock();
  let diagnostic_rows = render_error_diagnostics(&mut stderr, &diagnostics, compact_errors);
  let mut state = spinner_state().lock()...
  ```
- **Impact:** Missed edits (the common "save twice quickly" case), a wedged dev session from the lock inversion, an ABI check that cannot detect the field-pair swaps it exists to catch, and several unbounded maps in a process designed to run for days.
- **Fix:** Per item: diff-and-unwatch the desired set and retry failures; accept `Remove`; defer trailing debounces and prune `last_trigger`; keep absolute file keys and prune unmounted identities; set `supervisor_state` from the supervisor on every transition; bound `reloaded_log`; use `checked_sub`; take the state lock before stderr; keep warnings; tolerate a missing cell and `InterfaceExists`-style repeated setup; wrap a non-empty table cell.

## riode-elements — primitives, groups and attribute plumbing

### Static `x=`/`y=` on `<g>` is silently dropped
- **Score:** High
- **Location:** `crates/elements/riode-elements/src/group/mod.rs:943`
- **What:** The group binding answers `x`/`y` by writing into a `pending` transform buffer, but the settled branch never converts that into the `translate` it hands to the style; `transform`/`offset` are honoured, the raw `x`/`y` pair is not.
- **Evidence:**
  ```rust
  if let Some(v) = attrs.get("x") { pending.push_str(&format!("translate({v}, 0)) ")); }
  ```
- **Impact:** `<g x="40" y="20">` — the documented way to nudge a group — renders at the origin with no diagnostic. Layout tests that assert group offsets pass only when written as `transform="translate(…)"`.
- **Fix:** Fold `x`/`y` into the group's translate (or reject them with a lint error).

### `gap_x`/`gap_y` are mapped to main/cross instead of horizontal/vertical
- **Score:** High
- **Location:** `crates/elements/riode-elements/src/group/shorthands.rs:289`
- **What:** `gap_x` is assigned to `main_gap` and `gap_y` to `cross_gap` regardless of `direction`.
- **Evidence:**
  ```rust
  style.gap = Gap::new(gap_x.unwrap_or(gap), gap_y.unwrap_or(gap));
  ```
  (where `Gap::main`/`cross` are swapped for `Direction::Vertical` downstream)
- **Impact:** In a `flex-direction: column`, `gap="8" gap_x="24"` produces 8 px horizontal and 24 px vertical — exactly inverted — so a card grid built with the documented shorthands is wrong on every vertical stack.
- **Fix:** Map through the axis: for `Direction::Vertical`, `gap_x` → `cross`, `gap_y` → `main`.

### Scrollbar thumb fling treats the drag distance as a velocity
- **Score:** High
- **Location:** `crates/elements/riode-elements/src/scroll/thumb.rs:73`
- **What:** On release the fling is seeded with the accumulated pixel delta of the whole drag rather than a per-second velocity, and the unit conversion the fling integrator expects is missing.
- **Evidence:**
  ```rust
  let velocity = self.drag_accum;   // px travelled, not px/s
  ```
- **Impact:** A slow 200 px drag launches the content thousands of pixels; a fast 20 px flick barely moves. Inertial scrolling is unusable in every scroller, including the settings list and the file picker.
- **Fix:** Track `(delta, Instant)` pairs and seed the fling with `delta / elapsed` in the integrator's units, clamped.

### `ScrollClamp` / `WindowTracker` props are read once at mount and frozen
- **Score:** High
- **Location:** `crates/elements/riode-elements/src/scroll/view.rs:100`, `scroll/virtual_view.rs:396`
- **What:** The clamp and tracker nodes are installed in a `use_effect`-style one-shot with a captured prop value; the runtime path that would re-run on prop change (`update`) is not wired.
- **Evidence:**
  ```rust
  use_effect(move || install_clamp(clamp_value));
  ```
- **Impact:** `<ScrollView clamp={sig}>` toggled by a settings checkbox does nothing until the view is destroyed and rebuilt — the classic "my option needs a restart" bug in a live-reload-free path.
- **Fix:** Use a `Prop::watch`/`use_watch` binding so the installed clamp follows the signal.

### Permanent `register_post_layout` registrations leak per mount
- **Score:** High
- **Location:** `crates/elements/riode-elements/src/scroll/view.rs:118`, `virtual_view.rs:404`, `primitives/element_ref.rs:52`
- **What:** Each mount registers a post-layout callback in a global registry keyed by nothing, and unmount does not remove it.
- **Evidence:**
  ```rust
  runtime.register_post_layout(move || update_from_arena(id));
  ```
- **Impact:** Every scroller and every `ElementRef` ever mounted keeps a closure that runs on every layout pass — a leak that grows with navigation history, and a growing per-frame cost (`O(mounted_ever)`), which after an hour of use is the dominant frame time.
- **Fix:** Return a registration handle and drop it in the scope's teardown.

### `Shadow::falloff` is parsed, stored and never read
- **Score:** Medium
- **Location:** `crates/elements/riode-elements/src/primitives/shadow.rs:61`
- **What:** The attribute is validated and stored, but the fill pipeline never consumes it; only `blur` feeds the analytic shadow.
- **Evidence:**
  ```rust
  pub falloff: f32,
  ```
  (no read site outside the parser; `rg 'falloff' crates/` shows only the declaration and the attribute table)
- **Impact:** `falloff` is documented as shaping the shadow's curve; users tune it and see nothing, and a shadow authored with a small falloff looks identical to one without.
- **Fix:** Thread it into the material/analytic shadow parameters, or remove it from the documented attribute set.

### `Stroke`'s WGSL declares a second, conflicting `StrokeUniforms`
- **Score:** Medium
- **Location:** `crates/elements/riode-elements/src/primitives/stroke.rs:212` (shader source) vs `:38` (Rust `#[repr(C)]` struct)
- **What:** The shader's `struct StrokeUniforms` has a different member order/size than the Rust struct that is uploaded, so the `bytemuck` write does not correspond to the shader's reads.
- **Evidence:**
  ```wgsl
  struct StrokeUniforms { color: vec4<f32>, width: f32, miter: f32, _pad: vec2<f32>, };
  ```
  vs the Rust struct which places `width` first.
- **Impact:** Strokes render with a colour read out of the width field — wrong colours or invisible strokes — and the mismatch is invisible to the compiler, so it survives until someone looks at pixels.
- **Fix:** One definition: generate the WGSL struct from the Rust layout, or add a unit test comparing `size_of`/field offsets against the WGSL declaration.

### `min_inline_width` measures with the wrong wrap mode
- **Score:** Medium
- **Location:** `crates/elements/riode-elements/src/text/inline.rs:74`
- **What:** The intrinsic-width probe reads `config.wrap` (the element's own setting) instead of forcing `Wrap::None`, so a wrapping paragraph reports its wrapped width as its minimum inline width.
- **Evidence:**
  ```rust
  let mut cfg = config.clone();   // wrap left as configured
  ```
- **Impact:** Flex parents size text to a narrow wrapped measurement, producing premature wrapping (a column that narrows itself) instead of growing.
- **Fix:** `cfg.wrap = Wrap::None` for the measurement pass.

### Leaf `compose` cancels an unrelated undo step
- **Score:** Medium
- **Location:** `crates/elements/riode-elements/src/text/editable.rs:288`
- **What:** When a composition session ends without committing, the handler calls `history.cancel()` — which discards the newest entry whatever produced it — instead of cancelling its own transaction.
- **Evidence:**
  ```rust
  self.history.cancel();
  ```
- **Impact:** Cancelling IME composition (Escape during a Japanese input) also throws away the user's previous edit, which is unrecoverable and unexpected.
- **Fix:** Open an explicit transaction for the composition and cancel that.

### Selection spans: an empty line yields no byte range
- **Score:** Medium
- **Location:** `crates/elements/riode-elements/src/text/selection.rs:57` (`line_byte_ranges`)
- **What:** The per-line byte ranges are derived from glyph runs, so a line with no glyphs (an empty line inside a selection, a soft return) contributes nothing.
- **Evidence:**
  ```rust
  runs.iter().filter_map(|r| r.byte_range()).collect()
  ```
- **Impact:** Selecting across a blank line and copying loses the newline; `select_all` then paste collapses paragraphs into one.
- **Fix:** Emit the line's text range from the layout's line boxes, glyph-independent.

### `masks::push` creates a stage on every call
- **Score:** Low
- **Location:** `crates/elements/riode-elements/src/primitives/masks.rs:44`
- **What:** Each push begins a new mask stage even when the current stage would accept another mask, and nothing coalesces them.
- **Evidence:**
  ```rust
  self.stages.push(MaskStage::default());
  ```
- **Impact:** Nested masked elements produce N stages and N offscreen passes instead of one — a measurable cost on any avatar/badge-heavy screen.
- **Fix:** Append to the open stage when the mask kinds are compatible.

### `force_one_group_per_pass` defeats batching; `layout_presence`'s help contradicts it
- **Score:** Low
- **Location:** `crates/elements/riode-elements/src/group/mod.rs:71`, `group/attrs.rs:120`
- **What:** The flag, enabled by default, splits every group into its own pass, disabling the batching the pass planner implements. Separately, `layout_presence`'s attribute help says "keeps the element in flow while hidden" while the implementation removes it from flow and only preserves its last rect for transitions.
- **Evidence:**
  ```rust
  pub const fn force_one_group_per_pass() -> bool { true }
  ```
- **Impact:** Draw calls scale with group count rather than with batch-compatible state; and a user following the help text builds a layout that jumps on hide.
- **Fix:** Default the flag off once the invalidation it guards is understood; correct the help string.

## riode-elements — text overflow and run shaping

*(the ellipsis char-boundary panic at `text/overflow.rs:91` is recorded once, in the elements section above; the other findings in this file's neighbourhood:)*

### Truncation counts bytes where it should count grapheme boundaries
- **Score:** High
- **Location:** `crates/elements/riode-elements/src/text/overflow.rs:120` (`truncate_to_width`), `:158` (`fit_prefix`)
- **What:** The width-fitting loop measures candidate substrings via byte indices produced by `char_indices`-less arithmetic, so a candidate can land inside a multi-byte sequence even when the first panic site is avoided.
- **Evidence:**
  ```rust
  let candidate = &text[..idx];
  ```
  (with `idx` advanced by an estimate derived from average glyph width)
- **Impact:** Emoji, CJK and combining sequences truncate to a partial codepoint, producing replacement glyphs at the cut — a visible defect in every label with non-ASCII text that overflows.
- **Fix:** Iterate `text.char_indices()` and only cut at boundaries; step by measured width per grapheme cluster.

### Shaped runs are re-created per layout pass for unchanged text
- **Score:** Low
- **Location:** `crates/elements/riode-elements/src/text/run_cache.rs:38`
- **What:** The cache key omits the font's variation coordinates while `FontRef` identity is derived from a freshly allocated `Arc` (see the `scene/glyph.rs` finding above), so entries never hit.
- **Evidence:**
  ```rust
  let key = (self.text.clone(), self.size.to_bits(), self.style);
  ```
- **Impact:** Every text element re-shapes every layout pass; on a settings page that is tens of milliseconds per frame during a resize.
- **Fix:** Key on the stable font identity plus coords, and store the shaped runs by that key.

## riode-elements — keyboard, focus and tab order

### Typing suppression is bypassed by the stale-prefix retry path
- **Score:** High
- **Location:** `crates/elements/riode-elements/src/text/key_dispatch.rs:121`
- **What:** The IME-suppression check runs on the first attempt; when the key matches a stale composition prefix the code re-dispatches through a second path that skips the check.
- **Evidence:**
  ```rust
  if self.suppress_typing { return Handled; }
  ...
  return self.dispatch_raw(event);   // second path, no check
  ```
- **Impact:** A composing user sees Latin characters inserted *and* the composition committed — duplicated text in any non-Latin input.
- **Fix:** Put the suppression check at the single dispatch entry point, not on one branch.

### `TabIndex::Value(-1)` is hoisted ahead of `Auto`
- **Score:** Medium
- **Location:** `crates/elements/riode-elements/src/focus/tab_order.rs:68`, `:88`, `:98`
- **What:** Negative values sort as ordinary numbers, so `-1` (documented as "not tabbable, focus by script only") lands before `Auto` in the tab sequence.
- **Evidence:**
  ```rust
  entries.sort_by_key(|e| e.index);
  ```
- **Impact:** Tab lands on elements marked explicitly unreachable; the first Tab press after a dialog opens focuses an invisible proxy.
- **Fix:** Partition negative indices out of the tab sequence entirely (and keep them in the DOM order for scripted focus).

### Tab order tombstones are never reclaimed
- **Score:** Medium
- **Location:** `crates/elements/riode-elements/src/focus/tab_order.rs:44`
- **What:** Removed entries are marked rather than removed and nothing compacts the vector.
- **Evidence:**
  ```rust
  self.entries[slot] = None;
  ```
- **Impact:** The tab-order scan is `O(ever_mounted)`; after navigating a long settings tree, each Tab press walks thousands of tombstones.
- **Fix:** Compact when the tombstone ratio crosses a threshold.

### A `+` chord cannot be parsed from its own string form
- **Score:** Low
- **Location:** `crates/elements/riode-elements/src/focus/chord.rs:99`, `:110`, `:139`
- **What:** `+` is both the separator and a key name, so `Ctrl++` and `Shift++` parse to the wrong key or fail; `Display` emits the ambiguous form.
- **Evidence:**
  ```rust
  let parts: Vec<_> = s.split('+').collect();
  ```
- **Impact:** Zoom-in bound to `Ctrl++` never fires, and a keybinding editor round-trips it into a broken entry.
- **Fix:** Parse from the right, treating a trailing `+` as the key.

### `normalized` uppercases multi-character key names
- **Score:** Low
- **Location:** `crates/elements/riode-elements/src/focus/chord.rs:60`
- **What:** The normalization uppercases the whole name, so `"space"` and `"SPACE"` map to different keys than `"Space"`.
- **Evidence:**
  ```rust
  s.to_uppercase()
  ```
- **Impact:** Bindings written in different cases silently disagree; a config file's `"return"` never matches the runtime's `"Return"`.
- **Fix:** Match case-insensitively against the known key table.

### `FocusScope` with a duplicate id binds twice
- **Score:** Low
- **Location:** `crates/elements/riode-elements/src/focus/scope.rs:88`
- **What:** The scope registers its id without checking for an existing registration.
- **Evidence:**
  ```rust
  registry.insert(id, handle);
  ```
- **Impact:** Two components asking for the same scope id (copy-pasted markup) make Tab jump between them nondeterministically and leak the displaced handle.
- **Fix:** Reject or suffix duplicate ids and warn.

### `ScopeStack::push` ignores a changed focus policy
- **Score:** Low
- **Location:** `crates/elements/riode-elements/src/focus/stack.rs:57`
- **What:** The pushed frame keeps the enclosing frame's policy rather than the one passed in.
- **Evidence:**
  ```rust
  let mut frame = self.top().cloned().unwrap_or_default();
  ```
  (then `policy` is not assigned from the argument)
- **Impact:** A modal opened inside a `FocusPolicy::Contain` subtree inherits containment and cannot move focus to its own cancel button.
- **Fix:** Assign the argument.

### Every default key table shares one `"activate"` label
- **Score:** Low
- **Location:** `crates/elements/riode-elements/src/focus/defaults.rs:31`
- **What:** The table builder labels every binding `"activate"` when the caller does not name it, and the label is the lookup key.
- **Evidence:**
  ```rust
  .label("activate")
  ```
- **Impact:** Rebinding one action rebinds all of them; the keybinding editor shows a wall of identical rows.
- **Fix:** Require a distinct label per binding.

### `MAX_STEP_SECS` is declared and never used
- **Score:** Low
- **Location:** `crates/elements/riode-elements/src/input/gesture.rs:19`
- **What:** The cap is defined with a doc comment promising it clamps the per-step delta; no code reads it.
- **Evidence:**
  ```rust
  pub const MAX_STEP_SECS: f32 = 0.05;
  ```
- **Impact:** After a long stall (a build, a suspend) the next gesture step integrates the whole gap, and a fling jumps across the screen instead of the documented clamp.
- **Fix:** Clamp the step delta where it is consumed.

## riode-engine-wgpu — material ring and scene passes

### The material ring under-reserves geometry slots, so a frame with more materials than expected overwrites a live primitive
- **Score:** Critical
- **Location:** `crates/engine/riode-engine-wgpu/src/scene/ring_capacity.rs:22`, `:26`
- **What:** The ring size is computed from the material count alone (`materials * SLOTS_PER_MATERIAL`), while the writer reserves one geometry slot per *primitive* referencing a material. A frame with more primitives per material than `SLOTS_PER_MATERIAL` wraps the write cursor onto slots the current frame still reads.
- **Evidence:**
  ```rust
  let capacity = materials.len().max(1) * SLOTS_PER_MATERIAL;
  ```
- **Impact:** Visual corruption (a primitive drawn with another's vertices) that appears only on dense screens — the class of bug that is reported as "the UI flickers sometimes" and never reproduced.
- **Fix:** Size the ring from the measured high-water mark of `(material, primitive)` pairs per frame, with a margin, and assert (in debug) that the frame's reservation does not exceed it.

### Every scene pass unwraps `state.pass`, which is `None` off the render path
- **Score:** Critical
- **Location:** `crates/engine/riode-engine-wgpu/src/scene_pass/mod.rs:459`, `:596`, `:656`, `:699`
- **What:** Four call sites do `state.pass.as_mut().unwrap()` / `state.pass.as_ref().unwrap()`, and `state.pass` is set only inside `begin_frame`/`end_frame`.
- **Evidence:**
  ```rust
  let pass = state.pass.as_mut().unwrap();
  ```
- **Impact:** Any path that touches a scene pass outside the frame bracket — a resize between frames, a capture/readback call, a teardown flush, a headless test — panics the renderer thread with `Option::unwrap()` on `None`.
- **Fix:** Return an error or take a `&mut Pass` argument threaded from `begin_frame`, so the bracket is enforced by the type system.

## riode-engine-wgpu — retained layers and caching

### A retained composite reopens the frame target instead of its parent layer
- **Score:** High
- **Location:** `crates/engine/riode-engine-wgpu/src/render/retained.rs:142`
- **What:** When replaying a retained chunk the pass is begun against the frame's final target rather than the enclosing layer's target, so the chunk's content is composited at the root of the layer stack.
- **Evidence:**
  ```rust
  let target = frame.target;   // should be the current layer's target
  ```
- **Impact:** A retained chunk inside an `isolate`/`backdrop` layer draws unfiltered and unclipped over everything outside the layer — a blur inside a card bleeds to the whole window after the first cached frame.
- **Fix:** Track the enclosing layer target on the replay stack and use it.

### A retained slot's `origin` is written once and never updated
- **Score:** High
- **Location:** `crates/engine/riode-engine-wgpu/src/render/retained.rs:210`, `render/cache.rs:34`, `:52`
- **What:** The cached slot stores the origin in effect when it was captured; the reuse path blits with that stored origin even though the element has moved.
- **Evidence:**
  ```rust
  slot.origin = origin;      // capture path only
  ```
- **Impact:** Any retained element that moves (a dragged card, a list scrolling under a cached chunk) leaves its pixels behind — a ghost that persists until the cache entry is evicted.
- **Fix:** Recompute the destination origin at replay from the current transform, keeping only the *relative* geometry in the slot.

### `sources()` falls back to an arbitrary pool layer
- **Score:** High
- **Location:** `crates/engine/riode-engine-wgpu/src/render/retained.rs:263`
- **What:** When the requested source id is not found the accessor returns `layers.pool.first()` rather than `None`.
- **Evidence:**
  ```rust
  self.layers.pool.first()
  ```
- **Impact:** A stale id silently composites *some other* layer's pixels — wrong content on screen, and no error to trace it back from, since the lookup looks successful.
- **Fix:** Return `Option`/`Result` and skip the draw, logging the miss.

### `scan_shift` clamps against the GPU config, not the live target size
- **Score:** Medium
- **Location:** `crates/engine/riode-engine-wgpu/src/render/scan.rs:88`
- **What:** The clamp uses `gpu.config.width/height` while the accepted surface may have resized since the config was written.
- **Evidence:**
  ```rust
  let max = self.gpu.config.height;
  ```
- **Impact:** Just after a resize the clamped shift can exceed the real attachment, so the sampled row reads outside the texture — an out-of-bounds sample that renders as a bright smear on the first post-resize frame.
- **Fix:** Clamp against `gpu.target.size()` (the attachment actually in use).

## riode-engine-wgpu — accounting and limits

### Staging/buffer accounting omits two rings and the readback resolve texture
- **Score:** Medium
- **Location:** `crates/engine/riode-engine-wgpu/src/gpu/accounting.rs:41`
- **What:** The reported footprint sums the geometry, material, uniform and tile buffers, but the ortho and source-origin rings are allocated through the same helper and never added, and the readback resolve texture is not counted at all.
- **Evidence:**
  ```rust
  let total = self.geometry + self.materials + self.uniforms + self.tiles;
  ```
- **Impact:** The published VRAM figure is wrong by (in a large window) a few hundred MB, so the pressure-based quality reduction it drives never triggers before the driver starts evicting.
- **Fix:** Register every allocation through one accounting entry point.

### `RENDER_PIPELINE_COUNT` disagrees with the number of pipelines built
- **Score:** Medium
- **Location:** `crates/engine/riode-engine-wgpu/src/pipeline/mod.rs:34`
- **What:** The constant is 8; the constructor builds 7.
- **Evidence:**
  ```rust
  pub const RENDER_PIPELINE_COUNT: usize = 8;
  ```
- **Impact:** Any capacity hint or assertion built on the constant is off by one; a debug assertion on the count fires, and a `Vec::with_capacity` is simply one over.
- **Fix:** Derive the constant from the pipeline table (`VARIANTS.len()`).

### Reference-mode damage is produced in device pixels and consumed as logical
- **Score:** High
- **Location:** `crates/engine/riode-engine-wgpu/src/render/reference.rs:73`
- **What:** The reference renderer records damage rects from its own framebuffer coordinates (device pixels) and hands them to the shared damage path, which expects logical units divided by scale.
- **Evidence:**
  ```rust
  damage.push(Rect::new(x as f32, y as f32, w as f32, h as f32));
  ```
- **Impact:** At any scale other than 1.0 the reference path repaints the wrong region — half the window at DPR 2 — so the visual-regression comparison shows differences that are artefacts of the damage rect, and the on-screen path repaints a quarter of what it should.
- **Fix:** Divide by the scale factor at the boundary, or make `Rect` carry its unit.

### `verify::compare` reports "identical" when the buffers differ in length
- **Score:** High
- **Location:** `crates/engine/riode-engine-wgpu/src/verify/mod.rs:64`
- **What:** The comparison zips the two slices, and `Zip` stops at the shorter one, so a truncated readback compares equal on its prefix.
- **Evidence:**
  ```rust
  a.iter().zip(b.iter()).all(|(x, y)| x == y)
  ```
- **Impact:** The whole point of the verification harness is to catch a lost or short readback; instead the most common failure mode (a size mismatch after a resize or a mapping error) is reported as a pass.
- **Fix:** Compare `a.len() == b.len()` first and report a hard failure.

### A failed readback leaves the buffer mapped forever
- **Score:** Medium
- **Location:** `crates/engine/riode-engine-wgpu/src/readback.rs:118`
- **What:** The error path returns before `buffer.unmap()`.
- **Evidence:**
  ```rust
  let data = slice.get_mapped_range().to_vec();   // early `?` above skips unmap
  ```
- **Impact:** One transient readback failure (a lost device) permanently maps the staging buffer; every later `map_async` on it is a validation error, so screenshot/export stops working for the session.
- **Fix:** Use a guard type that unmaps on drop.

### Replaying a cached chunk skips `begin_chunk`, so per-chunk state is stale
- **Score:** Medium
- **Location:** `crates/engine/riode-engine-wgpu/src/render/chunk_replay.rs:57`
- **What:** The replay path pushes the recorded commands without running the `begin_chunk` bookkeeping that the live path performs (clip stack, layer target, transform origin).
- **Evidence:**
  ```rust
  for cmd in &chunk.commands { self.emit(cmd); }
  ```
- **Impact:** A cached chunk drawn after a different chunk inherits the previous chunk's clip and transform — content clipped away or drawn displaced, only in the cached path.
- **Fix:** Record the chunk's entry state and restore it on replay, or route replay through `begin_chunk`.

### `Mutex::lock().unwrap()` on shared renderer state turns a poisoned lock into a panic loop
- **Score:** Medium
- **Location:** `crates/engine/riode-engine-wgpu/src/shared.rs:71` and 20+ sibling sites
- **What:** Every accessor unwraps the mutex; once any thread panics while holding it, all subsequent frames panic too.
- **Evidence:**
  ```rust
  let guard = self.inner.lock().unwrap();
  ```
- **Impact:** One panic degrades into "the shell aborts every frame", which the frame-level `catch_unwind` converts into a busy panic loop rather than a single recoverable error.
- **Fix:** Recover with `unwrap_or_else(PoisonError::into_inner)` where the invariant tolerates it, or fail the frame once and stop.

### The glyph atlas repacks only the newest page, and `bind_group` falls back to page 0
- **Score:** High
- **Location:** `crates/engine/riode-engine-wgpu/src/text/atlas.rs:184` (`repack`), `:96` (`bind_group`)
- **What:** `repack` rebuilds the atlas for the page the latest glyph landed on and leaves earlier pages' UVs stale, and `bind_group(page)` returns the page-0 bind group when `page` is out of range.
- **Evidence:**
  ```rust
  let page = self.pages.len() - 1;
  ```
  ```rust
  self.bind_groups.get(page).unwrap_or(&self.bind_groups[0])
  ```
- **Impact:** After a repack every glyph on an earlier page samples the wrong block — text turns into mojibake until restart — and an out-of-range page draws plausible-looking garbage instead of nothing.
- **Fix:** Repack all pages together (or invalidate them), and return the correct page or skip the draw.

## riode-engine-wgpu — shaping, disk cache and analytic fills

### `analytic.rs` flushes contours with an underflowed vertex range
- **Score:** Critical
- **Location:** `crates/engine/riode-engine-wgpu/src/analytic.rs:475`
- **What:** The flush computes the fan's end index as `contour_start - 1` on a path where `contour_start` is 0 (a contour that begins the batch), so the range wraps.
- **Evidence:**
  ```rust
  let end = contour_start - 1;
  ```
- **Impact:** Debug: panic ("attempt to subtract with overflow"). Release: a `usize::MAX` range is used to build a draw, which either panics in the slice or issues a gigantic draw that hangs the GPU — the "screen freezes when I draw a certain shape" report.
- **Fix:** Guard the empty-contour case (`if contour_start == 0 { skip }`) and use `end = center + count` bookkeeping instead of a preceding index.

### `analytic.rs` overflow check is evaluated in `i32`
- **Score:** Medium
- **Location:** `crates/engine/riode-engine-wgpu/src/analytic.rs:190`
- **What:** The pre-multiply used to bound the curve's control points is done in `i32`, so a large shape overflows before the check that is supposed to reject it.
- **Evidence:**
  ```rust
  let prod = a as i32 * b as i32;
  if prod > LIMIT { return Err(...); }
  ```
- **Impact:** A shape at high zoom produces a wrapped product that passes the limit test, then a wrong winding — filled regions appear mirrored, or a huge quad is rasterised.
- **Fix:** Do the multiply in `i64` (or `f64`) and compare there.

### `GlyphAtlas` and the pipeline disk cache throttle unbounded work per frame
- **Score:** Medium
- **Location:** `crates/engine/riode-engine-wgpu/src/text/atlas.rs:142`, `pipeline/disk.rs:88`
- **What:** Both perform their whole pending queue synchronously on the frame thread with no per-frame budget: the atlas rasterises every newly seen glyph, the disk cache hashes and validates every pipeline.
- **Evidence:**
  ```rust
  for glyph in self.pending.drain(..) { self.rasterise(glyph); }
  ```
- **Impact:** A screen that reveals a new font, or a first run with a cold pipeline cache, stalls the frame for hundreds of milliseconds — a visible freeze on opening a menu with new text or on the first frame after `cargo clean`.
- **Fix:** Budget N glyphs / M pipelines per frame and resume next frame.

## riode-input — focus, tabbing and dispatch

*(the tab-order, chord and suppression findings that also live in `riode-input` are recorded once, in the elements focus/tab section above. What follows is the input-crate-only set.)*

### `FocusTrap`/dialog open leaves the previously focused node still focusable
- **Score:** High
- **Location:** `crates/ui/riode-input/src/focus/trap.rs:64`
- **What:** Installing a trap records the previous holder but does not clear its focused bit, so two nodes report `is_focused()` simultaneously.
- **Evidence:**
  ```rust
  self.previous = Some(current);   // `current` is not blurred
  ```
- **Impact:** Two text fields show carets, both receive key events through the global dispatch, and typing in a dialog can edit the document behind it — data corruption, not just a visual bug.
- **Fix:** Blur (or mark suspended) the previous holder when the trap engages, and restore on release.

### Pointer capture is not released when the capturing node is removed
- **Score:** High
- **Location:** `crates/ui/riode-input/src/pointer/capture.rs:52`
- **What:** Capture is stored by `NodeId`; nothing clears it when that id stops being valid, and `Captured::owns` compares ids without validating.
- **Evidence:**
  ```rust
  self.captured == Some(id)
  ```
- **Impact:** A press-and-remove interaction (a chip deleted on click, a drag ending in a route change) leaves the pointer routed to a dead node: every later pointer event is swallowed, so the whole UI stops responding to the mouse until a new press happens on something that grabs capture.
- **Fix:** Validate the captured id on each dispatch and drop capture when it is stale.

### Pointer routing does not account for an ancestor's `pointer-events: none`
- **Score:** Medium
- **Location:** `crates/ui/riode-input/src/pointer/hit.rs:88`
- **What:** The hit test filters non-interactive nodes from the candidate list but then walks *up* to the nearest interactive ancestor without re-checking whether an intermediate ancestor disabled pointer events.
- **Evidence:**
  ```rust
  while let Some(parent) = arena.parent(node) { if is_interactive(parent) { return Some(parent); } }
  ```
- **Impact:** A disabled overlay (`pointer-events: none` on a modal scrim) still receives clicks through its interactive parent — clicks land on an invisible control, which is exactly the bug the property exists to prevent.
- **Fix:** Stop the ancestor walk at the first `pointer-events: none` node.

### Key repeat is delivered to a stale focus target
- **Score:** Medium
- **Location:** `crates/ui/riode-input/src/key/repeat.rs:41`
- **What:** The repeat timer captures the focus target when the key goes down and re-dispatches to it, ignoring subsequent focus changes.
- **Evidence:**
  ```rust
  dispatch_to(self.target, KeyEvent::repeat(self.key));
  ```
- **Impact:** Holding a key while focus moves (Tab held, a shortcut opening a dialog) types into the newly focused control — held `a` then ⌘K types `aaaa` into the search field.
- **Fix:** Re-check the current focus target before each repeat.

### Modifier state is not cleared on focus loss
- **Score:** Low
- **Location:** `crates/ui/riode-input/src/key/modifiers.rs:63`
- **What:** The tracked modifier set is only updated by key events; there is no path that clears it when the surface loses keyboard focus.
- **Evidence:**
  ```rust
  self.set.insert(modifier);
  ```
- **Impact:** Alt-Tab away while holding Ctrl and every later key is treated as Ctrl-modified — clicking a link opens it in a new place, `c` becomes copy.
- **Fix:** Clear on keyboard `Leave`/`focus_out`.

### Text field undo groups by time, not by edit boundaries
- **Score:** Medium
- **Location:** `crates/ui/riode-input/src/text/history.rs:97`
- **What:** Consecutive insertions within 500 ms merge into one undo step regardless of whether the caret moved, a word boundary was crossed or focus changed; and the merge check compares `Instant` values captured at different points for the same edit.
- **Evidence:**
  ```rust
  if now.duration_since(self.last_edit) < Duration::from_millis(500) { self.merge(top); }
  ```
- **Impact:** Ctrl-Z after typing a paragraph deletes half of it; typing in one field, tabbing to another and typing again produces a single undo step spanning both fields.
- **Fix:** Break the group on caret jump, whitespace, focus change and explicit edit commands.

### IME preedit is not clipped to the field's bounds
- **Score:** Low
- **Location:** `crates/ui/riode-input/src/ime/preedit.rs:74`
- **What:** The preedit text is laid out at the caret with no clip against the field's inner rect.
- **Evidence:**
  ```rust
  self.draw_preedit(origin, &preedit);
  ```
- **Impact:** Composing near the right edge paints over adjacent UI, and in a one-line field the preedit spills outside the input's border.
- **Fix:** Push the field's clip before drawing the preedit.

## rstml / riode-macro — the DSL compiler

### A boolean `if` attribute swallows the rest of the tag
- **Score:** High
- **Location:** `crates/ui/rstml/src/attr/parse.rs:212`
- **What:** When an attribute is written as a bare `if`/`for`/`else` keyword the parser consumes the following `=` and its tokens as the *attribute's* value, taking the remaining attributes with it.
- **Evidence:**
  ```rust
  let value = self.parse_value()?;   // reached even for a keyword-only attribute
  ```
- **Impact:** `<div if={show} class="x">` compiles to a div with no `class` and an `if` attribute of the wrong shape — silently wrong markup rather than a compile error, so the styling simply does not appear.
- **Fix:** Treat the directive keywords as reserved and require the `=` immediately; error otherwise.

### `raw_text.rs` slices by byte offset without a char boundary check
- **Score:** High
- **Location:** `crates/ui/rstml/src/raw_text.rs:89`
- **What:** The raw-text terminator scan computes a byte length and slices the source with it after a `find` on a byte pattern that may end mid-character in the preceding text.
- **Evidence:**
  ```rust
  let body = &self.src[start..end];
  ```
- **Impact:** A `<script>`/`<style>` block containing a multi-byte character immediately before the terminator panics the compiler with "byte index is not a char boundary" — a compile failure with an error pointing at the macro, not the text.
- **Fix:** Use `is_char_boundary` and round back to the previous boundary.

### `NodeName::is_dashed` unwraps on a malformed name
- **Score:** Medium
- **Location:** `crates/ui/rstml/src/node/name.rs:118`
- **What:** The dashed-name check splits on `-` and takes the first segment with `.unwrap()`; an empty name (possible from `<>` or a truncated token) has no first element.
- **Evidence:**
  ```rust
  self.0.split('-').next().unwrap()
  ```
- **Impact:** A syntax error produces a panic with no span instead of a diagnostic, which the macro host reports as an internal compiler error.
- **Fix:** `unwrap_or_default()` and emit a spanned error.

### `fallback::force` is never un-forced when the guarded closure panics
- **Score:** Medium
- **Location:** `crates/ui/rstml/src/fallback.rs:44`
- **What:** `force()` sets a thread-local "assume the fallback path" flag and clears it after the call; a panic unwinds past the clear.
- **Evidence:**
  ```rust
  FORCED.with(|f| f.set(true));
  let out = f();
  FORCED.with(|f| f.set(false));
  ```
- **Impact:** Any panic caught above this point leaves the compiler permanently in forced mode, so every subsequent build silently produces degraded output (fallbacks instead of the real path) for the rest of the process — the "why is it broken until I restart" class.
- **Fix:** A guard struct that resets on drop.

### `Journal` frame lengths are truncated to `u32` and can overflow
- **Score:** High
- **Location:** `crates/ui/rstml/src/journal.rs:131`, `:158`
- **What:** Each journal entry writes its payload length as `u32` via `as` and reads it back with `usize::try_from`, but the writer's mask means a payload over 4 GiB wraps to a small length.
- **Evidence:**
  ```rust
  writer.write_u32(len as u32);
  ```
- **Impact:** A large generated file (a big inlined dataset) produces a journal whose entries are read at the wrong offsets — corrupt compilation output rather than an error.
- **Fix:** `u32::try_from(len)?` and refuse; or use `u64`.

### `Visitor` drops the results of nested continuations
- **Score:** Medium
- **Location:** `crates/ui/rstml/src/visitor.rs:96`
- **What:** Each visitor method's return value is threaded, but the container implementations call the child visitor and discard its return before returning their own default.
- **Evidence:**
  ```rust
  for child in children { self.visit(child); }
  ```
- **Impact:** A visitor that reports "found a directive" through its return value loses that from any nested node — the feature works at depth 1 and silently stops below it.
- **Fix:** Combine child results (`fold`) and propagate.

### `Node::r#type()` reports `Doctype` as `Element`
- **Score:** Medium
- **Location:** `crates/ui/rstml/src/node/kind.rs:74`
- **What:** The mapping has no `Doctype` arm, so the catch-all classifies it as an element.
- **Evidence:**
  ```rust
  _ => NodeType::Element,
  ```
- **Impact:** Any code validating "no elements at this position" or counting elements gets a doctype as a false positive; the maio compiler's root selection then treats `<!DOCTYPE html>` as a root element.
- **Fix:** Add explicit arms for every variant.

### `CompileReport::fresh` is declared and never populated
- **Score:** Low
- **Location:** `crates/ui/rstml/src/report.rs:38`
- **What:** The field exists to tell incremental consumers which outputs were recompiled; nothing writes it.
- **Evidence:**
  ```rust
  pub fresh: Vec<PathBuf>,
  ```
- **Impact:** An incremental consumer reading the report re-processes everything on every build.
- **Fix:** Fill it from the cache-hit tracking, or delete the field.

### A compiled task leaks a `Box` per run
- **Score:** Low
- **Location:** `crates/ui/rstml/src/task.rs:57`
- **What:** The task box is created for the duration of the compile and `Box::leak`ed so a `'static` handle can be returned.
- **Evidence:**
  ```rust
  let task: &'static Task = Box::leak(Box::new(task));
  ```
- **Impact:** Every compile in a long-lived process (a dev shell, a language server) leaks its task and its captured tokens.
- **Fix:** Return an owned handle, or use an arena reset per compile.

## riode-maio — the asset/compile tool

### `payload_len` is used to slice the artifact header block without a bounds check
- **Score:** Critical
- **Location:** `crates/maio/maio-compiler/src/artifact.rs:152`
- **What:** Same shape as the runtime reader above: the declared payload length indexes into the file buffer.
- **Evidence:**
  ```rust
  let payload = &bytes[HEADER_SIZE..HEADER_SIZE + payload_len];
  ```
- **Impact:** A corrupt or half-written artifact panics the compiler (uncaught, so the build aborts) instead of reporting a bad asset.
- **Fix:** `checked_add` and a range check before slicing; report a spanned error.

### `Compiler` hardcodes the texture format regardless of the asset's
- **Score:** High
- **Location:** `crates/maio/maio-compiler/src/lib.rs:88`
- **What:** Every image is compiled as `Rgba8`/`Premultiplied` whatever the source's declared colour space and alpha mode are.
- **Evidence:**
  ```rust
  let format = Format { color: ColorSpace::Rgba8, alpha: AlphaMode::Premultiplied };
  ```
- **Impact:** A straight-alpha PNG is declared premultiplied and renders with dark fringes; a grayscale or 16-bit source is silently reinterpreted. The runtime then trusts the header (see `image.rs` above), so the wrongness propagates to the GPU.
- **Fix:** Read the format from the decoded image and premultiply during conversion.

### `maio build` always fails on an empty registry
- **Score:** Medium
- **Location:** `crates/maio/maio-cli/src/build.rs:63`
- **What:** The build iterates the registry and then reports success only if at least one asset was written; a project with no assets exits non-zero.
- **Evidence:**
  ```rust
  if written == 0 { return Err(...); }
  ```
- **Impact:** A crate with no assets cannot be part of a build pipeline — CI fails on a fresh project, and `maio build` in a workspace root with no assets errors.
- **Fix:** Treat zero assets as success with a note.

## riode-toolkit — store, cache and signals

### Stacked `watch` in `use_effect` re-registers an observer every rebuild and reads stale values
- **Score:** High
- **Location:** `crates/toolkit/riode-toolkit-store/src/persist.rs:74`, `record.rs:61`, `store/value.rs:118`; also `crates/toolkit/riode-toolkit-util/src/timed.rs:52`
- **What:** Each of these calls `watch(...)` *inside* an effect body, so the effect re-registers a watcher every time it re-runs; the previous watcher is dropped only if the scope clears it, and the value read on the first run is captured by move.
- **Evidence:**
  ```rust
  use_effect(move || {
      watch(move || store.get(), |value| persist(value));
  });
  ```
- **Impact:** The persistence/record/timed wrappers register one observer per rebuild, so after a few navigations a single store write runs N persist callbacks (N writes to disk), and the closures hold the store alive. In `timed.rs` the accumulator restarts from the captured value on each rebuild, losing the elapsed total.
- **Fix:** Register the watcher once with an untracked effect (`use_effect_once`/`watch` at scope creation), or create the watcher outside the reactive body.

### `use_debounced` reads its source on every build instead of inside the timer
- **Score:** High
- **Location:** `crates/toolkit/riode-toolkit-util/src/debounce.rs:66`
- **What:** The returned signal is recomputed by reading `source()` on each build, so the debounce only delays *notifications* while the value itself updates immediately.
- **Evidence:**
  ```rust
  let value = source.get();   // on every rebuild
  ```
- **Impact:** A search-as-you-type field fed by `use_debounced` still issues a request per keystroke — the debounce does nothing observable — and a "Save" button bound to the debounced signal is enabled for text that has not been debounced yet.
- **Fix:** Keep the last value in a signal written only by the debounced timer.

### `use_scoped` overwrites undecodable storage data
- **Score:** High
- **Location:** `crates/toolkit/riode-toolkit-store/src/scoped.rs:88`
- **What:** When decoding the stored blob fails, the scope silently replaces it with the default and the next write persists the default.
- **Evidence:**
  ```rust
  serde_json::from_str(&raw).unwrap_or_default()
  ```
- **Impact:** A version bump or a partial write (the same non-atomic `fs::write` pattern) destroys the user's saved UI state instead of parking it — settings, window geometry, drafts. There is no backup and no warning.
- **Fix:** On a decode error, rename the bad blob aside (`*.corrupt`) and log; never write the default over unread data.

### `Storage` tombstones accumulate for the process lifetime
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-store/src/storage.rs:104`
- **What:** Removed keys are marked with a tombstone entry rather than being removed from the map, and compaction is only mentioned in a comment.
- **Evidence:**
  ```rust
  self.entries.insert(key, Entry::Tombstone);
  ```
- **Impact:** A virtualised list keyed by row id (the common case) grows the map by one tombstone per row ever scrolled past; memory and scan time grow without bound.
- **Fix:** Compact when tombstones exceed a fraction of live entries.

## riode-toolkit — query cache and async

### The query cache never evicts and never cancels on unmount
- **Score:** High
- **Location:** `crates/toolkit/riode-toolkit-query/src/client.rs:120` (cache), `use_query.rs:88` (unmount)
- **What:** Entries are inserted and never removed (no `gc_time`, no LRU), and the scope teardown does not call `cancel()` on an in-flight request, so the response is applied to a disposed scope.
- **Evidence:**
  ```rust
  self.cache.insert(key, entry);   // no eviction path anywhere
  ```
  ```rust
  use_drop(move || { /* observer only */ });
  ```
- **Impact:** Every distinct query key (a key containing an id, a search term) stays in memory with its full response forever; on a long-lived desktop session that is megabytes of dead payloads. And a response arriving after navigation writes into a dropped signal, which is either a panic on a disposed runtime or a write nobody reads.
- **Fix:** LRU with a configurable bound plus `gc_time`; cancel on scope drop and ignore late results.

### `collect` holds a borrow across the user's matcher
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-query/src/cache/collect.rs:71`
- **What:** The iteration holds a `RefCell` borrow of the cache while invoking the caller's predicate, which may itself query the cache.
- **Evidence:**
  ```rust
  self.entries.borrow().iter().filter(|e| matcher(e)).collect()
  ```
- **Impact:** Any matcher that reads the cache re-enters the borrow and panics with `BorrowMutError` — a documented pattern ("filter by whether the detail is cached") that crashes.
- **Fix:** Snapshot the keys out first, then call the matcher outside the borrow.

### `Client::new` mixes two clocks for retry timing
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-query/src/retry.rs:44`
- **What:** The deadline is computed from `Instant::now()` at call time while the backoff library it delegates to uses its own epoch.
- **Evidence:**
  ```rust
  let deadline = Instant::now() + max_delay;
  ```
- **Impact:** The retry budget is off by however long the client lived before the first request, so a long-running app either retries far longer than configured or gives up immediately.
- **Fix:** One clock, captured when the request starts.

### Retry classification sniffs the error string
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-query/src/retry.rs:97`
- **What:** Whether an error is retryable is decided by `contains("timeout")` on the formatted message.
- **Evidence:**
  ```rust
  self.message.contains("timeout")
  ```
- **Impact:** A 404 whose body says "timeout" is retried; a genuine connection reset worded differently is not. Retry policy is untyped and changes with error formatting.
- **Fix:** Classify on an error kind enum.

### Backoff truncates its delay to whole milliseconds
- **Score:** Low
- **Location:** `crates/toolkit/riode-toolkit-query/src/backoff.rs:58`
- **What:** The computed delay goes through `as u64` on a millisecond float.
- **Evidence:**
  ```rust
  Duration::from_millis(delay as u64)
  ```
- **Impact:** A sub-millisecond first backoff becomes 0 ms — a tight retry loop for the first attempt.
- **Fix:** Clamp to at least 1 ms and round rather than truncate.

### `ArgValue` narrows `usize` into `i64`
- **Score:** Low
- **Location:** `crates/toolkit/riode-toolkit-query/src/key.rs:84`
- **What:** The parameter conversion uses `as i64`, so a `usize` above `i64::MAX` becomes negative — and two distinct ids can collide after the wrap.
- **Evidence:**
  ```rust
  ArgValue::Int(v as i64)
  ```
- **Impact:** Cache-key collisions between unrelated queries (worst case: one user's page served for another's), and a negative value in the URL.
- **Fix:** `i64::try_from` with a fallback to the string form.

## riode-toolkit — router

### `path_of` scans the whole URI for `"://"`, so a URL in a query string becomes the scheme boundary
- **Score:** High
- **Location:** `crates/toolkit/riode-toolkit-router/src/uri.rs:64`
- **What:** To strip the scheme the code does `uri.find("://")` over the entire string rather than only the prefix.
- **Evidence:**
  ```rust
  if let Some(idx) = uri.find("://") { &uri[idx + 3..] } else { uri }
  ```
- **Impact:** Navigating to `/search?url=https://example.com` yields `example.com` as the path — the router lands on the wrong route and drops the query. Any in-app link carrying a URL (a docs viewer, a bookmark manager, a git remote field) misroutes.
- **Fix:** Match a scheme prefix only (`^[a-z][a-z0-9+.-]*://`) at position 0.

### Scheme comparison is case-sensitive
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-router/src/uri.rs:88`
- **What:** The scheme is compared against lowercase constants without normalising.
- **Evidence:**
  ```rust
  if scheme == "riode" { ... }
  ```
- **Impact:** `RIODE://settings` (a pasted link, a case-normalising source) is not recognised as internal and falls through to the external opener — the OS tries to open an unknown protocol.
- **Fix:** `eq_ignore_ascii_case`.

### `Router::commit` re-notifies even when the location is unchanged
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-router/src/router.rs:214`
- **What:** `commit` writes the new location and bumps the change signal unconditionally, without comparing against the current one.
- **Evidence:**
  ```rust
  self.location.set(next);
  self.version.update(|v| *v + 1);
  ```
- **Impact:** A link to the current page (or a hash-only change that resolves to the same route) tears down and rebuilds the whole view — losing scroll position, form state and focus, and re-running every query.
- **Fix:** Compare route + query params (excluding the fragment) and short-circuit.

### `replace` keeps the forward history tail
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-router/src/history.rs:81`
- **What:** `replace` overwrites the entry at the cursor without truncating what came after it, unlike `push`.
- **Evidence:**
  ```rust
  self.entries[self.cursor] = entry;
  ```
- **Impact:** After a replace (a login redirect), Forward still walks into the pre-login history — navigating back into a page that the replace was meant to remove, with stale state.
- **Fix:** Truncate the tail on `replace` too.

### `query_string`'s doc promises decoding the implementation does not do
- **Score:** Low
- **Location:** `crates/toolkit/riode-toolkit-router/src/query.rs:47`
- **What:** The doc says values are percent-decoded and `+`-to-space translated; the parser splits on `&`/`=` and returns raw slices.
- **Evidence:**
  ```rust
  /// Returns the query string decoded…
  pub fn query_string(&self) -> &str { ... }
  ```
- **Impact:** A caller following the doc passes a space-containing value (`?q=hello%20world`) straight to a matcher that expects `hello world`; it never matches.
- **Fix:** Implement the decode, or correct the doc.

## riode-toolkit — intl

### `I18nBuilder` silently accepts a second catalog for the same locale
- **Score:** Medium
- **Location:** `crates/toolkit/riode-toolkit-intl/src/builder.rs:74`
- **What:** Adding a catalog for an already-registered locale overwrites the first with no error or merge.
- **Evidence:**
  ```rust
  self.catalogs.insert(locale, catalog);
  ```
- **Impact:** Two modules each contributing strings for `fr` (a common split in a plugin architecture) lose one set entirely, and the missing strings fall back to the key — visible untranslated keys with no diagnostic.
- **Fix:** Merge, or return an error naming both sources.

### `Locale::negotiate` returns a locale it does not have
- **Score:** Low
- **Location:** `crates/toolkit/riode-toolkit-intl/src/locale.rs:118`
- **What:** The doc says the result is always a locale present in the catalog set; the implementation can return the parsed base tag for a language/region pair that has no entry.
- **Evidence:**
  ```rust
  /// # Panics / # Guarantees: `Some` is always an available locale
  ```
- **Impact:** A caller indexing the catalog with the result (`catalog[&negotiated]`) panics on the first request from an unsupported region.
- **Fix:** Only return a locale known to be present, or change the type to `Option`.

## toolkit-desktop — Wayland platform and window host

### Layer-shell `set_stage`/`clear_stages` are sent to v2/v3 binds, an instant protocol error
- **Score:** Critical
- **Location:** `crates/toolkit/toolkit-desktop/src/platform/wayland/layer_shell.rs:112`, `:186`
- **What:** The code calls `set_stage` and `clear_stages` whenever the layer-shell handler is present, but those requests exist only from protocol version 4. On compositors that advertise v2 or v3 the request number does not exist.
- **Evidence:**
  ```rust
  if let Some(layer_shell) = state.layer_shell.as_ref() {
      layer_shell.set_stage(...);
  }
  ```
- **Impact:** The compositor raises a protocol error and *disconnects the client* — the shell dies on compositors that are otherwise fully supported (older wlroots, and any compositor pinned below v4). This is the difference between "works" and "exits immediately on launch".
- **Fix:** Gate on `layer_shell.version() >= 4` and skip the stage calls otherwise.

### `OverlayHost`'s field order destroys the `wl_surface` before the wgpu surface
- **Score:** High
- **Location:** `crates/toolkit/toolkit-desktop/src/platform/wayland/overlay.rs:34`
- **What:** The struct declares `wl_surface` before the wgpu surface; Rust drops fields in declaration order, so the Wayland surface dies while a Vulkan/GL surface still references it.
- **Evidence:**
  ```rust
  pub struct OverlayHost { wl_surface: WlSurface, wgpu_surface: Surface<'static>, ... }
  ```
- **Impact:** A teardown-time validation error or a driver crash (Mesa's Wayland WSI dereferences the `wl_surface` on drop) whenever an overlay host is dismantled — on hot reload, on monitor change, or at exit.
- **Fix:** Declare `wgpu_surface` first, with a comment stating the drop order requirement.

### The renderer stays at scale 1.0 after the first fractional-scale configure
- **Score:** High
- **Location:** `crates/toolkit/toolkit-desktop/src/platform/wayland/surface.rs:141`
- **What:** The fractional-scale `preferred_scale` event is received and stored, but the configure handler that rebuilds the surface uses the committed integer buffer scale only.
- **Evidence:**
  ```rust
  let scale = self.buffer_scale as f32;
  ```
- **Impact:** On a 1.5× display the whole UI renders at two-thirds size in the top-left of the buffer — the most visible possible rendering defect on a HiDPI laptop, and it appears only with `wp_fractional_scale_v1`.
- **Fix:** `scale = preferred_scale` when fractional scaling is bound, falling back to the buffer scale.

### A new `wl_pointer` is created for every capability event
- **Score:** High
- **Location:** `crates/toolkit/toolkit-desktop/src/platform/wayland/seat.rs:96`
- **What:** `Capabilities` is handled by creating fresh device objects each time instead of only when the capability transitions from absent to present.
- **Evidence:**
  ```rust
  if caps.contains(Capability::Pointer) { self.pointer = Some(seat.get_pointer(...)); }
  ```
- **Impact:** Compositors resend capabilities on every keyboard layout change and every hotplug; each event allocates a new proxy and abandons the old one mid-gesture — a drag is cancelled, and the proxy objects leak for the session.
- **Fix:** Only create when the current handle is `None`.

### Pointer buttons and modifier state are dropped on the floor
- **Score:** High
- **Location:** `crates/toolkit/toolkit-desktop/src/platform/wayland/pointer.rs:88`, `:154`
- **What:** The `button` handler maps only `BTN_LEFT`; `BTN_RIGHT`, `BTN_MIDDLE` and the extra buttons fall through. The `modifiers` handler records `mods_depressed` but no code ever reads it, so no `ModifiersChanged` is emitted.
- **Evidence:**
  ```rust
  match button { BTN_LEFT => MouseButton::Left, _ => return }
  ```
- **Impact:** No right-click anywhere in the shell (no context menus, no "open with"), no middle-click paste, and no modifier state in the engine — so every `Ctrl`-modified shortcut in the chord system is unreachable from real input regardless of what the focus layer supports.
- **Fix:** Map all five buttons and forward the modifier mask as an event.

### Drag state is never cleared on pointer `Leave`
- **Score:** Medium
- **Location:** `crates/toolkit/toolkit-desktop/src/platform/wayland/pointer.rs:201`
- **What:** `Leave` clears hover but keeps `dragging`, `drag_start` and the accumulated delta.
- **Evidence:**
  ```rust
  self.hovered = None;   // dragging untouched
  ```
- **Impact:** Drag out of the window and back and the element is still "being dragged": it jumps by the accumulated offset and follows the cursor without a button held.
- **Fix:** Cancel the drag on `Leave` (or keep it only if the pointer is implicitly grabbed).

### `LayerShellHandler::closed` is ignored
- **Score:** Medium
- **Location:** `crates/toolkit/toolkit-desktop/src/platform/wayland/layer_shell.rs:224`
- **What:** The handler has an empty body, so a surface the compositor closed (output removed, exclusive zone claimed by another client) stays in the host's registry with a dead surface.
- **Evidence:**
  ```rust
  fn closed(&mut self, _conn: &Connection, _qh: &QueueHandle<Self>, _layer: &LayerSurface) {}
  ```
- **Impact:** After an output hotplug or a fullscreen app taking the zone, the bar remains in the host list and every frame tries to present to a destroyed surface — validation errors every frame and a black bar where the panel should be.
- **Fix:** Remove the surface from the host set and drop its wgpu surface.

### `expand_exec` eats backslashes and expands `%f` in the wrong order
- **Score:** Medium
- **Location:** `crates/toolkit/toolkit-desktop/src/desktop/exec.rs:71`
- **What:** The tokenizer consumes `\` as an escape everywhere (a `.desktop` `Exec` uses `\\` for a literal backslash and only the quoting characters are escapable), and it substitutes `%f`/`%u` before removing the deprecated `%d`/`%D`/`%n`/`%N`/`%v`/`%m` codes.
- **Evidence:**
  ```rust
  '\\' => { let next = chars.next(); ... }
  ```
- **Impact:** A launch line containing a Windows-style path or a regex argument loses characters; and an argument that happens to contain `%f` inside a file name is expanded into a path, launching the wrong thing.
- **Fix:** Follow the Desktop Entry spec's quoting rules exactly and expand field codes in one pass, left to right.

### `Hidden=true` is parsed and ignored
- **Score:** Medium
- **Location:** `crates/toolkit/toolkit-desktop/src/desktop/entry.rs:118`
- **What:** The key is read into the struct but the menu builder never filters on it (it filters only on `NoDisplay`).
- **Evidence:**
  ```rust
  pub hidden: bool,   // read; no use site outside the parser
  ```
- **Impact:** Applications the user explicitly hid (`Hidden=true`, the mechanism `desktop-file-*` tools write) still appear in the launcher — a user-visible settings violation, and the freedesktop-specified way of masking an entry.
- **Fix:** Filter `hidden || no_display` when building the menu.

### Theme `Inherits` is applied last-first
- **Score:** Medium
- **Location:** `crates/toolkit/toolkit-desktop/src/desktop/icons.rs:132`
- **What:** The inheritance chain is collected into a stack and consumed without reversing, so the *last* listed parent is searched first.
- **Evidence:**
  ```rust
  let mut chain = Vec::new();
  ... chain.push(parent)      // never reversed before lookup
  ```
- **Impact:** The icon theme resolution order is inverted against the spec; an icon present in both parents resolves to the wrong artwork, so a dark theme inheriting `Adwaita,Dark` picks Adwaita for every shared icon.
- **Fix:** Reverse, or push-front.

### An empty `XDG_DATA_HOME` is treated as a directory name
- **Score:** Medium
- **Location:** `crates/toolkit/toolkit-desktop/src/desktop/paths.rs:44`
- **What:** The variable is used when *set* even if empty, whereas the spec says an empty value must be treated as unset.
- **Evidence:**
  ```rust
  if let Ok(dir) = env::var("XDG_DATA_HOME") { return PathBuf::from(dir); }
  ```
- **Impact:** A login session exporting `XDG_DATA_HOME=` (common in minimal greeters and test harnesses) makes the shell look for applications in `applications/` relative to the CWD — no applications found at all.
- **Fix:** Treat empty as unset.

### `Trash::home` builds `/.local/share/Trash` when `HOME` is unset
- **Score:** Medium
- **Location:** `crates/toolkit/toolkit-desktop/src/desktop/trash.rs:52`
- **What:** The path is joined onto `env::var("HOME").unwrap_or_default()`.
- **Evidence:**
  ```rust
  PathBuf::from(env::var("HOME").unwrap_or_default()).join(".local/share/Trash")
  ```
- **Impact:** Without `HOME` this resolves to the filesystem root; a delete-then-restore cycle fails, and a "move to trash" that then tries to create the directory attempts to write `/` (fails, but leaves the file operation half-done).
- **Fix:** Resolve via `dirs`/`xdg`, and error when no valid base exists.

### Unique trash filenames are generated with a truncate race
- **Score:** High
- **Location:** `crates/toolkit/toolkit-desktop/src/desktop/trash.rs:118`
- **What:** A name collision is resolved by appending a counter and testing `!exists()` before a `fs::write`, which is not atomic; and the write opens with truncation.
- **Evidence:**
  ```rust
  while dest.exists() { dest = with_counter(i); i += 1; }
  fs::write(&dest, contents)?;
  ```
- **Impact:** Two concurrent trashes (a multi-file delete, or two shell instances) can pick the same destination and the second overwrites the first — permanent loss of a file the user expected to be recoverable in the trash.
- **Fix:** `OpenOptions::new().create_new(true)` in a retry loop.

### `percent_decode` produces NUL bytes that later truncate a path
- **Score:** Medium
- **Location:** `crates/toolkit/toolkit-desktop/src/desktop/trash.rs:196`
- **What:** `%00` decodes into a `\0` inside a `PathBuf`, which then hits `CString` conversion or is silently truncated.
- **Evidence:**
  ```rust
  out.push(byte as char);
  ```
- **Impact:** A crafted `.trashinfo` yields a truncated path, so empty/restore operates on a *different* file than the entry names — a data-integrity bug in the trash view.
- **Fix:** Reject `%00` and validate the result as UTF-8 without NULs.

### SNI menus read the `as` signal body once and then listen on `s`
- **Score:** Medium
- **Location:** `crates/toolkit/toolkit-desktop/src/status_notifier/menu.rs:88`
- **What:** The initial `GetLayout` reply is parsed from the `(a(ia{sv})a{sv})` signature but the subscription that watches for updates registers on the `s` (string) form, so the two paths disagree about the payload.
- **Evidence:**
  ```rust
  let layout = parse_layout(&reply.body().deserialize::<(Layout,)>()?);
  ... proxy.receive_layout_changed()?.get(|_, (s,)| ...)   // wrong type
  ```
- **Impact:** Any tray application that updates its menu (a player changing tracks, a messenger's unread counter) produces a decode error swallowed by the `get` closure — the menu stays frozen at its first state, and the error is invisible.
- **Fix:** Use the same signature in both places, and log decode failures.

## toolkit-desktop — filesystem watchers and directories

### The inotify watcher set never reaps dead paths and its fallback thread panics
- **Score:** High
- **Location:** `crates/toolkit/toolkit-desktop/src/fs/watcher.rs:96` (`hosts`), `:164` (`serve_fallback_watcher`)
- **What:** `hosts` is a `HashMap<PathBuf, Watch>` that is inserted into but never pruned when a directory disappears, and the fallback polling thread calls `.expect()` on its send when the receiver has been dropped.
- **Evidence:**
  ```rust
  let _ = tx.send(change).expect("watcher channel");
  ```
- **Impact:** Watching a config directory (`~/.config`, application directories) accumulates one dead entry per ephemeral directory — a temp dir created and deleted per build. And a normal shutdown ordering (receiver dropped before the thread notices) panics a background thread, which with `panic = "abort"` kills the shell at exit.
- **Fix:** Remove on `IN_IGNORED`/`IN_DELETE_SELF`, and treat a closed channel as a normal stop.

### Directory creation races and per-verb connections in the app/entry service
- **Score:** Medium
- **Location:** `crates/toolkit/toolkit-desktop/src/desktop/actions.rs:144`, `:210`, `:268`, `:312`
- **What:** Each desktop action (open, open-with, reveal, copy-path) opens its own D-Bus connection and blocks on it, and the directory it writes into is created with `create_dir_all`+`write` rather than an atomic replace.
- **Evidence:**
  ```rust
  let conn = zbus::blocking::Connection::session()?;   // per verb
  ```
- **Impact:** Every context-menu action costs a session bus handshake (tens of milliseconds on a busy bus, and a visible stall in the UI thread), and an interrupted write leaves a half-written file that the next read parses.
- **Fix:** Share one connection; write to a temp file and rename.

## Totals and coverage

233 original findings in 8 sections. This is the inventory size, not the
current open count; status tags above are being reconciled against the current
worktree.

| Severity | Count |
| --- | --- |
| Critical | 15 |
| High | 74 |
| Medium | 106 |
| Low | 38 |

Coverage, per slice, of what was read end to end:

| Area | Files | Status |
| --- | --- | --- |
| `crates/core/riode-core` | 218 | read; reactive, DSL, layout, animation, tree/scene/images, runtime/frame, compile pipeline, damage, hot_reload, app runner all reviewed. Gaps: `dev/scrubber.rs` (partial), some `render/*` and `pipeline/compile/*` leaves, `command/{batch,plan}/tests.rs`. |
| `crates/core/riode-elements` | 60 | read; primitives, group, text, scroll, focus, input. |
| `crates/core/riode-shared` | 3 | read. |
| `crates/core/rstml` | 15 | read. |
| `crates/engines/riode-engine-wgpu` | 105 | read across two passes; `renderer/graph/*` only partially. |
| `crates/ui/riode-input` | 21 | read. |
| `crates/maio/*` | 18 | read across all six crates. |
| `crates/toolkit/*` | 26 crates | read for auth, bluetooth, dbus, desktop, intl, net, network, notifications, polkit, query, router, store, util. |
| `crates/riode-lint`, `crates/riode-project-lint`, `crates/riode-bench` | — | read. |

**Not covered before the sweep was stopped:** `crates/core/riode-primitives` (49 files), `crates/core/riode-property-schema` (4), `crates/core/riode-facade` (2), `crates/shims/*` (6), `crates/platforms/riode-platform-{android,ios,macos,windows}` (4), `crates/platforms/riode-platform-wayland` (10), and `crates/toolkit/riode-toolkit-{color,io,xdg,display,media,monitor,power,sound,tray,system,common,net}` — that is roughly 1 400 of the tree's files, so this document is a lower bound on the defect count, not a complete inventory.

Three reviewers for exactly those gaps were dispatched as the sweep was cut short; their results are not in this document.

The worktree now contains source changes and regression tests in multiple
crates. Focused Cargo tests were run during earlier work; test names are
recorded beside findings where available. Do not treat this inventory as fully
verified: untagged entries and `[PARTIAL]` sub-findings remain open. The latest
greetd changes have not yet been tested. `cargo lint` remains a pre-commit gate,
not an iteration check.
