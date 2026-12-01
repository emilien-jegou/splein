# more-toolkid.md — the *other* toolkits: what the web ecosystem has that we don't

`toolkit-roadmap.md` / `desired-toolkit-api.md` cover **quickshell parity**: sound,
power, network, bluetooth, media, tray, auth, xdg, wayland, compositor. All of
that is *system integration* — hooks that talk to a daemon.

This document covers the other half, the half quickshell never had: **the
application toolkit**. Every shell — a launcher, a settings pane, a mail widget,
a matrix client, a dashboard pulling an API — ends up rebuilding the same
machinery that the JS ecosystem solved years ago: a request cache, persisted
state with migrations, tables, virtualization, forms, keybindings, focus
management, i18n. Today in Riode each of those is hand-rolled per widget, or not
written at all.

> **Status (2026-11-30):** six of these were selected for implementation —
> `util`, `store` (persistent + session), `net`, `query`, `intl`, `router`.
> Their API is specced in `desired-more-toolkit-api.md` and their build order in
> `more-toolkit-roadmap.md`. Everything else below stays **research**.

The inspirations are named per section: **TanStack** (Query, Table, Virtual,
Router, Form), **SWR**, **axios**, **Zustand / Jotai / Redux**, **IndexedDB /
Dexie / `idb-keyval`**, **react-hook-form / Zod**, **XState**, **react-use /
usehooks-ts**, **dnd-kit / react-dnd**, **react-aria**, **i18next / FormatJS**,
**cmdk / fuse.js**, **sonner**, **react-hotkeys-hook**, **comlink**. Rust-side
precedents where they exist (fjall, ureq, ron) are named too, because we do not
need a JS-shaped mechanism, only a JS-shaped *contract*.

Two rules carry over unchanged from `desired-toolkit-api.md`, and everything
below obeys them:

- **A signal is the state; a hook is the subscription.** No proxy objects, no
  `Q_PROPERTY`-style notify, no invisible re-render machinery.
- **Availability is a signal.** A backend that is absent degrades to inert
  state, never a panic. Every hook keeps the `Availability` head.

The one new rule this document adds:

- **A cache is not a component.** React can hang a cache off a module because
  module state is per-process and React tolerates it. Riode cannot: reactivity
  is thread-local and several runtimes live in one process (every test builds
  one). Caches, stores, and connection pools are therefore **runtime-owned**,
  allocated once per `ReactiveRuntime` and reachable without a component scope.
  §0.1 is the plumbing that makes this legal; nothing else here works without
  it.

---

## 0. Audit — what actually exists today

Only three toolkit crates exist (`crates/toolkit/`): `common`, `dbus`, `io`.
Everything else in `toolkit-roadmap.md` is unbuilt. On the core side the
reactive layer is in better shape than the toolkit list suggests.

### 0.1 Present and load-bearing

| Surface | Where | What it gives us |
|---|---|---|
| `use_signal`, `use_signal_keyed` | `crates/core/riode-core/src/reactive/hooks.rs` | Component-scoped state with slot recall and a stable identity; the keyed variant panics on aliasing, which is the corpus's whole hook discipline |
| `Signal::watch` | `reactive/watch.rs` | Untracked per-write subscription (event, not effect replay) |
| `Computed` | `reactive/computed.rs` | Memoized derivation, lazily refreshed, deallocation-safe |
| `use_effect`, `use_effect_post_layout` | `reactive/hooks.rs` | Body-scoped tracked effect with a teardown |
| `use_async` | `reactive/hooks.rs`, `reactive/task.rs` | `Signal<AsyncValue<T>>` for a **one-shot** piece of work |
| `spawn_task`, `spawn_task_with`, `TaskHandle` | `reactive/task.rs` | Off-thread work applied on the reactive thread; explicit cancel |
| Worker pool | `reactive/task/pool.rs` | 1–4 shared threads, panic-isolated per job |
| `use_frame_clock`, `use_interval`, `use_timeout`, `use_interval_toggle`, `use_playback` | `reactive/hooks.rs` | Time, but only *forward* time — nothing that can be advanced by a test |
| `use_window_size` | `reactive/hooks.rs` | Viewport as a signal |
| `Context` / `Ctx` / `Provider` / `initContext!` | `reactive/context.rs` | Provide/use across the tree, resolved **during node evaluation only** |
| `use_scroll`, `ScrollHandle` | `crates/core/riode-elements/src/scroll/handle.rs` | Scroll position + commands |
| `virtual_view.rs` | `.../scroll/virtual_view.rs` | Row windowing, welded to the scroll view |
| `use_gesture`, `use_input`, `use_reduced_motion` | `crates/ui/riode-input` | Pointer/keyboard events, motion preference |
| `Bridge`, `Availability`, `Poll`/`PollWarden`, `HookError` | `crates/toolkit/riode-toolkit-common` | The backend-thread marshal, the availability head, poll leases, the error vocabulary |
| `Process`, `FileView`, `JsonConfig`, `Socket`, `SocketServer`, `use_wall_clock` | `crates/toolkit/riode-toolkit-io` | Spawn/lines/exit, small files as reactive text with atomic writes, typed JSON config, unix stream client+server, UTC wall clock |

### 0.2 The gaps this document addresses

Concretely, none of the following exist anywhere in the workspace:

- **No HTTP client at all.** `grep` over every `Cargo.toml` finds no `reqwest`,
  `ureq`, `hyper`, `curl`, or `tokio` (the only hits are in
  `keep_dont_delete/` and a parked `.delta` worktree of the old `splein` app).
  There is no way to fetch a URL, so there is no request cache either.
- **`use_async` is not a query.** It takes an `FnOnce`, `take()`s it out of a
  `RefCell`, and never runs it again: no key, no cache, no sharing between two
  call sites asking the same thing, no stale policy, no refetch, no retry, no
  dedupe of concurrent requests, no invalidation, no optimistic write. It is
  `fetch()` once in an effect — the thing TanStack Query exists to replace.
- **No persistence beyond config files.** `JsonConfig` is a *typed whole-file*
  store: perfect for a settings file, useless as a KV store, a record store, a
  session scope, an evictable cache, or a backing store for the query cache.
  (The workspace does depend on `fjall` and `fs4` — via `maio`'s `.maiodb`
  journal and its file locks — so the hard parts are proven, just not exposed.)
- **No cross-component store.** Zustand/Jotai have no analogue: `Context` is the
  only shared-state channel and it only resolves during node evaluation, so a
  handler or an effect cannot read it.
- **No table abstraction.** Sorting/filtering/paging exists nowhere; each
  settings list re-sorts in a component body.
- **No headless virtualization.** `virtual_view.rs` windowing is inside the
  scroll view element, so a non-scrolling virtual list (a launcher's results, a
  laddered event log) cannot reuse it.
- **No form state.** No dirty/touched/validation/submit lifecycle; every input
  in the examples wires its own `Signal<String>` and its own error string.
- **No shortcuts.** No chord parsing, no scopes, no conflict detection, no
  keymap-as-data for a help overlay.
- **No focus management.** No focus trap for overlays, no restore, no roving
  tabindex for menus, no typeahead. This is the single largest a11y hole.
- **No i18n.** No message catalogs, no plural rules, no locale signal, no
  collation — and `io/clock.rs` documents "UTC for now: local-zone handling
  lands later", i.e. no timezone story either.
- **No state machines.** Every multi-step flow (wifi connect, PAM conversation,
  bluetooth pairing) is hand-written flags — exactly the shape XState removes,
  and `toolkit-roadmap.md` §1.5 calls NetworkManager's state mapping "the
  research goldmine" without having a place to put it.
- **No fuzzy search.** A launcher ranks by `contains`, so it ranks badly.
- **No observe/measure hooks.** `ElementRef` exists with a geometry snapshot
  and no `use_element_size` to read it reactively.
- **No devtools.** No visibility into caches, poll leases, bridge backpressure,
  or hook allocation.

---

## 1. The plumbing every toolkit needs first

These are not toolkits; they are the contracts the toolkit family shares. Three
of the four are additions to `riode-toolkit-common` (no core change); §1.1 is
the one proposed core change, and it is proposed, not made — per the
coordination rule in `toolkit-roadmap.md`.

### 1.1 Runtime-owned singletons (`Shared`) — *needs a core slot*

```rust
// Responsibility: Values allocated once per reactive runtime and reachable without a scope.

// crates/toolkit/riode-toolkit-common/src/shared.rs
pub struct Shared<T> { cell: Rc<OnceCell<T>> }   // OnceCell from std

impl<T> Shared<T> {
    /// The value for this runtime, constructed on first call. Stable across
    /// component rebuilds and across components; per-runtime, never global —
    /// every test that builds a runtime gets its own.
    pub fn with(runtime: &Rc<RefCell<ReactiveRuntime>>, init: impl FnOnce() -> T) -> Rc<T>;
}
```

The storage has to live on the runtime, because the runtime is the only object
every hook already holds. `ReactiveRuntime` has no extension slot today, so this
is a small core change: `extensions: RefCell<HashMap<TypeId, Box<dyn Any>>>`
with typed access. Without it, every one of the toolkits below either (a) makes
its cache a `thread_local!` (wrong: two runtimes on one thread share it, which
breaks the test story in `toolkit-roadmap.md` §Testing), or (b) forces user code
to thread a handle through every prop (wrong: that is the prop drilling
`Context` exists to remove).

Why React gets away with module state and we do not: React's cache is also
process-global, and React users live with it (this is why `QueryClient` leaks
between tests, which is a well-known annoyance in the TanStack test docs). We
can be correct here for free.

`QueryClient`, `StoreRegistry`, `ConnectionPool`, `Keymap`, `ToastQueue`, and
`Machines` are all `Shared`.

### 1.2 `Clock` — injectable time

`stale_time`, `gc_time`, `retry_delay`, `debounce`, `ttl` and backoff are all
time arithmetic, and a test that verifies them must not sleep.

```rust
// crates/toolkit/riode-toolkit-common/src/clock.rs
pub trait Clock {
    fn now(&self) -> Instant;
}
pub struct SystemClock;
#[cfg(any(test, feature = "test-clock"))]
pub struct ManualClock;   // now() advances only when the test says so
```

Every timer-sensitive toolkit takes `Rc<dyn Clock>` from the runtime's `Shared`
slot, defaulting to `SystemClock`. `io/clock.rs`'s wall clock keeps its own
period (it is a *display* clock, not a scheduler) but `use_relative_time`
(§2.9) reads it.

### 1.3 `Equality` — how selectors decide "unchanged"

```rust
// crates/toolkit/riode-toolkit-common/src/equality.rs
pub enum Equality { Always, Never, Shallow, Deep }
```

React's `useSyncExternalStore` needs an `isEqual` per selector or it re-renders
on every store write; `motion` needs it per prop. Riode's `Computed` compares by
identity today, which is right for `f32` and wrong for `Vec<Row>` recomputed
into a fresh allocation on every tick. `use_query(select = …, equality =
Equality::Shallow)` and `use_store(select = …)` take one. `Shallow` for
`Vec<f32>`/`Vec<Row>` compare, `Deep` behind an opt-in, `Always` for "the value
is cheap, don't bother" — the default, so nothing gets slower unless asked.

This also fixes an existing smell: `Signal::set` fires subscribers on an equal
write, with `set_if_changed` as the escape hatch. A `Signal::set_eq(value,
Equality)` is the general form and the selector hooks are its first consumers.

### 1.4 `Key` — a hashable query identity with prefix matching

TanStack Query keys are arrays and invalidation is a prefix match over them.
Rust can do better: a key is a struct, and "invalidate every user" is a *pattern*,
not a truncated array.

```rust
// crates/toolkit/riode-toolkit-common/src/key.rs
pub trait Key: Clone + 'static {
    fn hash_into(&self, state: &mut dyn std::hash::Hasher);
}

/// A key that can also answer "does this concrete key fall under me?".
/// `invalidate(&Users)` clears `Users { id: 3 }`, `Users { id: 9 }`, …
pub trait KeyPattern<K: Key> {
    fn matches(&self, key: &K) -> bool;
}
```

Deriving: `#[derive(Key)]` on a plain struct hashes its fields; `#[derive(Key,
pattern = …)]` on the *shape* enum generates `matches`. Two concrete keys hash
equal iff they are the same request — the whole cache contract in one line, and
the failure mode is at the derive, not at runtime.

### 1.5 `Cancel` — cooperatively abortable work

`TaskHandle::cancel` sets a flag *after* the work is queued; a request already
in an HTTP read has no way to notice. Queries abort (a keystroke invalidates a
search), so the token has to travel into the work.

```rust
// crates/toolkit/riode-toolkit-common/src/cancel.rs
pub struct Cancel(Arc<AtomicBool>);
impl Cancel { pub fn is_cancelled(&self) -> bool; pub fn on_cancel(&self, f: impl Fn() + Send + 'static); }
```

`HookError::Cancelled` joins `Unavailable | Disconnected | Backend(..)` so a
cancelled fetch is a value, not a log line.

---

## 2. The catalog

Ordered cheapest-first where a later toolkit depends on an earlier one. Every
crate follows the family rules: `crates/toolkit/riode-toolkit-<name>`, facade
`src/lib.rs` re-exporting `src/hooks.rs`, ≤250 code lines per file, a
responsibility header, `#[instrument(skip_all, fields(…))]` on every external
call, `Availability` on every hook struct that has a backend, and `cargo test -p
riode-toolkit-<name>` as its whole test story.

### 2.1 `query` — `tk-query`: the request cache (TanStack Query, SWR)

The single most valuable item in this document. `use_async` is fire-once; a
shell needs *shared, keyed, cached, invalidatable* reads.

```rust
// TanStack Query
const { data, error, status, isFetching, refetch } = useQuery({
  queryKey: ['user', id],
  queryFn: ({ signal }) => axios.get(`/api/u/${id}`),
  staleTime: 30_000, gcTime: 300_000, retry: 3,
  placeholderData: keepPreviousData,
});

// Riode — the hook call is the builder; the value is a handle, like use_scroll
#[derive(Clone, PartialEq, Eq, Hash, Key)]
struct UserKey { id: u64 }

let user = use_query(UserKey { id })
    .fetch(|key, cancel| net.get(format!("/api/u/{}", key.id)).json::<User>(cancel))
    .stale_after(Duration::from_secs(30))
    .gc_after(Duration::from_secs(300))
    .retry(Retry::times(3).backoff(Backoff::Exponential { base: 200, cap: 10_000 }))
    .keep_previous_data()                       // the search-as-you-type case
    .call();

user.data.get();        // Option<User>
user.status.get();      // QueryStatus::Pending | Success | Error
user.fetching.get();    // bool — background refetch in flight
user.stale.get();       // bool — past stale_after
user.error.get();       // Option<HookError>, never a panic
user.updated_at.get();  // Option<Instant>
user.refetch();         // ignore stale_after, fetch now
user.set_data(|d| …);   // optimistic local write, no request
```

What the cache must do, each line a test:

- **Key dedupe.** Two components mounting `UserKey { id: 3 }` in the same frame
  issue **one** request; both get the same `data`.
- **Stale-while-revalidate.** A fresh key returns cache immediately and does not
  fetch; a stale key returns cache immediately *and* fetches; `fetching` is true
  meanwhile, `data` keeps its old value (this is what `keep_previous_data` is
  for, and it is the default for a stale refetch).
- **`gc_after`.** An unobserved entry is dropped after `gc_after` of no
  observers. `Poll`'s warden logic is the model: unread costs nothing.
- **Retry policy.** `Retry::times(n)` only on retryable failures (5xx, network,
  timeout) — never 4xx; `Retry::until(predicate)`; `Backoff::Fixed |
  Exponential{jitter}`; `Retry-After` honoured when present.
- **`when(signal)`** — TanStack's `enabled`. A dependent query does not fire
  until its input exists; the input's own read is the subscription, so this is
  one `Option` join, not a scheduler.
- **`select(..)` + `Equality`** — the projection is a `Computed`, so a widget
  watching one field does not wake on an unrelated field's change.
- **Refetch policies.** `refetch_on_focus` (§2.17), `refetch_on_reconnect`
  (§2.2), `refetch_interval` (`Poll::Every`, gated by `Clock`).
- **`QueryClient`** — the imperative face, from `Shared<QueryClient>` (§1.1):
  `prefetch(key, fetch)` (a launcher warming a profile before you click),
  `invalidate(&pattern)` (a prefix match via `KeyPattern`, §1.4),
  `set_data`/`get_data` (a write landed over IPC, seed the cache),
  `cancel(key)`, `entries()` (devtools, §2.21).

```rust
let client = use_query_client();
client.invalidate(&Users);                 // every user key, any id
client.invalidate(&UserKey { id: 3 });     // exactly one
client.prefetch(UserKey { id: 3 }, |k, c| net.get(…).json::<User>(c));
```

**Mutations** — the write half, and the only place optimistic UI is allowed to
live:

```rust
// TanStack's useMutation + onMutate/onError rollback
let save = use_mutation()
    .run(|input: Profile, cancel| net.put("/api/me").json(input, cancel))
    .optimistic(|input, cache| cache.set_data(MeKey, |m| merge(m, &input)))
    .on_success(|_, client| client.invalidate(&MeKey))
    .call();

save.run(profile);
save.state.get();     // Idle | Pending | Success(T) | Error(HookError)
save.reset();
```

The optimistic write is applied to the cache *before* the request, and rolled
back on failure. Both halves are ordinary cache writes, which is why mutations
belong in this crate and not in a separate one.

**Infinite / cursor** — TanStack's `useInfiniteQuery`, the shape every paged
API needs:

```rust
let feed = use_infinite_query(FeedKey)
    .page(|cursor: Option<String>, cancel| net.get(… ?after={cursor}).json::<Page>(cancel))
    .call();

feed.pages.get();          // Vec<Page>, in order
feed.next_page();
feed.has_more.get();
feed.fetching_next.get();
```

**`use_query` is transport-agnostic.** The fetch closure returns a `Result`. DBus
reads, `Process` output, `JsonConfig` — anything can be cached. This is a design
decision worth stating: the cache does not know HTTP, §2.2 does not know cache.

- Gate: `tk-query`. Backend: none (it runs on the `spawn_task` pool, plus a
  dedicated pool once §3.1's thread budget says so).
- Tests: `ManualClock` for every TTL; a `fetch` closure that counts calls for
  dedupe; a flaky closure for retry/backoff; a rollback test for optimistic
  writes. All hermetic, no network.
- Not copied: array keys (`Vec<Box<dyn Any>>` is untyped and the invalidation
  prefix is a footgun), `queryKey` hashing by JSON serialization, React's
  structural sharing of results (our `Equality` covers it), Suspense.

### 2.2 `net` — `tk-net`: the transport (axios, ureq)

No HTTP client exists in the workspace, so this crate is a prerequisite for
`query`'s most common use, and for anything that talks to a web API.

```rust
// axios — a client with base config, then per-call options
const api = axios.create({ baseURL, timeout: 5000, headers });
api.interceptors.request.use(addToken);

// Riode
let api = use_http_client()                       // Shared<HttpClient>, §1.1
    .base_url("https://api.example.com")
    .timeout(Duration::from_secs(5))
    .header("user-agent", "riode/0.3")
    .call();

let res = api.get("/me")
    .bearer(&token.get())
    .send(&cancel)?;                              // blocks: caller is a backend thread
res.status();                                     // u16
res.json::<User>()?;                              // typed decode, serde
res.text()?;
```

In scope, because a shell hitting an API needs all of it:

- Method/body/header builder (`bon`, per house style), query-string encoding
  (percent-encoding is not optional), JSON encode/decode via `serde_json`,
  form/multipart for a file upload, `Content-Type` inference.
- Redirects (bounded, cross-origin header stripping), gzip/deflate/brotli.
- Timeouts: connect/read/total, distinct, since a hung TLS handshake and a hung
  body read are different bugs.
- TLS: `rustls` by default (no OpenSSL in a distro shell), `native-tls` behind a
  feature for corporate CAs; proxy from the environment (`http_proxy`,
  `no_proxy`, and `/etc/environment` for good measure).
- Interceptors become an explicit chain, not a mutable global: `.middleware(..)`
  receiving and returning a request — the token-refresh case is `on_401: retry
  once after refreshing`, and it belongs in `query`'s retry policy rather than
  in a transport hack.
- **Blocking only.** No async runtime is allowed in any toolkit
  (`toolkit-roadmap.md` opening constraints), so the transport is `ureq`-shaped
  and callers are backend threads. This is a feature: it makes `query`'s
  threading model trivially correct.
- `use_online()` — connectivity as a signal, the browser's `navigator.onLine`.
  Cheap source: route presence + a probe, or `tk-network` when it lands; the
  point is that `refetch_on_reconnect` has a dependency that is not
  NetworkManager-specific.

- Gate: `tk-net`; backend feature `net-backend-ureq` (and `net-backend-curl` if
  someone needs the full matrix). Mock server for tests: a `TcpListener` on
  loopback in the test binary, no external service (same style as
  `riode-toolkit-io/tests/sockets.rs`).
- Not copied: axios' global interceptor mutation, `XMLHttpRequest`-era error
  strings, cookie jar by default (a shell is not a browser; behind a feature).

### 2.3 `store` — `tk-store`, `tk-db`: persistence (localStorage / sessionStorage / IndexedDB)

`JsonConfig` covers *one typed config file*. It does not cover: a per-key KV,
a record store with indices, a session scope, an evictable cache, or a backing
store for the query cache.

Four scopes, one API — this is the whole point of the crate:

```rust
// web                         // lifetime                     // ours
localStorage                    process + user + forever        Store::persistent()
sessionStorage                  process lifetime                Store::session()
Cache API / SW                      evictable                      Store::cache()
(a JS variable)                     while mounted                  use_signal()

// Riode
let store = use_store(Scope::Persistent);        // per-shell-id dir under XDG
let sidebar = store.use_value("sidebar.open", false);   // Signal<bool> + writes
sidebar.get();
sidebar.set(true);            // debounced write-behind, atomic

// A whole typed struct with migrations (Zustand persist, Dexie)
#[derive(Clone, Serialize, Deserialize)]
struct Prefs { v: u32, density: Density, accent: Color }

let prefs = store.use_record::<Prefs>("prefs")
    .version(3)
    .migrate(1, |old: V1| V2 { .. })
    .migrate(2, |old: V2| V3 { .. })
    .default(|| Prefs { v: 3, .. })
    .call();
prefs.density.get();
```

What must be true:

- **Session scope is in-memory with a reload-survival file.** `sessionStorage`
  means "survives a navigation, dies with the tab"; ours means "survives a hot
  reload, dies with the process". `docs/hot-reload.md` already makes reload
  cheap and common, so state loss on reload is a real bug class — this scope is
  the fix, and it is what quickshell's `PersistentProperties` pretends to be.
- **Writes are debounced and atomic** (temp + rename, as `FileView` does),
  coalesced per key, flushed on `Drop`/exit.
- **Multi-instance safe.** Two shells (a bar and a launcher) may open the same
  store: a file lock (`fs4`, already a workspace dep) around the write, and a
  `notify` watcher for external changes — the `JsonConfig` watcher pattern,
  generalized to a value log.
- **`cache` scope is evictable** by LRU under a byte budget, and is *allowed to
  be lost* — anything that must survive goes in `persistent`.
- **Migrations are a chain, not a special case**: `version(n)` + `migrate(from,
  f)`; a payload from a newer version than the binary knows refuses to load and
  reports (never silently drops user data).
- Backends behind one `StoreBackend` trait: `store-backend-files` (one small
  file per key; the default, debuggable) and `store-backend-fjall` (fjall is
  already in the workspace via `maio`, so an LSM KV is a dependency away, not a
  new universe). Tests run both.

**Record store (`tk-db`)** — IndexedDB's real job, and what "use_db" means:

```rust
#[derive(Clone, Key)]
struct MailId(u64);
#[derive(Clone, Serialize, Deserialize)]
struct Mail { id: MailId, from: String, unread: bool }

let db = use_db().version(2).migrate(..).call();
let mails = db.table::<Mail>().by_key(|m| m.id).index("unread", |m| m.unread).call();

let unread = mails.range(|m| m.unread).collect();     // index scan
let live: Signal<Vec<Mail>> = mails.watch(|m| m.unread);   // reactive query
mails.put(mail);
mails.delete(id);
```

The reactive query is the part a web IndexedDB wrapper cannot give and a
reactive framework can: `watch` returns a signal kept fresh by the store's
writes *and* by external file changes, so a widget never polls. Start with
index scans over an in-memory index (thousands of rows, not millions); the
fjall backend is where a real cursor-based scan lives later.

Also here, because it is the same domain: **`QueryPersister`** for §2.1 —
TanStack's `persistQueryClient`, which is what makes a shell open instantly with
last-known data and refresh behind it.

- Gates: `tk-store`, `tk-db`; backends `store-backend-files`,
  `store-backend-fjall`.
- Tests: temp dirs, `ManualClock` for debounce flush, a forked second process
  for the lock test, migration fixtures (v1 payload → v3 value; future payload →
  refused), eviction under a tiny budget, and an external-edit watcher test.
- Not copied: IndexedDB's async-everything (`IDBRequest`), its abort semantics,
  Dexie's table DSL, `localStorage`'s string-only values.

### 2.4 `form` + `schema` — `tk-form`, `tk-schema` (react-hook-form, TanStack Form, Zod)

```rust
// react-hook-form
const { register, handleSubmit, formState: { errors, isDirty, isSubmitting } } = useForm();

// Riode
let form = use_form(Login::default())
    .field(|f: &Login| f.user)
        .validate(|user, _| if user.trim().is_empty() { Err("required".into()) } else { Ok(()) })
        .validate_async(|user, cancel| users.exists(user, cancel).map(|e| e.then_some("taken".into())))
    .field(|f: &Login| f.password)
        .validate(|pw, _| Rule::len(8..).and(Rule::not_whitespace()).check(pw))
    .submit(|value, cancel| api.login(value, cancel))
    .call();

form.value.get();        // Login — the current draft
form.field(|f| f.user).error.get();   // Option<String>
form.field(|f| f.user).touched.get();
form.dirty.get();
form.valid.get();
form.submitting.get();
form.set(|f| f.user = "ada".into());
form.touch(|f| f.user);
form.submit();
form.reset();
```

The field accessor is a projection (`Copy` field paths, monomorphized), so no
string keys and no `Any` downcast — the thing react-hook-form's `register("x")`
cannot give.

Scope:

- Dirty/touched/visited per field, validation modes (`on_change`, `on_blur`,
  `on_submit`) — all three exist in the web libs for a reason.
- Async validation racing: a newer keystroke cancels the older check (§1.5), the
  first *attaching* error wins.
- Field arrays: `use_field_array` with `push/remove/move`, stable row identity
  (the `ChildSegment::Dynamic` machinery already exists for this).
- Cross-field validators read the whole draft.
- Submit lifecycle: `submitting`, `submitted`, server-side field errors mapped
  back onto fields (the case that always gets lost), `on_error` and `on_success`.

**`tk-schema`** is the small companion Zod stands in for: composable runtime
rules over a `&T`, returning a message.

```rust
// Zod
z.object({ port: z.number().int().min(1).max(65535) })

// Riode
Rule::int().and(Rule::range(1..=65535)).check(&port)
Rule::len(1..=64).and(Rule::pattern(r"^[a-z0-9-]+$")).check(&name)
Rule::one_of(&["dark", "light", "auto"]).check(&mode)
```

Why it exists at all, given Rust types: the values come from *text* (a text
field, a config file, a CLI). `tk-schema` is the parser + message layer with a
`&'static str` fallback message, and it must compose (`and`/`or`/`optional`/
`default`/`refine`) because that is what makes it shorter than `if` chains.

- Gates: `tk-form`, `tk-schema`.
- Tests: validation-mode matrices, async-cancel race, array reorder keeping
  field errors attached to the right row, migration-free.
- Not copied: Zod's TS type inference (Rust types are the schema; we only add
  messages), react-hook-form's uncontrolled-input subscription hack (we have
  fine-grained signals, so there is nothing to optimize away).

### 2.5 `table` — `tk-table`: headless table model (TanStack Table)

Tables are the one widget where "just map the rows" always ends up wrong:
sorting, filtering, paging, grouping and selection interact, and each
interaction has an order that must be fixed.

```rust
// TanStack Table — headless: you get a row model, you render it
const table = useReactTable({ data, columns, getSortedRowModel: getSortedRowModel(), ... });
rows = table.getRowModel().rows;

// Riode
let table = use_table::<Package>(packages)          // Signal<Vec<Package>>
    .column("name", |p| p.name.clone()).sortable().width(240.0)
    .column("size", |p| p.size).sortable().default_sort_desc()
    .column("installed", |p| p.installed)
    .filter_global(|p, q| fuzzy(&p.name, q))
    .page_size(50)
    .selectable(Selection::Multiple)
    .call();

table.rows.get();            // Vec<Row<Package>> — the visible model, after all stages
table.header.get();          // Vec<Header> — groups, sort direction, width
table.sort().set(Sort::By("size", Desc));
table.filter().set("libc");
table.page().next();
table.selection.get();       // Vec<Key>
table.row(3).get();          // one row, one subscription
```

Rules: pipeline order is fixed (filter → group → sort → expand → paginate, the
order TanStack documents after years of bugs), each stage is memoized with
`Equality` so a sort does not invalidate a selection, and **the model is data,
not elements** — rendering is `for each` over `rows`, which is what
`ChildSegment::Dynamic` already consumes. Column defs are values (name, accessor,
comparator, formatter, width, visibility, pinning), so a "settings → columns"
pane is a form over the same table.

- Gate: `tk-table`. Depends on nothing but core (`Computed` + `Equality`).
- Tests: pipeline-order fixtures, a stable sort (equal keys keep input order),
  selection survival across sort/filter, paging edge cases (last page after a
  filter shrinks the set).
- Not copied: `getCoreRowModel()` boilerplate (one default pipeline), the
  flexrender renderer indirection, TS generics gymnastics.

### 2.6 `virtual` — `tk-virtual`: windowing as a model (TanStack Virtual)

`virtual_view.rs` windows rows, but it is inside the scroll view and thus
unusable for anything that is not a scrolling list — a launcher's result list, a
laddered log, a horizontal strip.

```rust
// TanStack Virtual
const virtualizer = useVirtualizer({ count, estimateSize, getScrollElement, overscan });

// Riode — the model does not own the scroll; it consumes one
let virt = use_virtualizer()
    .count(rows.signal_len())            // or .count(n)
    .estimate(|i| if i == 0 { 120.0 } else { 32.0 })
    .overscan(6)
    .scroll(&scroll)                     // any ScrollHandle, or none (paged model)
    .call();

virt.range.get();          // Range { first, last } — only what to build
virt.offset(12);           // f32 — where row 12 starts
virt.total.get();          // f32
virt.scroll_to_index(400);
virt.measure(12, 48.0);    // a row reported its real height (dynamic rows)
```

Two directions of integration matter and both already have seams: the
`ScrollHandle` from `riode-elements`, and dynamic measurement via `ElementRef`
(§2.17 gives `use_element_size`). Then `virtual_view.rs` becomes one *consumer*
of this model rather than the owner of the logic — the architecture win, and the
reason this crate is worth extracting rather than extending.

Also here: `use_visible(&ElementRef, threshold)` — the `IntersectionObserver`
side, for lazy image loads and "fetch the next page when the sentinel appears".
It needs no virtualizer and no scroll view.

- Gate: `tk-virtual`. Core-only.
- Tests: window math at boundaries (0 items, 1 item, window at the very end),
  hysteresis behaviour (the `WINDOW_HYSTERESIS` const has a test story today —
  move it here), dynamic-measure convergence, `scroll_to_index` round-trip.
- Not copied: React's `useVirtualizer` re-render subscription, `measureElement`
  ref callbacks.

### 2.7 `search` — `tk-search`: ranking, not `contains` (cmdk, fuse.js)

A launcher's quality *is* its ranking. Today any launcher built on these hooks
would rank by substring position, which is why every such launcher feels worse
than `rofi`.

```rust
// cmdk / fuse.js — fuzzy scoring with match positions for highlighting
useFuzzy(query, items)

// Riode
let index = use_index(String)
    .item("wifi", "Wi-Fi settings", |i| i.boost(1.2))
    .item("bluetooth", "Bluetooth", |i| i.boost(1.0))
    .from_signal(desktop_entries)            // dynamic sources, same index
    .call();

let hits = use_fuzzy(&index, query.get())
    .weights(Weights { prefix: 2.0, word_start: 1.5, recency: 1.0, frequency: 0.5 })
    .limit(20)
    .call();

hits.get();     // Vec<Hit> { item, score, spans: Vec<Range<usize>> }
```

The `spans` are the whole point: highlighting is why the match algorithm must
live below the widget, not in a `filter` closure that has already thrown the
positions away. Scoring: Smith-Waterman-ish forward pass (the fzf/fuse approach),
per-run boosts for prefix, word boundary, camel hump, path separator; recency and
frequency from `tk-store` (which is what `tk-store` is for); a stable tiebreak.

- Gate: `tk-search`. Core-only, pure functions — the most testable crate in the
  list, and the one with the best fixture corpus available (desktop entry names,
  file paths, window titles).
- Tests: golden ranking tables (the only honest way to test a scorer), span
  correctness, unicode/grapheme handling, performance ceiling on a 10k index.
- Not copied: fuse.js' options soup, cmdk's React component-shaped API (we
  expose an index and hits; the palette *widget* belongs to `riode-elements` or
  the shell).

### 2.8 `router` — `tk-router`: typed navigation (TanStack Router, React Router)

A shell has views, and today it has a `Signal<usize>` if it is lucky. TanStack
Router's insight is that **routes are data with typed params and loaders**, not a
component tree.

```rust
// TanStack Router
const route = createRoute({ getParentRoute, path: '/mail/$folder/$id', loader, beforeLoad });

// Riode — the route is an enum; params fall out of the variant
#[derive(Clone, PartialEq)]
enum Route {
    Bar,
    Launcher { query: String },
    Settings { page: SettingsPage },
    Mail { folder: Folder, id: Option<MailId> },
}

let nav = use_router(Route::Bar)
    .route(RouteKind::Settings, |r| r.loader(|p| client.prefetch(SettingsKey(p.page), …)))
    .guard(|from, to| from == Route::Mail{..} && !form.dirty.get())   // unsaved work
    .call();

nav.location.get();          // Route
nav.push(Route::Settings { page: SettingsPage::Network });
nav.replace(…);
nav.back(); nav.forward();
nav.can_go_back.get();
```

In scope: a history stack (bounded), `replace` vs `push`, guards that may veto
(unsaved form → confirm), route **loaders** integrated with §2.1 `prefetch` (a
route knows what data it needs; that is the biggest single win over ad-hoc
navigation), nested layouts as a projection over the current route, and **deep
links**: `riode://launcher?query=x` parsed into `Route` and pushed — which is
also how `use_ipc_target` (deferred in `riode-toolkit-io/src/lib.rs`) becomes
useful: `qs ipc call settings show network` is a route push.

Search params are typed here because they are part of the enum, so there is no
`URLSearchParams` stringly layer at all. Persistence of "where was I" is
`tk-store`'s session scope.

- Gate: `tk-router`. Core-only.
- Tests: history semantics (back after replace), guard veto leaves location
  untouched, loader fires once per param change, deep-link round-trip
  (route → URI → route) for every variant.
- Not copied: react-router's component-per-route tree, `useParams` string
  lookups, TanStack Router's file-based codegen (we have no file system router;
  the enum *is* the tree).

### 2.9 `intl` — `tk-intl`: messages, plurals, dates, zones (i18next, FormatJS, date-fns)

The largest *invisible* gap: every string in the shell is hardcoded English, and
`io/clock.rs` says "UTC for now: local-zone handling lands with the desktop
toolkit". Both belong here.

```rust
// i18next
t('mail.unread', { count: 3 })   // plural via the catalog's plural rule

// Riode
let i18n = use_i18n(Locale::detect())
    .catalog(include_str!("../locales/en.ftl"))
    .catalog(include_str!("../locales/fr.ftl"))
    .fallback(Locale::En)
    .call();

i18n.t("mail.unread").count(3);                 // Signal<String>, plural-correct
i18n.t("window.closed").arg("app", &name.get()); // reactive: re-renders on name
i18n.locale.get();
i18n.set_locale(Locale::Fr);                    // every t() re-evaluates
i18n.direction.get();                           // Ltr | Rtl — layout reads this
i18n.number(1234.5, NumberStyle::Decimal);      // grouping, separators
i18n.date(timestamp, DateStyle::Medium);        // locale-correct, zone-aware
i18n.relative(updated_at);                      // "3 minutes ago", live
i18n.collate(a, b);                             // sort order for tk-table
```

Decisions worth naming:

- **`.t(..)` returns a `Signal<String>`,** so a locale change is a normal
  reactive write, not a tree rebuild. This is what i18next's subscription model
  fakes.
- **Catalog format:** Fluent (`.ftl`) over ICU JSON, because plurals and gender
  are where the JSON key schemes fall apart; a JSON loader is a thin alternative
  if the authoring story matters more.
- **`use_relative_time`** is its own hook (a `ManualClock`-tested, frame-paced
  `Computed`), because "3 minutes ago" must tick *and* must respect a TTL'd
  `Clock`, not the frame clock.
- **Time zones:** `use_time_zone()` reads `TZ`/`/etc/localtime` and exposes
  offset + DST rules; this is the missing half of `use_wall_clock` and the
  prerequisite for a calendar widget. Deliberately *not* a full Temporal port:
  civil-time math already exists in `io/clock.rs` (`civil_from_days`); the crate
  adds the zone database read, not a new date algebra.
- Collation is included because a table sorted by `str::cmp` puts `Ä` after `Z`.

- Gate: `tk-intl`; feature `intl-backend-fluent`.
- Tests: plural matrices per locale (the CLDR categories: zero/one/two/few/
  many/other), fallback chain, missing-key behaviour (returns the key, never
  panics), `rtl` direction, DST boundary dates from fixtures, collation tables.
- Not copied: i18next's nested-JSON key paths with `:` namespacing,
  `Intl.DateTimeFormat` caching subtleties (we cache per (locale, style)).

### 2.10 `state` — `tk-state`: shared state heads (Redux, Zustand, Jotai, use-undo)

Shared state today is `Context`, which only resolves during node evaluation — so
an effect or a handler cannot read it, and a background write has nowhere to go.
This crate is the missing heads, all of them thin over `Shared` (§1.1) plus
`Computed`.

```rust
// Zustand — one store, selectors, actions living next to the state
const useStore = create((set) => ({ count: 0, inc: () => set(s => ({ count: s.count + 1 })) }));
const count = useStore(s => s.count);

// Riode — the store is a value; the selector is the subscription
let counter = use_store(Counter::default())            // Shared<Store<Counter>>
    .action("inc", |s| s.count += 1)
    .call();

let count = counter.select(|s: &Counter| s.count, Equality::Always);
count.get();                     // u32
counter.dispatch("inc");         // by name, for a keymap/CLI route
```

- **`use_store`** — Zustand's shape, minus the hook magic: one `Shared` value of
  `T`, named actions, `select(f, Equality)` giving a `Computed` per projection.
  Actions by name matter for shell integration (an `use_ipc_target` function or a
  shortcut dispatches `"inc"` without a closure).
- **`use_atom`** — Jotai's shape, for state that should not be a monolith: an
  atom is a `Signal`-like handle registered in a runtime-owned graph, `atom_family`
  is a keyed atom (`Signal` keyed by `K`), and `atom_derived` is `Computed` over
  atoms. The distinction from `use_store` is organizational, and both exist
  because both are used in practice.
- **`use_reducer`** — Redux's shape with a dispatch log: `(State, Action) ->
  Action::Apply(State) | Effect(Vec<Effect>)`, where effects are queued for the
  host to run. The action log is what devtools (§2.21) and time-travel replay
  read.
- **`use_selector`** — the primitive the others build on: `Computed` plus
  `Equality`, exported because "derive a slice without waking on unrelated
  writes" is needed everywhere and `Computed` alone compares by identity.
- **`use_undo`** — undo/redo over a signal with a bounded stack, `group(..)` to
  coalesce a drag into one entry, `merge_window(Duration)` to merge keystrokes.
  A settings pane and a text editor both want this.
- **`use_persist`** — the bridge to `tk-store` §2.3: `use_persist(&signal, Scope::Persistent,
  "key")`, debounced write-behind, load on mount, and *the* reason the two crates
  are separate (state is not storage; storage is not state).

- Gate: `tk-state`. Core-only; `use_persist` pulls `tk-store`.
- Tests: selector identity under unrelated writes (the whole point — assert the
  observer does *not* run), undo grouping, reducer effect queue order, atom
  family keying.
- Not copied: Redux middleware/saga/thunk (effects cover it), Immer's mutable
  drafts (we clone `T: Clone` and compare with `Equality`), Zustand's proxy
  selectors that re-render on every write by default.

### 2.11 `machine` — `tk-machine`: explicit state machines (XState)

Every multi-step flow in the shell is hand-rolled flags today: wifi connect,
PAM conversation, bluetooth pairing, the polkit retry loop.
`toolkit-roadmap.md` §1.5 says the NetworkManager state mapping is the research
goldmine and §1.8 warns that pairing cancellation paths are "notoriously subtle".
Both statements are asking for this crate.

```rust
// XState
createMachine({ initial: 'idle', states: { connecting: { invoke: { src: connect, onDone: 'connected' } } } })

// Riode — a definition is data; the hook runs it
let wifi = use_machine(WifiMachine::definition())
    .context(|| WifiCtx::default())
    .call();

wifi.state.get();        // WifiState::Connecting { ssid }
wifi.matches(WifiState::Connecting { .. });   // pattern test, cheap
wifi.context.get();      // WifiCtx
wifi.send(WifiEvent::Select(ssid));           // ignored in states that reject it
wifi.can(WifiEvent::Cancel).get();            // → a button's disabled prop
```

In scope: states as enums (so exhaustive matching is the type system's job),
transitions as `(state, event) -> Option<(state, actions)>`, guards, entry/exit
actions, `invoke` = spawn a `Cancel`-aware task (§1.5) whose result is an event,
delayed transitions via `Clock`, and a **transition log** for devtools. Out of
scope: hierarchical/parallel statecharts to the full XState spec — start with
flat machines plus one level of nesting (the flows above need exactly that), and
grow only when a real flow demands it.

- Gate: `tk-machine`. Core-only.
- Tests: every transition table row is a test; illegal events leave state
  untouched; invoke cancellation on exit; a fuzz-ish test that no event sequence
  panics.
- Not copied: XState's SCXML serialization, `assign()` action magic, the visual
  editor's shapes (the state enum *is* the diagram, `Debug` prints it).

### 2.12 `stream` — `tk-stream`: long-lived connections (react-use-websocket, RxJS, tRPC)

Sockets exist in `riode-toolkit-io` (a unix stream client that gives you
`Vec<String>` lines). What is missing is the *policy* layer every real
connection needs, and the HTTP-shaped siblings.

```rust
// react-use-websocket — reconnect policy is the whole value
useWebSocket(url, { shouldReconnect: () => true, reconnectAttempts: 10, reconnectInterval: … });

// Riode
let ws = use_websocket("wss://example.com/feed")
    .reconnect(Backoff::exponential(Duration::from_millis(250)).max_attempts(10).jitter(true))
    .heartbeat(Duration::from_secs(20))
    .queue_while_disconnected(64)              // outbound buffer, replayed on open
    .history(100)                              // bounded inbound log
    .call();

ws.status.get();        // Connecting | Open | Closed { code } | Failed(HookError)
ws.messages.get();      // Vec<Message>, bounded to history
ws.send(Message::Text(json));
ws.reconnect_now();
```

Also here, because they share the policy engine (retry + backoff + status +
bounded buffer):

- **`use_event_source(url)`** — SSE with `Last-Event-ID` resume, so a reconnect
  does not replay the world.
- **`use_channel(name)`** — cross-instance broadcast (bar ↔ launcher) over a unix
  socket in the runtime dir; typed messages, one serialization, no DBus needed.
  This is the `use_ipc_target` sibling from `desired-toolkit-api.md` §10.3 and
  the honest answer to "two shells need to agree".
- **`use_rpc_target(name)`** — tRPC's shape: a typed request/response registry
  (`register("volume.up", |args: f32| -> Result<(), _>)`), callable from another
  instance *or* from the CLI (`riode ipc volume.up 0.05`), with timeouts and one
  `Result` per call. This is deferred today in `riode-toolkit-io/src/lib.rs`; it
  belongs with the connection policy, not with the file IO.
- **`use_stream_source(factory)`** — the one the above compile to: a producer
  with a retry policy feeding a signal. Written once, tested once.

- Gate: `tk-stream`; feature `stream-backend-websocket` (RFC 6455 client over
  `net`'s transport, no runtime).
- Tests: a loopback server that closes after N messages (reconnect + backoff
  assertions with `ManualClock`), outbound queue replay ordering, heartbeat
  timeout detection, `Last-Event-ID` resume, RPC timeout and error mapping.
- Not copied: socket.io's protocol, RxJS's operator algebra (a producer plus a
  retry policy covers the shell's needs; operators are a language, not a hook).

### 2.13 `worker` — `tk-worker`: a persistent off-thread executor (comlink)

`spawn_task` is one-shot on a shared 1–4-thread pool, and `use_async` takes an
`FnOnce`. That is right for a fetch, wrong for anything with a lifetime: an image
decoder with a cache, a git status poller holding repo state, a JSON index built
once and queried many times.

```rust
// comlink — a worker behind an RPC-shaped proxy
const api = wrap(new Worker('./api.js'));  await api.search('x');

// Riode
struct Search { index: Index }             // worker-owned state, built once
impl WorkerInit for Search { fn init(args: Args) -> Self { … } }

let search = use_worker::<Search>(args)
    .restart_on_panic(true)
    .name("search-index")
    .call();

search.call(|s, q: String| s.query(&q));       // request/response, typed
search.progress.get();                         // Option<Progress> — indexing
search.status.get();                           // Starting | Ready | Panicked
```

Why not the shared pool: a long-lived worker must not occupy one of the four
pool threads forever (`pool.rs` clamps to 1–4 on purpose, so blocking it starves
`use_async`). The worker gets its own thread, its own panic isolation, and its
own restart. Progress reporting is a first-class signal because indexing and
decoding are what make a shell feel slow.

- Gate: `tk-worker`. Core-only (`spawn` + `Bridge`).
- Tests: request ordering, panic → restart → state lost, progress coalescing,
  cancellation of an in-flight call, drop tears the thread down.
- Not copied: shared-memory/`SharedArrayBuffer` transfer of buffers (later, if
  the image path needs it — `Arc<Vec<u8>>` is enough today).

### 2.14 `drag` — `tk-drag`: drag, drop, sortable (dnd-kit, react-dnd, react-dropzone)

`use_gesture` gives a pointer trace; `examples/motion_reorder` reimplements the
rest. Drag-and-drop is the widget interaction with the most hidden state (active
item, overlay offset, collision candidate, drop acceptance, auto-scroll), which
is why dnd-kit exists at all.

```rust
// dnd-kit
const sensors = useSensors(useSensor(PointerSensor), useSensor(KeyboardSensor));
const { attributes, listeners } = useDraggable({ id });
const { isOver } = useDroppable({ id });
const { items, move } = useSortable({ items });

// Riode
let drag = use_drag().sensors([Sensor::Pointer, Sensor::Keyboard]).call();

drag.draggable(RowId(3)).bind(|| g(child));     // wires press + motion
drag.droppable("trash").bind(|| g(icon));
drag.active.get();                              // Option<DragPayload>
drag.over.get();                                // Option<DropTarget>
drag.accepts(|payload, target| payload.kind() == target.kind());

// reorder: the sortable preset is where the math lives
let list = use_sortable(items.signal())         // Signal<Vec<Row>>
    .axis(Axis::Vertical)
    .keyboard(true)                             // space to pick up, arrows to move
    .on_move(|from, to| model.move_row(from, to))
    .call();
```

Also: **`use_file_drop`** — OS-level file drop (Wayland data device, §12.7 of
`desired-toolkit-api.md`), giving a typed `Vec<DroppedFile { path, mime, bytes }>`
plus `over` state. `react-dropzone`'s value is exactly this normalization, and it
is the one thing a shell cannot do without when dragging files from a file
manager.

- Gate: `tk-drag`. Depends on `use_gesture` + `ElementRef` geometry (hit testing
  needs rects, which §2.17 exposes); `use_file_drop` needs `tk-wayland`.
- Tests: hit-test matrices, drop acceptance/rejection, keyboard reorder
  transitions, auto-scroll near an edge, cancel on Escape restores position.
- Not copied: HTML5 DnD's event model, dnd-kit's modifier pipeline (two
  modifiers — clamp-to-axis and snap-to-grid — cover a shell).

### 2.15 `shortcut` — `tk-shortcut`: keybindings as data (react-hotkeys-hook, tinykeys)

```rust
// react-hotkeys-hook
useHotkeys('ctrl+k, meta+k', openPalette, { scopes: ['global'] });

// Riode
let keys = use_keymap()
    .bind("super+return", Scope::Global, |_| nav.push(Route::Launcher { query: String::new() }))
    .bind("g g", Scope::Launcher, |_| nav.push(Route::Home))       // sequence
    .bind("escape", Scope::Modal, |_| overlay.pop())
    .call();

keys.scope(Scope::Launcher);        // stack of active scopes, innermost wins
keys.display("super+return").get(); // Signal<String> — "Super+Return" for the help overlay
keys.entries();                     // the whole keymap, for a cheat sheet
```

In scope: chord and **sequence** parsing (`g g`, `ctrl+k ctrl+s`), a scope stack
(a modal's `escape` beats the shell's), a timeout between sequence keys
(`Clock`), the *same* keymap given to the help overlay as data (this is the point
of a keymap being a value, not a pile of `if key == …`), conflict detection that
reports (two handlers on one chord in one scope is a bug, and it is detectable at
registration), and the GlobalShortcuts portal for system-wide chords when
`tk-xdg` lands.

- Gate: `tk-shortcut`. Core + input; portal integration behind `tk-xdg`.
- Tests: parser table (every spelling: `Super`, `super`, `Mod`, `Ctrl+K`), scope
  precedence, sequence timeout, conflict reporting, a keymap round-trip through
  `display()`.
- Not copied: `event.code`/`event.key` browser dualism, jQuery-era `keydown`
  string soups.

### 2.16 `focus` — `tk-focus`: focus management and a11y plumbing (react-aria, focus-trap)

The biggest correctness gap in a keyboard-driven shell, and the one that has no
usable substitute: if focus is not managed, the bar is unusable with a keyboard.

```rust
// focus-trap-react / react-aria
<FocusTrap active={open}><Dialog/></FocusTrap>
useRovingTabIndex(items)

// Riode
let trap = use_focus_trap(open.get()).initial(&first_field).restore(true).call();
// Escape, Tab cycling, and focus restoration on close are the trap's job.

let menu = use_roving_index(entries.len()).orientation(Axis::Vertical).call();
menu.index.get();        // 0..n — "which row is focused"
menu.on_key(|k, i| match k { Key::Down => i + 1, Key::Home => 0, _ => i });
menu.bind(i);            // wires tabindex=0 on exactly one row

let typeahead = use_typeahead(&labels);   // press "s" → jump to "Slack"
let announce = use_announce();            // screen-reader live region
announce.say("Volume muted");
```

Why roving tabindex and not one focus stop per row: with 200 rows, Tab must visit
the list once, arrows move inside it. That is `react-aria`'s model and it is not
optional for a launcher, a menu, or a tray.

`use_announce` also matters for a shell that is a11y-hostile by default: nothing
in the current API says anything to a screen reader when the workspace changes.

- Gate: `tk-focus`. Core + input.
- Tests: Tab cycles inside a trap and never escapes, restoration target after
  close, roving wrap-around, typeahead buffer reset, focus order determinism
  (given the tree, the sequence is a list).
- Not copied: ARIA attribute strings (that is `riode-elements`' surface; this crate
  produces the *state* those attributes mirror), react-aria's hooks-per-widget
  proliferation.

### 2.17 `observe` — `tk-observe`: measure and visibility (react-measure, react-intersection-observer, usehooks-ts)

`ElementRef` already keeps a geometry snapshot and registers interest with the
runtime — but there is no way to *read* it as a signal. That is a one-file hook
away and it unblocks layout-dependent widgets, virtualization measurements, and
tooltips.

```rust
// react-measure / @react-three/flex
const [ref, bounds] = useMeasure();

// Riode
let r = use_ref();
let size = use_element_size(&r);         // Signal<Size> from the geometry snapshot
let vis  = use_visible(&r, 0.5);         // Signal<bool>, 50% threshold
let focus = use_window_focus();          // Signal<bool> — refetch_on_focus reads it
let hover = use_hover(&r);               // Signal<bool>

<g bind=r>{ … }</g>
size.get().width;                        // f32
```

Also the small, high-frequency-use observations that the web gets from
`usehooks-ts` and that this codebase currently lacks: `use_previous(v)`,
`use_debounced(signal, ms)` / `use_throttled` (both `Clock`-tested — and
`use_debounced` is a hard dependency of `tk-search` and `tk-form`),
`use_media_preference(Preference::ReducedMotion)` (generalizing
`use_reduced_motion`), `use_element_rect` for hit testing (§2.14),
`use_key_held` for held-modifier UI, and `use_scroll_progress(&ScrollHandle)`.

- Gate: `tk-observe`. Core + `riode-elements`' geometry.
- Tests: size updates on relayout, visibility thresholds crossing both ways,
  debounce/throttle against `ManualClock`, `use_previous` on first build (None).
- Not copied: `ResizeObserver`/`IntersectionObserver` browser APIs (we own the
  tree, so this is a geometry read, not an observer).

### 2.18 `resource` — `tk-resource`: images, fonts, any asset (react-image, next/image)

`ImageSource` exists; loading, caching, decode off-thread and eviction do not.
Every image in the demo currently assumes the pixels are already there.

```rust
// next/image / react-image
<Image src={url} placeholder="blur" onLoad={…} />

// Riode
let img = use_image(url.get())
    .decode_off_thread(true)             // tk-worker
    .placeholder(Placeholder::Blurhash(hash))
    .priority(Priority::High)
    .call();

img.state.get();     // Loading | Ready(ImageSource) | Failed(HookError)
img.size.get();      // Option<(u32, u32)> — intrinsic, for layout before pixels

<image src={img.state.map(|s| s.source())} placeholder=img.placeholder />
```

Also: `use_font(path)` (load a font file, trigger relayout, report failure),
`use_svg(source)` (parse + cache a resolved vector), `use_preload(list)` (warm
the cache without mounting — the launcher-icon case), and `use_asset(id)`
against `maio`'s content-addressed store, which already knows how to look up a
built artifact by `AssetId`.

Cache policy: same shape as §2.1 — keyed, deduped in flight, bounded (bytes, not
entries), evictable, and persisted through §2.3's cache scope so a shell's icons
survive restart.

- Gate: `tk-resource`; features `resource-worker` (decode pool).
- Tests: decode of a tiny PNG/JPEG fixture in-tree, failure on truncated bytes,
  dedupe of two mounts of one URL, eviction under a byte budget, blurhash
  placeholder presence before pixels.
- Not copied: `<img>`'s `srcset`/sizes negotiation (no network layout engine),
  next/image's optimizer service (a shell renders local assets).

### 2.19 `toast` — `tk-toast`: transient feedback queue (sonner, react-hot-toast)

Notifications-as-a-service (`tk-notifications`) is the *daemon*; a toast is the
*in-shell* ephemeral message, and its whole value is the queue policy.

```rust
// sonner
toast.promise(saveSettings(), { loading: 'Saving…', success: 'Saved', error: 'Failed' });
toast('Copied', { id: 'clip', duration: 2000 });

// Riode
let toasts = use_toaster()
    .max_visible(3)
    .dedupe(|t| t.id.clone())            // id-based replacement, not stacking
    .call();

toasts.show(Toast::info("Copied")).id("clip").duration(Duration::from_secs(2));
toasts.promise(save.dispatch(), PromiseLabels { … });   // → tracks a Query/Mutation
toasts.stack.get();                   // Vec<Toast> — the render input
toasts.dismiss("clip");
```

Policy in scope: max visible + overflow queue, id dedupe/update in place,
pause-on-hover (via `use_hover`, §2.17), auto-dismiss ordered by deadline
(`Clock`), severity → style mapping, and the escalation rule that matters on a
desktop: a toast about a *failed* action must not vanish in two seconds — the
crate's policy includes "errors persist until dismissed or acknowledged".

No backend, no daemon: this is the presentation layer that a shell's own
notification rendering uses, and `tk-notifications` uses for its fallback path.

- Gate: `tk-toast`. Core + `riode-elements`.
- Tests: overflow ordering, dedupe replaces rather than appends, hover pauses
  deadlines, dismissal during a promise, error toasts do not auto-expire.
- Not copied: sonner's React component API and its CSS-in-JS theming.

### 2.20 `util` — `tk-util`: the `usehooks-ts` bag that is not worth a crate each

Deliberately last and deliberately boring: the ten-line hooks that would
otherwise be reimplemented in every shell's `helpers.rs`. No backend, no
threads, no policy — pure reactivity over what §1 and core already provide.

```rust
use_toggle(false)              // Signal<bool> + toggle()/set_on()/set_off()
use_counter(0)                 // Signal<i32> + increment/decrement/reset
use_map::<K, V>()              // Signal<HashMap> + insert/remove/clear
use_set::<T>()
use_list::<T>()                // push/remove/move/retain — the array primitive
use_previous(&signal)          // Option<T> — for "was X, now Y" animations
use_mounted()                  // bool, false on first build, true after
use_debounced(&signal, ms)
use_throttled(&signal, ms)
use_async_state(AsyncValue<T>) // adapt tk-query's Query → AsyncValue for use_async interop
use_countdown(deadline)        // Signal<Duration> + expired — timers, lock screen, OSD
use_stopwatch()
use_idle(Duration)             // Signal<bool> — screensaver / lock / "away"
use_interval_when(signal, period)  // a poll that runs only while a predicate holds
```

`use_idle` earns its place: a lock screen and a bar's "am I visible" both need it,
and `PollWarden` is the wrong primitive (idle is an absence of events, not an
observation count).

- Gate: `tk-util`. Core-only, zero dependencies.
- Tests: trivial and exhaustive; the crate is where `Peekable`-style boundary
  cases get cheap coverage.
- Not copied: `usehooks-ts`' DOM-dependent half (`useLocalStorage` is §2.3,
  `useMediaQuery` is §2.17, `useOnClickOutside` is §2.16's trap).

### 2.21 `devtools` — `tk-devtools`: the inspector (TanStack devtools)

React's devtools ecosystem exists because invisible caches are undebuggable. If
§2.1–2.3 ship without an inspector, every "why didn't it refetch" question is a
`tracing` dive.

```rust
// Riode — the inspector is data, and a shell renders it (or the CLI prints it)
let dt = use_devtools();

dt.queries.get();      // Vec<QueryEntry> { key, status, fetching, stale, observers, updated_at, error }
dt.stores.get();       // Vec<StoreEntry> { name, bytes, scope, version }
dt.bridges.get();      // per-bridge pending count + pump rate
dt.polls.get();        // lease counts, periods, last run
dt.hooks.get();        // scoped-hook allocation per component identity
dt.actions.get();      // reducer/machine transition logs
```

Plus the imperative bits that make it useful: `invalidate_all()`,
`clear_cache()`, `time_travel(StoreEntry, index)` (replays a reducer log), and
`dump(path)` for a bug report. Exposed three ways: a signals struct a shell can
render, a `riode-devtools` example window, and `riode ipc devtools queries` via
§2.12's RPC.

Notes: this crate must be **optional and zero-cost when off** (feature
`devtools`, entries only recorded when the inspector has observers — the
`PollWarden` rule again), and it is the natural home for the counters
`docs/frame-tracing.md` and `riode-bench` already instrument, so the tracing
story and the toolkit story meet in one place instead of two.

- Gate: `tk-devtools` (feature `devtools` on each hook crate to record entries).
- Tests: recording is off with no observers, entries reflect real cache state
  after a scripted sequence, dump is stable JSON.
- Not copied: a browser-extension SDK shape (we have no browser), React's
  fiber-tree walking (our scopes are already numbered).

---

## 3. Cross-cutting concerns the family must settle

### 3.1 Thread budget (the one place a blocking design bites)

Every toolkit here is blocking-by-design (§2.2). A query beyond the pool size
therefore *waits*, which is correct but must be bounded and observable:

- `tk-net` gets its own pool, separate from `spawn_task`'s 1–4 threads
  (`reactive/task/pool.rs`), because a slow fetch must not starve `use_async`
  and a `use_async` must not starve a fetch.
- Default: `min(available_parallelism, 4)` for `query` fetches, configurable via
  `HttpClient::pool_size`, with a bounded queue (a hundred queued requests is a
  bug, not a plan).
- `Bridge`'s existing `pending: Arc<AtomicUsize>` already counts
  queued events, so "*n* requests in flight, *m* queued" is a signal for
  devtools, not a guess.
- Timeouts are mandatory, not optional: a hook with no timeout is a leaked
  thread.

### 3.2 Hot reload vs `Shared` (§1.1)

`Shared` values are per-runtime, which is what makes tests honest — and then hot
reload throws the runtime away and the query cache with it. That is not
acceptable: the whole value of a cache is surviving the reload.

Resolution: the reload orchestrator (`crates/core/riode-core/src/hot_reload/`)
constructs the new runtime and hands it the old one's `CarryOver` set. Only
values whose type declares `Reloadable` migrate — `QueryClient`, `Store` handles,
the `HttpClient` connection pool, machines, the router's history. Component-scoped
hook state does *not* (that is the documented reload semantics today). This
means `Shared::with` needs the carry-over path from day one; retrofitting it
after twenty crates use the slot would be a rewrite.

### 3.3 File layout per crate (so the 250-line budget is planned, not discovered)

```
riode-toolkit-<name>/
  src/lib.rs        # Responsibility: facade
  src/hooks.rs      # Responsibility: the use_* surface (builders only)
  src/types.rs      # Responsibility: keys, payloads, status enums, errors
  src/<domain>.rs   # the policy/state machine, independently testable
  src/backend/      # threads, transport, marshal (only when there is one)
  tests/<scenario>.rs
```

`hooks.rs` is builders and nothing else; every non-obvious decision lives in a
`<domain>.rs` with its own header. `use_query`'s cache alone is `cache.rs`,
`entry.rs`, `retry.rs`, `policy.rs` — planned as four files, not one 900-line one
that `cargo lint` will reject.

### 3.4 Testing template (identical for all of them)

1. `ManualClock` for anything time-shaped — never `sleep`.
2. A loopback `TcpListener` fixture for `net`/`stream`; temp dirs for `store`.
3. Counting closures for dedupe/refetch assertions ("this ran exactly once").
4. Golden tables for `search`, `intl` plurals, `shortcut` parsing.
5. No engine, no daemon, no display. `cargo test -p riode-toolkit-<name>`.

---

## 4. Dependencies

The design goal is that most of these add **nothing**: the reactive core does the
hard part. Twelve of the rows below need no new crate at all.

| Crate | New workspace deps | Already present |
|---|---|---|
| `tk-query` | — | `riode-core` |
| `tk-net` | `ureq` (rustls), `url`, `percent-encoding`, optional `flate2`/`brotli` | `serde_json` |
| `tk-store` | — | `notify`, `fs4`, `serde`, `serde_json`, `ron`, `blake3` |
| `tk-db` | — | `fjall`, `serde`, `postcard` |
| `tk-form`, `tk-schema` | `unicode-segmentation` (length rules) | `serde` |
| `tk-table` | — | — |
| `tk-virtual` | — | — |
| `tk-search` | `unicode-segmentation` | — |
| `tk-router` | `url` (deep links) | `serde` |
| `tk-intl` | `fluent-bundle` + `unic-langid` (or `icu_*`, see §6) | — |
| `tk-state` | — | — |
| `tk-machine` | — | — |
| `tk-stream` | `base64`, `sha1` (WS handshake) or `tungstenite` | `serde_json` |
| `tk-worker` | — | — |
| `tk-drag` | — | — |
| `tk-shortcut` | — | `riode-input` |
| `tk-focus` | — | `riode-input` |
| `tk-observe` | — | `riode-elements` |
| `tk-resource` | — | `image`, `blake3` (both already used by `maio`) |
| `tk-toast` | — | — |
| `tk-util` | — | — |
| `tk-devtools` | — | `serde_json` |

Caveat from `AGENTS.md` worth repeating for whoever lands this: adding workspace
dependencies changes the dependency graph every developer recompiles, so land the
new deps in **one** pass, through `direnv exec . env CARGO_HOME=$HOME/.cargo …`,
and never between two cargo runs of the developer's.

---

## 5. Sequencing and priority

Value is "how many shells need it"; cost is "policy to get right", not lines.

| # | Crate | Value | Cost | Order |
|---|---|---|---|---|
| 1 | §1.1 `Shared` + runtime slot (core change) | blocks 8 crates | S | 0 |
| 2 | §1.2 `Clock`, §1.3 `Equality`, §1.4 `Key`, §1.5 `Cancel` | blocks 12 crates | S | 0 |
| 3 | §2.20 `util` (incl. `use_debounced`) | every shell | S | 1 |
| 4 | §2.1 `query` | every shell with data | L | 1 |
| 5 | §2.2 `net` | prerequisite for `query` | M | 1 |
| 6 | §2.3 `store` + `db` | every shell with settings/history | L | 2 |
| 7 | §2.17 `observe` | unblocks virtual/drag/measure | S | 2 |
| 8 | §2.6 `virtual` | any list over ~50 rows | M | 2 |
| 9 | §2.5 `table` | settings, package lists, mail | M | 3 |
| 10 | §2.4 `form` + `schema` | any input beyond one field | M | 3 |
| 11 | §2.15 `shortcut` | keyboard-driven shell | S | 3 |
| 12 | §2.16 `focus` | a11y, overlays, menus | M | 3 |
| 13 | §2.9 `intl` | distribution outside en_US | M | 4 |
| 14 | §2.10 `state` | cross-cutting state | S | 4 |
| 15 | §2.7 `search` | launcher quality | M | 4 |
| 16 | §2.12 `stream` (+ RPC/channel) | two-instance shells | M | 4 |
| 17 | §2.13 `worker` | slow work off the frame | S | 4 |
| 18 | §2.10 `machine` | wifi/pam/bt flows | M | 5 |
| 19 | §2.8 `router` | multi-view shell | M | 5 |
| 20 | §2.19 `toast` | feedback | S | 5 |
| 21 | §2.14 `drag` | reorder UI | L | 6 |
| 22 | §2.18 `resource` | images/fonts | M | 6 |
| 23 | §2.21 `devtools` | debuggability | M | 6 |

Two lanes make sense: **data lane** (`util` → `query` → `net` → `store`/`db` →
`devtools`) and **widget lane** (`observe` → `virtual` → `table` → `form` →
`shortcut` → `focus` → `drag`). They share only §1, the same way
`toolkit-roadmap.md` splits DBus-heavy from native.

Definition of done per crate — same four lines as `toolkit-roadmap.md`, plus one:

- facade exposing exactly the §2 hooks, `Availability` where a backend exists;
- unit + mock-integration tests green via `cargo test -p riode-toolkit-<name>`;
- every external call instrumented `skip_all` with named fields;
- `cargo lint` exit 0, 250-line budget respected by *planned* file splits (§3.3);
- **a doc-test per hook carrying the snippet from this document**, so this file
  and the code cannot drift (the rule `toolkit-roadmap.md` §Testing.4 already
  states).

---

## 6. Non-goals, stated so they are not re-litigated

- **GraphQL / Apollo's normalized cache.** Document caching keyed by request is
  the right level for a shell; an entity graph is a product decision, not a
  toolkit.
- **React Suspense and error boundaries.** Riode has no suspension: `Query`
  exposes `status`/`data` and the *body* matches on it (or binds
  `.map(...)` into props). Nothing in this document reintroduces a thrown-into-
  the-tree control flow.
- **`useMemo(cb, [deps])` dependency arrays.** `Computed` tracks reads; a deps
  array is a manual, wrong-prone restatement of what tracking already knows.
- **SSR/hydration, service workers, `<img srcset>` optimization services.** No
  browser.
- **Redux middleware/saga, RxJS operators, Immer drafts.** `Effects`, `Computed`
  and `Clone` cover the shell's needs; each of those is a language, and a Shell
  should not host two.
- **A second async runtime.** `tokio` never enters the graph. If a backend
  *forces* an executor (zbus already does), it stays inside that crate's thread,
  as `toolkit-roadmap.md` §0.2 establishes.
- **Message catalogs at compile time** (`t!("key")` with codegen). Attractive
  later; it bakes locale into the binary and blocks a runtime locale switch,
  which is exactly what §2.9 must support.

---

## 7. Open decisions (need an owner, not a guess)

1. **`Shared` storage** — core runtime extension slot (§1.1) vs a toolkit-side
   registry keyed by pointer identity. The core slot is clean but touches
   `ReactiveRuntime`; the registry is uglier (leaks on runtime drop unless
   carefully wired) but leaves core untouched. This blocks eight crates, so it
   is the first decision to make.
2. **Where the derives live** — `#[derive(Key)]`, `#[derive(Validate)]` in
   `crates/core/riode-core/macros` (already depended on by everything) or a new
   `riode-toolkit-macros` proc-macro crate (keeps toolkit concepts out of core).
   Leaning toolkit-macros.
3. **TLS** — `rustls` only, or `native-tls` behind a feature for corporate CAs?
   A shell is often the only HTTP client on a locked-down machine.
4. **Catalog format** — Fluent (correct plurals, new syntax) vs ICU4X (correct,
   heavy: `icu_*` pulls a data blob) vs plain JSON with CLDR plural *rules* only
   (light, wrong for gender). Binary size is the deciding budget.
5. **`Query` shape** — separate signals (`data`, `status`, `fetching`, `stale`,
   `error`) as written, or one `Signal<QueryState<T>>` (one subscription, but any
   reader wakes on every field). The document assumes separate; confirm.
6. **Does `tk-virtual` absorb `virtual_view.rs` now**, or does the element keep
   its copy for one release while the model proves itself? Absorbing is the
   bigger win and the bigger diff.
7. **`query` pool size and whether `use_query` may reuse `spawn_task`** for
   short fetches — a scheduling policy, measurable with `riode-bench`, not
   guessable.

---

## Appendix A — the one-page map

| Web hook / lib | Ours | Crate |
|---|---|---|
| `useQuery` / `useSWR` | `use_query` | §2.1 `tk-query` |
| `useMutation` + `onMutate` rollback | `use_mutation` | §2.1 |
| `useInfiniteQuery` | `use_infinite_query` | §2.1 |
| `queryClient.prefetch/invalidate` | `QueryClient` | §2.1 |
| `axios.create` / interceptors | `use_http_client` | §2.2 `tk-net` |
| `navigator.onLine` | `use_online` | §2.2 |
| `localStorage` | `use_store(Scope::Persistent).use_value` | §2.3 `tk-store` |
| `sessionStorage` | `use_store(Scope::Session)` | §2.3 |
| Cache API / SW cache | `use_store(Scope::Cache)` | §2.3 |
| IndexedDB / Dexie | `use_db().table::<T>()` | §2.3 `tk-db` |
| `persistQueryClient` | `QueryPersister` | §2.3 |
| `useForm` / TanStack Form | `use_form` | §2.4 `tk-form` |
| Zod | `Rule::…` | §2.4 `tk-schema` |
| TanStack Table | `use_table` | §2.5 `tk-table` |
| TanStack Virtual | `use_virtualizer` | §2.6 `tk-virtual` |
| IntersectionObserver | `use_visible` | §2.6 / §2.17 |
| cmdk / fuse.js | `use_index` + `use_fuzzy` | §2.7 `tk-search` |
| TanStack Router / React Router | `use_router(Route)` | §2.8 `tk-router` |
| i18next / FormatJS | `use_i18n().t(..)` | §2.9 `tk-intl` |
| date-fns `formatDistance` | `use_relative_time` | §2.9 |
| Intl timezone | `use_time_zone` | §2.9 |
| Zustand | `use_store` | §2.10 `tk-state` |
| Jotai | `use_atom` / `atom_family` | §2.10 |
| Redux `useReducer` + devtools log | `use_reducer` | §2.10 |
| `use-undo` | `use_undo` | §2.10 |
| `persist` middleware | `use_persist` | §2.10 + §2.3 |
| XState | `use_machine` | §2.11 `tk-machine` |
| `react-use-websocket` | `use_websocket` | §2.12 `tk-stream` |
| EventSource | `use_event_source` | §2.12 |
| tRPC | `use_rpc_target` | §2.12 |
| BroadcastChannel | `use_channel` | §2.12 |
| `comlink` Web Worker | `use_worker` | §2.13 `tk-worker` |
| dnd-kit / react-dnd | `use_drag` / `use_sortable` | §2.14 `tk-drag` |
| react-dropzone (OS files) | `use_file_drop` | §2.14 |
| react-hotkeys-hook / tinykeys | `use_keymap` | §2.15 `tk-shortcut` |
| focus-trap / react-aria roving tabindex | `use_focus_trap` / `use_roving_index` | §2.16 `tk-focus` |
| react-measure | `use_element_size` | §2.17 `tk-observe` |
| `usehooks-ts` debounce/throttle | `use_debounced` / `use_throttled` | §2.17 / §2.20 |
| react-image / next/image | `use_image` | §2.18 `tk-resource` |
| sonner / react-hot-toast | `use_toaster` | §2.19 `tk-toast` |
| `useToggle`/`useCounter`/`useMap` | same names | §2.20 `tk-util` |
| TanStack devtools | `use_devtools` | §2.21 `tk-devtools` |
