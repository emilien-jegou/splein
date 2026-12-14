# riode-platform-wayland

Wayland layer-shell hosting for the riode UI engine.

Licensed under OSL-3.0.

**Status: a workspace member, and a host over the seam.** The crate makes layer surfaces, owns the
protocol, and answers [`riode_core::app::host::Host`] — the same seam `winit` implements. It owns no
rasterizer, no swapchain, no reactive runtime and no hot-reload supervisor, because those are not
platform concerns: the app supplies a backend factory and core owns the loop.

### What an app writes

```ignore
let host = riode_platform_wayland::WaylandHost::new(
    riode_platform_wayland::LayerShell::new("dock")
        .surface(riode_platform_wayland::SurfacePolicy::BottomFixed {
            reserve: riode_platform_wayland::ExclusiveZone::SelfSize,
        })
        .interactive(true),
)?;

riode::app::App::config()
    .backend_factory(riode_engine_wgpu::create_backend)
    .run_on(view, Box::new(host));
```

That is the whole door. `LayerShell` states four things — the namespace the compositor knows the app
by, the layer shape, which screens get a surface, and whether the pointer reaches it — and a fifth,
`.backdrop(paint)`, sends the compositor's glass.

### Shape of the port

| File | Lines | Responsibility |
| --- | --: | --- |
| `lib.rs` | 50 | The allow-list an embedder names. Everything else is private. |
| `host.rs` | 323 | `WaylandHost`: the loop, the two descriptors it waits on, the four answers. |
| `handlers.rs` | 350 | The protocol dispatch, routed to the surface each event names. |
| `client.rs` | 245 | The protocol state, the surfaces it opened, and the outbox the loop empties. |
| `open.rs` | 223 | Opening a declared surface, and a popup against its parent. |
| `create.rs` | 190 | Creating a layer surface: the shape a policy asks for, the margins a popup states. |
| `surface.rs` | 250 | A layer surface as the `Surface` core drives — size, scale, redraw, visibility. |
| `place.rs` | 258 | Where a popup goes, as margins a layer surface can state. |
| `input.rs` | 227 | The pointer as riode's events, in the units the seam states. |
| `config.rs` | 189 | `LayerShell`, `SurfacePolicy`, `ExclusiveZone`, `OutputPolicy`. |
| `poll.rs` | 145 | What one wait on two descriptors decided. |
| `redraw.rs` | 110 | The queue of surfaces that want a frame, and the one wake that empties it. |
| `hints.rs` | 109 | The blur region, the shape and the stage stack a surface carries. |
| `stage.rs` | 193 | Composes one paint into the stages the compositor draws. |
| `item_hints.rs` | 178 | `riode-item-v1` client plumbing (stage channel, shape hint). |
| `px.rs` | 91 | The two conversions a protocol call needs and Rust will not do silently. |
| `background_effect.rs` | 91 | `ext-background-effect-v1` client plumbing (blur regions). |
| `foreign_surface.rs` | 84 | Turns a `wl_surface` into the handle pair a rasterizer takes. |
| `drag_out.rs` | 139 | Carrying a drag out of a layer surface, and starting it at the press's serial. |
| `tests/protocol_sync.rs` | 59 | Guards the scanned protocol against the copy the plugin ships. |

### Three things this crate decides, and only these

- **One declaration, every screen.** `OutputPolicy::EveryOutput` answers `Host::surfaces` with the
  number the compositor announced, so a bar is one declaration and each monitor shows it, with its
  own layout. It is the reason core's `Slots` holds a *set* per declaration.
- **A popup is a layer surface.** `xdg_popup` needs an `xdg_surface` parent, and a layer surface is
  not one — so a popup that must leave its window is another layer surface on the overlay layer,
  positioned by anchors and margins (`place.rs`). It extends past the parent's edges; it does not
  constrain itself to the parent, which is the compositor's job and the one thing it knows better.
- **Hints are geometry.** The blur region, the shape and the stage stack are re-sent on every
  configure, because all three are functions of the surface's size.

### What is not here yet

The keyboard. A surface is created with `KeyboardInteractivity::None` except a grabbing popup, and
`text-input-v3` is not bound, so a dock with a search field is the next item
(`roadmap/platforms.md`). `xdg_popup`'s grab is also the reason a click on another *application*
does not dismiss a menu: a layer surface is told nothing about clients it does not own, so
dismissal today arrives as the compositor's `closed` or as a press on one of our own surfaces.

### Verifying

```bash
# From the root, through devenv, with the developer's cargo home — see the root `AGENTS.md`.
cargo test  -p riode-platform-wayland   # 35 unit probes + 2 protocol probes
cargo lint                              # the commit gate
```

The probes cover what has no compositor here: the popup geometry, the poll classification, the wake
socket, the redraw queue, the pointer translation and the stage composition. Everything a compositor
would have to say — configure, popup placement against a real output, the grab — is unproven in this
tree and named as such in `roadmap/platforms.md`.
