# hardening-lifecycle.md — who owns the thread, the collector and the pump

> `[ ]` open · `[!]` deferred · `[?]` unverified — see `.agents/roadmap-process.md`

The in-process half of the hardening effort. Every item here is a resource the process creates in
answer to something outside it — an OS thread per command, a collector thread and a bus match rule
per watched object, a bridge registration per head — and a lifecycle that never ends it.

The rule is the one in `hardening.md`: **an owner, not a call site**. Nine of these seventeen are the
same defect — a head registers a pump and throws the id away, so nothing can ever unregister it — and
no amount of calling `dispose()` at the right moment fixes that, because the *next* call site forgets
too. `Drop` is the only place that cannot be forgotten, which is why the guard comes first. Where an
item below still names an explicit `dispose()` call it is because the head already exposes one and a
caller must stop early; the ownership itself is the guard's.

The shared rules, the primitive table and the four criticals are in `hardening.md`; the arithmetic
half is `hardening-state.md`.

## The two primitives

- [ ] 🧱 **A registered pump has an owner, so no call site can leak it.** `pump::register` returns a `Copy` `PumpId` that nobody owns; `PropertyGroup::dispose` unregisters unconditionally, so one clone's dispose kills every clone's drain; twelve hooks (media, monitor, network, notifications, polkit, power, sound, system, tray, xdg, desktop, display) discard the id entirely. A `Subscription` in `common` owning the id and the `Cancel`, `Rc`-shared so `Drop` runs on the reactive thread where the registry is thread-local, releasing on last drop. Then `PumpId` leaves the public surface entirely: a head that cannot hold the id cannot lose it, and the twelve leaks are compile errors rather than review findings.
  - Where: `crates/toolkit/riode-toolkit-common/src/` (new `subscription.rs`), `pump.rs:37,53`, `dbus/src/property_group.rs:119`, `object_manager.rs:106`
  - Gate: `pump.rs::clones_unregister_exactly_once`, `dbus/tests/object_manager.rs::a_clone_dispose_leaves_the_shared_pump_registered`

- [ ] 🧱 **One door to a background job, and it is bounded.** `net`'s `Pool` already has a queue cap, an error type, per-job panic isolation and tests — and zero consumers, in the wrong crate (bluetooth, media and system do not depend on `net`). Move it to `common`, keep `net`'s re-export, add `executor_of(&Runtime)`/`set_executor` mirroring `spawn::spawner_of` so a test can inject a gated worker, and then delete `thread::spawn` from the toolkit daemons: with the executor as the only door, "unbounded thread per command" has no spelling. The `no-thread-spawn` lint row is what keeps it that way.
  - Where: `crates/toolkit/riode-toolkit-net/src/pool.rs:76`, `common/src/spawn.rs:87`
  - Gate: `pool.rs::a_zero_queue_capacity_builds_one_real_slot`, `plumbing.rs::an_injected_executor_runs_the_job_on_its_worker`

- [ ] 🐛 **A pool cannot advertise a capacity it did not build.** `sync_channel(queue_cap)` but `Pool` stores `queue_cap.max(1)`, so a zero-capacity pool is rendezvous-only while `PoolError::Full` reports one slot — the diagnostic lies about the contract. One stored value, normalised before construction; better, do not store it at all and report what the channel is.
  - Where: `crates/toolkit/riode-toolkit-net/src/pool.rs:77,91`
  - Gate: `pool.rs::a_zero_queue_capacity_builds_one_real_slot`

## The commands that spawn

- [ ] 🐛 **BlueZ routes its commands through the executor.** Five call sites spawn a one-shot thread with no queue, cap, cancellation or retained handle, each opening a fresh blocking bus connection. The fix is the primitive above plus five submissions — and a full pool is a logged refusal, which is a state the reactive side can show rather than a thread count nobody watches.
  - Where: `crates/toolkit/riode-toolkit-bluetooth/src/device.rs:116,149,160,234,252`
  - Gate: `tests/device.rs::commands_are_bounded_and_refused_jobs_log`

- [ ] 🐛 **Acquiring a sleep inhibitor cannot block the caller, because the blocking call is not on the reactive path.** `Inhibitor::take` connects to the system bus and calls `Inhibit` synchronously inside what reads like view construction, while the neighbouring `power()` verb hops to a thread. Return a `Signal<Option<Inhibitor>>` handed back through the bridge, so the reactive side only ever holds the *result*; `take` stays as the documented escape hatch, and the four silent `?` drops become logs.
  - Where: `crates/toolkit/riode-toolkit-system/src/power.rs:35,61-80`
  - Gate: `tests/power.rs::taking_an_inhibitor_returns_before_the_bus_call_completes`

- [ ] ⚡ **MPRIS commands go through the executor, and a slider drag is one job.** Every play/pause/skip routes through a `thread::spawn` that opens a new blocking session connection, so a drag is one thread per pixel. Submit to the shared executor, and make the pending value per player the *last write wins* state (`Cell<Option<f64>>` plus a dirty flag) so coalescing is a property of the queue rather than a caller's discipline.
  - Where: `crates/toolkit/riode-toolkit-media/src/player.rs:241,274,286`
  - Gate: `tests/player.rs::a_volume_drag_submits_one_coalesced_job`

- [ ] 🐛 **A cancelled request cannot be blocked in a socket, because the transport owns the interrupt.** The token is checked before DNS and between reads, but `connect_timeout`, `write_all` and `read` block to their own deadlines and the write path never looks at it. The transport installs `cancel.on_cancel(shutdown)` when it opens the socket — so no read or write site has to remember — maps the resulting EOF to `NetError::Cancelled`, and clamps the connect so the bound in `Limits`' doc is real.
  - Where: `crates/toolkit/riode-toolkit-net/src/transport.rs:82,97-105,144-148`
  - Gate: `tests/client.rs::cancelling_a_blocked_read_returns_cancelled_promptly`

## The collectors nobody disposes

- [ ] 🐛 **One clone's dispose cannot kill the shared pump, because the pump belongs to a shared owner.** `ObjectManager` and `PropertyGroup` derive `Clone`, copy the same `Copy` `PumpId`, and dispose unconditionally — the doc comment claims the opposite, and the `Cancel` half really is shared and idempotent. The `Subscription` guard is the repair: `dispose()` becomes "drop the lease", which every clone shares and which runs once.
  - Where: `crates/toolkit/riode-toolkit-dbus/src/object_manager.rs:21,27,106-112`, `property_group.rs:22,119-125`
  - Gate: `tests/object_manager.rs::a_clone_dispose_leaves_the_shared_pump_registered` (the existing test cannot see it: `detached()` sets `pump: None`)

- [ ] 🐛 **A `Gone` cannot be half-implemented, because the groups live in one type that knows how to go.** `LogindEvent::Gone` clears the lists and availability but never resets `sleeping`, and drops the session values without the `group.dispose()` that `SessionRemoved` performs one arm above. A `GroupSet<K>` in `riode-toolkit-dbus` whose `clear()` disposes what it holds, plus `Availability::lost()` clearing every signal it owns, makes `Gone` one call — and the same holds for the item below, which is the same defect in another crate.
  - Where: `crates/toolkit/riode-toolkit-system/src/logind.rs:115-126,136-140`
  - Gate: `tests/logind.rs::gone_resets_sleep_state_and_disposes_session_watches`

- [ ] 🐛 **UPower service loss disposes its collectors, because the same `GroupSet` owns them.** `PowerEvent::Gone` empties the visible devices and the display device but leaves `device_groups` and `service_group` alive, while `DeviceRemoved` one arm above does it correctly. `GroupSet::clear()` plus a `Power::dispose()` — one sequence, written once, in the two places that need it.
  - Where: `crates/toolkit/riode-toolkit-power/src/power.rs:41,151-155,162-166`
  - Gate: `tests/power.rs::a_gone_service_disposes_every_device_group`

- [ ] 🐛 **MPRIS discovery stops when its head goes, because the loop takes a cancellation and the head owns it.** `run_watcher` loops forever on two-second sleeps, `use_media_players` discards the `PumpId`, and the spawn is an `expect` on thread exhaustion — dropping the returned head stops nothing. A shared `common` tick loop (`poll_loop(lister, sender, cancel, period)`) that the tray watcher adopts too, a `Subscription` on the head, and a logged degrade where the `expect` was.
  - Where: `crates/toolkit/riode-toolkit-media/src/players.rs:119-135`, `lib.rs:43-50`
  - Gate: `tests/players.rs::the_watcher_stops_when_the_head_is_disposed`

- [ ] ⚡ **A removed MPRIS player takes its two watches with it, because the player owns them.** Each player owns two `PropertyGroup`s and exposes neither a root accessor nor a dispose; `handle` diffs names and drops the values, so both collectors and their match rules keep watching a player that is no longer listed. The player holds a `Subscription` covering both groups, so dropping it is the disposal — and `handle` stops having a sequence to get wrong.
  - Where: `crates/toolkit/riode-toolkit-media/src/players.rs:58-81`, `player.rs:24-36`
  - Gate: `tests/players.rs::a_vanished_player_disposes_both_groups`

- [ ] 🐛 **An unregistered tray item disposes its group, because the item's group is leased.** `handle(Unregistered)` retains-out the item and drops it; `TrayItem` owns a `PropertyGroup` whose collector stops only on an explicit `dispose()`, and there is no `Drop` anywhere in the crate. `TrayItem` holds the lease, so the unregistration and the watcher-loss path both dispose without naming the call. The same defect exists with no roadmap entry in `menu.rs`'s `DBusMenu` pump, and the same lease closes it.
  - Where: `crates/toolkit/riode-toolkit-tray/src/host.rs:78,91`, `item.rs:31-38`, `menu.rs:103`, `dbus/src/property_group.rs:119`
  - Gate: `host.rs::unregistering_an_item_disposes_its_group`, `gone_disposes_every_group`

- [ ] 🐛 **The monitor's backend dies with the monitor, because the head owns its lifespan.** `use_monitor_at` discards the `PumpId`, `run_backend` sleeps forever, and the registered closure holds the head — so dropping the monitor still reads `/proc` and emits into an unpumped bridge. `Cancel` + `Subscription` on the head, a loop that waits on the cancellation instead of sleeping through it, and a logged degrade where the `.expect` was.
  - Where: `crates/toolkit/riode-toolkit-monitor/src/lib.rs:62-66,76-94`
  - Gate: `lib.rs::dropping_the_monitor_unregisters_its_pump`, `dispose_is_idempotent`

- [ ] 🐛 **A head cannot report a measurement it no longer has, because a sample is a type that is either current or absent.** `Gone` flips `available` and nothing else: the measurements, the retention baseline and readiness all survive, so a later sample computes a rate across the outage — and `ready` is never set true at all, which is the same omission from the other side. `Availability::lost()` clears what it owns and the retention baseline is a field of the same value, so "available, ready, holding last week's number" has no representation.
  - Where: `crates/toolkit/riode-toolkit-monitor/src/head.rs:87-109`
  - Gate: `head.rs::gone_clears_every_measurement_and_readiness`, `no_cpu_rate_spans_an_outage`

- [ ] 🐛 **An empty sound graph is not a missing daemon, because the dump is parsed into an outcome, not a `Vec`.** `dump.map(parse_dump).unwrap_or_default()` erases the difference between "the command failed", "the JSON is broken" and "the graph is empty", and then `nodes.is_empty()` emits `Gone` — so available-and-empty is reported as unavailable. `parse_dump -> Result<Vec<SoundNode>, DumpError>` makes the three outcomes distinct in the type, and the head's existing empty-`Sync` path does the rest; `pw-dump` goes through the `Spawner` port so all three can be tested.
  - Where: `crates/toolkit/riode-toolkit-sound/src/lib.rs:67-91`
  - Gate: `lib.rs::a_valid_but_empty_graph_is_available_and_empty`, `a_failed_pw_dump_is_gone`

## The setup that lies
