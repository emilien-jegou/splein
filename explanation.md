# The ambient context, before and after

Four things changed. Everything an app author writes stayed the same.

## App code — before = after

```rust
// before
#[component]
pub fn Mixer() -> impl IntoElement {
    let volume = use_stored("audio.volume", 0.8);
    let muted = use_signal(false);
    let theme = use_context::<Theme>();

    view! {
        <col gap=8>
            <slider value={volume} />
            <g on:click={move |_| muted.toggle()}>"mute"</g>
        </col>
    }
}

// after — identical. A head, a core hook and a provider are all still ambient, because a component
// body has exactly one runtime and exactly one provider chain. That is the feature being protected.
```

## The head — before / after

```rust
// before: one function is both the ambient read and the thing that builds the domain.
pub fn use_storage(scope: Scope) -> Rc<Storage> {
    let runtime = use_runtime();
    let map = Shared::with(&runtime, ScopeMap::default);
    if let Some(existing) = map.opened.borrow().get(&scope) {
        return Rc::clone(existing);
    }
    let dir = Paths::detect().dir(scope).to_path_buf();
    let opened = Rc::new(Storage::open(dir, scope));
    map.opened.borrow_mut().insert(scope, Rc::clone(&opened));
    opened
}
```

```rust
// after: the build moved to a constructor named for what it builds; the head reads the ambient once.
impl Storage {
    pub fn for_scope(runtime: &Runtime, scope: Scope) -> Rc<Storage> {
        let map = Shared::with(runtime, ScopeMap::default);
        if let Some(existing) = map.opened.borrow().get(&scope) {
            return Rc::clone(existing);
        }
        let dir = Paths::detect().dir(scope).to_path_buf();
        let opened = Rc::new(Storage::open(dir, scope));
        map.opened.borrow_mut().insert(scope, Rc::clone(&opened));
        opened
    }
}

pub fn use_storage(scope: Scope) -> Rc<Storage> {
    Storage::for_scope(&Cx::expect_current().runtime(), scope)
}
```

No `use_storage_in`. Two public names for one job is the bug, not the fix.

## `use_runtime` — before / after

```rust
// before: walks the scope stack, then panics from its own site.
pub fn use_runtime() -> Runtime {
    let Some(scope) = current_scope() else { no_scope() };
    scope.runtime()
}
```

```rust
// after: one owner. Cx already holds the runtime, and already owns the panic message.
pub fn use_runtime() -> Runtime {
    Cx::expect_current().runtime()
}
```

## A test — before / after

```rust
// before: the test has to be inside a component body to name a runtime.
#[test]
fn a_store_keeps_one_entry_per_scope() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);
    let cx = Cx::new(Rc::clone(&runtime));
    let store = cx.enter_keyed("shell", || use_storage(Scope::Persistent));
    let again = cx.enter_keyed("shell", || use_storage(Scope::Persistent));
    assert!(Rc::ptr_eq(&store, &again));
}
```

```rust
// after: no guard, no Cx, no key.
#[test]
fn a_store_keeps_one_entry_per_scope() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let store = Storage::for_scope(&runtime, Scope::Persistent);
    let again = Storage::for_scope(&runtime, Scope::Persistent);
    assert!(Rc::ptr_eq(&store, &again));
}
```

## Two runtimes — before / after

```rust
// before: which runtime is a property of the thread, so a second one on the thread is a collision.
let first = Rc::new(RefCell::new(ReactiveRuntime::new()));
let _ambient = ambient_guard(&first);
let a = use_storage(Scope::Persistent);      // resolves against `first`

let second = Rc::new(RefCell::new(ReactiveRuntime::new()));
let _other = ambient_guard(&second);         // the stack top is now a different engine
let b = use_storage(Scope::Persistent);      // resolves against `second`, and `a` is now unusable
```

```rust
// after: which runtime is an argument, so both stores exist at once.
let first = Rc::new(RefCell::new(ReactiveRuntime::new()));
let second = Rc::new(RefCell::new(ReactiveRuntime::new()));
let a = Storage::for_scope(&first, Scope::Persistent);
let b = Storage::for_scope(&second, Scope::Persistent);
assert!(!Rc::ptr_eq(&a, &b));                // the map is keyed by the runtime
```

A `Signal<T>` read is still ambient, and still panics under a foreign runtime. That is deliberate:
a `Signal` is a `Copy` handle that carries no `Rc`, so "which graph" has to come from somewhere.

## The other three domains — same change

```rust
// before
let http  = use_http_client().base_url(url).call();
let cache = use_query_client();
let nav   = use_router(Route::Bar).call();
let shell = use_router(Route::Bar).layout(|r| r.section()).call();

// after
let http  = use_http_client().base_url(url).install(&runtime);
let cache = query_client_of(&runtime);
let nav   = use_router(Route::Bar).install(&runtime);
let shell = use_router(Route::Bar).layout(|r| r.section()).install(&runtime);
```

## Heads that did not change — before = after

```rust
// These call use_cell/use_signal in their own bodies, so they need a scope, not a runtime.
// A constructor cannot replace them, and a test that fakes a body is testing the slot, which is
// the thing under test. That is why `ambient_guard` still appears ~150 times under crates/toolkit/.
use_i18n, use_query, use_mutation, use_persist,
use_debounced, use_throttled, use_remembered, use_async, use_interval_once
```

## Rejected: hand every body its `Cx`

```rust
// the fork's before — a hook reaches into the thread; this compiles, then panics at click time.
fn Mixer() -> impl IntoElement {
    let volume = use_stored("audio.volume", 0.8);
    view! { <g on:click={move |_| use_stored("other", 0.0)}>"x"</g> }
}
```

```rust
// the fork's after — rejected, not applied. The context becomes a parameter on every hook of every app.
pub fn enter<R>(&self, body: impl FnOnce(&Cx) -> R) -> R
fn Mixer(cx: &Cx) -> impl IntoElement {
    let volume = use_stored(cx, "audio.volume", 0.8);
}
```

Its only gain is a compile error on the line above — a hook called from a handler, which is a call
nobody writes. Its cost is a parameter in every hook call, forever, and the dynamic scope the
providers are built on. The panic stays: it is the right answer for a line that should not exist, and
a frame-time panic on an impossible call is cheaper than an argument on every possible one.
