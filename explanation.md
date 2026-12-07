# The ambient context stays. Here is the shape that keeps it and costs nothing.

`roadmap/audit.md` L6 kept reading as a choice between two bad options: carry a `Cx` through every
signature, or keep a shim twin. It is neither. Ambient context is the framework's dynamic scope — it
is what providers *are* — and the answer is to let one type own it and to stop every head from
reaching past it.

This file is one program in three lanes: an app body, the head that builds the domain, and the test
that mounts it. Lane 1 never changes. Lane 2 loses a thread-local read. Lane 3 loses its ceremony.

```rust
// ═══════════════════════════════════════════════════════════════════════════════════════════════
// ONE PROGRAM. Three lanes. The same file a reader would find spread across an app, a toolkit crate
// and a test, in the order they are read.
// ═══════════════════════════════════════════════════════════════════════════════════════════════

use riode::prelude::*;

// ───────────────────────────────────────────────────────────────────────────────────────────────
// LANE 1 — the app author. Frozen. Never names a runtime, never sees a thread-local.
// ───────────────────────────────────────────────────────────────────────────────────────────────

#[component]
pub fn Mixer() -> impl IntoElement {
    let volume = use_stored("audio.volume", 0.8);   // ambient shorthand, unchanged
    let muted = use_signal(false);                  // ditto
    let theme = use_context::<Theme>();             // providers are ambient too, unchanged

    view! {
        <col gap=8>
            <slider value={volume} />
            <g on:click={move |_| muted.toggle()}>"mute"</g>
        </col>
    }
}

// ───────────────────────────────────────────────────────────────────────────────────────────────
// LANE 2 — the head. This is where ambient is *read*, and the only thing that changes.
// ───────────────────────────────────────────────────────────────────────────────────────────────

// Today, a head reads a thread-local of its own to find the runtime, then builds the domain inline:
pub fn use_storage(scope: Scope) -> Rc<Storage> {
    let runtime = use_runtime();                     // ← current_scope().runtime()
    let map = Shared::with(&runtime, ScopeMap::default);
    if let Some(existing) = map.opened.borrow().get(&scope) {
        return Rc::clone(existing);
    }
    let dir = Paths::detect().dir(scope).to_path_buf();
    let opened = Rc::new(Storage::open(dir, scope));
    map.opened.borrow_mut().insert(scope, Rc::clone(&opened));
    opened
}

// The fix is a move, not a new spelling: the body above becomes the domain's *public constructor*,
// and the head becomes the ambient shorthand for it — one ambient read, through `Cx`, which is the
// one type that owns the contract and already carries the runtime (`Inner.runtime`).
//
//     impl Storage {
//         pub fn for_scope(runtime: &Runtime, scope: Scope) -> Rc<Storage> { /* the body above */ }
//     }
//
//     pub fn use_storage(scope: Scope) -> Rc<Storage> {
//         Storage::for_scope(&Cx::expect_current().runtime(), scope)
//     }
//
// Two properties make this the right shape rather than a rename:
//   · nothing is carried — a component body still writes `use_storage(Scope::Persistent)`;
//   · nothing is shadowed — `for_scope` is named for the resource it builds and is the tested door,
//     while `use_storage` is one line that adds nothing but the ambient read. There is no
//     `use_storage_in`, no twin, no second public spelling.

// And the ambient itself is untouched. Three thread-locals carry dynamic scope, and all three
// survive, because each is the *only* way to answer its question:
//
//     CURRENT   hooks.rs   which component body is running (hook slots, `Cx::current`)
//     DESCENT   context.rs which providers are in scope        (this is what providers ARE)
//     STACK/LAST ambient.rs which runtime resolves a Copy handle (deliberate, pinned by tests)
//
// `Cx` is the handle onto the first and holds the runtime; `use_runtime()` becomes
// `Cx::expect_current().runtime()`, so a head asks one owner instead of a raw thread-local.

// ───────────────────────────────────────────────────────────────────────────────────────────────
// LANE 3 — the test. It stops faking a component body, because it never needed one.
// ───────────────────────────────────────────────────────────────────────────────────────────────

#[test]
fn today_a_test_has_to_be_inside_a_body() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);        // pretend a frame is running
    let cx = Cx::new(Rc::clone(&runtime));         // the context the frame would have had
    let volume = cx.enter_keyed("mixer", || use_stored("audio.volume", 0.8));
    assert_eq!(volume.get(), 0.8);
}

#[test]
fn after_the_sweep_the_test_opens_the_domain() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    // No guard, no `Cx`, no key: the runtime is an argument, and the constructor is the door.
    let store = Storage::for_scope(&runtime, Scope::Persistent);
    let volume = stored(&store, "audio.volume", 0.8);
    assert_eq!(volume.get(), 0.8);                 // created on this runtime, so LAST resolves it
}

#[test]
fn two_runtimes_are_two_domains() {
    let first = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let second = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let a = Storage::for_scope(&first, Scope::Persistent);
    let b = Storage::for_scope(&second, Scope::Persistent);
    assert!(!Rc::ptr_eq(&a, &b), "the per-runtime map is what keeps them apart");

    // Reads are the part that stays ambient, and that is not a defect being papered over:
    // `Signal<T>` is a Copy handle, so a read under a foreign runtime still panics by design
    // (`ambient.rs`, pinned by `ambient_tests.rs::a_handle_used_under_another_engine_names_both_epochs`).
    // A test with two live runtimes guards around the read; a test with one does not, because the
    // signal's creation recorded its runtime as last-active.
}
```

## What the sweep is, then

1. Each domain gets its public constructor back — `Storage::for_scope(runtime, scope)`,
   `PropertyGroup::subscribe(runtime, …)`, `Http::new(…)`. Most already exist; the ones that exist as
   `pub(crate)` become public, named for the resource.
2. Each `use_*` head becomes one line: `Ctor::…(&Cx::expect_current().runtime(), …)`.
3. `use_runtime()` is defined as `Cx::expect_current().runtime()`, so the ambient contract has one
   owner and one panic message.
4. Tests that only need a domain call the constructor and drop `ambient_guard`; tests that need a
   *body* (hook slots, keyed recall) still build a `Cx` and `enter`, because that is what a body is.

Nothing in lane 1 moves, no `Cx` is carried, no twin spelling appears, and providers are untouched.

## What the sweep turned out to be

Three doors, and the rest is by nature:

| Domain | Door | Hook |
| :--- | :--- | :--- |
| store | `Storage::for_scope(runtime, scope)` | `use_storage(scope)` |
| net | `HttpClient::install(runtime)` | `use_http_client()…call()` |
| query | `query_client_of(runtime)` | `use_query_client()` |
| router | `RouterBuilder::install(runtime)`, `LayoutBuilder::install(runtime)` | `use_router(..).call()` |

The heads that did *not* get one are the ones that arm hook state — `use_i18n`, `use_query`,
`use_mutation`, `use_persist`, `use_debounced`, `use_throttled`, `use_remembered`, `use_async`. A head
whose body calls `use_cell`/`use_signal` needs a *scope*, not a runtime, so it cannot be built outside
a component body at all. Its test builds a `Cx` and enters, which is the honest way to test a hook:
the thing under test is the arming of a slot. That is why the `ambient_guard` count under
`crates/toolkit/` stays where it is — the remaining sites are testing hooks, not domains.

## The rejected alternative, and why it is rejected

Handing every component body its `Cx` — `Cx::enter(|cx| …)`, hooks taking `&Cx` — would delete the
`CURRENT` thread-local and turn "hook called outside a body" into a compile error. It was rejected on
the owner's call (2026-12-13): ambient context is a feature, and a framework whose hooks need the
context threaded through every call site has traded a dynamic scope for a parameter that appears
everywhere. The panic in `no_scope()` stays the loud, correct answer for the one case that has no
context: a handler calling a hook.
