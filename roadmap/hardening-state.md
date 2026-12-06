# hardening-state.md — state machines and numbers that must not lie

> `[ ]` open · `[!]` deferred · `[?]` unverified — see `.agents/roadmap-process.md`

The in-process half of the hardening effort that is not about resources: a state machine whose
transitions can be driven from outside it, a signal that can be written by the wrong party, and
arithmetic that wraps where it should clamp. None of these has an external interface, and all of
them present a wrong answer as a true one — a `Success` with no data, a rate computed across an
outage, a count that went negative.

The rule is `hardening.md`'s: make it unrepresentable, then make it a compile error, then degrade,
and only then guard. In this file that mostly means **one source of truth per fact** — half of these
items are a second copy of something the code already knows (a count next to a queue, a cache key
next to the thing it caches, a generation next to a ticket), and the repair is deleting the copy
rather than checking it.

The shared rules, the primitive table and the four criticals are in `hardening.md`; the resource half
was `hardening-lifecycle.md`, closed 2026-12-09, and its primitives (`Subscription`, `executor`,
`answer`, `Latest`) are what several items here build on. Two items here are prerequisites for others:
the counter helper, and the single-flight state the cache entry should own — four items are one
surgery on `Entry`.

## High

- [ ] 🧱 **Delete the second copy of a count before guarding it.** The same defect — an unsigned count or an `Instant`/`i64` arithmetic that wraps or panics — is hand-rolled four times, and in two of those the count exists only because someone kept their own tally beside a structure that already knows. `common` gains a `Counter` whose acquire is checked and whose release is floored (`Drop`-balanced, so release cannot run twice), plus saturating `Instant`/`i64`/`i128` helpers; where a tally duplicates the queue's own state, the tally goes instead.
  - Where: `crates/toolkit/riode-toolkit-common/src/` (new `counter.rs`), consumers `bridge.rs:146`, `poll.rs:54`, `clock.rs:61`, `intl/src/datetime.rs:155`
  - Gate: `plumbing.rs::a_counter_at_its_limit_does_not_wrap`

- [ ] 🧱 **A cache entry owns its single flight, so no reader can cancel another's.** Every call site builds its own `cancel_slot` and generation with `use_cell`, while all of them share the entry's `fetching` signal — which is why one reader cancels the request another is waiting on, and why the entry's state is editable from outside it. `Entry` gains the flight (`RefCell<FlightState> { canceller, generation, owner }`) and `Query` keeps only its own run id; `flight.rs` takes the entry instead of two cells. Ownership becomes a rule the type can state: a reader may cancel a flight it started, everyone else detaches.
  - Where: `crates/toolkit/riode-toolkit-query/src/entry.rs`, `query.rs:153-154`, `flight.rs:30-32,59-70`
  - Gate: `tests/cache.rs::a_second_reader_cannot_clear_the_first_readers_spinner`, `the_owner_cancelling_ends_the_shared_flight`

- [ ] 🐛 **A cache key collision cannot alias two entries, because identity is a type with equality.** `slot_of` folds the user key and the `(K, T)` identity into one `u64` and uses it as the map key; a cross-type collision makes `find` return `None` and `entry` then *overwrites the live slot*. `KeyId { fingerprint, types: TypeId }` as the map key plus a per-fingerprint bucket — equality instead of presumed uniqueness — without adding an `Eq` bound to the public `Key` trait; a same-type collision logs and keeps the first entry rather than evicting it.
  - Where: `crates/toolkit/riode-toolkit-query/src/client.rs:58,107-138,236-238`
  - Gate: `tests/cache.rs::two_key_types_that_hash_alike_do_not_share_a_slot`, `a_bucket_never_overwrites_a_live_entry`

- [ ] 🐛 **A caller cannot write to the cache, because it is handed a read view.** The fields are `pub(crate)` since `2487f02d`, but every accessor returns the `Signal` by value and `Signal::set` is public, so `client.find(&k).unwrap().fetching().set(true)` is still reachable from outside. `find`/`entry` return an `EntryRead` (data, status, fetching, error, `is_stale`) and `Entry` itself stays crate-only; `set_data` is the one write, which is what makes `Success` without data unrepresentable rather than merely discouraged.
  - Where: `crates/toolkit/riode-toolkit-query/src/entry.rs:26-40,65-85`, `client.rs:141`
  - Gate: an `entry.rs` `compile_fail` doctest on the write, plus `tests/cache.rs::set_data_is_the_only_route_into_the_cache`

- [ ] 🐛 **A disabled query arms itself when its gate opens, because the gate is a subscription.** `.when()` is stored and evaluated once in `call()`, so a gate that flips true with no rebuild leaves the entry stale forever — and nothing in the tree uses it, which is why it has gone unnoticed. The gate becomes an effect over the entry's flight (which the item above puts where it belongs), so opening it arms and closing it stops; a per-call-site closure could never stop a shared flight.
  - Where: `crates/toolkit/riode-toolkit-query/src/query.rs:78-83,171-174`
  - Gate: `tests/cache.rs::a_gate_that_turns_true_arms_the_fetch_without_a_rebuild`

- [ ] 🐛 **A reset run cannot publish over the reset, because publishing consumes a ticket the reset invalidates.** `reset()` only writes `Idle`; unlike `cancel()` it neither bumps the generation nor cancels, so the still-running run publishes `Success`/`Error` over it and the next `run` can start on top of an orphan. A one-shot `RunTicket` (the `ApplyTicket` already specified as `audit-defensive.md` D5) is what `apply` requires, and `reset`/`cancel` both supersede it — so the check at `flight.rs:71` stops being a generation comparison every future writer must remember.
  - Where: `crates/toolkit/riode-toolkit-query/src/mutation.rs:40,71-80,138-149`
  - Gate: `tests/mutation.rs::a_reset_voids_the_run_already_in_flight` (the crate has no test module today)

- [ ] 🐛 **The bridge stops keeping a tally of its own queue.** `emit` publishes before it increments and `deliver` subtracts unconditionally, so a concurrent pump dequeues first and the `usize` wraps — then `has_pending()` reports work forever. Incrementing before publication makes it merely unlikely; the fix is to delete `pending` and answer `has_pending()` from the queue itself, because two representations of one queue length is the defect, not the arithmetic.
  - Where: `crates/toolkit/riode-toolkit-common/src/bridge.rs:40,123-125,142-148`
  - Gate: `tests/bridge.rs::a_concurrent_emit_and_pump_never_reports_pending_when_empty`, `has_pending_agrees_with_the_queue_after_a_flood`

- [ ] 🐛 **There is one manual clock, and advancing it cannot panic.** `advance` uses unchecked `Instant + Duration` while `from_offset` deliberately uses `checked_add`; the store has a second `ManualClock` with the identical defect. `try_advance -> Option<Instant>` is the operation and `advance` saturates through it, so the arithmetic exists once — and `riode_toolkit_store::ManualClock` is deleted in favour of a re-export, because two clocks is how the second one drifted.
  - Where: `crates/toolkit/riode-toolkit-common/src/clock.rs:52-64`, `store/src/clock.rs:26-49`
  - Gate: `clock.rs::advancing_past_the_instant_boundary_freezes_instead_of_panicking`, `store::a_manual_clock_stands_still_until_advanced` (unchanged, proving the re-export)

- [ ] 🐛 **A poll lease cannot overflow, because observation is a reference count that already exists.** `lease` increments a `usize` unchecked; at the limit a debug build panics and a release build wraps to zero, so live leases read as unobserved and the loop stops — and the release side cannot simply refuse, or a drop decrements someone else's lease. The warden holds a `Weak` and each lease an `Rc`: `observed()` is `strong_count() > 0`, there is no counter to wrap, and neither side can get it wrong.
  - Where: `crates/toolkit/riode-toolkit-common/src/poll.rs:47-58,66-72`
  - Gate: `poll.rs::a_lease_at_the_count_limit_never_wraps_to_unobserved`

- [ ] 🐛 **A loader cannot run for a navigation that did not commit, because warming requires the committed value.** Half the finding is already false — `Deny` and `Ask` never reach `commit` — but inside `commit` every loader runs before `stack.update` reports whether the stack moved, and `retire()` runs first, so pushing the current route starts loaders and cancels the previous navigation's warm for a navigation that does nothing. `commit` returns `Option<Committed<R>>` and only `Committed` has `warm()`, so the order is the type's rather than a line's; `resolve` and `restore` take the same pair.
  - Where: `crates/toolkit/riode-toolkit-router/src/router.rs:218-257`
  - Gate: `tests/navigation/main.rs::a_navigating_to_where_you_are_starts_no_loader_and_retires_no_warm`, `a_pending_confirmation_starts_no_loader`

- [ ] 🐛 **A relative age cannot be negative, because its count is unsigned.** `age_of` takes `unsigned_abs()` and later casts the magnitude or quotient back to `i64`; the cast is unreachable today only because the ladder always matches a coarser unit first, and the invariant "count is always positive" is prose. `Age { unit, count: u64 }` and one `age_from_magnitude(magnitude: u128, ahead: bool)` behind both the bucket ladder and the new `age_between`, so a sign-wrapped count has no type to live in.
  - Where: `crates/toolkit/riode-toolkit-intl/src/datetime.rs:153-186`
  - Gate: `datetime.rs::both_extremes_bucket_without_wrapping` — `i64::MIN` and `i64::MAX`, direction preserved, count never negative

- [ ] 🐛 **Relative time cannot overflow before it buckets, because the difference is computed once, widened.** `relative_at` computes `now_unix() - at` in `i64`; a valid extreme timestamp panics in debug and wraps in release, so the render reports a timestamp in the future. `age_between(now: i64, at: i64) -> Age` does the subtraction in `i128` and is the only door `relative_at` can use; out-of-range renders as the clamped year bucket rather than a new key or a blank.
  - Where: `crates/toolkit/riode-toolkit-intl/src/i18n.rs:122`
  - Gate: `tests/hooks.rs::an_out_of_range_timestamp_renders_instead_of_panicking`

- [ ] 🐛 **A duplicate locale cannot be shadowed, because the catalog is keyed by locale.** Every `add` appends a slot while lookup takes the first match, so a later catalog for the same locale is accepted, dead and unreported, and `locales()` lists it twice. The slots become a map keyed by `Locale` — insert replaces, duplicates are unrepresentable — and the builder counts the replacements it made (`conflicts()`, mirroring `failed`) so the override is visible rather than silent.
  - Where: `crates/toolkit/riode-toolkit-intl/src/catalog.rs:139-145,163-192`
  - Gate: `catalog.rs::a_locale_declared_twice_is_counted_and_the_later_catalog_wins`

- [ ] 🐛 **A translation argument cannot be bound twice, because arguments are a map with one setter.** `arg` and `count` append, `build_args` re-`set`s, so the earlier binding is gone but still visible in `Debug` — and `count` is a coincidence of key naming rather than a rule. One `Args` type (an ordered map with `set`) is the storage, so a duplicate is a replacement by construction, and `count` becomes `set("count", …)` spelled once.
  - Where: `crates/toolkit/riode-toolkit-intl/src/text.rs:76,91,100,141-149`
  - Gate: `tests/hooks.rs::a_rebound_argument_keeps_the_last_value_and_one_slot`, in both binding orders

- [ ] 🐛 **A `/proc` line that does not parse yields no sample, because each sample parses through its own `TryFrom`.** `filter_map(parse().ok())` then positional indexing means one bad early field shifts every later counter, a missing `MemAvailable:` reads as 100% used, and `parse_loadavg("junk")` answers `Some((0.0, 0.0, 0.0))` — a test pins that last one, so it changes with the fix. `TryFrom<&str>` per sample type, expecting exactly the fields it needs and refusing otherwise, so there is no partial vector to index and no zero to substitute.
  - Where: `crates/toolkit/riode-toolkit-monitor/src/proc.rs:24,27,67,108,124`
  - Gate: `proc.rs::a_short_cpu_line_is_not_a_sample`, `a_missing_memavailable_is_not_a_sample`, `net_dev_with_a_malformed_counter_drops_the_interface`

- [ ] 🐛 **A rate cannot be computed over an interval that is not one, because the interval is a `Duration`.** `net_rates` accepts any `f64` and divides, so a zero, negative, NaN or infinite interval hands public callers `inf`/`NaN`/negative rates. `Duration` is the parameter (zero is the only bad value left, and it is checked once), and a non-positive interval yields no rates rather than a number nobody can use.
  - Where: `crates/toolkit/riode-toolkit-monitor/src/head.rs:123-135`
  - Gate: `head.rs::a_zero_interval_yields_no_rates`

- [ ] 🐛 **Connectivity has three answers, so "unknown" cannot be reported as online.** `default_route_present` answers `true` when `/proc/net/route` cannot be read at all, and callers use that answer to suppress offline handling and refetch policy, while a malformed line fails the other way. `Reachability { Online, Offline, Unknown }` replaces the `bool` in the probe's signature — there is no boolean left to conflate — computed by a pure `route_table_reachability(&str)`, and `use_online` holds its last answer instead of flapping.
  - Where: `crates/toolkit/riode-toolkit-net/src/connectivity.rs:15,31-34,41-42,51-58`
  - Gate: `connectivity.rs::an_unreadable_route_table_is_unknown_not_online`, `a_table_with_no_default_route_is_offline`

- [ ] 🐛 **A duration in the grammar cannot be NaN, because the grammar has a `Finite` type.** `ease` re-checks with `text::finite`; `stagger` only tests `< 0.0`, which `NaN` passes, and the delay then never satisfies `elapsed >= duration`, so the node stays registered as an enterer forever. The root is `text::seconds`, whose `ms` and `s` arms bypass the `text::number` filter every other grammar uses. A `Finite` newtype with `TryFrom<&str>`/`new(f32) -> Option` becomes the type of every duration, ease, spring and axis value, so the hole closes in one place and cannot reopen in the next grammar.
  - Where: `crates/core/riode-grammar/src/text.rs:39,52-61`, `phases.rs:165-170`, `transition_timed.rs:81`, `riode-core/src/dsl/presence_exit.rs:152-161`
  - Gate: `text_tests::seconds_refuses_non_finite`, `phases_tests.rs::a_non_finite_stagger_is_refused`, `presence_stagger_tests.rs::a_nan_stagger_never_strands_an_enterer`

- [ ] 🐛 **A spring cannot start non-finite, and there is only one spring parser.** The grammar's `check` only tests inequalities, which non-finite values pass, so the integrator produces non-finite position and velocity and never settles — and `riode-core`'s `Spring::parse` is a second, unguarded implementation of the same vocabulary. `check` takes `Finite` values, and `Spring::parse` is deleted in favour of the grammar's `transition::spring`, exactly as `Ease::from_str` already delegates: one parser, and the second door cannot drift.
  - Where: `crates/core/riode-core/src/anim/spring.rs:187-205`, `riode-grammar/src/transition_spring.rs:156-162`
  - Gate: `transition_tests.rs::a_non_finite_spring_parameter_is_refused`, `spring_tests::spring_parse_refuses_non_finite_physics`

- [ ] 🐛 **A still scroll position cannot hide a changed base, because the cache key is the painted input.** The key is the seek fraction alone, while `base_transform` is re-read every frame and applied only past the early return — so a reactive change to the declared transform at a stationary offset is never painted. `last: Option<Painted>` where `Painted { seek, base, composite }` is what the pose is a function of: the cache cannot key on a subset, and the `NAN` sentinel goes with it.
  - Where: `crates/core/riode-core/src/dsl/scroll_timeline.rs:31,47,76-79,92-98`
  - Gate: `scroll_timeline_tests.rs::a_changed_base_transform_repaints_at_a_still_fraction`, with `a_still_box_asks_for_no_paint` as the negative control

- [ ] 🐛 **Two distinct keys cannot share a keyed scope, because identity is a value, not its display.** `ChildSegment::keyed` accepts any `ToString` and builds hook and node identity from that text, so two keys that print alike share one scope and each other's component state — and the `for` macro has already stringified the key, so this is a second stringification of a `String`. `Hash + Eq + Clone` plus `TypeId`, with the identity layer carrying a typed `KeyId` instead of a `Rc<str>`, so an aliasing key has no spelling in the API.
  - Where: `crates/core/riode-core/src/dsl/children.rs:19,28,41`, `reactive/hooks.rs:155`, `reactive/scope_identity.rs:22`
  - Gate: `children_keyed_tests.rs::two_distinct_keys_with_one_display_form_do_not_share_state`, `the_same_key_across_rebuilds_keeps_its_state`
