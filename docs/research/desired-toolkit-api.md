# desired-toolkit-api.md — the system-toolkit API, concept by concept

The system-integration layer of quickshell, restated as **Riode hooks** —
`use_*` functions that return signals, wired into `view!` like any other prop.
Style follows `motion-desired.md`: each concept is a quickshell (QML) block
against the Riode block we want; code is the document, prose one line where a
spelling needs a decision.

The whole document rests on one decision, stated once: **a Riode signal is
the reactive state; a hook is the subscription.** Quickshell needs QML types
with Q_PROPERTY/NOTIFY because the engine has no fine-grained value type;
Riode does, so every integration lowers to "hook returns signals + command
functions", the same shape `use_scroll()` returns `ScrollInfo`.

Two conventions every toolkit obeys:

- **Availability is a signal, not a compile-time fact.** Every hook is usable
  when its daemon is absent; `use_battery()` on a desktop without upower
  returns `available = false` and inert state. One spelling, no panics.
- **The backend is a trait behind the toolkit, the toolkit is a cargo
  feature.** `tk-sound` gates the domain; `sound-backend-pipewire` gates the
  implementation. User code never names a backend.

Hook naming: `use_<thing>` for state (returns a struct of `Signal`s and
commands), `use_<thing>_events` for streams. Toolkit modules live under
`riode_toolkit::{sound, power, …}`.

---

## 0. The availability pattern (cross-cutting)

Every hook struct carries the same head:

```rust
// quickshell — a DBus singleton degrades to empty models / false flags
Bluetooth { defaultAdapter: BluetoothAdapter | null, … }
// greetd is simply inert without GREETD_SOCK
Greetd { available: false, … }

// Riode — one Availability head, identical in every toolkit
pub struct Battery {
    pub available: Signal<bool>,          // daemon present + initial sync done
    pub ready:     Signal<bool>,          // first value set landed
    …
}
let bat = use_battery();
<text hidden={bat.available.map(|a| !*a)}>…</text>
```

`available`/`ready` mirror quickshell's `ready` (UPower, PipeWire) and inert
singletons (greetd, Bluetooth). Commands on a hook are no-ops while
`available` is false.

---

## 1. Toolkit `sound` (`tk-sound`, backend `sound-backend-pipewire`)

### 1.1 The audio graph

```qml
// quickshell
Pipewire { nodes: ObjectModel<PwNode>, links: ObjectModel<PwLink>,
           defaultAudioSink: PwNode }
PwObjectTracker { objects: [ Pipewire.defaultAudioSink ] }   // binding is explicit
```

```rust
// Riode — the tracker disappears: a hook that names a node binds it
let audio = use_audio();                     // graph entry point
let sink  = audio.default_sink();            // AudioNode, bound on access

// the node's state is plain signals
sink.volume.get();                           // f32, average
sink.muted.get();                            // bool
sink.channels.get();                         // Vec<Channel>
sink.volumes.get();                          // Vec<f32>, per channel

// commands are methods; writes propagate to PipeWire and back
sink.set_volume(0.5);
sink.set_muted(true);
sink.set_volumes([0.6, 0.6]);
```

Why the tracker dies: quickshell must bind lazily because binding allocates a
subscription per object; in Riode the hook owns the subscription for the
lifetime of the returned handle. Explicit `PwObjectTracker` is ceremony the
API can absorb.

### 1.2 Selecting devices

```rust
let audio = use_audio();
audio.sinks.get();                           // Vec<AudioNode>, live
audio.sources.get();
audio.default_sink.get();                    // Signal<AudioNode>
audio.set_default_sink(&node);               // persisted via PipeWire metadata
audio.preferred_sink.get();                  // what the shell asked for
```

### 1.3 Peak metering (the volume bar)

```qml
// quickshell
PwNodePeakMonitor { node: sink, enabled: true }   // peaks: QVector<float>, peak: float
```

```rust
// Riode
let peaks = use_peaks(sink);                 // Signal<Vec<f32>> per channel
// a per-channel volume bar, one frame-driven element
<for each={peaks.channels}>
    <g w={peaks.level(chan).map(|v| v * bar_w)} fill={level_fill} />
</for>
```

`use_peaks` is `enabled` by construction while observed — a signal nobody
reads costs nothing, the same rule `.animated(t)` lives by.

### 1.4 Links (routing / per-app streams)

```rust
let audio = use_audio();
audio.link_groups.get();                     // Vec<LinkGroup>, deduplicated source→sink
let stream = audio.link_groups.get()[0].source;
// an app stream's volume is the same node API as 1.1
stream.set_volume(0.2);
```

---

## 2. Toolkit `power` (`tk-power`, sub-gate `tk-power-profiles`)

### 2.1 Batteries

```qml
// quickshell
UPower { displayDevice: UPowerDevice, onBattery: bool, devices: ObjectModel }
displayDevice.percentage; displayDevice.timeToEmpty; displayDevice.state
```

```rust
// Riode
let up = use_power();
let bat = up.display_device();               // the aggregate system device

bat.percentage.get();                        // 0.0..1.0
bat.state.get();                             // PowerState: Charging | Discharging | …
bat.time_to_empty.get();                     // Option<Duration>
bat.energy / bat.energy_capacity / bat.change_rate.get();
bat.health.get();                            // Option<f32>, None when unsupported
up.on_battery.get();                         // bool, global

// every battery, not just the aggregate — a laptop battery widget
<for each={up.batteries.get()}>
    <battery_icon state={it.state} pct={it.percentage} />
</for>
```

### 2.2 Power profiles

```qml
// quickshell
PowerProfiles { profile: PowerProfile, holds, degradationReason }
PowerProfile { power_saver = 0, balanced = 1, performance = 2 }
```

```rust
let profiles = use_power_profiles();         // separate hook, own daemon, own gate
profiles.profile.get();                      // PowerProfile
profiles.set_profile(PowerProfile::Performance);
profiles.available.get();                    // has_performance_profile
profiles.degradation.get();                  // Option<Degradation> (lap, high-temp)
```

---

## 3. Toolkit `network` (`tk-network`, backend `network-backend-networkmanager`)

### 3.1 Connectivity and wifi switch

```qml
// quickshell
Networking { connectivity: NetworkConnectivity, wifiEnabled, wifiHardwareEnabled }
connectivity: Unknown | None | Portal | Limited | Full
```

```rust
let net = use_network();
net.connectivity.get();                      // Connectivity enum
net.check_connectivity();                    // async, result lands in the signal
net.wifi_enabled.get(); net.enable_wifi(true);
net.wifi_hardware_enabled.get();             // rfkill — drives the disabled icon
```

### 3.2 The wifi list

```qml
// quickshell
WifiDevice { scannerEnabled, networks: ObjectModel<WifiNetwork> }
network.signalStrength; network.security; network.connectPsk(psk)
```

```rust
let wifi = use_wifi();                       // narrows net to the wifi device
wifi.scanner_enabled.set(true);
let nets = wifi.networks.get();              // live, sorted by signal

<for each={nets} key={|n| n.name.clone()}>
    <network_row ssid={n.name}
                 strength={n.strength}        // 0.0..1.0
                 secure={n.secured}
                 connected={n.connected} />
</for>

wifi.connect(nets[0]);                       // open network
wifi.connect_psk(nets[0], "secret");         // secured — async, failure surfaces below
wifi.last_failure.get();                     // Option<FailReason> (NoSecrets, AuthTimeout, …)
```

### 3.3 Wired, and forgetting

```rust
let wired = use_wired();
wired.has_link.get();
wired.link_speed.get();                      // Mb/s
wired.disconnect();

let known = net.saved_profiles.get();        // saved connections
known[0].forget();
known[0].write(settings_map);                // read()/write() never carry secrets
```

---

## 4. Toolkit `bluetooth` (`tk-bluetooth`)

```qml
// quickshell
Bluetooth { defaultAdapter, devices }
adapter.enabled / discovering / pairable
device.connected / paired / battery / trusted
```

```rust
let bt = use_bluetooth();
let adapter = bt.default_adapter();          // Option<Adapter>, availability-aware

adapter.enabled.get(); adapter.set_enabled(true);
adapter.discovering.get(); adapter.set_discovering(true);
bt.devices.get();                            // Vec<Device>, across adapters

let dev = bt.devices.get()[0];
dev.state.get();                             // Disconnected | Connected | …
dev.battery.get();                           // Option<f32> 0..1
dev.connect(); dev.pair(); dev.forget();
dev.trusted.set(true); dev.blocked.set(false);
```

---

## 5. Toolkit `media` (`tk-media`)

### 5.1 The player list

```qml
// quickshell
Mpris { players: ObjectModel<MprisPlayer> }
player.trackTitle; player.trackArtists; player.playbackState
```

```rust
let media = use_media();
let players = media.players.get();
let player = media.preferred();              // first playing player, else first

player.track.get();                          // Track { title, artists, album, art_url, … }
player.state.get();                          // Playing | Paused | Stopped
player.position.get();                       // Duration, tracked live
player.length.get();                         // Option<Duration>
```

### 5.2 Controls, gated by capability

```qml
// quickshell
player.canGoNext; player.canPlay; player.canSeek
player.next(); player.togglePlaying(); player.setPosition()
```

```rust
player.next(); player.previous();
player.toggle_playing();
player.set_position(Duration::from_secs(30));
player.raise(); player.quit();

// capability flags are signals — a button reads them, it never guesses
<if {*player.can_next.get()}><btn label="next" on:click={|_| player.next()} /></if>
```

---

## 6. Toolkit `notifications` (`tk-notifications`) — provider

We are the daemon; the hook is the service side of the same shape.

```qml
// quickshell — the shell implements org.freedesktop.Notifications
NotificationServer {
    bodyMarkupSupported: true, actionsSupported: true, inlineReplySupported: false
    trackedNotifications: ObjectModel<Notification>
    onNotification: (n) => …
}
n.urgency; n.summary; n.body; n.actions; n.expire(); n.dismiss()
```

```rust
// Riode — one hook registers the daemon and hands out notifications
let server = use_notification_server()
    .capabilities()                 // set before any client connects
    .body_markup(true)
    .actions(true)
    .inline_reply(false)
    .image(true);

server.incoming.watch(|n| {          // untracked subscription — reacts, no re-render
    match n.urgency.get() {
        Urgency::Critical => osd.critical(n),
        _ => banner.push(n),
    }
});

n.summary.get(); n.body.get(); n.image.get();
n.actions.get();                     // Vec<(id, label)>, invoke via n.invoke(id)
n.expire(); n.dismiss();
n.send_inline_reply("done");
server.tracked.get();                // Vec<Notification>, live model
```

`keep_on_reload` maps to Riode's reload story by default: the daemon name is
held by the toolkit process, not the shell tree, so a reload never drops it.

---

## 7. Toolkit `tray` (`tk-tray`)

```qml
// quickshell
SystemTray { items: ObjectModel<SystemTrayItem> }
item.id; item.title; item.status; item.icon
item.activate(); item.secondaryActivate(); item.scroll(delta, horizontal)
item.menu  // DBusMenu handle → QsMenuOpener
```

```rust
let tray = use_tray();
tray.items.get();                    // Vec<TrayItem>, live

let item = tray.items.get()[0];
item.title.get(); item.icon.get(); item.status.get();   // Passive | Active | NeedsAttention
item.activate();
item.scroll(Scroll::vertical(-120.0));

// menus flow through the shared menu model (see §13)
let menu = item.menu();              // Option<MenuTree>
<if let Some={m} menu>
    <menu_button item={item} tree={m} />
</if>
```

---

## 8. Toolkit `auth` (`tk-auth`)

### 8.1 PAM

```qml
// quickshell
PamContext { config: "swaylock", user, active }
start(); abort(); respond(response)
completed(PamResult); failed(PamError); pamMessage(...)
```

```rust
let pam = use_pam()
    .config("riode-lock")
    .user("emilien");

pam.start();
pam.message.get();                   // Signal<Prompt { text, is_error, response_visible }>
pam.respond("secret");
pam.result.watch(|r| match r {       // Success | Failed | MaxAttempts | Error(e)
    PamResult::Success => lock.hide(),
    _ => shake.start(),
});
pam.abort();
```

### 8.2 Polkit agent

```qml
// quickshell
PolkitAgent { path, registered, flow }
flow.message; flow.identities; flow.submit(value); flow.cancelAuthenticationRequest()
```

```rust
let agent = use_polkit_agent();      // registers on the session bus, unique path
agent.registered.get();

agent.flow.get().watch(|flow| {      // Option<AuthFlow> — the dialog exists iff Some
    let f = flow.unwrap();
    f.message.get();                 // "Authentication is required to…"
    f.icon.get(); f.action_id.get();
    f.input_prompt.get(); f.response_visible.get();
    f.submit("secret");
    f.cancel();
});
```

### 8.3 Greetd

```qml
// quickshell
Greetd { available, state, user }
createSession(user); respond(response); launch(command)
authMessage(...); authFailure(...); readyToLaunch()
```

```rust
let g = use_greetd();                // inert unless GREETD_SOCK is set
g.available.get();

g.create_session("emilien");
g.respond("password");
g.state.get();                       // Inactive | Authenticating | ReadyToLaunch | …
g.launch(["rio-session"]);           // hands off to the session, exits the greeter
```

---

## 9. Toolkit `desktop` (`tk-desktop`)

```qml
// quickshell
DesktopEntry { id, name, icon, command, actions, noDisplay, categories }
DesktopEntryMonitor  // live add/change/remove
Quickshell.iconPath(name); Quickshell.hasThemeIcon(name)
```

```rust
let apps = use_desktop_entries();    // live, XDG data dirs, watched
apps.all.get();                      // Vec<AppEntry>, no_display filtered out

let entry = apps.by_id("firefox");
entry.name.get(); entry.icon.get();
entry.executable.get(); entry.run_in_terminal.get();

entry.launch();
entry.actions.get();                 // Vec<(id, name)>, e.g. "new-private-window"
entry.launch_action("new-private-window");

// launcher search is derived state, not a new hook:
let results = use_computed([apps.all, query], |apps, q| apps.filter_matches(q));

let icons = use_icon_theme().theme("breeze-dark");
icons.path("firefox");               // Option<ImageSource> for <img>
icons.has("firefox");
```

---

## 10. Toolkit `io` (`tk-io`)

### 10.1 Child processes

```qml
// quickshell
Process { command: ["pgrep", "rio"], stdout: SplitParser { splitMarker: "\n" } }
started(); exited(exitCode); signal(SIGTERM); write(data); startDetached()
```

```rust
let mut p = use_process()
    .command(["pgrep", "rio"])
    .line_stdout();                  // parser choice is part of the builder

p.stdout.watch(|line| log(line));    // Signal<String> per line
p.exit.watch(|(code, status)| …);
p.signal(Signal::Term);
p.write("input\n");
p.kill();

use_process_detached()               // survives the shell process
    .command(["notify-send", "hi"])
    .spawn();
```

### 10.2 Config files as reactive state

```qml
// quickshell
FileView { path, watchChanges, atomicWrites }
JsonAdapter  // JSON keys become reactive properties
```

```rust
// the JsonAdapter pattern: a config file is a struct of signals with write-back
let config = use_json_config::<BarConfig>("~/.config/riode/bar.ron");
config.height.get();                 // f32, from disk
config.set_height(48.0);             // atomic write, watcher-safe
config.reloaded.watch(|_| {});       // external edits land live
```

Typed by a `Deserialize` struct: keys outside the struct are ignored, one
error surface at the parse, and the write-back is atomic — quickshell's
`blockWrites`/`atomicWrites` flags are the default, not options.

### 10.3 Sockets and shell IPC

```qml
// quickshell
Socket { path, connected } / SocketServer { path, active, handler }
IpcHandler { target: "clock", function: toggle() }   // qs ipc call clock/toggle
```

```rust
let sock = use_socket("~/.cache/rio/daemon.sock");
sock.connected.get();
sock.send("ping");
sock.lines.watch(|line| …);

let server = use_socket_server("/run/rio/widget.sock");
server.connections.get();            // per-connection Socket, same API as the client

// inter-instance: typed targets, callable from the CLI or another shell
use_ipc_target()
    .target("volume")
    .function("up", |_delta: f32| audioctl.up(0.05))
    .function("mute", |m: bool| audioctl.set_muted(m));
```

### 10.4 Clipboard and clocks

```qml
// quickshell
Quickshell { clipboardText, screens, dataDir, cacheDir }
SystemClock { precision, hours, minutes, seconds }
```

```rust
let clip = use_clipboard();
clip.text.set("copied");             // Wayland caveat inherited: set needs focus
clip.text.get();

let clock = use_clock(Precision::Second);
clock.time.get();                    // NaiveTime — a clock face is a map from it
let dirs = use_paths();              // data()/state()/cache(), XDG per shell id
```

---

## 11. Toolkit `compositor` (`tk-compositor`) — WM-agnostic

Backed today by ext-workspace-v1; the provider trait lets our compositor
plug in without touching these hooks.

### 11.1 Screens

Screens are compositor-owned state, so the hook lives here. This is
quickshell's `Quickshell.screens` + `ShellScreen` + `Variants` pattern made
ordinary — per-screen UI is a `<for>`, and `<surface screen={s}>` (§12.4)
names its target.

```qml
// quickshell
Quickshell { screens: list<ShellScreen> }   // + screensChanged()
ShellScreen { name, model, serialNumber, x, y, width, height,
              devicePixelRatio, orientation }
Variants { model: Quickshell.screens }      // one delegate per monitor
```

```rust
let screens = use_screens();
screens.all.get();                          // Vec<Screen>, live
screens.primary.get();                      // Signal<Option<Screen>>
screens.added.watch(|s| …); screens.removed.watch(|s| …);   // hotplug

let s = screens.all.get()[0];
s.name.get();                               // "DP-1"
s.geometry.get(); s.scale.get(); s.serial.get(); s.model.get();

// the per-monitor bar — quickshell's Variants, spelled as the <for> we have:
<for each={screens.all.get()} key={|s| s.name.clone()}>
    <surface screen={s} layer="top" namespace="rio-bar">
        <bar screen={s} />
    </surface>
</for>
```

Hotplug is engine reconciliation: a monitor leaving drops the `<for>` subtree,
no dangling-handle story of its own.

### 11.2 Windowsets

```qml
// quickshell
WindowManager { windowsets, windowsetProjections, screenProjection(screen) }
Windowset { name, active, urgent, coordinates,
            canActivate/canDeactivate/canRemove }
ws.activate(); ws.deactivate(); ws.remove(); ws.setProjection(p)
```

```rust
let wm = use_workspaces();           // provider-agnostic

wm.sets.get();                       // Vec<Windowset>, live
wm.projections.get();                // Vec<Projection> — sets of screens
wm.projection_for(screen);           // ScreenProjection aggregate

let ws = wm.active_set(screen);
ws.name.get(); ws.urgent.get();
ws.activate(); ws.deactivate();
// capability flags gate the UI, the way MPRIS can* does:
<if {*ws.can_remove.get()}><btn "close workspace" on:click={|_| ws.remove()} /></if>
```

---

## 12. Toolkit `wayland` (`tk-wayland`) — generic protocols only

Each hook corresponds to one protocol; `available` reports protocol presence.

### 12.1 Toplevels (the taskbar)

```qml
// quickshell
ToplevelManager { toplevels, activeToplevel }
t.appId; t.title; t.activated; t.maximized; t.minimized; t.fullscreen
t.activate(); t.close(); t.setRectangle(window, rect)
```

```rust
let wins = use_toplevels();

wins.all.get();                      // Vec<Toplevel>, live
wins.active.get();                   // Signal<Option<Toplevel>>

let t = wins.all.get()[0];
t.app_id.get(); t.title.get(); t.toplevel_state.get();
t.activate(); t.close();
t.set_maximized(true); t.set_minimized(true); t.set_fullscreen(true);

// a taskbar entry is one component over these signals
<for each={wins.all.get()} key={|t| t.id}>
    <task_button title={t.title} focused={t.activated} on:click={|_| t.activate()} />
</for>
```

### 12.2 Idle

```qml
// quickshell
IdleMonitor { timeout, respectInhibitors, isIdle }
IdleInhibitor { enabled, window }
```

```rust
let idle = use_idle(120.0);          // seconds
idle.is_idle.get();
idle.inhibit(Inhibit::while_playing(media.player));  // inhibitor as a value

// the lock screen is the inhibitor's consumer:
let idle2 = use_idle(300.0);
idle2.is_idle.watch(|i| if *i { lock.show() });
```

### 12.3 Session lock

```qml
// quickshell
WlSessionLock { locked, secure, surface: Component }
WlSessionLockSurface { screen, width, height }
```

```rust
let lock = use_session_lock();
lock.locked.set(true);               // atomic across screens
lock.secure.get();                   // true once the compositor confirms
// the surface content is ordinary views — one per screen:
<for each={use_screens().all.get()}>
    <lock_screen screen={s} />       // the lock toolkits owns the window kind
</for>
```

### 12.4 Layer surface (bars, docks) — placement is implicit

```qml
// quickshell — manual because QML has no layout: every number is hand-written
PanelWindow {
    anchors { top: true; left: true; right: true }
    exclusiveZone: 48          // or exclusionMode: Auto to derive it
    WlrLayershell { layer: WlrLayer.Top; namespace: "quickshell" }
}
```

```rust
// Riode — the bar is laid out like any element; the surface follows it
let bar = view! {
    <surface layer="top" namespace="rio-bar">
        <g fill h={48.0} surface={bar_fill}> … </g>
    </surface>
};
```

**The decision: the hook carries intent, layout carries geometry.** A
`<surface>` is placed by Riode's layout engine exactly like any element —
the bar docks top because it is the first child in a column, its width is
`fill` because its parent says so. The toolkit reads the computed rect and
edge and lowers it to the protocol: edge → anchors, rect → size+margins,
size → exclusive zone. No anchor/edge/margin spelling exists on purpose;
hand-writing geometry that layout already computed would be a second source
of truth, and it would drift.

What stays explicit — because it is intent, not geometry:

```rust
<surface layer="top"                 // stacking intent (top vs overlay for OSDs)
         namespace="rio-bar"         // identity for external tools
         reserve="auto"              // default: exclusive zone = laid-out extent
         reserve="0"                 // opt out: float over other surfaces
         keyboard_focus="none">      // none | exclusive | on-demand
    …
</surface>
```

`reserve="auto"` is quickshell's `ExclusionMode.Auto` as the default: the
compositor reserves exactly the laid-out extent, so a 48px bar never needs
the number 48 written twice. Panels on a side edge, docks, and
full-screen-under-windows (`layer="background"`) are the same surface with a
different layout position — not a different API.

Popup windows inherit the same rule: they are placed by their anchor element's
layout rect (the PopupAnchor state machine runs inside the toolkit), never by
hand coordinates. A `<surface>` without a `screen` prop lands on the primary
screen; with one (§11.1) it follows that screen, hotplug included.

### 12.5 Screencopy

```qml
// quickshell
ScreencopyView { captureSource, live, paintCursor, sourceSize }
captureFrame(); stopped()
```

```rust
let cap = use_screen_capture(screen);
cap.frame.get();                     // Signal<Frame> — a material input, engine-side
cap.size.get();
cap.stopped.watch(|_| retry.schedule());

let shot = cap.capture_frame();      // single frame; cap.live(true) for streaming
```

### 12.6 Fractional scaling

Quickshell gets this for free from Qt; as a toolkit we own it.

| Hook | Backing | Notes |
|---|---|---|
| `fractional_scale` | wp_fractional_scale_v1 + wp_viewporter | per-surface scale factor events + logical-surface sizing; the layout engine consumes it, not user code — a hook only in the sense that the toolkit must wire it for every surface it creates |

### 12.7 Data device (drag and drop)

| Hook | Backing | Notes |
|---|---|---|
| `data_device` | wl_data_device_manager (core Wayland) | drag source/target registration for surfaces: file URI drops onto dock icons, drag-out; the spring-loaded launch timing is the caller's |

---

## 13. Toolkit `dbus` (`tk-dbus`) — the escape hatch and the shared menu model

```qml
// quickshell
DBusPropertyGroup  // org.freedesktop.DBus.Properties as bindable props
DBusObjectManager  // GetManagedObjects tracking
QsMenuEntry / QsMenuOpener / QsMenuAnchor  // shared menu model over DBusMenu
```

```rust
// unmodeled services in user shells, without writing a toolkit:
let props = use_dbus_properties("org.freedesktop.UPower", "/org/freedesktop/UPower")
    .interface("org.freedesktop.UPower");
props.get::<f64>("Percentage");      // Signal<f64>, change-notified

let objs = use_dbus_object_manager("org.bluez");
objs.objects.get();                  // the ObjectManager pattern, generic

// the shared menu model every menu source funnels into (tray, app menus):
let menu = use_menu_tree(tray_item.menu());
menu.children.get();                 // Vec<MenuEntry>
entry.text.get(); entry.checked.get(); entry.separator;
entry.invoke();
```

The menu model is the same shape as quickshell's `QsMenuEntry` tree —
one representation, many providers (SNI, app menus, our own menus).

---

## 14. Toolkit `display` (`tk-display`) — brightness & output color

Not in quickshell at all; fresh implementation. Two backends behind one hook:
internal panels (`/sys/class/backlight`) and external monitors (DDC/CI over
I²C, gated separately as `display-backend-ddc`).

| Hook | Backing | Notes |
|---|---|---|
| `backlights` | `/sys/class/backlight` (+ udev events) | per-device brightness/`max_brightness`, `set_brightness` with a target-change animation surface |
| `backlights_external` (`display-backend-ddc`) | DDC/CI over I²C (`ddc-i2c`) | same hook shape for external monitors; slow round-trips, so commands are async with in-flight tracking |
| `night_light` | wlr-gamma-control-v1 (wayland, listed here because the *intent* is display) | temperature curve by time of day; requires the gamma protocol from the compositor — research gate if our compositor opts out |

```rust
let bl = use_backlights();
bl.devices.get();                       // Vec<Backlight>, live via udev
let panel = bl.internal();
panel.level.get();                      // 0.0..1.0, normalized
panel.set_level(0.4);                   // async; `panel.settling.get()` while in flight
```

## 15. Toolkit `xdg` (`tk-xdg`) — freedesktop integration

The freedesktop specs a shell is expected to honor, beyond DBus services.

| Hook | Quickshell source | Backing | Notes |
|---|---|---|---|
| `appearance` | — (absent from quickshell) | xdg-desktop-portal `org.freedesktop.appearance` | `color_scheme` (Light/Dark/PreferNoPreference) + accent; live change events — every shell widget's dark-mode source |
| `trash` | — (absent from quickshell) | freedesktop Trash spec | `use_trash()`: contents, `trash(path)`, `restore(entry)`, `empty()`, per-volume; the dock's Trash |
| `portal_settings` | — (absent from quickshell) | xdg-desktop-portal Settings | generic `read(namespace, key)` escape hatch alongside appearance |
| `portals` (availability) | — | xdg-desktop-portal | presence check; `tk-xdg` degrades to hardcoded light when absent |

## 16. Toolkit `system` (`tk-system`) — logind & session

| Hook | Quickshell source | Backing | Notes |
|---|---|---|---|
| `session` | — (absent from quickshell) | org.freedesktop.login1 | `lock()`/`unlock()` events, `active` state, session switch |
| `power_actions` | — (absent from quickshell) | logind | `suspend()`, `reboot()`, `power_off()` — the session power actions |
| `sleep_inhibitor` | — (quickshell's idle inhibit is screen-only) | logind inhibitor locks | the keep-awake toggle: delay sleep while held; distinct from `wayland.idle_inhibit`, which stops screen idle only |
| `screensaver_inhibit` | — | org.freedesktop.ScreenSaver (portal) | inhibit for media playback sessions, cooperating with third-party locks |

```rust
let sys = use_system();
sys.power_off();                        // confirmation is the UI's job, not the hook's
let coffee = sys.inhibit_sleep("playing media");
coffee.release();

sys.locked.watch(|locked| if *locked { shell.lock_ui() });
```

## 17. Toolkit `monitor` (`tk-monitor`) — system statistics

Not in quickshell (waybar/i3status-rust territory). Pure /proc + sysfs reads on
a refresh policy — no daemon, no DBus.

| Hook | Backing | Notes |
|---|---|---|
| `cpu` | `/proc/stat` | utilization per core + total, frequency; refresh-policy driven |
| `memory` | `/proc/meminfo` | used/total/swap |
| `disks` | sysfs + statvfs | per-mount usage, IO rates |
| `temps` | hwmon sysfs | per-sensor temperatures, labeled |
| `net_throughput` | `/proc/net/dev` or the network toolkit's devices | rx/tx rates — reads `tk-network` device identity, own polling |

Refresh policy is a hook parameter (`use_cpu(Poll::every(2.0)))`), and an
unread hook costs nothing — the same observation-driven rule `use_peaks` and
`.animated(t)` follow.

---

## Actual usage — what a shell looks like over these hooks

Examples follow `motion-desired.md` conventions: literals take no braces,
values with a grammar are strings, Rust constructors where no DSL spelling
exists yet, `{..props}` spreads typed props (§6 of motion-desired), and
`.animated(t)` / `.watch()` are the motion doc's proposed signal extensions.

### A screen bar, per monitor, over workspaces

```rust
// one bar per monitor — quickshell's Variants, spelled with the <for> we have
let screens = use_screens();
let ws = use_workspaces();

<for each={screens.all.get()} key={|s| s.name.clone()}>
    <surface screen={s} layer="top" namespace="rio-bar">
        <g fill h={48.0} surface={bar_fill} padding={Padding::x(12.0)}>
            // left: workspaces — the model is live, commands are plain calls
            <for each={ws.sets.get()} key={|w| w.id.clone()}>
                <text
                    fill={ws.active_set(s).name.get().map(|a| if a == it.name.get() { 0xCBA6F7 } else { 0xA6ADC8 })}
                    on:click={|_| it.activate()}>
                    {it.name.get()}
                </text>
            </for>
            <spacer />
            // right: clock — io toolkit's clock hook, use_format! composes it
            <text>{use_format!("{h}:{mm}", use_clock(Precision::Minute))}</text>
            <tray_icon item={use_tray().items.get().first()} />
        </g>
    </surface>
</for>
```

What this example buys over quickshell: the surface is placed by layout
(§12.4 — the bar is 48px because its child says `h=48`, and the exclusive
zone follows), per-monitor spawning is the same `<for>` used anywhere, and
workspace state is signals — no QML object models to reach into.

### A volume OSD — audio state, spring, peak meter

```rust
let audio = use_audio();
let sink = audio.default_sink();
let visible = use_signal(false);
// any volume change pokes the OSD open; the spring closes it
let shown = visible.map(|v| if *v { 1.0 } else { 0.0 })
    .animated(Transition::spring(Spring::snappy()));

<if {*visible.get()}>
    <surface layer="overlay" namespace="rio-osd">
        <g col surface={osd_fill} rounded=12 padding={Padding::all(16.0)}>
            <g h={6.0} fill rounded=3>
                // fill width is the animated volume; height of the tick is the peak
                <g w={sink.volume.get().map(|v| v * 240.0).animated(Transition::ease(0.15, Ease::out()))} />
            </g>
            <g h={4.0}>
                <for each={use_peaks(sink).channels}>
                    <g w={peaks.level(chan).map(|p| p * 240.0)} fill={peak_fill} />
                </for>
            </g>
        </g>
        // a scroll anywhere on the bar is one command:
        // sink.set_volume((sink.volume.get() + delta).clamp(0.0, 1.0))
    </surface>
</if>
```

Note what does not exist in this example: no tracker, no binding ceremony, no
manual signal wiring to the compositor. `sink.volume` is a signal; the engine
repaints the fill when PipeWire moves it or when we write it.

### A wifi picker — list model, failure surfacing

```rust
let wifi = use_wifi();
let selected = use_signal::<Option<Network>>(None);

<for each={wifi.networks.get()} key={|n| n.name.clone()}>
    <g on:click={|_| { selected.set(Some(it)); wifi.connect_psk(it, ask_secret()) }}>
        <text>{it.name.get()}</text>
        <signal_meter value={it.strength} />
        <if {*it.connected.get()}><text>"✓"</text></if>
    </g>
</for>

// failure is a signal on the hook, read next to the list — no try/catch path:
<if let Some={e} wifi.last_failure.get()>
    <text fill={0xF38BA8}>{e.to_string()}</text>
</if>
```

### A launcher — desktop entries, process, keyboard

```rust
let apps = use_desktop_entries();
let query = use_signal(String::new());
let results = use_computed([apps.all, query], |apps, q| apps.filter_matches(q));

<surface layer="overlay" keyboard_focus="exclusive" namespace="rio-launcher">
    <input text={query} placeholder="run…" />
    <for each={results.get()} index={i}>
        <row selected={i == cursor.get()}
             on:click={|_| it.launch()}>
            <img src={use_icon_theme().path(it.icon.get())} />
            <text>{it.name.get()}</text>
        </row>
    </for>
</surface>
// enter launches; the process hook is what spawn-on-enter lowers to:
// use_process_detached().command(entry.command()).spawn()
```

`keyboard_focus="exclusive"` is the only compositor-facing word in the whole
launcher — and it is intent (§12.4), not geometry.

### A lock screen — session lock + PAM, two toolkits composing

```rust
let lock = use_session_lock();
let idle = use_idle(300.0);
let pam = use_pam().config("rio-lock").user(current_user());

idle.is_idle.watch(|i| if *i { lock.locked.set(true) });

<if {*lock.locked.get()}>
    // the toolkit creates one surface per screen; content is ordinary views
    <for each={use_screens().all.get()}>
        <g fill surface={wallpaper} w="fill" h="fill">
            <if {*pam.message.get().response_required}>
                <input secret on:submit={|s| pam.respond(s)} />
            </if>
        </g>
    </for>
</if>

pam.result.watch(|r| if r == PamResult::Success { lock.locked.set(false) });
```

Two toolkits compose at the signal level; neither knows the other exists.

### What this requires in the engine today (codebase findings)

The usage above is not free — the current tree is single-surface. Concretely:

1. **One viewport today.** `Cx::window_size()` reads a single `viewport_slot`
   on the reactive runtime (`riode-core/src/reactive/hooks.rs:255`), and
   `use_window_size()` is the only geometry source. A `<surface>` per screen
   needs the viewport to become per-surface state: a slot keyed by surface id,
   with `use_window_size()` resolving against the *enclosing* surface's scope
   (HookScope already carries the identity machinery for this —
   `ScopeIdentity`/keyed slots at `hooks.rs:45`).
2. **One Scene, one `SurfaceRequest` per frame.** `Backend::present` takes a
   single `SurfaceRequest {background, width, height}` and one compiled
   `Scene` (`riode-core/src/app/runner/backend.rs`). A `<surface>` splits the
   element tree into per-surface roots: scene compilation (Phase 3) must emit
   one `Scene` per mounted surface, and `Backend` gains a per-surface present
   (or a multi-surface present batch). Clean subtree chunk reuse survives
   unchanged — surfaces are just more cache keys.
3. **The window contract is one struct.** `HotWindowInfo {width, height,
   background}` (`riode-core/src/hot_reload/chrome.rs`) is the entire
   hot-reload window contract. `<surface>` needs the contract to carry N
   declared surfaces (layer, namespace, reserve, screen) so the platform can
   create them before the first frame — same shape, N entries.
4. **The platform boots exactly one surface.** `overlay_run` binds the first
   output (`output_state.outputs().next()`) and creates one layer surface
   selected by the `SurfacePolicy::{Fullscreen, BottomFixed}` enum
   (`riode-platform-wayland/src/runner.rs`). This becomes a surface manager:
   create/destroy layer surfaces as `<surface>` elements mount/unmount and as
   outputs hotplug, route per-surface configure events to the right tree, and
   replace the two-value `SurfacePolicy` enum with the lowering from §12.4 —
   intent (layer/namespace/reserve) + the laid-out rect.
5. **Placement lowering is a settle-phase side effect.** The layout engine
   already latches rects (`RectSettle`, Phase 2). The lowering is a new
   consumer of settled rects: edge → anchors, rect → margins, extent →
   exclusive zone, committed only when the settled rect actually changes. That
   is where "implicit placement" physically lives.
6. **Already real**: the platform crate already speaks ext-background-effect-v1
   and the custom `riode-item-v1` protocol, and presents through one swapchain
   per process. Multi-surface is the missing piece, not multi-protocol — the
   codebase comment says the seam was drawn exactly so a second surface story
   is cheap (`surface_target.rs`).

---

## 18. Toolkit overview (gates)

| Toolkit | Cargo gate | Backend gate | Quickshell source(s) | Backing |
|---|---|---|---|---|
| `sound` | `tk-sound` | `sound-backend-pipewire` | `src/services/pipewire` | libpipewire |
| `power` | `tk-power` | — | `src/services/upower` | UPower DBus |
| `display` | `tk-display` | `display-backend-ddc` (external monitors) | — (fresh) | sysfs backlight + DDC/CI |
| `xdg` | `tk-xdg` | — | — (fresh) | xdg-desktop-portal, trash spec |
| `system` | `tk-system` | — | — (fresh) | logind DBus |
| `monitor` | `tk-monitor` | — | — (fresh) | /proc + sysfs polling |
| power profiles | `tk-power-profiles` | — | `src/services/upower/powerprofiles` | power-profiles-daemon DBus |
| `network` | `tk-network` | `network-backend-networkmanager` | `src/network` | NetworkManager DBus |
| `bluetooth` | `tk-bluetooth` | — | `src/bluetooth` | BlueZ DBus |
| `media` | `tk-media` | — | `src/services/mpris` | MPRIS2 DBus |
| `notifications` | `tk-notifications` | — | `src/services/notifications` | we own org.freedesktop.Notifications |
| `tray` | `tk-tray` | — | `src/services/status_notifier`, `src/dbus/dbusmenu` | SNI + dbusmenu |
| `auth` | `tk-auth` | `auth-backend-pam` | `src/services/{pam,polkit,greetd}` | PAM subprocess; polkit DBus; greetd socket |
| `desktop` | `tk-desktop` | — | `src/core/desktopentry`, icons | XDG dirs, icon theme |
| `io` | `tk-io` | — | `src/io`, `src/core` | POSIX, unix sockets, clipboard |
| `compositor` | `tk-compositor` | `compositor-backend-ext-workspace` (today), ours (tomorrow) | `src/windowmanager` | ext-workspace-v1 / provider trait |
| `wayland` | `tk-wayland` | one gate per protocol | `src/wayland` (generic modules) | the named Wayland protocol |
| `dbus` | `tk-dbus` | — | `src/dbus` | org.freedesktop.DBus.* |
| `display` | `tk-display` | `display-backend-ddc` (external monitors) | — (fresh) | sysfs backlight + DDC/CI; gamma for night light |
| `xdg` | `tk-xdg` | — | — (fresh) | xdg-desktop-portal (appearance), Trash spec |
| `system` | `tk-system` | — | — (fresh) | org.freedesktop.login1 |
| `monitor` | `tk-monitor` | — | — (fresh) | /proc + sysfs polling |

`compositor` and `wayland` are kept apart even though both speak Wayland:
`wayland` is per-protocol plumbing any shell needs, `compositor` is the
workspace/windowset abstraction whose backend *is* our compositor.

---

## 19. Research gate — compositor-specific actions (reference only)

We are building the compositor; nothing below becomes a hook until the
compositor decision lands. These are the compositor-level actions found in
quickshell, grouped by what they demand from *our* compositor.

### Already routed through generic hooks (§11–12)

| Compositor-level action | Protocol | Riode hook |
|---|---|---|
| Layer windows (bars/docks), exclusive zones, keyboard interactivity | zwlr_layer_shell_v1 | `<surface>` (§12.4) |
| Secure session lock, all screens | ext_session_lock_v1 | `use_session_lock` (§12.3) |
| Window list, activate/close/state requests, animation rectangles | zwlr_foreign_toplevel_management_v1 | `use_toplevels` (§12.1) |
| Workspace sets, activate/deactivate/remove/projection | ext-workspace-v1 | `use_workspaces` (§11) |
| Monitor frame capture | wlr-screencopy / ext-image-copy-capture | `use_screen_capture` (§12.5) |
| Window frame capture | ext-image-copy-capture (toplevel source) | future `use_window_capture` |
| Idle notify / inhibit | ext_idle_notify_v1, idle_inhibit_v1 | `use_idle` (§12.2) |
| Compositor shortcut grabbing per window | keyboard-shortcuts-inhibit-v1 | future `use_shortcut_inhibit` |
| Background blur regions | ext-background-effect-v1 | future `use_background_effect` |
| Popup positioning | xdg_popup semantics | engine-side positioning |
| Focus activation tokens | xdg-activation-v1 | future `use_activation` |

### Tied to a specific compositor — reference behavior, no protocol yet

| Compositor-level action | Quickshell source | What it would need from our compositor |
|---|---|---|
| Full state control: monitors, workspaces, toplevels, dispatch, raw events | `src/wayland/hyprland/ipc` | our own dispatch/event surface (the socket1/socket2 pair is the richest reference) |
| Correlating foreign toplevels with compositor-internal handles | hyprland-toplevel-mapping-v1 | a handle-mapping mechanism if we expose foreign toplevels |
| Click-outside focus grab for popups | hyprland_focus_grab_v1 | a generic focus-grab protocol |
| Shell-registered global keybinds (no portal) | hyprland_global_shortcuts_v1 | a global-shortcut protocol; quickshell bypasses xdg-desktop-portal on purpose |
| Per-surface opacity multiplier + visible-region render hint | hyprland-surface-v1 | a generic surface-effects protocol |
| Window (toplevel) frame export | hyprland-toplevel-export-v1 | covered if we do ext-image-copy-capture with toplevel sources |
| i3/Sway IPC dispatch + arbitrary event subscriptions | `src/x11/i3/ipc` | n/a — listed only as the minimal-subscription reference |

### Compositor decisions gating §19 → hooks

1. Session lock: adopt ext-session-lock-v1 as-is.
2. Screencopy: ext-image-copy-capture-v1 route (window capture falls out for free).
3. Workspace model: ext-workspace-v1, custom, or both.
4. Surface effects: accept ext-background-effect-v1; design opacity/visible-mask generically.
5. Global shortcuts and focus grabs: protocol design needed (Hyprland's types are the reference behavior set).
6. The dispatch/event surface: our compositor's equivalent of Hyprland's socket pair.

---

## 20. Conventions the toolkits share (process-side)

- **Tracing is part of a hook, not an afterthought.** Every call that touches
  an external system (DBus, sockets, PipeWire, the Wayland socket) is
  `#[instrument(skip_all, fields(…))]` per the workspace coding style; hot
  per-frame paths (peak meters, clock ticks) are never instrumented.
- **No hook spawns threads the engine doesn't know about.** Backend event
  loops park on their source (DBus dispatch, `poll` on sockets); wakeups land
  on the engine's reactive scheduler so signal writes are always engine-side.
- **Errors are values on the hook, not panics or logs.** A failed DBus call
  surfaces as `last_error: Signal<Option<Error>>` (the pattern
  `wifi.last_failure` and `pam.failed` already follow) plus a `Result`
  where the caller awaits.
- **Exit/lifecycle is one hook.** quickshell's `lastWindowClosed`,
  `reloadCompleted`/`reloadFailed` and crash handler are process concerns:
  `use_lifecycle()` exposes `quit()`, `quitting`, and reload events; the
  crash reporter stays outside the toolkits (engine/debug layer).
- **Every toolkit's README states its daemon and its degradation table** —
  the "requires upower; without it, empty batteries and `available=false`"
  line each hook inherits from §0.

---

## Dropped from quickshell, on purpose

- `Quickshell.Widgets` — pure QML widgets; Riode renders its own.
- Quickshell's window types (`PanelWindow`, `PopupWindow`, `FloatingWindow`) —
  engine surfaces, not hooks; their *protocol* sides live in `tk-wayland`.
- Reload machinery, `ShellRoot`/`QuickshellSettings`, reload popup — Riode has
  its own reload story.
- Hyprland/i3 IPC toolkits as first-class hooks — compositor-specific,
  research-gated (§19).
- Deprecated aliases (`configDir`, `shellRoot`, `I3Workspace.num`,
  `PopupWindow.relativeX/Y`) and `PwObjectTracker`/`PwNodeLinkTracker` as
  user-facing ceremony (absorbed by the hooks that name objects).
