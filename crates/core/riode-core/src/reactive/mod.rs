//! Reactive engine: signals, derivations, effects, tickers — no UI knowledge.
//!
//! This layer is deliberately free of any UI knowledge: it owns the dependency graph and
//! nothing else. Animation adapts to it ([`crate::anim`]); the UI tree consumes it
//! ([`crate::dsl`], [`crate::runtime`]). A `Signal<bool>` here works identically whether
//! it drives a pixel, a layout width, or a test assertion — that indifference is the
//! whole design.
//!
//! # The vocabulary
//!
//! - [`Signal<T>`]: a copyable handle to a versioned value. `.get()` tracks the read
//!   (inside a derivation, effect, or binding); `.set()` writes and invalidates
//!   dependents. `Copy` is load-bearing: handles are meant to be cloned into closures
//!   freely, and cross-engine misuse fails loudly via runtime epochs instead of
//!   aliasing the wrong graph.
//! - [`Computed<T>`]: a memoized computation. Lazy, cached, dependency-tracked —
//!   `signal.map(|v| ...)` is the one-line form.
//! - [`Effect`]: a subscriber that *runs* when its dependencies change (as opposed to a
//!   derivation, which *recomputes* when read).
//! - [`Ticker`]: frame-driven work. `advance(dt)` returns whether to keep being asked;
//!   returning `false` retires it. This is how animations request frames without the
//!   engine knowing what animation is.
//! - [`batch()`]: wraps a burst of writes so the graph walks once, not once per write.
//!
//! # Showcase
//!
//! ```ignore
//! use riode::prelude::*;
//! use std::{cell::RefCell, rc::Rc};
//!
//! let rt = Rc::new(RefCell::new(ReactiveRuntime::new()));
//! let cx = Cx::new(Rc::clone(&rt));
//! let view = cx.enter(|| {
//!     let count = use_signal(0);
//!     let doubled = count.map(|c| c * 2);          // Computed: recomputes on read
//!     Effect::new(&cx, move || {                   // Effect: runs on write
//!         println!("count is now {}", count.get());
//!     });
//!     batch(&rt, || { count.set(1); count.set(2); }); // one invalidation, not two
//!     doubled
//! });
//! assert_eq!(view.get(), 4);
//! ```
//!
//! Inside a `#[component]` body you never write this scaffolding — the ambient scope
//! (`Cx::expect_current`) makes `use_signal(0)` just work, with state filed per
//! component instance and recalled across rebuilds.
//!
//! # Hooks for time
//!
//! [`hooks::use_frame_clock`], [`hooks::use_interval`] / [`hooks::use_timeout`],
//! [`hooks::use_interval_toggle`], and [`Transition::playback`] / [`Transition::bind`]
//! allocate clocks, timers, and animation adapters in component scope. See
//! [`crate::anim`] for which motion flavor to pick.
//!
//! # Module map
//!
//! | Module | Holds |
//! |--------|-------|
//! | [`signal`] / [`computed`] / [`effect`] | The three primitives |
//! | [`runtime`] | [`ReactiveRuntime`]: the store, plus [`runtime::tick`] and [`runtime::run_post_layout`] frame drivers |
//! | [`hooks`] | [`Cx`] + all `use_*` hooks + the `use_signal!` macro |
//! | [`memo`] | [`use_memo`]: one derived value owned by a component instance |
//! | [`prop`] / [`readable`] | [`Prop`]/[`IntoProp`], [`Readable`]/[`SignalRead`]: binding-facing adapters |
//! | [`ticker`] / [`mod@batch`] / [`ambient`] / [`observer`] / [`id`] | Plumbing: ticker registry, batching, scope guards, observer edges, id types |
//!
//! # Pitfalls
//!
//! - Reading a signal outside any tracking context just returns the value — no
//!   subscription is recorded. If your derivation "never updates", its `.get()` ran
//!   where nobody was listening.
//! - `Effect::new` runs its action once at creation. If that surprises you mid-debug,
//!   it is working as designed (and why FLIP cells store their `Effect` instead of
//!   dropping it).
//! - Deep chains can't overflow the stack: writes refresh transitive derivations in
//!   dependency-first order without re-entering user handles.

pub mod ambient;
pub mod animated;
pub mod batch;
pub mod callback;
pub mod computed;
pub mod context;
pub mod context_scope;
pub mod deferred;
pub mod effect;
pub mod fmt;
pub mod hooks;
pub mod id;
pub mod memo;
pub mod observer;
pub mod prop;
pub mod readable;
pub mod resource;
pub mod runtime;
pub mod service;
pub(crate) mod scope_identity;
pub mod signal;
pub(crate) mod slot;
pub(crate) mod subscriptions;
pub mod use_hook;
pub mod task;
pub mod ticker;
pub mod velocity;
pub mod viewport;
pub mod watch;

mod imports {
    pub(super) use crate::input::handler::Handler;
    #[cfg(test)]
    pub(super) use crate::reactive::prop::IntoProp;
    #[cfg(test)]
    pub(super) use crate::reactive::readable::SignalRead;
    #[cfg(test)]
    pub(super) use crate::reactive::prop::Prop as TestProp;
    #[cfg(test)]
    pub(super) use crate::input::handler::Callback;
    pub(super) use crate::input::handlers::Propagation;
    pub(super) use crate::runtime::panic::boundary;
    pub(super) use crate::anim::transition::{Transition, TransitionCell};
    pub(super) use crate::dsl::element_ref::ElementRef;
    #[cfg(test)]
    pub(super) use crate::dsl::{ChildSegment, Element};
    #[cfg(test)]
    pub(super) use crate::foundation::{Key, Position, Sizing, Size, Transform};
    #[cfg(test)]
    pub(super) use crate::runtime::{Engine, FrameReport};
    #[cfg(test)]
    pub(super) use crate::tree::{LayoutNode, TreeArena};
}

#[cfg(test)]
#[path = "fmt_tests.rs"]
mod fmt_tests;
#[cfg(test)]
#[path = "watch_tests.rs"]
mod watch_tests;
#[cfg(test)]
#[path = "prop_read_tests.rs"]
mod prop_read_tests;
#[cfg(test)]
#[path = "runtime_tests.rs"]
mod runtime_tests;
#[cfg(test)]
#[path = "subscription_tests.rs"]
mod subscription_tests;
#[cfg(test)]
#[path = "effect_deps_tests.rs"]
mod effect_deps_tests;
#[cfg(test)]
#[path = "computed_tests.rs"]
mod computed_tests;
#[cfg(test)]
#[path = "memo_tests.rs"]
mod memo_tests;
#[cfg(test)]
#[path = "call_read_tests.rs"]
mod call_read_tests;
#[cfg(test)]
#[path = "custom_hook_tests.rs"]
mod custom_hook_tests;
#[cfg(test)]
#[path = "hook_diagnostic_tests.rs"]
mod hook_diagnostic_tests;
#[cfg(test)]
#[path = "callback_tests.rs"]
mod callback_tests;
#[cfg(test)]
#[path = "read_capability_tests.rs"]
mod read_capability_tests;
#[cfg(test)]
#[path = "resource_tests.rs"]
mod resource_tests;

pub use ambient::{guard as ambient_guard, AmbientGuard};
pub use animated::{Animated, AnimatedExt};
pub use batch::batch;
pub use computed::Computed;
pub use context::{Ctx, CtxId, Data};
pub use context_scope::in_scope;
pub use service::use_service;
pub use effect::Effect;
pub use hooks::{
    use_async, use_camera, use_clipboard, use_drag_out, use_effect, use_effect_post_layout,
    use_file_drop, use_frame_clock, use_frame_steps,
    use_interval, use_interval_toggle, use_signal, use_signal_keyed, use_timeout, use_window,
    use_window_focused, use_window_size, Clipboard, Cx, DragOut, Teardown,
};
pub use callback::use_callback;
pub use memo::{use_memo, Memo};
pub use resource::{use_resource, Resource, ResourceHandle};
pub use use_hook::use_hook;
pub use id::{SignalId, SubscriberId};
pub use observer::Observer;
pub use prop::{IntoLength, IntoProp, Prop, PropDefault, PropIdentity};
pub use readable::{Readable, SignalRead};
pub mod census;

pub use census::ResourceCensus;
pub use runtime::{run_post_layout, tick, PostLayoutId, ReactiveRuntime};
pub use signal::Signal;
pub use task::{
    pump_tasks, spawn_task, spawn_task_cooperative, spawn_task_cooperative_here, spawn_task_with,
    AsyncValue, TaskHandle, TaskId, TaskToken,
};
pub use ticker::Ticker;
pub use velocity::VelocityExt;

#[cfg(test)]
mod panic_coherence_tests;

#[cfg(test)]
mod cycle_tests;
