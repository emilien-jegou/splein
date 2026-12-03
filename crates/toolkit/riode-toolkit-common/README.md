# riode-toolkit-common

Shared plumbing for riode toolkit hooks: reactive bridge, availability head, poll policy

This crate holds the pieces no toolkit should reinvent, so the per-toolkit
hooks stay one shape across the family:

- [`bridge::Bridge`]: the marshal from backend threads onto the reactive
runtime thread, in order. Backends never touch signals directly.
- [`availability::Availability`]: the availability head every hook struct
mixes in; commands no-op while `available` is false.
- [`poll::Poll`] / [`poll::PollWarden`]: refresh policy with observation
counting — an unread poll hook costs nothing.
- [`error::HookError`]: the error vocabulary — errors are values on the
hook (`last_error: Signal<Option<HookError>>`), never panics or logs.
- [`shared`]: values allocated once per runtime (a cache, a store, a pool)
and reachable without a component scope, with [`shared::Reloadable`] for
what must survive a hot reload.
- [`clock`]: the injectable clock, so a TTL test advances time instead of
sleeping.
- [`equality`]: the comparison policy a projection uses before it wakes its
observers.
- [`key`]: request identity plus the patterns an invalidation matches.
- [`cancel`]: the token that travels into backend work, so an abandoned
request stops instead of being ignored.
- [`pump`]: the host's single drain for every bridge on a runtime.

The crate is engine-agnostic by contract: it depends on `riode-core`
reactivity only, never on the engine, a renderer, or a platform crate. The
bridge's pump is a plain call, so a test or a standalone daemon pumps its
own bridge — which is what keeps every toolkit testable without the engine.

Part of the riode toolkit family; see the documentation site's Libraries section for usage.
