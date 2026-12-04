# riode toolkits

The toolkit family: one crate per concern, one shape for all of them. A hook
returns a **head** — a struct whose fields are signals — and the IO behind it
runs on a backend thread. Nothing here needs an async runtime, a renderer, or
the engine.

Read this file first; each crate's own `README.md` covers its surface, and the
documentation site's [Libraries](https://riode.dev/docs/libs-index) section is
the same material rendered.

## The rule

**Absent daemon, absent service, absent hardware — the head degrades to an
inert default, and nothing blocks the render.**

`riode_toolkit_common::Availability::degraded(runtime)` builds that head: its
`available()` signal reads false, its commands no-op, and its signals hold the
empty value. A shell built on the family keeps its shape on a machine with no
session bus, no PipeWire and no polkit. A hook never panics on a missing
service and never blocks a frame waiting for one.

Three corollaries, and they are what make the crates look alike:

1. **No hook is async.** Every IO call blocks on a backend thread and is
   marshalled onto the reactive runtime thread, in order, through a
   `bridge::Bridge`. The reactive thread only ever holds signals.
2. **Errors are values.** A failure lands on the head
   (`last_error: Signal<Option<HookError>>`) or comes back as a typed error from
   a command. The family does not panic, and it does not log its way out of a
   failure — the only `tracing` calls are off the degrade path.
3. **Nothing outlives its owner.** A head that watches a service is `dispose()`d
   (which drops its match rule and stops its collector), and a polled head holds
   a lease that stops the poller once the last handle drops.

## The crates

| Crate | What it owns |
| :--- | :--- |
| `riode-toolkit-common` | the floor: bridge, availability, poll policy, shared values, cancel, clock |
| `riode-toolkit-util` | debounce, throttle, containers, counts, async work |
| `riode-toolkit-query` | keyed cached reads, mutations, invalidation |
| `riode-toolkit-net` | blocking HTTP client, transports, connectivity |
| `riode-toolkit-store` | scoped, typed, reactive persistence |
| `riode-toolkit-io` | processes, file views, JSON config, unix sockets, wall clock |
| `riode-toolkit-intl` | locales, catalogues, plurals, dates, time zones |
| `riode-toolkit-router` | routes as data, history, guards, layouts |
| `riode-toolkit-color` | median-cut palettes from images |
| `riode-toolkit-dbus` | connections, property groups, object managers |
| `riode-toolkit-power` | UPower batteries, power profiles |
| `riode-toolkit-system` | logind sessions, sleep state, power verbs, inhibitors |
| `riode-toolkit-monitor` | cpu, memory, network and load from `/proc` |
| `riode-toolkit-display` | backlights, LEDs, DDC/CI monitors |
| `riode-toolkit-notifications` | the `org.freedesktop.Notifications` daemon side |
| `riode-toolkit-tray` | StatusNotifierItem hosts and their DBus menus |
| `riode-toolkit-bluetooth` | BlueZ adapters, devices, battery, discovery |
| `riode-toolkit-network` | NetworkManager connectivity, wifi, saved profiles |
| `riode-toolkit-media` | MPRIS players, playback state, track metadata |
| `riode-toolkit-sound` | PipeWire nodes, volumes, defaults |
| `riode-toolkit-auth` | PAM conversations on a forked helper, greetd sessions |
| `riode-toolkit-polkit` | the polkit authentication agent |
| `riode-toolkit-desktop` | freedesktop entries and icon themes |
| `riode-toolkit-xdg` | portal appearance, the home trash |

## The shape of a hook

```
use_thing(runtime) -> Thing

Thing {
    // state: what a view reads
    field: Signal<…>,               // resolved on the reactive thread
    availability: Availability,     // available() / ready()

    // commands: no-ops while unavailable
    start(), stop(), set_x(x),

    // lifecycle
    dispose(),                      // watchers
    // or a Poll lease for polled heads
}
```

Call sites are one line, because the head is a value:

```rust
let power = use_power(runtime);
view! { <text>{power.percentage().get().to_string()}</text> }
```

## Adding a crate to the family

1. Depend on `riode-core` (reactivity only) and `riode-toolkit-common`. Never on
   the engine, a renderer, or a platform crate.
2. Return a head struct; put every piece of state on a `Signal` and mix in
   `Availability`.
3. Do the IO on a backend thread and push it across a `Bridge`. If the work is
   polled, take a `Poll` lease; if it is watched, keep the `Cancel` token and
   `dispose()` it.
4. Degrade: build the head from `Availability::degraded` when the connection or
   the device is missing, instead of returning an error or a `None`.
5. Test without the engine: pump the bridge by hand and use the injectable
   clock, so a test never sleeps, and the service is a fake backend rather than
   a running daemon.

A crate that violates the rule (async, panics on a missing daemon, or hands the
reactive thread a blocking call) is not part of the family, whatever directory
it lives in.

## Testing

Each crate tests its head, not its service: the backend is a fake, the clock is
injected, and the bridge is pumped explicitly. `cargo test -p riode-toolkit-<name>`
runs one crate; `cargo test -p riode-toolkit-common` runs the shared plumbing.
