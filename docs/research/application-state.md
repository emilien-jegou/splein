# Application state — source evidence

Read-only investigation of `roadmap/application-state.md` p1 + p2. Every claim is a citation from the
tree as it stands; anything inferred is marked **[inferred]**.

## 1. Ambient epoch model (`crates/core/riode-core/src/reactive/ambient.rs`)

- "One thread, one ambient engine" is the stated contract: a `Signal<T>` read under a different engine
  is *an error*, not a different signal (`ambient.rs:13-16`).
- Two thread-locals hold the answer — `STACK` (driven regions, innermost last) and `LAST`
  (last created/guarded runtime + its epoch), `ambient.rs:38-48`. `AmbientGuard::drop` restores the
  outer engine or leaves its own recorded (`ambient.rs:60-76`).
- `resolve(epoch)` (`ambient.rs:117`) asserts stack-top epoch equality, panicking with both epochs
  (`:122-127`); outside a driven region it upgrades `LAST` with three arms — match (`:130-133`),
  mismatch (`:134-137`), no record (`:138-141`). No fallback path exists.
- Epochs come from a process-global `AtomicU64` (`runtime.rs:19`, field `:133-136`, minted `:564`), so
  two runtimes are never confusable.
- A handle is `Copy` (id + epoch, no owner, `signal.rs:16-19`) and `!Send`/`!Sync` by type — both
  proofs are `compile_fail` doctests at `signal.rs:28-59`. A `static Signal<T>` therefore does not
  compile, and would be dishonest if it did: a `static` carries no epoch, so it could not say which
  runtime it belongs to and `resolve` would panic for every window but one.
- Hook state — where a service lives — is stored **on the runtime** (`hook_states`, `hooks.rs:566-577`), so it dies with the runtime.

## 2. `use_service` (`reactive/service.rs`, `service_tests.rs`)

- `pub fn use_service<T: Clone + 'static>() -> T` (`service.rs:29`) — no `Send`/`Sync`, no factory.
- Read once at mount from the nearest construction scope (`service.rs:35`), then recalled from the
  hook slot on rebuild (`service.rs:31-34`); the scope stack is thread-local (`hooks.rs:19-22`) but
  resolves to state on that scope's runtime.
- Release is the slot: dropped on unmount (`service_tests.rs:123-148`), a nested component releasing
  only its own copy (`service_tests.rs:151-190`); a rebuild gets the identical handle
  (`Rc::ptr_eq`, `service_tests.rs:96-119`).
- Scoping is per `Cx` and per runtime, never per process: the grant is a `Data` over a `Signal` of that
  runtime (`service_tests.rs:24-30`), the scope stack is `context_scope.rs:26`, and nothing in the type
  can carry the value to another thread or runtime.

## 3. Scoped context (`reactive/context.rs`, `context_scope.rs`)

- Channel identity *is* the payload type, `TypeId::of::<T>()` (`context.rs:52`, `:137`) — no
  declarations, no strings, two channels over one type impossible.
- Shapes: `Data::held` (same value each read — a service, `context.rs:66-78`) and `Data::live` (re-reads a signal, `context.rs:80-93`).
- Markers resolve by walking the retained ancestor provider chain of the node under evaluation
  (`context.rs:211-241`, `provider_chain` at `:283`), descent scope first (`:221-224`); outside node
  evaluation they panic (`:214-217`), `CURRENT` being a thread-local frame (`:267`).
- Construction-time reads: `in_scope(&[Data], body)` (`context_scope.rs:36-46`), `Ctx::get_now` (`:105`);
  unwind pops the grant (`context_scope.rs:60-66`, proven `service_tests.rs:76-95`).
- Crossing: ancestor → descendant only, within **one** runtime and **one** thread — no arena/runtime
  parameter exists on the path, so it cannot cross a window.
- Portal: `<portal on=…>` routes into an anchor in **the same tree** (`dsl/portal.rs:12-27`), filed by
  arena id in a thread-local (`dsl/portal_registry.rs:24-32`, `claim` `:36`) — intra-arena, never
  cross-runtime.
- Popup: a **satellite** engine — own arena, surface, backend — over the parent window's runtime
  (`app/runner/boot.rs:150-186`, `app/popup.rs:149-156`), built with that runtime ambient and a numbered
  hook scope per popup (`boot.rs:169-184`). A popup shares its parent's signals.

## 4. Window boot, runtime count, close/reopen (`app/`)

- `run_on` builds the declaration table once (`app/run.rs:30-35`), wraps it in one `Rc<Windows>`
  (`run.rs:147`), hands it to `WindowBoot` (`run.rs:165-170`).
- Each window's engine takes a **fresh** `ReactiveRuntime` unless the app supplied one — `take()`n
  once, never given to a second window (`boot.rs:43-44`, `:225-229`) — then `set_windows`/
  `set_window_id` (`boot.rs:230-231`) and the root is built in `cx.enter_keyed("root", …)`
  (`boot.rs:232-239`).
- One `Engine` per window slot, each owning its runtime (`app/runner/slot.rs:105-116`); a popup slot
  reuses the parent's (`slot.rs:96`). Runtimes per process: one per live window, plus one per repeated
  surface of a declaration (`boot.rs:124-133`).
- Shared by two windows: exactly one object, `Rc<Windows>` (declarations, request queue, open set,
  popup capability) — `app/window.rs:159-173`, installed at `boot.rs:230`. The *open set* a view reads
  is per-runtime: `Cx::open_windows()` creates and installs a `Signal<OpenWindows>`
  (`hooks.rs:388-406`) — a copy, not the hub.
- Close drops the declaration's slots whole, popups first (`app/runner/slots.rs:109-124`); reopen rebuilds from scratch (`hooks.rs:857-858`, `window.rs:155`).
- Process-wide non-reactive state: `Vec<Box<dyn AppExtension>>` (`app/runner/windows.rs:25`), per
  process, not per window (`roadmap/windows.md:41-50`).

## 5. Query state today (`crates/toolkit/riode-toolkit-query/src/`)

- `QueryClient { entries: RefCell<HashMap<KeyId, Slot>>, persister, clock }` (`client.rs:79-86`) —
  `Rc`/`RefCell`, so neither `Send` nor `Sync`.
- Every entry is five `Signal`s on the runtime that created it (`entry.rs:104-112`, `:235-239`), so an
  entry is epoch-bound like any handle.
- Reachability is per **runtime**: `use_query_client()` = `query_client_of(&use_runtime())`
  (`client.rs:359-361`), and `query_client_of` is `Shared::with(runtime, …)` (`:368-371`). `Shared` is a
  thread-local registry keyed by `Weak<ReactiveRuntime>` + `TypeId` (`toolkit-common/src/shared.rs:20-38`,
  `shared()` `:65`, injection `set()` `:92`) — per runtime *and* per thread, a late `set` warning when
  handles are live (`:96-111`).
- The fetch half already crosses threads: key `Send`, value `Send`, fetcher
  `Arc<dyn Fn(&K,&Cancel)->HookResult<T> + Send + Sync>` (`query.rs:41-42`, `flight.rs:21`), applied on
  the pumping thread via `spawn_task_with` (`flight.rs:78`, `task.rs:164-192`).
- A cross-window cache would require (a) a `Send`/`Sync` store of plain values — no `Signal`s, they are
  `!Send`; (b) one per-runtime subscription per window mirroring values into that window's signals;
  (c) invalidation over a `Send` channel pumped per frame — the shape `Bridge<E: Send>` already has
  (`bridge.rs:27-47`, `on_event` `:87`, `pump` `:103`, `emit` `:135`), unwired for queries today.

## 6. Process-global state inventory (grep, `crates/core`)

- 28 `thread_local!` blocks (`anim/config.rs:20,39,61`, `tree/style.rs:240`, `dsl/portal_registry.rs:24`,
  `reactive/hooks.rs:19,866`, `reactive/ambient.rs:38`, `reactive/context.rs:267`,
  `reactive/context_scope.rs:26`, `reactive/task/pool.rs:123`, `runtime/instances.rs:8`,
  `a11y/mod.rs:157`, …) — all per-thread, none per-app.
- Genuinely process-global `static`s are all non-reactive and thread-safe: `NEXT_EPOCH`
  (`runtime.rs:19`), `POOL: OnceLock<Pool>` (`task/pool.rs:50`), panic surface/hook/sink
  (`panic/surface.rs:42`, `panic/hook.rs:17`, `incident/sink.rs:26`), clock origin (`clock.rs:20`),
  callback budget (`callback_budget.rs:10`), frame-trace flag (`frame_trace.rs:14`), dev spinner
  (`dev/console.rs:136`), decoder factory (`riode-media/src/decoder.rs:88`), incident sequence
  (`incident/value.rs:197`). No `static Signal<T>` exists anywhere (`grep 'static .*: Signal<'` is
  empty) and `ReactiveRuntime` has no app-wide scope slot.

## 7. What is shared / recreated / rejected

| Surface | Two mounted apps | Two windows, one app | Popup on a window | Bare test runtime |
|---|---|---|---|---|
| `Rc<Windows>` hub | separate (`run.rs:147`) | **shared** (`boot.rs:230`) | via parent window | throwaway thread-local (`hooks.rs:866-870`) |
| `ReactiveRuntime` | separate | **separate** (`boot.rs:225-229`) | **shared with parent** (`boot.rs:186`) | separate |
| Signals / hook state / tickers | separate | separate, dropped on close (`slots.rs:114-121`) | parent's | separate |
| `use_service` value | separate | separate, recreated on reopen | parent's | separate |
| Scoped context | separate | per subtree | per popup scope (`boot.rs:176-184`) | separate |
| `QueryClient` | separate (`shared.rs:20-38`) | separate | parent's | separate |
| `Vec<Box<dyn AppExtension>>` | process-global (`windows.rs:25`) | process-global | not run for popups | n/a |

## 8. Viable ownership models

| | A. App-owned service by handle | B. Per-window state + context (today) | C. Cross-runtime bridge |
|---|---|---|---|
| Ownership | the app: store created before `run_on`, captured by the root factories (`config.rs:117-118` states this is the answer) | the component: hook slot on the window's runtime (`hooks.rs:566-577`) | a `Send` queue shared by owner + per-runtime subscriber (`bridge.rs:27-47`) |
| Initialization | once in `AppConfig`/`before_run` (`run.rs:129-131`), provided per window with `in_scope(&[Data::held(..)], ..)` (`context_scope.rs:36`) | at mount, read once (`service.rs:29-37`) | bridge created app-side; window registers `on_event` at mount (`bridge.rs:87`) |
| Disposal | last `Rc` drop (loop end); explicit `Drop` | on unmount (`service_tests.rs:123-148`), then with the runtime on close | `off_event` on unmount (`bridge.rs:100-105`); queue dies with last sender (`:135-145`) |
| Thread boundaries | UI thread only; worker writes post via `task.rs:164-192` or `bridge.rs:65` | UI thread only (`service.rs:29`) | crosses by construction (`bridge.rs:27`, `:45`) |
| Window reopen | **survives**; views re-subscribe at mount | **recreated** — new runtime, new epoch (`slots.rs:114-121`) | survives; a stale registration would panic (`ambient.rs:130-133`), hence `off_event` |
| Library isolation | strong: the channel is the payload `TypeId` (`context.rs:52`, `:137`) | strongest: two windows hold two instances, zero cross-talk | weakest: a `Send` channel with no type-level owner |
| Honest gap | no signal crosses epochs, so repaint fan-out is the app's job | nothing survives a close; windows cannot agree | ordering, back-pressure and ownership stay policy |

### Flow — authenticate / read settings / share a document

**A.** 1. `main` builds `Rc<AppState>` (session, settings, document). 2. Every root factory closes
over a clone (`run.rs:30-35`, `config.rs:140-146`). 3. Each window's root opens
`in_scope(&[Data::held(state)], || …)`. 4. A body calls `use_service::<Rc<AppState>>()`, captured once
(`service.rs:29-37`). 5. Authentication runs off-thread (`task.rs:164-192`) and the `apply` writes the
store plus that runtime's signal. 6. Settings read straight from the store; the document is edited
through the store, and other windows repaint only if the store also fans out — today that fan-out is C.

**B.** 1. Each root opens `scoped(&[Data::held(controller), Data::live(theme)], …)`
(`context_scope.rs:12-22`). 2. Components `use_service` the controller. 3. Settings live in that
window's signals; close disposes them (`slots.rs:114-121`). 4. Reopen re-reads them from disk, since
nothing in memory survived. 5. Right for a status bar, wrong for a document editor.

**C.** 1. App creates `Bridge<AppEvent>::channel()` (`bridge.rs:65`) and keeps a `BridgeSender` for
workers. 2. Each window root installs `bridge.on_event(|e| …)` and writes its own signals in the
handler (`bridge.rs:87-99`). 3. The bridge must be pumped on the reactive thread (`bridge.rs:103`);
core pumps tasks per engine each frame (`engine/frame.rs:103`) but pumps no bridges. 4. Authentication
emits `AppEvent::Authenticated(session)`; each window applies it to its own signals. 5. Unmount
`off_event`s; a dead runtime's signal would panic at resolve (`ambient.rs:130-133`). Only events cross,
never state.

## 9. Executable probes for the unresolved cases

1. Mount the same keyed component on two `ReactiveRuntime`s and assert the two hook-state maps are
   distinct — pins "hook state is per runtime, not per thread".
2. Boot two declared windows through a fake host and assert `Rc::ptr_eq` holds for
   `engine.runtime().borrow().windows()` and fails for the runtimes — pins the hub as the only shared
   object.
3. Close and reopen one window and assert the new runtime's `epoch` differs — pins "reopen is fresh".
4. Assert a popup engine's `runtime()` is `Rc::ptr_eq` to its parent's while the arenas differ — pins
   the satellite model.
5. Read window B's signal inside window A's `ambient_guard` and assert the panic names both epochs —
   pins that handles cannot cross windows.
6. Ask `query_client_of` for two runtimes and assert the `Rc`s differ and `set_data` on one is
   invisible through the other — pins per-runtime caching.
7. Have a worker `emit` on a `BridgeSender` and assert visibility only after `pump()` on the reactive
   thread — pins the only transport a cross-window cache could use.
8. Take a `Shared` handle, `set` a replacement, assert the old handle still reads the old value — pins
   "configure before mount".
9. Add `compile_fail` probes for `static GLOBAL: Signal<u32>` and for sending a `Signal` to a thread —
   pins that a global signal is impossible, not merely discouraged (extends `signal.rs:30-59`).
10. Supply `AppConfig::runtime(rt)`, boot two windows, assert window 1's epoch is `rt`'s and window 2's
    is not — pins "the injected runtime is taken once".
11. Build two `Rc<Windows>` and assert their open-set signals are distinct — pins that two mounted apps
    cannot see each other.

## 10. Verdict

Support A, keep B, refuse C-as-state, refuse a global signal. **A is the model to bless**: the repo
already says so at `config.rs:117-118` ("State that has to cross a window boundary is therefore the
app's own `Rc` captured by both closures — a framework-blessed shared scope would be a channel later,
not an ambient today"), and A is the only one that survives a window close while keeping every
`Signal` inside its own epoch. It needs three affordances, two of which are already public — provide
the handle to each root with `in_scope` + `Data::held` (`context_scope.rs:36`, `context.rs:66`), carry
cross-thread work on `Bridge<E: Send>` (`bridge.rs:27`) or `spawn_task_with` (`task.rs:164`), and add a
per-frame bridge pump beside the existing task pump (`engine/frame.rs:103`). **B stays exactly as it
is** for UI-scoped services: correct, proven (`service_tests.rs:96-190`), and what a controller, focus
scope or per-window cache wants. **C is kept only as an event channel, refused as a state channel** —
it names no owner, has no type-level identity, and its handlers can capture a signal from a closing
window. **Refused outright**: a process-global `static Signal<T>`, or a runtime-independent app scope
reachable from every window — `Signal` is `!Sync` (`signal.rs:28-59`), `resolve` panics on any epoch
mismatch (`ambient.rs:122-127`), and the only thing that already spans windows is a non-reactive
`Rc<Windows>`. **A cross-window query cache is refused inside core**: `QueryClient` is a `RefCell`
`HashMap` of `Signal`s (`client.rs:79-86`, `entry.rs:104-112`) and cannot leave its thread or runtime;
if wanted, it is app code over A + C — a `Send` value store plus one mirroring subscription per
window — not a new ownership model in the reactive graph.
