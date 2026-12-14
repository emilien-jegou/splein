# Reactive resource

A resource reruns work when its tracked inputs change, exposes loading and results, and stops
delivering results when its owner leaves. Blocking workers and Rust futures remain distinct.

## p1

- [ ] 🧭 **Add reactive `use_resource`** — a component provides a future-producing closure; reads
  while the future is polled define the resource's dependencies and changes restart the work.
  - Why: fetching a user by a changing ID should not restart on an unrelated component rebuild.
  - Where: `crates/core/riode-core/src/reactive/{task,hooks,runtime}.rs`, executor integration.
  - Gate: a controlled future reads signals before and after an await; changing either restarts it,
    inactive branch dependencies are removed, and unrelated writes do not restart it.
  - Needs: an executor/waker, scoped observer per poll, `reactive-call-reads.md` and the owner
    lifecycle in `custom-hooks.md`; do not present future support as already implemented.
  ```rust
  // before — blocking work without reactive request tracking
  let user = use_async(move || fetch_user_blocking(id));
  // after — proposed future restarts when user_id changes
  let user = use_resource(move || async move { fetch_user(user_id()).await });
  ```

- [ ] 🧭 **Define results, refresh and controls** — expose pending, result, restart and cancellation,
  retaining typed application errors and distinguishing them from worker/executor failures.
  - Why: callers need to render loading and failures and know whether a previous value remains while
    refreshing; `use_async` currently returns `Ready(Result<…>)`.
  - Where: `crates/core/riode-core/src/reactive/task.rs` and the resource handle.
  - Gate: application-style probes assert initial loading, success, typed failure, refresh, explicit
    restart and cancellation, including the exact previous-value policy.
  - Needs: preserve `use_async`'s existing `Ready(Result<…>)` or provide an explicit migration;
    do not silently flatten it into another enum.
  ```rust
  // before — application Result stays inside Ready
  match user.get() { AsyncValue::Ready(result) => handle(result), _ => {} }
  // after — resource exposes a documented loading/result state
  match user.read() { /* pending, success or typed application error */ }
  ```

- [ ] 🐛 **Prevent obsolete task delivery** — associate work with an owner and generation, cancel
  superseded runs when possible and discard late completions even if work cannot be interrupted.
  - Why: older work must not overwrite newer data or reach an unmounted component; rejected or
    panicked workers must not leave the resource loading forever.
  - Where: `crates/core/riode-core/src/reactive/task/{pool,deferred}.rs`, `reactive/task.rs`.
  - Gate: controlled workers finish in reverse order, cancel during work, panic, are rejected and
    finish after unmount; assert no stale writes and a defined observable outcome.
  - Needs: preserve cooperative cancellation and integrate with `custom-hooks.md` teardown.

## p2

Compare `crates/toolkit/riode-toolkit-query` before introducing cache or retry policy: a core
resource's execution lifecycle and a query cache are different responsibilities.
