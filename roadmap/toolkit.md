# toolkit.md — `crates/toolkit/`, application half: the six hook crates and their shared enablers

> `[ ]` open · `[!]` deferred, with the reason · `[?]` unverified · there is no `[~]` — see `.agents/roadmap-process.md`

The spec is `docs/research/desired-more-toolkit-api.md` (six crates: `util`, `store`, `net`,
`query`, `intl`, `router`, plus the enablers in `riode-toolkit-common`). The system half —
wayland, sound, the core input fixes, and the whole deferred inventory — is `toolkit-system.md`.
`riode-toolkit-macros` does not exist and is no longer needed: `Key` is blanket-implemented for
`Hash + Clone + Debug + 'static` (`riode-toolkit-common/src/key.rs`), so a key is a plain derive.

**Why most of this file is deferred (2026-12-12), and what ends the deferral.** A dependency sweep
of the whole tree found that of the six crates, only `riode-toolkit-net` has an in-tree consumer
(`riode-image-assets`, which uses `TcpTransport`), and even that path issues no request; `query`,
`store`, `intl`, `router` and `util` have zero dependents *today*. So the hardenings below each fix
a failure with no instance yet.

That word is the whole argument, so it carries the expiry: **the deferral lapses on the first
dependent**, not on a date or a review. A crate or app whose manifest names one of these crates, or a
`use` that reaches one, and the item is open again with an instance to point at — the same sweep that
deferred them answers the question in one `grep`. Between now and then the item stays listed rather
than deleted, because the defect is in the code, not in the roadmap: `https` is still refused by a
feature no manifest declares, `RetryPolicy` is still unreachable, a rebuild still re-reads the file.

The three that stay open are the ones where the crate's own truth is at stake regardless of who
calls it — its `https` refusal, its retry policy sitting unreachable, and a rebuild that re-reads
the file.

## riode-toolkit-net — the transport

- [ ] 🐛 **A TLS-capable transport, or a recorded refusal.** `TcpTransport` answers `https` with
  `NetError::Url("https needs a TLS backend; enable net-backend-tls")`, but no such feature exists —
  `crates/toolkit/riode-toolkit-net/Cargo.toml` declares only `default` and `ureq`, and ureq's own
  `tls` feature (rustls) is the only path to a TLS origin.
  - Why: the crate's own doc example uses `https://api.example.com`, so the documented usage cannot
    run through the std transport.
  - Where: `crates/toolkit/riode-toolkit-net/src/transport.rs` (the `https` guard, ~line 68),
    `src/backend/ureq.rs`, `src/backend/mod.rs`, `Cargo.toml`.
  - Gate: a loopback TLS fixture round-trips through the chosen backend
    (`cargo test -p riode-toolkit-net`), plus a test pinning the std transport's refusal message.
  - Needs: the decision — `rustls` only, or `native-tls` as a second feature. Nothing picks one.

  ```rust
  // before — the crate's own example, refused: the message names a feature Cargo.toml never had
  http.get("/status").send(&Cancel::never())?;   // Err(NetError::Url("…net-backend-tls"))

  // after — the same call site: the spelling does not change, the transport does
  http.get("/status").send(&Cancel::never())?;
  ```
- [!] 🐛 **A total timeout budget.** `Limits` carries `connect`, `read` and `max_body` only
  (`src/transport.rs`; defaults 5 s / 30 s / 8 MiB), so a slow-drip server holds a request open for
  roughly `read × chunk-count`.
  - Why: a bounded pool (`src/pool.rs`) whose slots can be pinned indefinitely is not bounded.
  - Where: `src/transport.rs` (`Limits`, `exchange`), `src/client.rs`.
  - Gate: a fixture sending one byte just inside the read timeout per interval aborts with
    `NetError::Timeout { phase }` within the total budget.
  - Deferred 2026-12-12, conditionally: no crate or app in this tree depends on this one today
    (`grep` for dependents returns zero), so the failure it fixes has no instance yet. The deferral
    lapses on the first dependent — see the note at the top of this file.
- [ ] 🐛 **Wire `RetryPolicy` into something, or delete it.** `src/middleware.rs` implements
  `RetryPolicy::verdict`, `retry_after`, `parse_http_date` and `exchange_with_retry`; nothing in
  `src/client.rs` calls any of them (`Http` holds a rewrite chain only).
  - Why: the retry contract is tested but unreachable, and the facade doc still claims `on_status`
    retry is deferred, which contradicts the file.
  - Where: `src/middleware.rs`, `src/client.rs`, `src/lib.rs` (crate doc "Deferred" line).
  - Gate: either an `Http` builder method installing the policy with a test that a 503 +
    `retry-after` produces two exchanges, or the module is gone and the crate doc says so.
- [!] 🐛 **Decide compression and multipart bodies.** Both are specced and neither exists: §3.8's
  transport table rows `gzip`/`brotli` behind `net-compression` (`flate2` / `brotli`), and §3.2's
  body row lists `.multipart(..)`. The crate doc instead files both under "Deferred … §3.9", a list
  that refuses async APIs, an interceptor registry, retry inside `send`, HTTP/2 + WebSockets and a
  default-on cookie jar — and neither of these two.
  - Why: the doc sends the reader to a refusal list that never mentions them, so "refused" and
    "specced but unbuilt" read the same.
  - Where: `src/lib.rs` crate doc, `docs/research/desired-more-toolkit-api.md` §3.2 and §3.8.
  - Gate: a `net-compression` feature round-trips a gzip fixture through `send`, and `.multipart(..)`
    frames a boundary body — or the two spec rows go and the crate doc stops naming them.
  - Deferred 2026-12-12, conditionally: no crate or app in this tree depends on this one today
    (`grep` for dependents returns zero), so the failure it fixes has no instance yet. The deferral
    lapses on the first dependent — see the note at the top of this file.

## riode-toolkit-query — the request cache

All five are named in `src/lib.rs`'s "Deferred" paragraph and specced in
`docs/research/desired-more-toolkit-api.md` §4.3–§4.11.

- [!] 🐛 **Eviction, and a key index that survives a fingerprint collision.** The cache looks an entry
  up by 64-bit fingerprint and never compares the key (`src/client.rs`), and `gc_after` does not
  exist, so an unobserved entry lives until the process ends.
  - Why: two colliding keys serve each other's data, and a long-lived bar grows without bound.
  - Where: `src/client.rs` (entry map), `src/entry.rs` (`updated_at`; no observer count exists yet,
    so `gc_after` needs one).
  - Gate: two hand-built colliding fingerprints get two entries (`HashMap<u64, Vec<Slot>>` + an
    `Any` comparison is the shape that works); a `ManualClock` test drops an unobserved entry past
    `gc_after`.
  - Deferred 2026-12-12, conditionally: no crate or app in this tree depends on this one today
    (`grep` for dependents returns zero), so the failure it fixes has no instance yet. The deferral
    lapses on the first dependent — see the note at the top of this file.
- [!] 🧭 **`use_infinite_query` — cursor-paged reads with a flattened view.**
  - Why: every paginated list hand-rolls the concatenation and the done flag.
  - Where: new `src/infinite.rs`; `src/entry.rs` for the cursor.
  - Gate: §4.9's termination and flattening behaviour under a counting fetch closure.
  - Deferred 2026-12-12, conditionally: no crate or app in this tree depends on this one today
    (`grep` for dependents returns zero), so the failure it fixes has no instance yet. The deferral
    lapses on the first dependent — see the note at the top of this file.

  ```rust
  // before — the append, the cursor and the done flag are the caller's, per list
  let all = use_signal(Vec::<Item>::new());
  let page = use_query("feed").fetch(|_key, cancel| load_page(None, cancel)).call();
  use_effect(move || {
      if let Some(items) = page.data.get() { all.update(|v| v.extend(items)); }
      Box::new(|| ())
  });

  // after — §4.9: the hook owns the cursor, the append and the done flag
  let feed = use_infinite_query(FeedKey).page(load_page).call();
  feed.all_items.get();    // the flattened `<for>` input
  feed.next_page();        // `has_more` comes from the page's own cursor
  ```
- [!] 🧭 **`use_queries` — several queries at once, one status.**
  - Why: §4.10; a pane with four independent reads composes four `status` signals by hand today.
  - Where: a new module beside `src/query.rs`.
  - Gate: per-key status aggregation, with one failing key not clearing the others' data.
  - Deferred 2026-12-12, conditionally: no crate or app in this tree depends on this one today
    (`grep` for dependents returns zero), so the failure it fixes has no instance yet. The deferral
    lapses on the first dependent — see the note at the top of this file.

  ```rust
  // before — nothing: two reads, and "one status" is two signals compared by hand per frame
  let (a, b) = (use_query("a").fetch(load).call(), use_query("b").fetch(load).call());

  // after — the tuple is the whole API; `any_error` is a projection over it
  let pane = use_queries((use_query("a").fetch(load), use_query("b").fetch(load)));
  ```
- [!] 🧭 **The persistence adapter — cache entries to and from a store scope.** `riode-toolkit-query`
  has no `serde` dependency, so nothing bridges to `riode-toolkit-store`.
  - Why: §4.11's offline cold start is the whole reason `store`'s cache scope exists.
  - Where: new `src/persist.rs`, gated by `KeyPattern` and max age.
  - Gate: round-trip through a temp dir; an expired entry and a version-mismatched entry are both
    rejected rather than served.
  - Deferred 2026-12-12, conditionally: no crate or app in this tree depends on this one today
    (`grep` for dependents returns zero), so the failure it fixes has no instance yet. The deferral
    lapses on the first dependent — see the note at the top of this file.

  ```rust
  // before — no bridge: each entry is read out and hand-encoded into a cache scope
  let disk = use_storage(Scope::Cache);
  let users = use_query_client().get_data::<Users, Vec<User>>(&Users::All);
  disk.write("users.all", serde_json::to_vec(&users).unwrap());

  // after — §4.11: one attach; `only` and `max_age` are the privacy and age rules
  QueryPersister::attach(use_query_client())
      .store(use_storage(Scope::Cache))
      .only(&Users::All)
      .max_age(Duration::from_secs(86_400))
      .call();
  ```
- [!] 🧭 **Refetch policies: focus, reconnect, interval.** `stale_after` and `when` exist; the three
  triggers do not, and `use_online` (`riode-toolkit-net/src/connectivity.rs`) has no consumer.
  - Why: §4.3's `refetch_on_reconnect` is the documented answer to a laptop waking.
  - Where: new `src/policy.rs`, `src/client.rs`.
  - Gate: `ManualClock` interval tests, and a `use_online` flapping fixture for reconnect.
  - Deferred 2026-12-12, conditionally: no crate or app in this tree depends on this one today
    (`grep` for dependents returns zero), so the failure it fixes has no instance yet. The deferral
    lapses on the first dependent — see the note at the top of this file.

  ```rust
  // before — nothing: `use_online` has no consumer, so the trigger is hand-wired
  use_effect(move || { if use_online().get() { unread.refetch(); } Box::new(|| ()) });

  // after — the trigger is the policy, and focus and interval join it there
  let unread = use_query("mail.unread").fetch(load).refetch_on_reconnect().call();
  ```

## riode-toolkit-store — scoped persistence

- [!] 🧱 **External-edit watching.** The crate doc names `notify` + `MtimeWatch` as deferred; nothing in
  `src/` reads an mtime, so a value edited outside the process never reaches a live signal.
  - Why: a settings file edited with `$EDITOR` is what separates "a file per config" from installed.
  - Where: new `src/watch.rs` over `riode-toolkit-common`'s `MtimeWatch`
    (`crates/toolkit/riode-toolkit-common/src/watch.rs`); `src/value.rs` for the live re-read.
  - Gate: a test writes the file out of band, pumps, and the signal updates once.
  - Deferred 2026-12-12, conditionally: no crate or app in this tree depends on this one today
    (`grep` for dependents returns zero), so the failure it fixes has no instance yet. The deferral
    lapses on the first dependent — see the note at the top of this file.
- [!] 🐛 **The cross-process writer lock.** Deferred by name in `src/lib.rs`; two shells writing one
  scope interleave today.
  - Why: a half-written record is data loss, and "did the file change" has no cross-process answer.
  - Where: `src/storage.rs` alongside `src/backend/files.rs` (atomic replace already exists).
  - Gate: a forked second process writing the same scope serialises or reports contention.
  - Deferred 2026-12-12, conditionally: no crate or app in this tree depends on this one today
    (`grep` for dependents returns zero), so the failure it fixes has no instance yet. The deferral
    lapses on the first dependent — see the note at the top of this file.
- [!] 🐛 **LRU eviction under a byte budget for the cache scope.** `Scope::Cache` honours a TTL
  (`use_cached`) but no size budget.
  - Why: a cache with no ceiling is a disk leak on a long-lived bar.
  - Where: `src/scope.rs`, `src/storage.rs`.
  - Gate: a tiny byte budget evicts least-recently-used entries and never evicts a `Persistent` key.
  - Deferred 2026-12-12, conditionally: no crate or app in this tree depends on this one today
    (`grep` for dependents returns zero), so the failure it fixes has no instance yet. The deferral
    lapses on the first dependent — see the note at the top of this file.
- [ ] ⚡ **`use_record` re-reads and re-migrates on every rebuild.** `UseRecord::call` (`src/record.rs`)
  runs `load()` unconditionally — a file read plus every migration step — before it takes its
  signals; `use_persist` guards the same read behind a `use_cell` flag (`src/persist.rs`) and pins it
  with `a_rebuild_does_not_reload_the_file_over_a_fresh_edit`.
  - Why: a v1→v3 migration run once per build for a value that cannot have changed.
  - Where: `src/record.rs` (`call`, `load`), `src/persist.rs` (the guard to copy).
  - Gate: a counter around the migration closure stays at one across three builds.

## riode-toolkit-common — the enablers

- [!] 🐛 **`Shared::set` semantics, documented or fixed.** A handle taken before a `set` keeps the old
  value; only `set_clock` documents this, and `ClockSlot` is the write-through pattern to copy.
  - Why: any crate calling `Shared::with` can hold a stale `Rc` after a hot-reload swap.
  - Where: `crates/toolkit/riode-toolkit-common/src/shared.rs`, `src/clock.rs`.
  - Gate: either a `set` every existing handle sees, or one doc paragraph on `Shared::set` plus a
    test pinning the stale-handle behaviour.
  - Deferred 2026-12-12, conditionally: no crate or app in this tree depends on this one today
    (`grep` for dependents returns zero), so the failure it fixes has no instance yet. The deferral
    lapses on the first dependent — see the note at the top of this file.
## riode-toolkit-util — the trivial hooks

## riode-toolkit-intl — messages, formats, zones

- [!] 🐛 **`TimeZone::system` must not name an unnamed zone `Etc/UTC`.** `src/zone.rs` falls back to the
  literal string, which then formats as if the host were on UTC.
  - Why: a wrong zone label is worse than an absent one, and the fallback hides a missing tz
    database.
  - Where: `crates/toolkit/riode-toolkit-intl/src/zone.rs` (`system`), `src/datetime.rs`.
  - Gate: an unnameable system zone yields `None` (or a documented "local" label) while the offset
    stays correct; asserted against a `posix/` `TZ` fixture.
  - Deferred 2026-12-12, conditionally: no crate or app in this tree depends on this one today
    (`grep` for dependents returns zero), so the failure it fixes has no instance yet. The deferral
    lapses on the first dependent — see the note at the top of this file.

  ```rust
  // before — an unnamed zone is given the literal name `Etc/UTC`: the offset is right, the label
  // is a lie, and a missing tz database is invisible
  let zone = TimeZone::system();
  zone.name();                // "Etc/UTC" for a host on a bare offset

  // after — the Gate's first option: no zone rather than a wrong name
  let zone = TimeZone::system();   // Option<TimeZone>
  zone.map(|zone| zone.name());    // None when the zone cannot be named
  ```
- [!] ⚡ **Stop allocating a locale tag `String` per formatter lookup.** Every decimal/datetime lookup
  builds a fresh tag.
  - Why: a table of formatted numbers allocates once per cell per frame.
  - Where: `crates/toolkit/riode-toolkit-intl/src/formats.rs`, `src/formatting.rs`, `src/number.rs`.
  - Gate: a counting allocator over 1 000 `number(...)` reads allocates a constant number of times,
    not once per read.
  - Deferred 2026-12-12, conditionally: no crate or app in this tree depends on this one today
    (`grep` for dependents returns zero), so the failure it fixes has no instance yet. The deferral
    lapses on the first dependent — see the note at the top of this file.

## riode-toolkit-router — typed navigation

- [!] 🧱 **Wire `Router::restore` to the session scope.** `restore(route)` exists (`src/router.rs`) and
  the crate does not depend on `riode-toolkit-store`, so "reopen where I was" is entirely the
  caller's job.
  - Why: the history-capacity design assumes a persisted location; today every shell hand-rolls the
    store join.
  - Where: `crates/toolkit/riode-toolkit-router/src/router.rs`,
    `crates/toolkit/riode-toolkit-store/src/persist.rs` (`use_persist` is the intended join).
  - Gate: a headless example restores a location in a second runtime sharing one session scope.
  - Deferred 2026-12-12, conditionally: no crate or app in this tree depends on this one today
    (`grep` for dependents returns zero), so the failure it fixes has no instance yet. The deferral
    lapses on the first dependent — see the note at the top of this file.

## Decisions that bind

- Async IO is refused, not deferred: every call blocks on a backend thread and is marshalled through
  `Bridge`; no `tokio` anywhere.
- HTTP/2, WebSockets, a default-on cookie jar, a global interceptor registry and auto-retry inside
  `send` are refused (`desired-more-toolkit-api.md` §3.9). Retry policy belongs to `query`, where the
  key and the cache live.
- A non-2xx response is a value, not an error, unless `error_for_status()` is called — that is what
  lets `query` decide retry in one place.
- `use_http_client` configuration is first-wins by design: the client is shared per runtime, so a
  second configuration cannot apply. Documented, not a defect.
- Five separate signals per query entry, not one `Signal<QueryState<T>>`: one value would wake a
  spinner when data lands.
- Array keys, Suspense, structural sharing, normalising entity caches and implicit invalidation are
  refused (`desired-more-toolkit-api.md` §4.12).
- Fluent for messages, ICU4X *per domain* (`icu_decimal`, `icu_list`, `icu_collator`,
  `icu_datetime`) rather than the `icu` facade; zoneinfo is read from the system, never embedded. The
  style vocabulary, the relative-time buckets and the 1024-byte ladder stay this crate's policy, not
  a dependency's.
- A missing translation renders the key, never an empty string. FTL forbids a dot in a message id, so
  built-in ids are hyphenated and `Catalog::format` folds dots to hyphens on a second attempt.
- A duration joins with the ICU *unit* list pattern, not the conjunction pattern: "1 h, 2 min".
- `Session` means "survives a reload, dies with the process".
- The store's model is a value per key with no index; `use_db` is not a `store` milestone.
- Toolkit state lives in a per-runtime, `Weak`-keyed registry (`common::Shared`), not a core runtime
  slot: a dropped runtime's weak stops upgrading, so a reused address cannot inherit its values.
- Keys are blanket-implemented over `Hash + Clone + Debug`; invalidation is an explicit `KeyPattern`
  predicate, not an array prefix.
- Guards and loaders register once, inside the per-runtime initialiser; a guard registered per build
  would be evaluated per frame. A modal is a history entry, not a second stack.
- A test never sleeps and never boots an engine: `ManualClock`, a loopback fixture, a mock bus, a
  temp dir. Counting closures over spies, golden tables for formatting.
- Quickshell is the reference, not the dependency: its protocol edge cases and known bugs are read
  from source and asserted as behaviour tests, never ported.
