# Application state

This is an investigation, not a decision to add process-global signals. Component signals belong to
a thread-local runtime; separate windows may use separate runtimes, while a popup can share its
parent's runtime.

## p1

- [ ] 🔬 **Compare app-state ownership models** — investigate app-owned services, per-window state,
  context handles and cross-runtime bridges for authentication, settings and a shared document.
  - Why: a `static Signal<T>` cannot honestly represent shared application state under the current
    ambient epoch and `!Send` signal contract.
  - Where: `crates/core/riode-core/src/reactive/{ambient,context}.rs`, app window boot and popup.
  - Gate: a written comparison names ownership, initialization, disposal, thread boundaries, window
    reopen and library isolation, with source evidence and a concrete flow for each viable model.

- [ ] 🔬 **Inventory existing services and query state** — map `use_service`, scoped context,
  `use_window` and `riode-toolkit-query` before proposing a global-state API.
  - Why: a second ownership model is unnecessary if existing services already solve the use case;
    shared query caching and cross-window notification are distinct questions.
  - Where: `crates/core/riode-core/src/reactive/{service,context,context_scope}.rs`,
    `crates/toolkit/riode-toolkit-query/src/`, `crates/core/riode-core/src/app/window/`.
  - Gate: compare two mounted apps, two windows, a popup and a test runtime; document what is shared,
    recreated or rejected, and name the executable probes needed for unresolved cases.
