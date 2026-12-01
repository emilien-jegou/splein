# desired-more-toolkit-api.md — the application toolkit, concept by concept

The companion to `desired-toolkit-api.md`, not a replacement: that document
restates **quickshell's system integration** (sound, power, network, tray, …) as
Riode hooks. This one covers what quickshell never had and every real shell ends
up rebuilding by hand — **the application toolkit**:

| # | Toolkit | Gate | Crate | Precedent |
| :-- | :--- | :--- | :--- | :--- |
| §1 | `util` | `tk-util` | `riode-toolkit-util` | `usehooks-ts`, react-use |
| §2 | `store` | `tk-store` | `riode-toolkit-store` | `localStorage`, `sessionStorage`, `Cache` API, IndexedDB |
| §3 | `net` | `tk-net` | `riode-toolkit-net` | axios, `fetch`, `ureq` |
| §4 | `query` | `tk-query` | `riode-toolkit-query` | TanStack Query, SWR |
| §5 | `intl` | `tk-intl` | `riode-toolkit-intl` | i18next, FormatJS, date-fns |
| §6 | `router` | `tk-router` | `riode-toolkit-router` | TanStack Router, React Router |

Everything else in `more-toolkid.md` — tables, virtualization, forms, machines,
drag, focus, shortcuts, search, streams, workers, toasts, devtools — stays
**research** in that file. It is not part of this plan and nothing here depends
on it.

The whole document rests on three decisions, stated once:

1. **A signal is the state; a hook is the subscription.** No proxy objects, no
   `Q_PROPERTY`/notify, no invisible re-render machinery. Same rule as
   `desired-toolkit-api.md`, and the reason `Query` can be a struct of signals
   instead of a component that re-renders.
2. **A cache is not a component.** React hangs `QueryClient` off a module
   because module state is per-process. Riode's reactivity is thread-local and a
   process holds several runtimes (every test builds one), so caches, stores and
   connection pools are **runtime-owned singletons** — §0.1 is the contract that
   makes this legal, and nothing else here works without it.
3. **Blocking IO, no async runtime.** Every crate in the family runs its IO on
   backend threads and marshals results through `riode_toolkit_common::Bridge`,
   exactly as `riode-toolkit-io` does today. `tokio` never enters the graph.

Code is the document; prose is one line where a spelling needs a decision.
Examples follow `dsl-plan.md` conventions: a literal takes no braces (`w=240`), a
value with a grammar is a string, and a Rust constructor appears only where the
DSL has no spelling for the thing.

Companion documents: `more-toolkid.md` (the research these six were chosen
from), `desired-toolkit-api.md` (§0 availability, §10 io, §20 conventions),
`more-toolkit-roadmap.md` (order, files, tests, gates).

---

## 0. The enablers (`riode-toolkit-common`)

Six additions to the existing common crate. They are not toolkits; they are the
contracts the toolkits share: five enablers (§0.2–§0.5 are pure additions; §0.1
is a *proposed* core change) and one rule about who drives the machine (§0.6).

### 0.1 A runtime-owned singleton

```rust
// Zustand / TanStack: module scope, so two tests share one cache and React's
// test docs tell you to reset it by hand.

// Riode — allocated once per ReactiveRuntime, reachable without a component scope
let client = Shared::with(&runtime, || QueryClient::new());   // Rc<QueryClient>
let again  = Shared::with(&runtime, || unreachable!());        // same Rc
```

`Shared<T>` stores its value in a slot on the runtime, so:

- **per runtime, never global** — a test that builds its own runtime gets its own
  cache, store and pool, and two runtimes on one thread cannot alias;
- **no `thread_local!`** — which would make the second runtime on a thread read
  the first one's cache;
- **no prop threading** — user code does not pass a `QueryClient` down the tree,
  which is the prop drilling `Context` exists to remove.

`ReactiveRuntime` has no extension slot today, so this is the one core change
the plan needs: a type-keyed slot with typed access. It is *proposed* to the core
owner, not made here (the coordination rule in `toolkit-roadmap.md`).

Two consequences that must be designed in from the first line, because they
cannot be retrofitted:

```rust
// 1. hot reload: the reload orchestrator builds a new runtime and hands it the
//    old one's carry-over set. Only types declared Reloadable migrate.
trait Reloadable { fn carry_over(&mut self, old: &mut dyn Any); }
// QueryClient, Storage, HttpClient, Router history: Reloadable.
// Component-scoped hook state: not — that is the documented reload semantics.

// 2. tests: Shared must be observable, so a test can assert a value was
//    allocated once, not twice.
fn Shared::<T>::entries(runtime: &Rc<RefCell<ReactiveRuntime>>) -> usize;
```

### 0.2 A clock you can advance

```rust
// web: Date.now() and setTimeout, so every TTL test sleeps or fakes timers.

// Riode
pub trait Clock { fn now(&self) -> Instant; }
pub struct SystemClock;                 // the default
pub struct ManualClock;                 // now() moves only when the test says so
```

`stale_after`, `gc_after`, retry backoff, `use_debounced`, token expiry and
storage flush all read one `Clock` out of the runtime's `Shared` slot. **No test
in this family sleeps.** `use_frame_clock` stays what it is (a display clock);
`use_wall_clock` stays what it is (a civil-time reading); `Clock` is the
scheduler's clock, and they are three different things.

### 0.3 Equality, for selectors

```rust
// React: useSyncExternalStore takes isEqual per selector, or you re-render on
// every store write.
let count = useQuery({ select: s => s.count });        // re-renders on identity

// Riode
let count = q.select(|u: &User| u.name.clone(), Equality::Shallow);
```

`Equality::{Always, Never, Shallow, Deep}`. `Always` is the default: comparing a
`f32` or a `Copy` struct needs nothing, and the expensive policies are opt-in.
`Shallow` is for `Vec<T>`/`String` projections recomputed into a fresh
allocation (the common case for a `select`); `Deep` is for nested structures and
is opt-in because it is `fn`-per-field work on every write. This also generalizes
the existing `Signal::set_if_changed` into `set_eq(value, Equality)`.

### 0.4 A key

```rust
// TanStack Query — array keys, prefix invalidation by array truncation
queryKey: ['users']          // invalidating this clears ['users', 3] too

// Riode — a struct key, and a pattern for "all of them"
#[derive(Clone, Debug, PartialEq, Eq, Hash, Key)]
struct UserKey { id: u64 }

#[derive(Key, pattern)]
enum Users { All, One { id: u64 } }

client.invalidate(&Users::All);          // clears every UserKey
```

`Key::hash_into` is the identity — two keys that hash equal are the same request,
and the derive is what makes that true instead of hopeful. Invalidation is a
*pattern match* (`KeyPattern::matches`), not array truncation, so `Users::All`
clears `UserKey { id: 3 }` without a shared `Vec` shape.

`Key` is a plain hash, not a serialized form: persistence (§4.11) stores the key
alongside its value through serde, and a key that cannot be deserialized is
dropped on load rather than guessed.

### 0.5 A cancel token

```rust
// fetch — AbortSignal, threaded into the request
fetch(url, { signal });

// Riode
use_query(SearchKey { q })
    .fetch(|key, cancel| api.get("/search").query("q", &key.q).send_json(cancel))
```

```rust
pub struct Cancel(Arc<AtomicBool>);
impl Cancel {
    fn is_cancelled(&self) -> bool;
    fn on_cancel(&self, f: impl FnOnce() + Send + 'static);   // fires once
}
```

`TaskHandle::cancel` today sets a flag after the work is queued; a request already
inside a socket read cannot notice. The token travels *into* the work instead.
`HookError::Cancelled` joins the vocabulary, so an aborted request is a value,
not a log line.

### 0.6 The pump rule

The existing crates expose `pump()` and the host calls it: the engine at frame
seams, `examples/dbg_config.rs` in its own loop. This family keeps that rule, and
says it once so six crates do not each invent a driver:

```rust
// engine host, once per frame, after input and before commit:
riode_toolkit_common::pump_all(&runtime);
// which is: every Bridge registered on the runtime, in registration order,
// capped per pump (the existing PUMP_CAP = 256), returning the drained count.
```

A hook therefore never needs a thread of its own to become live, and a test
drives the same code path the engine drives. `pump_all` is what makes §4's
"results land on the reactive thread" true by construction rather than by
convention.

---

## 1. Toolkit `util` (`tk-util`) — the trivial hooks

No backend, no threads, no policy. Pure reactivity over what core already
provides, so a shell stops writing `helpers.rs`. This crate exists because these
ten-liners are silently duplicated in every widget, and because `use_debounced`
is a hard dependency of §3's search field and §2's write-behind.

### 1.1 State containers

```rust
// usehooks-ts
const [on, toggle] = useToggle(false);
const [count, { inc }] = useCounter(0);
const [map, actions] = useMap<string, number>();

// Riode — the signal *is* the container; methods are sugar over set/update
let on = use_toggle(false);
on.get(); on.toggle(); on.set_true();

let count = use_counter(0);        // Signal<i32> + increment()/decrement()/reset()
let tabs = use_map::<TabId, TabState>();
tabs.insert(id, state); tabs.remove(&id); tabs.get(&id);   // Signal<HashMap<_,_>>

let tags = use_set::<String>();
let rows = use_list::<Row>();
rows.push(row); rows.remove(i); rows.move_item(from, to); rows.retain(|r| …);
```

`use_list` is the array primitive the whole family leans on: `move_item` is what
a reorder handler calls, and `retain` is what a filter does, both writing once
(one observer pass, not one per element).

Every one of them returns `Signal<T>`, so a container composes with `.map()`,
`<for each>`, and a `Prop<T>` prop with no adapter. Nothing here is a new type.

### 1.2 Derived and remembered values

```rust
// usehooks-ts
const prev = usePrevious(value);
const mounted = useMounted();

// Riode
let prev = use_previous(&value);   // Option<T>, None on the first build
let mounted = use_mounted();        // false on first build, true after
let is_open = use_computed([&query.is_fetching, &mounted], |f, m| *f && *m);
```

`use_computed([a, b, …], f)` is `Computed` over N inputs — it exists because
`Signal::combine` already does the join, and a component should not have to write
two closures and a tuple to say "these two, together".

**Not here:** `useMemo(f, [deps])`. `Computed` tracks reads; a dependency array is
a manual, wrong-prone restatement of what tracking already knows, and adding the
spelling would teach the wrong model.

### 1.3 Time-shaped values

```rust
// usehooks-ts / react-use — every one of these sleeps in its own tests
useDebounce(value, 200);
useCountdown(deadline);

// Riode — all of them read the injected Clock (§0.2), so the tests do not sleep
let q = use_debounced(&raw_query, Duration::from_millis(200));   // Signal<T>
let click = use_throttled(&press, Duration::from_millis(50));

let dead = use_countdown(deadline);      // Signal<Duration> + expired: Signal<bool>
let sw = use_stopwatch();                // elapsed()/start()/stop()/reset()

let tick = use_interval_when(move || visible.get(), Duration::from_secs(1));
let away = use_idle(Duration::from_secs(300));   // Signal<bool>: screensaver, lock
```

`use_debounced` is `Fn(&Signal<T>) -> Signal<T>` on purpose: debouncing is a
property of *a value*, not of a callback, and a debounced callback with a stale
closure is the bug the value form cannot have. `use_idle` is not an interval —
it is the *absence* of events, which is why `Poll`'s warden is the wrong
primitive for it.

### 1.4 Interop with `use_async`

```rust
// use_async gives Signal<AsyncValue<T>>; a Query gives separate signals (§4.2).
// One adapter, so a component written against either reads the same.
let state: Signal<AsyncValue<User>> = user.query.as_async();
```

### 1.5 The `util` refusal list

| Not shipped | Why |
| :--- | :--- |
| `use_memo(f, deps)` | `Computed` tracks; a deps array restates it wrongly |
| `use_force_update` | not a model Riode has; a signal write is the update |
| `use_local_storage` | that is §2, and it must not live in the bag of tricks |
| `use_media_query("(min-width: …)")` | no CSS, no media queries: `use_window_size` exists |
| `use_on_click_outside` | focus/overlay policy, deferred (research §2.16) |

---

## 2. Toolkit `store` (`tk-store`) — persistent and session storage

`JsonConfig` in `riode-toolkit-io` is a **typed whole-file** config: one struct,
one path, atomic write-back. It is right for `bar.json` and wrong for everything
below — a per-key KV, a session scope, an evictable cache, a value with a schema
version. Those are this crate.

### 2.1 The four scopes

```rust
// web                          lifetime                      survives reload?  survives restart?
localStorage                    process + user + forever       yes               yes
sessionStorage                  the tab                        yes               no
Cache API / service worker      until evicted                  yes               yes (evictable)
a JS variable                   while mounted                  no                no

// Riode
Scope::Persistent   // $XDG_DATA_HOME/<shell>/…      yes    yes    never evicted
Scope::Session      // in memory + a reload file      yes    no     never evicted
Scope::Cache        // $XDG_CACHE_HOME/<shell>/…      yes    yes    LRU-evictable, TTL
Scope::Ephemeral    // in memory only                 no     no     — use_signal's job
```

`Scope::Session` is the one the web has no honest analogue for, and the one this
project needs most: `docs/hot-reload.md` makes a reload cheap and common, so
"state died because I edited my shell" is a real bug class. Session means
**survives a reload, dies with the process** — written to a file at exit-worthy
moments and read at boot, keyed by scope.

`Scope::Ephemeral` is listed and immediately deferred to `use_signal`, because a
second in-memory store is a way to lose the one rule that makes this crate
useful: if it is in the store, it outlives the build that made it.

### 2.2 A value

Two spellings, one implementation: `use_storage(scope)` is the handle (several
keys, records, migrations, an explicit `flush()`), and `use_stored(key, default)`
is the single-value one-liner most widgets want.

```rust
let store = use_storage(Scope::Persistent);   // handle over Shared<Storage>
store.flush();                                // force the write-behind now
store.keys();                                 // what is actually stored
store.remove("sidebar.open");
```

```rust
// web
localStorage.setItem('sidebar.open', 'true');
const open = localStorage.getItem('sidebar.open') === 'true';   // stringly, sync, per read

// Riode — typed, reactive, one write-behind
let open = use_stored("sidebar.open", false);     // Signal<bool>
open.get();
open.set(true);                                   // debounced flush, atomic

let accent = use_stored_eq("accent", Color::WHITE, Equality::Always);
// set_eq writes only when the value actually changed — the "don't touch the
// disk on every drag frame" spelling, next to the plain one.
```

A key is a path segment, not a flat string blob: `use_stored("mail.folder", …)`
and `use_stored("mail.density", …)` land as two entries in one file (or two
files, per backend §2.7) and neither can corrupt the other. A key that stops
existing (a removed setting) is dropped on the next flush, and that is deliberate:
a value nobody reads is garbage, and the store reports the drop in dev.

### 2.3 A typed record, with migrations

```rust
// Zustand persist
{ version: 3, migrate: (persisted, version) => …, partialize }

// Riode
#[derive(Clone, Serialize, Deserialize)]
struct Prefs { density: Density, accent: Color }

let prefs = use_record::<Prefs>("prefs")
    .version(3)
    .migrate(1, |v1: PrefsV1| PrefsV2::from(v1))
    .migrate(2, |v2: PrefsV2| Prefs::from(v2))
    .default(Prefs::default())
    .call();

prefs.get();                         // Prefs
prefs.update(|p| p.density = Density::Compact);
```

Semantics, each an assertion in the crate's tests:

- **A payload older than the binary** runs the migration chain from its recorded
  version to the current one. `version()` is stored next to the value.
- **A payload *newer* than the binary** refuses to load: it reports
  `HookError::Backend("store version 4 > known 3")` and leaves the file
  untouched. Silently downgrading user data is how a settings pane eats a
  config.
- **A payload that fails to parse** keeps the default, reports the error, and
  does **not** overwrite the file until the user writes. The existing
  `JsonConfig` rule ("a parse failure keeps the last good value") is the model.
- **`default(..)` is lazy** — a default that allocates is not built on the boot
  path when the value is on disk.

### 2.4 A cache entry

```rust
// Cache API / SWR with ttl
cache.match(req, { maxAge });

// Riode
let icons = use_cached::<IconSet>("icon-set", Duration::from_secs(86_400));
icons.get();          // Option<IconSet> — None when absent, never a "loading"
icons.store(set);
icons.invalidate();   // delete + notify
```

`Scope::Cache` is explicitly **losable**: LRU under a byte budget, TTL per entry,
evicted without ceremony. Anything that must survive belongs in `Persistent`.
Budget is per scope (`Scope::Cache.with_budget(64 * 1024 * 1024)`), and hitting it
is a normal event, not an error.

### 2.5 The bridge to a plain signal

```rust
// the missing piece between "component state" and "on disk"
let filter = use_persist(use_signal(String::new()), Scope::Session, "launcher.filter");
//                     └─ loaded from the store at first build, written behind
```

`use_persist` is why storage and state are separate crates: `use_signal` owns the
value, `tk-store` owns the durability, and `use_persist` is the one-line join.
Writing it the other way round (`use_stored` returning something that is also a
`Signal`) is what forces every implementation to make the store the source of
truth, which is how a slow disk becomes a slow UI.

### 2.6 Write policy

| Concern | Rule |
| :--- | :--- |
| Coalescing | per-key debounce (`Clock`), one flush per key per window; a drag slider writes once, not 60 times |
| Atomicity | temp file + rename, in the directory of the target (`FileView::write` already does this) |
| Ordering | writes to one key are serialized; two keys may land in either order |
| Durability points | explicit `flush()`, scope `Drop`, and process exit — a `Drop` that blocks is capped at a deadline |
| Concurrency | a writer lock (`fs4`) around the flush: two shells (bar + launcher) may open the same store |
| External edits | a `notify` watcher per scope, mtime-diffed like `JsonConfig`'s watcher, so a hand-edited file lands live |
| Permissions | `0600` on files, `0700` on directories created by the store — a shell stores tokens |
| Corruption | a truncated file keeps the last good value in memory, reports, and refuses to overwrite until the next explicit write |

### 2.7 Backends and paths

```rust
// one trait, two implementations, chosen by feature and by payload size
trait StoreBackend { fn load(&self, key: &str) -> Result<Option<Vec<u8>>>; fn store(…) }
// store-backend-files  — one directory per scope, one file per record, plus an
//                        index file; debuggable, the default
// store-backend-fjall  — an LSM KV (fjall is already a workspace dependency via
//                        maio); for the cache scope and large keys
```

Paths come from one function so no crate invents its own:

```rust
let dirs = use_paths();
dirs.data();    // $XDG_DATA_HOME/<shell-id>/
dirs.cache();   // $XDG_CACHE_HOME/<shell-id>/
dirs.session(); // $XDG_RUNTIME_DIR/<shell-id>/session/
```

`use_paths` is the `Quickshell.dataDir`/`cacheDir` concept from
`desired-toolkit-api.md` §10.4, promoted to a hook that every crate reads. A
shell id comes from the binary name unless declared, so two shells never share a
directory by accident.

### 2.8 The `store` refusal list

| Not shipped now | Why |
| :--- | :--- |
| A record store with indices (`use_db`, IndexedDB's real job) | phase 2 of the roadmap: an index is a cursor engine, not a value |
| Async/`await` storage API | the hook returns a signal; there is nothing to await at the call site |
| String-only values | typed, or it is a config file (§`JsonConfig`) |
| A `Storage` event | one process, one store; cross-instance change comes from the watcher |

---

## 3. Toolkit `net` (`tk-net`) — the transport

There is no HTTP client in this workspace: no `reqwest`, `ureq`, `hyper`, `curl`
or `tokio` in any `Cargo.toml`. This crate is that client, and it is a
prerequisite for §4's most common use. It knows nothing about caching; §4 knows
nothing about sockets. That split is the design.

### 3.1 The client

```js
// axios
const api = axios.create({ baseURL, timeout: 5000, headers: { 'user-agent': 'x' } });
```

```rust
// Riode — a Shared client (§0.1), so every component gets the same pool
let api = use_http_client()
    .base_url("https://api.example.com")
    .timeout(Duration::from_secs(5))
    .header("user-agent", concat!("riode/", env!("CARGO_PKG_VERSION")))
    .call();                                  // Http, a cheap handle over Shared
```

`.call()` returns a handle over the shared client; calling `use_http_client()`
twice with different builders is a dev-time warning (the first one wins), because
two clients with different timeouts sharing one connection pool is the kind of
ambiguity that shows up as a mysterious timeout.

### 3.2 A request

```rust
let res = api.get("/users/{id}")
    .path("id", &id.get())                    // path parameters, percent-encoded
    .query("expand", "profile")               // query string, percent-encoded
    .bearer(&token.get())
    .header("accept", "application/json")
    .send(&cancel)?;                          // Result<Response, HookError>
```

The builder is `bon` (house rule: 5+ arguments is a builder). In scope, because a
shell hitting an API needs all of it:

| Concern | Spelling |
| :--- | :--- |
| methods | `api.get/.post/.put/.patch/.delete/.head` |
| bodies | `.json(&value)`, `.form(&pairs)`, `.text(..)`, `.bytes(..)`, `.multipart(..)` |
| auth | `.bearer(..)`, `.basic(user, pass)` |
| conditional | `.if_none_match(etag)` — the cache-friendly spelling §4.11 persists |
| encoding | path and query parameters always percent-encoded; a raw string is `.raw_query(..)` |
| cancellation | `.send(&cancel)`; check between connect, headers and body reads |

### 3.3 A response

```rust
res.status();                 // u16
res.header("content-type");   // Option<&str>
res.json::<User>()?;          // typed decode, serde
res.text()?;                  // String, lossy on invalid utf-8, reported
res.bytes()?;                 // Vec<u8>
res.url();                    // the final URL, after redirects
```

**A non-2xx status is not an error by default.** `res.status()` and a body are
available for a 404 the caller wants to interpret; `.error_for_status()?` is the
opt-in that turns 4xx/5xx into `HookError::Http { status, body }`. This is the
`fetch` model, not axios' throw-on-4xx, and it is what lets §4 decide retry
policy in one place instead of guessing from a string.

### 3.4 The error vocabulary

```rust
pub enum NetError {
    Timeout { phase: Phase },      // Connect | Headers | Body
    Dns(String),
    Tls(String),
    Connect(String),
    Http { status: u16, body: Option<String> },   // only via error_for_status
    Decode(String),                                // serde / utf-8
    TooManyRedirects,
    BodyTooLarge { limit: u64 },                   // a hard cap, default 8 MiB
    Cancelled,
}
```

Flattened into `HookError` so a query's `error` is one type. `Timeout` carries a
*phase* because "hung during TLS handshake" and "server accepted and went silent"
are different bugs with the same symptom, and a shell's error toast should not
say "timeout" for both.

### 3.5 Middleware

```js
axios.interceptors.request.use(addToken);
```

```rust
// Riode — an explicit chain on the client, not a mutable global registry
api.middleware(|req| {
    if let Some(token) = session.token() { req.bearer(token) } else { req }
});
// the 401 case: not a retry inside the transport, but a policy the caller names
api.on_status(401, |req, res, retry_once| { … });
```

Two reasons it is not axios' interceptor: a global mutable registry cannot be
tested hermetically (two tests mutate it in either order), and a 401 refresh
belongs to whoever owns the token — usually a `use_mutation` (§4.8) or a session
store, not the socket layer. `on_status` is a *hook* into the response path with
one retry in hand, which is the smallest shape that covers the real case.

### 3.6 Timeouts, limits, cancellation

- Three timeouts, all optional and all distinct: `connect`, `headers`, `total`.
  A default `total` of 30 s exists and is visible in the builder that set it.
- A body cap (`8 MiB` default) — a shell is not a browser and an unbounded body
  is how a 400 MB video JSON kills a bar.
- Redirects: 10 max, cross-origin strips `authorization`/`cookie`, loop detected
  by visited set.
- Cancellation is checked at three points (pre-connect, post-headers, per chunk);
  a cancelled request returns `Backend(Cancelled)` and frees its thread.

### 3.7 Connectivity

```rust
// navigator.onLine
navigator.onLine

// Riode
let online = use_online();       // Signal<bool>
online.get();
```

Source: the routing table plus a cheap TCP connect, behind one `Connectivity`
trait so `tk-network` (when it lands) can replace the probe without changing a
call site. §4.3's `refetch_on_reconnect` reads this and nothing else.

### 3.8 Transport decisions

| Decision | Choice | Why |
| :--- | :--- | :--- |
| Backend | `ureq` (blocking, small) | no async runtime is allowed in the family; `blocking + thread` is the model |
| TLS | `rustls` by default, `native-tls` behind `net-backend-native-tls` | a distro shell must not need OpenSSL; a corporate CA must be possible |
| HTTP/2 | off initially | one connection per request is fine for a shell; revisit with a real workload |
| Proxy | `http_proxy`/`https_proxy`/`no_proxy`, then `/etc/environment` | the only place a user configures it |
| gzip/brotli | `flate2` / `brotli` behind `net-compression` | a shell fetches mostly JSON and pages |
| Cookies | none by default, `net-cookies` optional | a session token belongs in the store (§2), not in a jar |

### 3.9 The `net` refusal list

| Not shipped | Why |
| :--- | :--- |
| An async API (`async fn get`) | no runtime; a caller is a backend thread already |
| A global request interceptor registry | untestable mutation; `.middleware()` is per client |
| Auto-retry inside `send` | policy belongs to §4.4, where the key and the cache are |
| HTTP/2, WebSockets | `tk-stream` is research (`more-toolkid.md` §2.12) |
| A cookie jar as default-on | state leaking between unrelated requests |

---

## 4. Toolkit `query` (`tk-query`) — the request cache

`use_async` is fire-once: it takes an `FnOnce`, `take()`s it out of a `RefCell`,
and never runs it again. No key, no sharing between call sites, no stale policy,
no refetch, no retry, no dedupe, no invalidation. This crate is that missing half,
and it is the most valuable item in the plan.

### 4.1 A key

```rust
#[derive(Clone, Debug, PartialEq, Eq, Hash, Key)]
struct UserKey { id: u64 }

#[derive(Key, pattern)]
enum Users { All, One { id: u64 }, Team { id: u64 } }
```

Two call sites with an equal key share one entry — that equality is the entire
cache contract, and it is a type, not a stringly convention. A key must be
`Clone` (it travels to the backend thread) and cheap to hash.

### 4.2 A query

```js
// TanStack Query
const { data, error, status, isFetching } = useQuery({
  queryKey: ['user', id], queryFn, staleTime: 30_000, gcTime: 300_000, retry: 3,
});
```

```rust
// Riode — the hook call is the builder; the value is a handle, like use_scroll
let user = use_query(UserKey { id })
    .fetch(|key, cancel| api.get("/users/{id}").path("id", &key.id).send_json(cancel))
    .stale_after(Duration::from_secs(30))
    .gc_after(Duration::from_secs(300))
    .keep_previous()                  // a new key shows the old value while fetching
    .call();

user.data.get();        // Option<User>
user.status.get();      // QueryStatus::Pending | Success | Error
user.fetching.get();    // bool — a background fetch is in flight
user.stale.get();       // bool — past stale_after
user.error.get();       // Option<HookError>
user.updated_at.get();  // Option<Instant>
user.refetch();         // fetch now, ignoring stale_after
user.cancel();          // abort the in-flight fetch (§0.5)
```

Why five signals and not one `Signal<QueryState<T>>`: with one value, a component
watching `fetching` wakes on every data write, and a `<for>` over `data` rebuilds
because a spinner started. Fine-grained reads are what this framework is *for*.
`as_async()` (§1.4) is the one-value view for callers who want it.

`QueryStatus` exists next to `data` because "no data yet" and "no data because it
failed" are different screens:

```rust
match (user.status.get(), user.data.get()) {
    (_, Some(u)) => view! { <profile user=u /> },       // data wins, even stale
    (QueryStatus::Pending, None) => view! { <spinner /> },
    (QueryStatus::Error, None) => view! { <error msg=user.error /> },
}
```

### 4.3 Staleness, lifetime, and refetch policies

```rust
let feed = use_query(FeedKey)
    .fetch(…)
    .stale_after(Duration::from_secs(60))     // fresh: serve cache, do not fetch
    .gc_after(Duration::from_secs(600))       // unobserved: drop after this
    .refetch_on_focus()                        // §0.2 Clock + window focus signal
    .refetch_on_reconnect()                    // §3.7 use_online
    .refetch_interval(Duration::from_secs(30)) // Poll::Every semantics, lease-gated
    .call();
```

| Rule | Behaviour |
| :--- | :--- |
| fresh | serves `data`, **no** request, `fetching` stays false |
| stale | serves `data` immediately **and** fetches; `fetching` true; `data` unchanged until the new value lands |
| no entry | `status = Pending`, `data = None` until it lands |
| unobserved for `gc_after` | entry dropped; a later mount is a fresh query |
| interval | the loop runs only while a lease is held — `PollWarden`'s rule: an unread query costs nothing |
| `keep_previous` | when the **key** changes (search-as-you-type, page 2), `data` keeps the previous key's value while the new one fetches, instead of reverting to `None` and blanking the list |

`refetch_interval` reuses `Poll::Every` and the warden from
`riode-toolkit-common`: a bar that scrolls off screen stops polling without any
code at the call site.

### 4.4 Retry

```rust
.retry(Retry::times(3).backoff(Backoff::exponential(Duration::from_millis(200)).cap(Duration::from_secs(10)).jitter(true)))
```

- **Retryable by default: network errors, timeouts, 5xx, 429.** Never 4xx
  (except 429), never a decode error, never `Cancelled`.
- `Retry::until(|err| …)` for a caller who knows better; `Retry::never()`.
- `Retry-After` (seconds or HTTP-date) overrides the backoff when present.
- Backoff is computed against the injected `Clock`, so the test asserts the
  schedule (200, 400, 800 ms ± jitter) without waiting for it.
- A retry does not clear `data`: a stale value stays on screen while retrying.

### 4.5 Dependent queries

```rust
// TanStack: enabled
useQuery({ queryKey: ['todos', userId], enabled: !!userId });

// Riode — the input's own read is the subscription
let user = use_query(UserKey { id }).fetch(…).call();
let todos = use_query(TodosKey { id })
    .when(user.data.map(|u| u.is_some()))      // Computed<bool>
    .fetch(…)
    .call();
```

`when` takes anything readable as a `bool`. While false the query is `Idle`, does
not fetch, and does not error — a dependent query that has not been enabled is
not a failure.

### 4.6 Selecting

```rust
// TanStack: select, with structural sharing
select: (u) => u.name

// Riode
let name = user.select(|u: &User| u.name.clone(), Equality::Shallow);   // Computed<String>
```

The projection is a `Computed`, so a widget watching the name does not wake when
the avatar URL changes. Without `Equality::Shallow`, a `String`/`Vec` projection
wakes on every refetch that produced an equal value — which is the "my list
flickers on every poll" bug.

### 4.7 The client

```rust
let client = use_query_client();          // handle over Shared<QueryClient>
```

| Command | Use |
| :--- | :--- |
| `prefetch(key, fetch)` | warm an entry before a click (open a profile, preload a page) |
| `invalidate(&pattern)` | clear entries matching a `KeyPattern`; observers refetch if mounted |
| `invalidate_all()` | the nuclear option, named as such |
| `set_data(key, f)` | a write landed elsewhere (IPC, another mutation); seed the cache |
| `get_data::<T>(key)` | read a cached value without subscribing — the "is it warm?" question |
| `cancel(key)` | abort an in-flight fetch, leave the entry |
| `remove(key)` | drop the entry; the next mount is a cold fetch |
| `is_fetching(key)` | `bool`, for a list of rows each with its own spinner |
| `entries()` | the recorded list, for devtools and tests (`feature = "devtools"`) |

`invalidate` is the idiom that keeps a shell coherent: a mutation names what it
invalidated once, and every widget showing that data refreshes without knowing
about the mutation.

### 4.8 Mutations

```rust
// TanStack: onMutate applies an optimistic write, onError rolls it back
let save = use_mutation()
    .run(|input: Profile, cancel| api.put("/me").json(&input, cancel))
    .optimistic(|input, cache| cache.set_data(MeKey, |me| merge(me, input)))
    .on_success(|_, client| client.invalidate(&Users::All))
    .call();

save.run(profile);
save.state.get();     // MutationState: Idle | Pending | Success(T) | Error(HookError)
save.reset();
```

- The optimistic write goes into the **cache**, before the request, and the
  previous value is captured for rollback. Both are ordinary cache writes, which
  is why mutations live here and not in a separate crate.
- Serialization: mutations on the same key run in submission order, one at a
  time — a double-click on "save" must not race itself.
- `on_error` receives the `HookError` *and* the rolled-back value, so a toast can
  say what failed and the UI can show what it reverted to.
- `optimistic` is opt-in: an unoptimistic mutation leaves the cache alone until
  `on_success` invalidates.

### 4.9 Paged reads

```rust
let feed = use_infinite_query(FeedKey)
    .page(|cursor: Option<String>, cancel| {
        let mut req = api.get("/feed");
        if let Some(c) = cursor { req = req.query("after", &c); }
        req.send_json::<Page>(cancel)
    })
    .call();

feed.pages.get();          // Vec<Page>, in order
feed.all_items();          // Computed of the flattened view — the <for> input
feed.next_page();
feed.has_more.get();       // from the page's own cursor field
feed.fetching_next.get();
```

Cursor, not page number: a feed re-orders under you, and `page=3` is a different
page by the time you ask. A page that returns no cursor ends the list.

### 4.10 Several at once

```rust
// three independent reads, one handle
let dash = use_queries((
    use_query(BatteryKey).fetch(…),
    use_query(WeatherKey).fetch(…),
    use_query(NewsKey).fetch(…),
));
dash.all_ready.get();      // bool — every one has data
dash.any_error.get();      // Option<HookError>
```

Not a combinator algebra: the tuple is the whole API, and the aggregate signals
are projections over the children.

### 4.11 Persistence

```rust
QueryPersister::attach(use_query_client())
    .store(use_storage(Scope::Cache))
    .only(&Users::All)                  // KeyPattern: which entries are worth disk
    .max_age(Duration::from_secs(86_400))
    .call();
```

TanStack's `persistQueryClient`. A shell that boots with last-known data and
refreshes behind it is the difference between "instant" and "spinner on every
launch" — the OS-level version of server-side hydration. Only entries matching a
pattern persist (persisting a search-as-you-type cache is a privacy problem, not
a performance one), and an entry older than `max_age` loads as *absent*.

### 4.12 The `query` refusal list

| Not shipped | Why |
| :--- | :--- |
| Array keys (`["users", id]`) | untyped; struct keys hash exactly and invalidate by pattern |
| Suspense / error boundaries | no suspension in Riode; `status` + `data` is the model |
| Structural sharing of results | `Equality` on the projection covers the real case |
| A normalizing entity cache (Apollo/Relay) | a product decision, not a toolkit |
| `queryFn` retries inside the transport | one policy, in §4.4 |
| Automatic refetch on *every* signal change | `when` + `stale_after` are explicit; implicit invalidation is unpredictable |

---

## 5. Toolkit `intl` (`tk-intl`) — messages, numbers, dates, zones

Two holes, one crate. Every string in a shell is hardcoded English today, and
`riode-toolkit-io/src/clock.rs` says *"UTC for now: local-zone handling lands with
the desktop toolkit"* — that half also belongs here, because a date is formatted
in a locale and a zone at the same time and splitting them produces two
conventions.

### 5.1 Locale

```rust
// i18next
i18n.changeLanguage('fr');  // then every t() must be re-run by the framework

// Riode — the locale is a signal, so a t() is a computed, not a re-render
let i18n = use_i18n().detect().call();     // LANG/LC_ALL/LANGUAGE, then en
i18n.locale.get();                         // Locale
i18n.set_locale(Locale::Fr);               // every t() and every formatted value re-evaluates
i18n.locales();                            // every catalog compiled in
```

`detect()` reads `LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, `LANG` in that order,
handles `fr_CA.UTF-8` → `fr-CA` → `fr` negotiation, and returns `en` when nothing
matches. A declared `.default_locale(Locale::En)` wins over detection; the shell
id's own setting (from `tk-store`) wins over both, because a user who picked a
language in a settings pane did not mean "whichever `LANG` the compositor
exported".

### 5.2 Catalogs

```rust
// i18next
i18next.addResourceBundle('en', 'translation', { 'mail.unread': '…' });

// Riode — a catalog is a file, compiled in or loaded lazily
let i18n = use_i18n()
    .catalog(include_str!("../locales/en.ftl"))
    .catalog(include_str!("../locales/fr.ftl"))
    .fallback(Locale::En)
    .call();
```

Fluent (`.ftl`) rather than a JSON key map, for one concrete reason: plurals and
gender are *grammar* (and ICU4X owns the rules Fluent selects with), and a key
map forces a count-suffix convention
(`key_one`, `key_other`, `key_few`) that has to be hand-maintained per language.
A catalog that fails to parse is a compile error for `include_str!` and a
reported `HookError` for a runtime load — never a silently empty UI.

```rust
// lazily, from the store (§2) or an embedded feature — a "load my language" path
i18n.load(Locale::Ja).from_path(data_dir.join("locales/ja.ftl")).call();
```

Keys are written with dots (`mail.unread`) and stored with hyphens
(`mail-unread`): FTL forbids a dot in a message id, so the catalog folds dots on
its second attempt rather than forcing every call site to know the restriction.

Missing-key behaviour, stated because every catalog system gets it wrong: a
missing message returns the **key** (`"mail.unread"`) and reports once in dev.
Never an empty string (a blank label is indistinguishable from a layout bug) and
never a panic (a missing translation must not take down a bar).

### 5.3 A message

```rust
// i18next
t('mail.unread', { count: 3 })

// Riode
i18n.t("mail.unread").count(3).get();            // String
i18n.t("window.closed").arg("app", &name.get()); // -> a Computed<String> input
```

`.t()` returns a handle, `.get()` a `String`, and every argument may be a plain
value or a readable — so the common case in a `view!` is one expression:

```rust
<text>{i18n.t("mail.unread").count(unread.get()).get()}</text>
<text>{i18n.t("window.closed").arg("app", &app_name).get()}</text>
```

`.count(n)` selects the plural category through the catalog's own rule
(`zero/one/two/few/many/other` differences are the point: Arabic has six,
Japanese has one). `.arg()` performs the catalog's placeholder substitution; a
missing argument is a dev-time report and leaves the placeholder visible.

### 5.4 Numbers, dates, durations

```rust
// Intl.NumberFormat / Intl.DateTimeFormat
new Intl.NumberFormat(locale, { style: 'percent' }).format(0.42)

// Riode
i18n.number(1234.5, NumberStyle::Decimal);           // "1,234.5" / "1 234,5"
i18n.number(0.42, NumberStyle::Percent);             // "42%" / "42 %"
i18n.number(bytes, NumberStyle::Bytes);              // "1.4 MB" — one spelling, not per-widget
i18n.date(ts, DateStyle::Medium);                    // "Nov 30, 2026" / "30 nov. 2026"
i18n.time(ts, TimeStyle::Short);                     // "14:05" / "2:05 PM"
i18n.time_with_zone(now, zone);                      // §5.6: wall time in that zone, formatted
i18n.duration(Duration::from_secs(3725));            // "1 h 2 min" — compact form
i18n.list(&["a", "b", "c"]);                         // "a, b, and c" — the Oxford-comma case
```

`NumberStyle::Bytes` earns its place because a shell prints file sizes and
transfer rates constantly and every one of them currently writes its own `/1024`
ladder — with a different rounding rule each time.

### 5.5 Relative time

```rust
// date-fns
formatDistanceToNow(date)

// Riode — live: it ticks, and it reads the injected Clock (§0.2)
let age = i18n.relative(updated_at);     // Signal<String>
age.get();                               // "3 minutes ago" → "4 minutes ago" by itself
```

`relative` is a `Computed` over the injected clock with a coarse tick (the update
granularity follows the current bucket: seconds below a minute, minutes below an
hour), so fifty timestamps on screen do not mean fifty tickers.

### 5.6 Time zones

```rust
// Intl.DateTimeFormat().resolvedOptions().timeZone

// Riode — the missing half of use_wall_clock
let zone = use_time_zone();          // Signal<TimeZone> — from TZ, then /etc/localtime
zone.get();                          // TimeZone { name, offset, dst }
zone.offset_at(instant);             // seconds, DST-correct for that date
zone.is_dst_at(instant);
```

This closes the `io/clock.rs` TODO without rewriting that crate: `use_wall_clock`
keeps its UTC reading (it is a display clock at a precision), and a clock face
that needs local civil time formats `zone.offset_at(now)` — the same composition
`intl.date` does. A full `Temporal` port is explicitly not the goal; `cfg(tz)`
data is read from `/usr/share/zoneinfo` when present, and a missing zone falls
back to UTC with a report rather than to a wrong hour.

### 5.7 Collation

```rust
i18n.collate("Ärger", "Zimmer");    // Ordering — Ä sorts near A in German
i18n.sort_by(&mut names, |n| n.as_str());
```

`str::cmp` puts `Ä` after `Z`, which is visible in any sorted list of names or
files. Collation is one function on the same locale state, so a list sorted by
`i18n.sort_by` re-sorts when the locale changes — which is exactly the bug a
hand-rolled sort has.

### 5.8 Direction

```rust
i18n.direction.get();     // Direction::Ltr | Rtl
```

Read by layout (a `row`'s start/end, a chevron's mirror), never by a string
manipulation. Arabic/Hebrew catalogs ship with `Rtl`; a shell that ignores this
produces a mirrored sign pointing the wrong way, which is worse than an
untranslated string.

### 5.9 The `intl` refusal list

| Not shipped | Why |
| :--- | :--- |
| Compile-time `t!("key")` codegen | bakes the locale into the binary and blocks runtime switching |
| ICU4X's *facade* (`icu`) | binary size; the per-domain crates (`icu_decimal`, `icu_list`, `icu_collator`, `icu_datetime`) ship only the data their field sets need |
| A full Temporal port | civil-time math already exists in `io/clock.rs`; only the zone read is missing |
| Message extraction tooling | a repo script, not a runtime hook |
| `Intl`'s `srcset`-style layout negotiation, RTL mirroring of shadows | layout concerns, not message concerns |

---

## 6. Toolkit `router` (`tk-router`) — typed navigation

A shell has views, and today it has a `Signal<usize>` if it is lucky. The web's
insight (TanStack Router) is that **routes are data with typed parameters and
loaders**, not a component tree — which maps onto an enum better than onto React.

### 6.1 A route

```rust
// React Router — stringly paths and useParams lookups
<Route path="/mail/:folder/:id" element={<Mail/>} />

// Riode — the route *is* the enum; parameters are fields
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Route {
    Bar,
    Launcher { query: String },
    Settings { page: SettingsPage },
    Mail { folder: Folder, id: Option<MailId> },
}
```

A parameter cannot be missing (it is a field), a new required parameter is a
compile error at every construction site, and there is no `useParams::<T>("id")`
string lookup to get wrong. `Serialize`/`Deserialize` are for deep links (§6.7)
and for restoring the location (§6.9) — the enum is the wire format.

### 6.2 The router

```rust
let nav = use_router(Route::Bar).call();

nav.location.get();                       // Route
nav.push(Route::Settings { page: SettingsPage::Network });
nav.replace(Route::Settings { page: SettingsPage::Display });
nav.back();  nav.forward();
nav.can_go_back.get();  nav.can_go_forward.get();
nav.depth.get();                          // history length — the "stack" question
```

`push` grows the stack; `replace` overwrites the current entry (a settings
sub-page's first navigation is a `replace`, or Back takes you to a tab you never
saw). Navigating to the *current* route is a no-op, not a duplicate entry — the
single most common history bug in hand-rolled shells.

### 6.3 Nested views

```rust
// the layout is a projection over the location, not a parent component
let shell = use_router(Route::Bar).layout(|r: &Route| match r {
    Route::Bar | Route::Launcher { .. } => Layout::Bar,      // the bar stays mounted
    Route::Settings { .. } => Layout::Fullscreen,
    Route::Mail { .. } => Layout::Split,
}).call();

<match {shell.layout.get()}>
    {Layout::Bar} => view! { <bar /> {shell.child()} },
    …
</match>
```

A layout change remounts what it has to; a route change *within* a layout does
not, which is what keeps a bar from flickering on every navigation. `child()` is
the current route's body, so the shell has no per-route copy-paste.

### 6.4 Guards

```rust
// unsaved work must not be discarded by a navigation
let nav = use_router(Route::Bar)
    .guard(|from, to| {
        if matches!(from, Route::Mail { .. }) && !composer.dirty.get() {
            Guard::Allow
        } else {
            Guard::Confirm(Confirm::new("Discard draft?"))
        }
    })
    .call();
```

`Guard::{Allow, Deny, Confirm(..), Redirect(Route)}`, evaluated in registration
order, the last non-`Allow` winning. A denied navigation leaves `location`
untouched — no half-applied history entry, which is the failure mode of a guard
implemented as a check inside the destination view.

### 6.5 Loaders

```rust
// the reason a router exists at all in a data framework: a route knows its data
let nav = use_router(Route::Bar)
    .loader(|route: &Route, client: &QueryClient| match route {
        Route::Mail { folder, .. } => client.prefetch(MailKey(*folder), fetch_mail),
        Route::Settings { page } => client.prefetch(SettingsKey(*page), fetch_settings),
        _ => {}
    })
    .call();
```

A loader runs on `push`/`replace`, *before* the route becomes current, and calls
§4.7's `prefetch`. Result: by the time the view builds, its data is already in
cache (or in flight) — the difference between a view that pops in with content
and one that pops in with a spinner. A loader that fails does not block
navigation (the destination renders its own error state); it only warms a cache.

### 6.6 Deep links

```rust
// route <-> URI, both directions, one implementation
Route::to_uri(&Route::Settings { page: SettingsPage::Network });
// "riode://settings/network"
Route::from_uri("riode://launcher?query=firefox")?;   // Result<Route, LinkError>
```

`from_uri` is strict: an unknown route or a malformed parameter is an error the
caller reports, not a silent fallback to the bar (a silent fallback makes a
broken launcher shortcut look like "the shell ignores me"). Unknown *query*
parameters are ignored, because a link may carry tracking the shell does not know.

This is also the honest face for `use_ipc_target` (deferred in
`riode-toolkit-io/src/lib.rs`): `riode ipc navigate settings/network` parses a
URI and pushes a route. One parser, two front doors.

### 6.7 Overlays as routes

```rust
// a modal is a location you can go back from — not a bool
enum Route { … , Palette { seed: String } }
nav.push(Route::Palette { seed: String::new() });   // Escape/back pops it
```

The rule that makes this work: an overlay route is a *stack entry*, so `back()`
closes it and the shell's Back button and `use_shortcut`'s Escape agree by
construction. A modal stack kept in its own `Vec<Modal>` is a second history that
disagrees with the first.

### 6.8 Restoring where you were

```rust
// a shell that reopens on the view you left, across a reload
use_persist(use_router(Route::Bar).call().location_signal(), Scope::Session, "router.location");
```

Session scope (§2.1) and not persistent: a reload restores the view, a *restart*
opens on the default. That distinction is the whole reason both scopes exist.

### 6.9 The `router` refusal list

| Not shipped | Why |
| :--- | :--- |
| String paths + `useParams` | the enum is the contract; a string lookup is unchecked |
| File-based route codegen | no file system router in a compiled binary |
| Transition ownership | routes say *what*; `animation-desired.md`'s presence layer says *how it appears* |
| A separate modal stack | overlays are routes (§6.7), or they disagree with history |
| Nested outlets that remount everything | layouts are projections (§6.3) |

---

## 7. What a shell looks like over these hooks

Three vignettes, written the way `examples/` writes them, because an example
settles in five seconds what a paragraph argues for two minutes.

### 7.1 A bar with local time and weather

```rust
#[component(name = "bar::Status")]
pub fn Status() -> impl IntoElement {
    let i18n = use_i18n().detect().call();
    let zone = use_time_zone();
    let now = use_wall_clock(Precision::Minute);            // io, still UTC
    let weather = use_query(WeatherKey { city: city.get() })
        .fetch(|k, cancel| api.get("/weather").query("city", &k.city).send_json(cancel))
        .stale_after(Duration::from_secs(600))
        .refetch_on_reconnect()
        .call();

    view! {
        <g row gap=8 align_v="center">
            <text>{i18n.time_with_zone(now.get(), zone.get()).get()}</text>
            {match weather.data.get() {
                Some(w) => view! { <text>{i18n.number(w.temp, NumberStyle::Decimal).get()}</text> },
                None => view! { <spinner /> },
            }}
        </g>
    }
}
```

What this shows: `use_wall_clock` + `use_time_zone` compose into one formatted
string; the query serves cache instantly and refreshes on reconnect; the failure
path is `weather.error` bound to a tooltip, not a panic.

### 7.2 A settings pane that remembers

```rust
#[derive(Clone, Serialize, Deserialize)]
struct Appearance { density: Density, accent: Color, scale: f32 }   // v2

let prefs = use_record::<Appearance>("appearance")
    .version(2)
    .migrate(1, |v1: AppearanceV1| Appearance::from(v1))
    .default(Appearance::default)
    .call();

let page = use_router(Route::Settings { page: SettingsPage::Display })
    .guard(|_, _| if prefs.dirty().get() { Guard::Confirm("Discard?") } else { Guard::Allow })
    .call();
```

What this shows: a typed record with a migration chain, a guard reading the same
value the form writes, and a route that *is* the page state — no `Signal<usize>`,
no `Vec<Modal>`.

### 7.3 A launcher with a debounced server search

```rust
let raw = use_signal(String::new());
let query = use_debounced(&raw, Duration::from_millis(180));      // util

let hits = use_query(SearchKey { q: query.get() })
    .when(query.map(|q| !q.is_empty()))
    .fetch(|k, cancel| api.get("/search").query("q", &k.q).send_json(cancel))
    .keep_previous()                     // the previous list stays while typing
    .call();

let i18n = use_i18n().detect().call();

view! {
    <text_input value=raw />
    <for each={hits.data.get().unwrap_or_default()} key={|h| h.id}>
        {|_, hit| view! {
            <g row gap=8>
                <text>{hit.title.clone()}</text>
                <text s=11>{i18n.t("search.score").count(hit.score).get()}</text>
            </g>
        }}
    </for>
}
```

What this shows: `use_debounced` cuts the keystrokes, `when` prevents the empty
query, `keep_previous` stops the list from blanking between keystrokes — three
separate behaviours that a hand-rolled search field conflates into one
`if loading { … }`.

---

## 8. Conventions these six share

Inherited from `desired-toolkit-api.md` §20 and stated once more because these
crates are new code, not ports:

- **Errors are values on the hook**, never panics or logs: `error:
  Signal<Option<HookError>>` plus `Result` on the commands a caller awaits. A
  failed write, a failed fetch and a missing catalog all land in the same
  vocabulary (`Unavailable | Disconnected | Backend(..) | Cancelled | Http{..}`).
- **`Availability` wherever a backend can be absent**: `tk-net` (no network),
  `tk-store` (unwritable directory), `tk-intl` (no catalog for the locale). Not
  `tk-query` (its backend is the caller's closure) and not `tk-router` (no
  daemon at all). A hook that cannot be unavailable does not grow the head.
- **Tracing**: `#[instrument(skip_all, fields(…))]` on every call that leaves the
  process (a request, a flush, a watcher tick), never on a per-frame path.
  A query fetch's span carries the key's `Debug`; a request's carries method, URL
  host and status — never the body, never a bearer token.
- **Threads**: `tk-net` and `tk-query` share a dedicated pool (default
  `min(available_parallelism, 4)`, bounded queue, mandatory timeout); `tk-store`
  gets one writer thread per scope; `tk-intl` and `tk-router` get none. Nothing
  blocks the frame, and nothing borrows `spawn_task`'s 1–4 threads for a socket
  read.
- **The host pumps** (§0.6). A hook never needs its own driver; a test drives the
  same `pump_all` the engine drives.
- **Doc-tests carry the snippets in this document** — the rule
  `toolkit-roadmap.md` §Testing.4 already states, applied per hook so this file
  and the code cannot drift.
- **No engine dependency, ever**: these crates depend on `riode-core` reactivity
  and `riode-toolkit-common`, never on the engine, a renderer, or a platform
  crate. A bar, a daemon and a test binary all use them the same way.

---

## 9. Build order

Priority drives the sequence; the dependency drives what cannot move. The order
below is the one `more-toolkit-roadmap.md` executes.

| # | Item | Prio | Blocks | Why here |
| :-- | :--- | :--- | :--- | :--- |
| 1 | §0 enablers (Shared, Clock, Equality, Key, Cancel, pump) | **highest** | everything | six crates, one contract each; retrofitting `Shared` after twenty call sites is a rewrite |
| 2 | §1 `util` | **highest** | `query` (debounce), `store` (debounce) | smallest diff, and it makes the other five pleasant to write |
| 3 | §3 `net` | high | `query` | a cache with nothing to fetch is a cache nobody uses |
| 4 | §4 `query` | high | — | the item that changes how views are written |
| 5 | §2 `store` | high | `query` persistence, `router` restore | durable state is what makes a shell feel installed |
| 6 | §5 `intl` | normal | — | independent; lands as soon as a translator shows up |
| 7 | §6 `router` | normal | — | depends on `query` (`prefetch`) and `store` (`Session`) for its best form |

The dependency, not the value, fixes the tail: `router` is last because both of
its best features are compositions, not because it matters least. `intl` is
independent and can land in parallel with the data lane.
