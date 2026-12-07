# Is it only for tests? No — and the code says it better than prose

`roadmap/audit.md` L6 is confusing because it names one mechanism (the ambient runtime) and three
different audiences feel it. This file is one program, written in three lanes, that shows who touches
what. Lane 1 is an app author. Lane 2 is whoever writes a toolkit head. Lane 3 is a test. Only lane 3
is a test; lanes 1 and 2 are the reason the ambient exists, and the fork `Cx::enter(|cx| …)` changes
lane 1 too.

Everything below is the tree's real spelling today unless it says `after the fork`.

```rust
// ═══════════════════════════════════════════════════════════════════════════════════════════════
// ONE PROGRAM. Three lanes. The same file a reader would find spread across an app, a toolkit crate
// and a test, in the order they are read.
// ═══════════════════════════════════════════════════════════════════════════════════════════════

use riode::prelude::*;

// ───────────────────────────────────────────────────────────────────────────────────────────────
// LANE 1 — the app author. Never names a runtime, never sees a thread-local.
// ───────────────────────────────────────────────────────────────────────────────────────────────

#[component]
pub fn Mixer() -> impl IntoElement {
    // A head. It returns a Copy handle. It found its runtime by asking the thread.
    let volume = use_stored("audio.volume", 0.8);
    // A core hook. Same answer, from the same place.
    let muted = use_signal(false);

    view! {
        <col gap=8>
            <slider value={volume} />
            // A handler is NOT a component body: it runs on a later click, long after the body
            // returned. Reading `volume` here is fine — the handle is a value, and this thread has
            // one runtime on it.
            <g on:click={move |_| muted.toggle()}>"mute"</g>
        </col>
    }

    // ── what LANE 1 cannot do today, and why the ambient is a footgun here ──
    //
    //     <g on:click={move |_| { let x = use_signal(0); }}>"boom"</g>
    //
    // A hook allocates a slot in the *body's* scope. A handler has no scope. Today that compiles and
    // panics at click time, mid-frame:
    //
    //     hook called outside a component body; take a `Cx` argument instead     // hooks.rs:346
    //
    // The panic message already tells you the design: take a `Cx`. Nothing in lane 1 can take one,
    // because a component body is not given one — see lane 2's `component_scope`.
}

// ───────────────────────────────────────────────────────────────────────────────────────────────
// LANE 2 — whoever writes a head or a component. This is where the ambient is *created*.
// ───────────────────────────────────────────────────────────────────────────────────────────────

// The head, from riode-toolkit-store. One line of it matters:
pub fn use_storage(scope: Scope) -> Rc<Storage> {
    let runtime = use_runtime();   // ← hook_state.rs:21 — `current_scope().runtime()`
    let map = Shared::with(&runtime, ScopeMap::default);
    // …open the scope's file, hand back the Rc…
}

// And the thing that puts a scope on the thread in the first place, from dsl/component.rs:61:
pub fn component_scope<T: IntoElement>(body: impl FnOnce() -> T) -> Element {
    let cx = Cx::expect_current();     // ← the context is HERE, as a value, in a variable
    cx.enter(body)                     // ← and it reaches `body` through a thread-local instead
}

// So the thread-local is not storing something that does not exist. It is storing something the
// caller is already holding. That is the whole finding: the ambient scope un-invents a parameter.
//
// after the fork — three lines, and both problems in this file go away:
//
//     pub fn use_storage(cx: &Cx, scope: Scope) -> Rc<Storage> { /* cx.runtime(), no thread-local */ }
//     pub fn enter<R>(&self, body: impl FnOnce(&Cx) -> R) -> R                    // core
//     let volume = use_stored(cx, "audio.volume", 0.8);                            // lane 1, one word more

// ───────────────────────────────────────────────────────────────────────────────────────────────
// LANE 3 — a test. This is the lane L6's item talks about, and it is the only one that is a test.
// ───────────────────────────────────────────────────────────────────────────────────────────────

#[test]
fn today_the_test_fakes_a_component_body() {
    // Three lines of ceremony before a single assertion, because a head will not build without a
    // scope, and a scope only exists on the thread.
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _ambient = ambient_guard(&runtime);            // pretend a frame is running
    let cx = Cx::new(Rc::clone(&runtime));             // build the context the frame would have had

    // And only inside `enter_keyed` can a head be called at all:
    let volume = cx.enter_keyed("mixer", || use_stored("audio.volume", 0.8));
    assert_eq!(volume.get(), 0.8);                     // resolves: the guard put this runtime on top
}

#[test]
fn today_two_runtimes_collide() {
    let first = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _guard = ambient_guard(&first);
    let volume = Cx::new(Rc::clone(&first)).enter_keyed("a", || use_stored("audio.volume", 0.8));

    let second = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let _other = ambient_guard(&second);               // the stack top is now a different engine
    volume.get();
    //     panicked: signal used under the wrong engine (ambient epoch 1, handle epoch 0);
    //     signals cannot cross engines — allocate from the engine that owns them
    //
    // That panic is deliberate. `Signal<T>` is Copy, so nothing in the handle keeps or names its
    // runtime; "which runtime" is a property of the thread at each read, and a handle that silently
    // resolved under the wrong one would be a wrong answer instead of an error.
    // `ambient_tests.rs::a_handle_used_under_another_engine_names_both_epochs` pins it.
}

#[test]
fn after_the_fork_the_test_builds_a_context() {
    let runtime = Rc::new(RefCell::new(ReactiveRuntime::new()));
    let cx = Cx::new(Rc::clone(&runtime));             // no guard, no fake frame, no key

    let volume = use_stored(&cx, "audio.volume", 0.8); // the same call the app body makes
    assert_eq!(volume.get(), 0.8);                     // one runtime on this thread: the
                                                       // last-active record resolves it (ambient.rs:93)
}
```

## Who feels it, in one table

| Lane | Today | After `Cx::enter(\|cx\| …)` | What it is |
| :--- | :--- | :--- | :--- |
| app author, in a body | `use_stored("k", d)` | `use_stored(cx, "k", d)` | one more word, and the hook can no longer be called where there is no context |
| app author, in a handler | compiles, panics at click | does not compile | the footgun becomes a type error — this is the part that is *not* about tests |
| toolkit head author | `use_runtime()`, a private twin if a test needs a runtime | takes `&Cx` | no shim, no second spelling |
| test | `ambient_guard` + `Cx::new` + `enter_keyed` | `Cx::new` | the ceremony goes; reads keep working because one runtime is the last-active one |

Two things this file is deliberately precise about, because both were wrong in earlier drafts:

1. **It is not "tests only".** The ambient scope is read on every hook call, so it is app code that
   pays for it — the cost is just invisible until a hook is called outside a body or a second runtime
   exists.
2. **The fork does not make two runtimes one engine.** `Signal<T>` stays a Copy handle, so a read
   under a foreign runtime still panics. The fork removes the *scope* thread-local, not the runtime
   one; `ambient.rs` and its five pinned arms survive either way.
