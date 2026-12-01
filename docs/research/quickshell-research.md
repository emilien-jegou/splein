# Quickshell Feature Research — for a Standalone System-Integration Hook Library

Goal of this document: an exhaustive inventory of everything quickshell exposes to
QML, so we can design a **tooling library of system-integration hooks that is not
tied to the Riode engine**. Each entry lists the exposed surface, the backing
mechanism (DBus daemon, Wayland protocol, kernel interface, unix socket…), and the
external requirement — the latter two are what a hook library must own.

Source: `https://git.outfoxxed.me/quickshell/quickshell` (cloned to `/tmp/quickshell`
during research). Documentation lives in per-module `module.md` files plus
QML-annotated headers (`QML_NAMED_ELEMENT`, `QML_SINGLETON`, `QML_ATTACHED`,
`Q_PROPERTY`, `Q_INVOKABLE`).

## Module inventory (the QML module surface)

| QML module | Source | Backing |
|---|---|---|
| `Quickshell` | `src/core` (+ `src/window`) | Qt platform APIs, no daemon |
| `Quickshell.Io` | `src/io` | POSIX / QLocalSocket |
| `Quickshell.Wayland` | `src/wayland` | Wayland protocols (per type) |
| `Quickshell.Hyprland` | `src/wayland/hyprland` | Hyprland IPC sockets + protocols |
| `Quickshell.I3` | `src/x11/i3` | i3/Sway IPC unix socket |
| `Quickshell.WindowManager` | `src/windowmanager` | ext-workspace-v1 |
| `Quickshell.Services.UPower` | `src/services/upower` | UPower + power-profiles-daemon DBus |
| `Quickshell.Services.Pipewire` | `src/services/pipewire` | native libpipewire |
| `Quickshell.Services.Mpris` | `src/services/mpris` | MPRIS2 DBus |
| `Quickshell.Services.Notifications` | `src/services/notifications` | implements org.freedesktop.Notifications |
| `Quickshell.Services.SystemTray` | `src/services/status_notifier` | KDE StatusNotifierItem/Watcher DBus |
| `Quickshell.Services.Pam` | `src/services/pam` | PAM (forked subprocess conversation) |
| `Quickshell.Services.Polkit` | `src/services/polkit` | polkit Authority DBus + PAM |
| `Quickshell.Services.Greetd` | `src/services/greetd` | greetd unix socket (`GREETD_SOCK`) |
| `Quickshell.Bluetooth` | `src/bluetooth` | BlueZ DBus |
| `Quickshell.Networking` | `src/network` | NetworkManager DBus (pluggable backend) |
| `Quickshell.DBusMenu` | `src/dbus/dbusmenu` | com.canonical.dbusmenu |
| `Quickshell.Widgets` | `src/widgets` | pure QML/Qt Quick (not system integration) |

Not exposed to QML (internal): `src/crash` (CrashHandler/CrashReporterGui),
`src/debug` (qs lint), `src/launch` (CLI), `src/dbus` property plumbing,
`src/ui` (reload popup).

---

## 1. System services (the "quickshell builtin integrations")

### 1.1 `Quickshell.Services.UPower` — battery & power

Backing: UPower D-Bus (`org.freedesktop.UPower`). Requires the UPower daemon.
PowerProfiles additionally require **power-profiles-daemon**.

**`UPower`** — singleton
- `displayDevice: UPowerDevice` (aggregate system device; not in `devices`)
- `devices: ObjectModel<UPowerDevice>` (all connected devices)
- `onBattery: bool` + `onBatteryChanged()`

**`UPowerDevice`** — uncreatable type (one per UPower device object)
- `type` (`UPowerDeviceType`), `powerSupply: bool`
- `energy`, `energyCapacity`, `changeRate`, `timeToEmpty`, `timeToFull`
- `percentage`, `isPresent`, `state` (`UPowerDeviceState`)
- `healthPercentage`, `healthSupported`, `iconName`, `isLaptopBattery`
- `nativePath`, `model`, `ready` (initial DBus `GetAll` finished)
- One `*Changed()` signal per property.

**`PowerProfiles`** — singleton (power-profiles-daemon)
- `profile: PowerProfile` (writable; `Performance` only when `hasPerformanceProfile`)
- `hasPerformanceProfile: bool`, `degradationReason` (`PerformanceDegradationReason`: None/LapDetected/HighTemperature)
- `holds: list<PowerProfileHold>` (value type: `profile`, `applicationId`, `reason`)

**Enum holders** (singletons with `toString()`):
- `UPowerDeviceState`: Unknown, Charging, Discharging, Empty, FullyCharged, PendingCharge, PendingDischarge
- `UPowerDeviceType`: Unknown, LinePower, Battery, UPS, Monitor, Mouse, Keyboard, Pda, Phone, MediaPlayer, Tablet, Computer…
- `PowerProfile`: PowerSaver=0, Balanced=1, Performance=2

### 1.2 `Quickshell.Services.Pipewire` — audio graph (volume)

Backing: native **libpipewire** connection (registry watching objects; no DBus).
Requires a running PipeWire server. Objects must be *bound* via a tracker before
their full property set is valid.

**`Pipewire`** — singleton
- `nodes: ObjectModel<PwNode>`, `links: ObjectModel<PwLink>`, `linkGroups: ObjectModel<PwLinkGroup>`
- `defaultAudioSink`, `defaultAudioSource` (read-only actual defaults)
- `preferredDefaultAudioSink`, `preferredDefaultAudioSource` (writable hints, persisted via PipeWire metadata)
- `ready: bool` (initial registry sync complete)

**`PwNode`** — uncreatable
- `id: uint`, `name`, `description`, `nickname`, `isSink: bool`, `isStream: bool`
- `type: PwNodeType` flags, `properties: map` (needs binding), `audio: PwNodeAudio`, `ready: bool`

**`PwNodeAudio`** — uncreatable (via `PwNode.audio`, non-null iff audio node)
- `muted` (rw), `volume` (average, rw), `channels: list<PwAudioChannel>`, `volumes` per-channel (rw)
- Invalid unless bound by a tracker.

**`PwObjectTracker`** — type: `objects: list<Object>` (writable); binds objects so their
properties become usable. Signals `objectsChanged`.

**`PwNodeLinkTracker`** — type: `node: PwNode`, `linkGroups: list<PwLinkGroup>` (non-monitor links).

**`PwLink`** — one link per channel: `id`, `source`, `target`, `state` (`PwLinkState`: Error, Unlinked, Init, Negotiating, Allocating, Paused).
**`PwLinkGroup`** — deduplicated source→sink pair: `source`, `target`, `state`.

**`PwNodePeakMonitor`** — type (peak metering)
- `node: PwNode` (rw), `enabled: bool` (rw)
- `peaks: QVector<float>` per channel, `peak: float` (max channel), `channels: list<PwAudioChannel>`
- Signals per property. Backing: PipeWire stream tap on the node.

**Enum holders**: `PwNodeType` flags (Untracked, Audio, Video, Stream, Source, Sink, + composites AudioSink/AudioSource/AudioDuplex/AudioOutStream/AudioInStream/VideoSource/VideoSink), `PwAudioChannel` (full SPA channel list: Mono, FrontCenter, FrontLeft, FrontRight, LFE, …), `PwLinkState`.

### 1.3 `Quickshell.Services.Mpris` — media control

Backing: MPRIS2 D-Bus (`org.mpris.MediaPlayer2.*` service-name watcher). Position is
tracked internally by a poll loop.

**`Mpris`** — singleton: `players: ObjectModel<MprisPlayer>`.

**`MprisPlayer`** — uncreatable:
- capabilities: `canControl`, `canPlay`, `canPause`, `canTogglePlaying`, `canSeek`, `canGoNext`, `canGoPrevious`, `canQuit`, `canRaise`, `canSetFullscreen`
- identity: `identity`, `desktopEntry`, `dbusName` (const), `uniqueId` (changes per track)
- track: `trackTitle`, `trackArtists`, `trackAlbum`, `trackAlbumArtist`, `trackArtUrl`, `metadata` (map), `trackChanged()`
- position/volume: `position` (w), `positionSupported`, `length`, `lengthSupported`, `volume` (w), `volumeSupported`
- playback: `playbackState` (`MprisPlaybackState`: Stopped/Playing/Paused, w), `isPlaying` (w), `loopState` (`MprisLoopState`: None/Track/Playlist, w), `loopSupported`, `rate` (w), `minRate`, `maxRate`, `shuffle` (w), `shuffleSupported`, `fullscreen` (w)
- invokables: `play()`, `pause()`, `stop()`, `togglePlaying()`, `next()`, `previous()`, `seek(offset)`, `setPosition()`, `openUri(uri)`, `raise()`, `quit()`
- `supportedUriSchemes`, `supportedMimeTypes`

### 1.4 `Quickshell.Services.Notifications` — notification daemon

Backing: quickshell **implements** `org.freedesktop.Notifications` (the shell becomes
the notification daemon; no other daemon may own the name).

**`NotificationServer`** — type:
- capability flags (set early, before clients connect): `keepOnReload`, `persistenceSupported`, `bodySupported`, `bodyMarkupSupported`, `bodyHyperlinksSupported`, `bodyImagesSupported`, `actionsSupported`, `actionIconsSupported`, `imageSupported`, `inlineReplySupported`, `extraHints: list<string>`
- `trackedNotifications: ObjectModel<Notification>`
- signal `notification(Notification*)`

**`Notification`** — uncreatable:
- `id` (const), `tracked` (w; false = ignore), `lastGeneration` (const), `expireTimeout`
- `appName`, `appIcon`, `summary`, `body`, `urgency` (`NotificationUrgency`: Low/Normal/Critical)
- `actions: list<NotificationAction>` (`identifier`, `text`, `invoke()`), `actionIcons`, `resident`, `transient`, `desktopEntry`, `image`, `hints` (map)
- inline reply: `hasInlineReply`, `inlineReplyPlaceholder`, `sendInlineReply(text)`
- invokables: `expire()`, `dismiss()`; signal `closed(NotificationCloseReason)` (Expired=1, Dismissed=2, CloseRequested=3)

### 1.5 `Quickshell.Services.SystemTray` — StatusNotifier tray

Backing: KDE **StatusNotifierItem/Watcher** protocol (org.kde.*) with DBusMenu for
menus; quickshell registers a Watcher and acts as a Host.

**`SystemTray`** — singleton: `items: ObjectModel<SystemTrayItem>`.

**`SystemTrayItem`** — uncreatable:
- `id`, `title`, `status` (Passive/Active/NeedsAttention), `category` (Hardware/SystemServices/ApplicationStatus/Communications)
- `icon` (icon handle with pixmaps), `tooltipTitle`, `tooltipDescription`
- `hasMenu`, `menu` (DBusMenu handle → `QsMenuOpener`), `onlyMenu`, `displayName`
- invokables: `activate()`, `secondaryActivate()`, `scroll(delta, horizontal)`, `display(parent, x, y)`

### 1.6 `Quickshell.Services.Pam` — authentication

Backing: real PAM conversation in a **forked subprocess** (subprocess kill on abort);
only `auth` stacks supported. Requires PAM + configured modules (pam_unix, pam_fprintd…).

**`PamContext`** — type:
- `active` (w), `config` (w), `configDirectory` (w), `user` (w)
- conversation state (readonly): `message`, `messageIsError`, `responseRequired`, `responseVisible`
- invokables: `start(): bool`, `abort()`, `respond(response)`
- signals: `completed(result: PamResult)` (Success/Failed/Error/MaxAttempts), `failed(error: PamError)`, `pamMessage()`
- `PamError`: StartFailed, AuthFailed, internal errors (distinct from user failure)

### 1.7 `Quickshell.Services.Polkit` — privilege escalation agent

Backing: `org.freedesktop.PolicyKit1.Authority` DBus + polkit-agent-1 session
interface at a configurable object path (one agent per session path); conversations
run through PAM (see 1.6).

**`PolkitAgent`** — type:
- `path` (w, unique DBus object path), `registered: bool`, `active: bool`, `flow: AuthFlow`
- signals: `authenticationRequestStarted()`, `registeredChanged()`, `activeChanged()`, `flowChanged()`

**`AuthFlow`** — uncreatable (from `PolkitAgent.flow`):
- request info (const): `message`, `iconName`, `actionId`, `cookie`, `identities: list<PolkitIdentity>`, `selectedIdentity` (w)
- conversation: `isResponseRequired`, `inputPrompt`, `responseVisible`, `supplementaryMessage`, `supplementaryIsError`
- state: `isCompleted`, `isSuccessful`, `isCancelled`, `failed`
- invokables: `submit(value)`, `cancelAuthenticationRequest()`
- signals: `authenticationSucceeded()`, `authenticationFailed()` (auto-retries with a fresh session), `authenticationRequestCancelled()`

**`PolkitIdentity`** — `id: uint`, `identity` (string), `displayName`, `isGroup` (all const).

### 1.8 `Quickshell.Services.Greetd` — login greeter

Backing: greetd unix socket from `GREETD_SOCK` (JSON line protocol). Inert when not
launched by greetd (`available: false`).

**`Greetd`** — singleton:
- `available: bool` (const), `state` (`GreetdState`: Inactive/Authenticating/ReadyToLaunch/Launching/Launched), `user: string`
- invokables: `createSession(user)`, `cancelSession()`, `respond(response)`, `launch(command[, environment[, quit]])`
- signals: `authMessage(message, isError, responseRequired, echoResponse)`, `authFailure(message)`, `readyToLaunch()`, `applicationLaunched()`, `error(error)`

### 1.9 `Quickshell.Bluetooth`

Backing: BlueZ DBus (Adapter1/Device1 via ObjectManager). Requires bluetoothd.

**`Bluetooth`** — singleton: `defaultAdapter: BluetoothAdapter` (bindable), `adapters` model, `devices` model (all adapters), `defaultAdapterChanged()`.

**`BluetoothAdapter`** — uncreatable:
- `name` (ro), `enabled` (w — power, rfkill-aware), `state` (`BluetoothAdapterState`: Disabled/Enabled/Enabling/Disabling/Blocked)
- `discoverable` (w), `discoverableTimeout` (w), `discovering` (w), `pairable` (w), `pairableTimeout` (w)
- `devices: model`, `adapterId`, `dbusPath` (const)

**`BluetoothDevice`** — uncreatable:
- `address`, `name` (w — local alias), `deviceName` (remote name), `icon`
- `state` (`BluetoothDeviceState`: Disconnected/Connected/Disconnecting/Connecting), `connected` (w), `paired`, `bonded`, `pairing`, `trusted` (w), `blocked` (w), `wakeAllowed` (w)
- `batteryAvailable`, `battery` (0–1), `adapter`, `dbusPath`
- invokables: `connect()`, `disconnect()`, `pair()`, `cancelPairing()`, `forget()`

### 1.10 `Quickshell.Networking`

Backing: pluggable backend; implemented backend is **NetworkManager** DBus
(`org.freedesktop.NetworkManager`). Requires NetworkManager running.

**`Networking`** — singleton:
- `devices: ObjectModel<NetworkDevice>`, `backend` (`NetworkBackendType`: None/NetworkManager)
- `wifiEnabled` (w), `wifiHardwareEnabled`, `canCheckInternet`, `connectivityCheckEnabled` (w)
- `connectivity` (`NetworkConnectivity`: Unknown/None/Portal/Limited/Full)
- invokables: `checkConnectivity()`
- signals: `deviceAdded(NetworkDevice)`, `deviceRemoved(NetworkDevice)`

**`NetworkDevice`** — uncreatable base:
- `type` (None/Wifi/Wired), `name` (interface), `networks: ObjectModel<Network>`, `address` (MAC)
- `connected`, `state` (`ConnectionState`: Unknown/Connecting/Connected/Disconnecting/Disconnected), `nmManaged` (w), `autoconnect` (w)
- invokables: `disconnect()`

**`WifiDevice`** — `scannerEnabled` (w), `mode` (`WifiDeviceMode`: AdHoc/Station/AccessPoint/Mesh/Unknown).
**`WiredDevice`** — `network` (single Network, when `hasLink`), `linkSpeed` (Mb/s), `hasLink`.

**`Network`** — uncreatable base:
- `name` (SSID for wifi), `device`, `nmSettings: list<NMSettings>`, `connected`, `known`, `state`, `stateChanging`
- invokables: `connect()`, `connectWithSettings(settings)`, `disconnect()`, `forget()`
- signal: `connectionFailed(ConnectionFailReason)` (Unknown, NoSecrets, WifiClientDisconnected, WifiClientFailed, WifiAuthTimeout, WifiNetworkLost)

**`WifiNetwork`** — `signalStrength` (0–1), `security` (`WifiSecurityType`: Wpa3SuiteB192/Sae/Wpa2Eap/Wpa2Psk/WpaEap/WpaPsk/StaticWep/DynamicWep/Leap/Owe/Open/Unknown), `connectPsk(psk)`.

**`NMSettings`** (one saved connection profile, `org.freedesktop.NetworkManager.Settings.Connection`):
- `id`, `uuid`
- invokables: `deleteSettings()`, `write(settings: map)`, `read(): map` (never includes secrets), `clearSecrets()`

### 1.11 `Quickshell.DBusMenu` + generic DBus plumbing

**`DBusMenuHandle`** — handle to a remote menu tree over `com.canonical.dbusmenu`;
`menu` (root `DBusMenuItem`), `updateLayout()` (force refresh when remote doesn't push `layoutUpdated`).
**`DBusMenuItem`** — `isSeparator`, `enabled`, `text`, `icon`, `buttonType`, `checkState`, `hasChildren`, `triggered()`.

Internal (not directly QML-creatable) but reusable in a library:
- `DBusObjectManager` — tracks `GetManagedObjects` for services like UPower.
- `DBusPropertyGroup` / `DBusBindableProperty` — caches `org.freedesktop.DBus.Properties` values as bindable properties. This is the generic lever most services above are built on.

---

## 2. Wayland / compositor integration

### 2.1 `Quickshell.Wayland`

**`WlrLayershell`** (also attached on `PanelWindow`) — zwlr_layer_shell_v1:
- `layer` (`WlrLayer`: Background=0/Bottom/Top/Overlay), `namespace` (default `"quickshell"`, immutable after windowConnected), `keyboardFocus` (`WlrKeyboardFocus`: None/Exclusive/OnDemand)

**`WlSessionLock`** / **`WlSessionLockSurface`** — ext_session_lock_v1:
- lock: `locked` (w; only one lock may be locked), `secure` (ro), `surface` (component)
- surface: `screen`, `width/height`, `color`, `contentItem`
- Behavior: atomic multi-screen realize; killing the client leaves the session securely locked by design.

**`ToplevelManager`** (singleton) / **`Toplevel`** — zwlr_foreign_toplevel_management_unstable_v1:
- manager: `toplevels: ObjectModel<Toplevel>`, `activeToplevel`
- toplevel: `appId`, `title`, `parent`, `activated`, `screens`, `maximized`, `minimized`, `fullscreen` (writable requests)
- invokables: `activate()`, `close()`, `fullscreenOn(screen)`, `setRectangle(window, rect)`, `unsetRectangle()`; signal `closed`

**`ScreencopyView`** — live monitor/window capture:
- `captureSource` (ShellScreen or Wayland Toplevel), `paintCursor`, `live`, `hasContent`, `sourceSize`, `constraintSize`
- invokable `captureFrame()`; signal `stopped`
- backends: wlr-screencopy-unstable-v1, or ext-image-copy-capture-v1 + ext-capture-source-v1 (monitor); hyprland-toplevel-export-v1 (window, Hyprland only). Buffers: wl_shm + DMA-BUF/EGL.

**Idle / input:**
- `IdleInhibitor` (`enabled`, `window`) — idle_inhibit_unstable_v1
- `IdleMonitor` (`enabled`, `timeout` seconds, `respectInhibitors`, `isIdle`) — ext_idle_notify_v1
- `ShortcutInhibitor` (`enabled`, `window`, `active`, `cancelled`) — keyboard_shortcuts_inhibit_unstable_v1

**`BackgroundEffect`** (attached) — ext-background-effect-v1: `blurRegion: Region` behind a window.

Other Wayland facilities (internal, reusable): xdg-activation tokens, wl_output↔QScreen
tracking, xdg-popup positioner for `PopupWindow`, DMA-BUF buffer management.

### 2.2 `Quickshell.Hyprland`

**`Hyprland`** — singleton (Hyprland IPC unix sockets + hyprland-toplevel-mapping-v1):
- `usingLua`, `requestSocketPath`, `eventSocketPath` (const)
- `focusedMonitor`, `focusedWorkspace`, `activeToplevel`
- `monitors`, `workspaces`, `toplevels: ObjectModel<…>`
- invokables: `dispatch(request)`, `monitorFor(screen)`, `refreshMonitors()`, `refreshWorkspaces()`, `refreshToplevels()`
- signal `rawEvent(HyprlandEvent*)` (`name`, `data`, `parse(argumentCount)`), `connected`

**`HyprlandMonitor`** — `id`, `name`, `description`, `x/y/width/height`, `scale`, `activeWorkspace`, `focused`, `lastIpcObject`.
**`HyprlandWorkspace`** — `address`, `id`, `name`, `active`, `focused`, `urgent`, `hasFullscreen`, `monitor`, `toplevels`, `lastIpcObject`; `activate()`.
**`HyprlandToplevel`** (also attached on Wayland `Toplevel`) — `address`, `handle`, `wayland`, `title`, `activated`, `urgent`, `workspace`, `monitor`, `lastIpcObject`.

**`HyprlandFocusGrab`** — hyprland_focus_grab_v1: `active`, `windows: list<QObject>`; signal `cleared` (click-outside dismissal for popups).
**`GlobalShortcut`** — hyprland_global_shortcuts_v1: `appid` (default `quickshell`), `name`, `description`, `pressed`; signals `pressed()`/`released()`. Binds via `bind = <mods>, <key>, global, <appid>:<name>`; bypasses xdg-desktop-portal.
**`HyprlandWindow`** (attached) — hyprland-surface-v1 (Hyprland ≥ 0.47): `opacity` (0..1), `visibleMask` (region hint). Static `available()`.

### 2.3 `Quickshell.I3` (i3 and Sway)

**`I3`** — singleton (i3 IPC protocol over unix socket, `MAGIC "i3-ipc"` framing):
- `socketPath` (const), `focusedWorkspace`, `focusedMonitor`, `monitors`, `workspaces: ObjectModel<…>`
- invokables: `dispatch(request)`, `refreshMonitors()`, `refreshWorkspaces()`, `findWorkspaceByName()`, `findMonitorByName()`, `monitorFor(screen)`
- signal `rawEvent(I3Event*)` (`type`, `data` JSON), `connected`

**`I3Workspace`** — `id`, `name`, `number`, `urgent`, `active`, `focused`, `monitor`, `lastIpcObject`; `activate()`.
**`I3Monitor`** — `id`, `name`, `power`, `activeWorkspace`, `x/y/width/height`, `scale`, `focused`, `lastIpcObject`.
**`I3IpcListener`** — subscribe to arbitrary events: `subscriptions: list<string>`, signal `ipcEvent(I3IpcEvent*)`.

### 2.4 `Quickshell.WindowManager` (WM-agnostic)

Backing: currently only **ext-workspace-v1**; provider registration exists for future backends.

- **`WindowManager`** (singleton): `windowsets`, `windowsetProjections`, `screenProjection(screen)`.
- **`Windowset`**: `id` (persistent), `name`, `coordinates` (N-dim), `active`, `projection`, `shouldDisplay`, `urgent`, capability flags (`canActivate/canDeactivate/canRemove/canSetProjection`) + gated invokables `activate()`, `deactivate()`, `remove()`, `setProjection(projection)`. Generic supertype of "workspace" and "tag".
- **`WindowsetProjection`** / **`ScreenProjection`**: sets of screens occupied by windowsets.

---

## 3. Core runtime & IO (engine-adjacent but useful to a hook library)

### 3.1 `Quickshell` singleton (core)
- `processId`, `instanceId`, `shellId`, `appId`, `launchTime`
- `screens: list<ShellScreen>` (+ `screensChanged()`); **`ShellScreen`**: `name`, `model`, `serialNumber`, geometry, `physicalPixelDensity`, `logicalPixelDensity`, `devicePixelRatio`, `orientation`, `primaryOrientation`
- `workingDirectory` (w), `watchFiles` (w), `clipboardText` (rw; Wayland: empty unless a quickshell window is focused)
- `dataDir`/`stateDir`/`cacheDir` + `dataPath()/statePath()/cachePath()/shellPath()`
- invokables: `reload(hard)`, `env(name)`, `execDetached(cmd|context)`, `iconPath(icon[, check|fallback])`, `hasThemeIcon(name)`, `hasVersion()`, `hasQtVersion()`, `inhibitReloadPopup()`
- signals: `lastWindowClosed()`, `reloadCompleted()`, `reloadFailed(error)`

### 3.2 `Quickshell.Io`
- **`Process`**: `running`, `command` (argv, no shell), `workingDirectory`, `environment` (map), `clearEnvironment`, `stdinEnabled`, `stdout`/`stderr` parser slots, `processId`; `started()`, `exited(exitCode, exitStatus)`; `exec()`, `signal(sig)`, `write(data)`, `startDetached()`
- **`Socket`** / **`SocketServer`**: unix stream client/listener (`path`, `connected`, `active`, per-connection `handler` component)
- **`FileView`**: `path`, `preload`, `blockLoading`, `blockWrites`, `atomicWrites`, `watchChanges`, `printErrors`; async `loaded()`/`loadFailed(FileViewError)`; `text()`, `data()`, `reload()`, `writeAdapter()`; pluggable adapters
- **`JsonAdapter`**: exposes JSON file keys as reactive properties, writes back through the FileView
- **`SplitParser`** (`splitMarker`, default `\n`, `read(QString)`) / **`StdioCollector`** (`text`, `data`, `waitForEnd`)
- **`IpcHandler`**: registers typed IPC targets callable from other instances via `<runtime>/ipc.sock` and the `qs ipc` CLI (call/prop/wait/listen)

### 3.3 Desktop & utility types in core
- **`DesktopEntry`**: parsed freedesktop entries — `id`, `name`, `genericName`, `startupClass`, `noDisplay`, `comment`, `icon`, `execString`, `command`, `workingDirectory`, `runInTerminal`, `categories`, `keywords`, `actions`; `execute()`. Backed by XDG data dirs (there is a DesktopEntries aggregation in the shell runtime).
- **`SystemClock`** (`enabled`, `precision`, `date`, `hours`, `minutes`, `seconds`), **`ElapsedTimer`** (`elapsed()`/`restart()` in s/ms/ns)
- **`EasingCurve`** (`valueAt(x)`, `interpolate(x, a, b)`), **`TransformWatcher`** (map between item spaces), **`BoundComponent`**, **`ColorQuantizer`** (palette from image), **`LazyLoader`** (async incubation), **`ObjectModel<T>`** / **`ScriptModel`** (diffing list models), **`PersistentProperties`**, **`Retainable`** attached (delayed destruction), **`box`/`margins`/`Edges`** value types

### 3.4 Menus & popups (core)
- **`QsMenuEntry`** (uncreatable handle): `isSeparator`, `enabled`, `text`, `icon`, `buttonType` (None/CheckBox/RadioButton), `checkState`, `hasChildren`; `display(parentWindow, x, y)`; `triggered()`
- **`QsMenuOpener`**: `menu`, `children: ObjectModel<QsMenuEntry>`
- **`QsMenuAnchor`**: `anchor: PopupAnchor`, `menu`, `open()`/`close()`, `opened()`/`closed()` — native platform menu rendering
- **`PopupAnchor`**: `window`/`item`, `rect`, `margins`, `edges`, `gravity`, `adjustment` (Slide/Flip/Resize flags), `updateAnchor()`, `anchoring()`
- Backing: Qt QMenu rendering of DBus menu trees; xdg-popup/X11 positioning

---

## 4. Windowing (for completeness — likely stays engine-side)

- **`QsWindow`** (base + attached): `contentItem`, `visible`, `backingWindowVisible`, `screen`, `color`, `mask: Region` (clickthrough), `surfaceFormat.opaque`, `updatesEnabled`, `windowTransform`; `mapFromItem`-family invokables; signals `closed`, `resourcesLost`, `windowConnected`, `windowDestroyed`
- **`PanelWindow`**: `anchors` (panelAnchors), `margins`, `exclusiveZone`, `exclusionMode` (Normal/Ignore/Auto), `aboveWindows`, `focusable`. Wayland: wlr-layer-shell; X11: EWMH dock + struts.
- **`PopupWindow`**: `anchor`, `grabFocus`, follows anchor window. Wayland xdg_popup; X11 transient.
- **`FloatingWindow`**: `title`, `min/maximumSize`, `minimized/maximized/fullscreen`, `parentWindow`, `startSystemMove()/startSystemResize()`.
- **`Region`** (composable input/blur regions): `shape` (Rect/Ellipse), `intersection` (Combine/Subtract/Intersect/Xor), `item` or `x/y/w/h`, `radius` + per-corner radii, nested `regions`.
- **`Quickshell.Widgets`**: `WrapperItem`, `WrapperRectangle`, `WrapperMouseArea`, `ClippingRectangle`, `ClippingWrapperRectangle`, `IconImage`, manager internals — pure QML, not system integration.

---

## 5. Hook-library mapping — what each feature needs

Grouped by what a standalone (engine-agnostic) hook library must provide. Every
property is signal-notify based in quickshell, i.e. each hook is naturally a
reactive source of state + a set of command functions.

| Feature | Mechanism a hook must implement | External requirement |
|---|---|---|
| Battery / power | UPower DBus properties + ObjectManager watch | upower daemon |
| Power profiles | power-profiles-daemon DBus | power-profiles-daemon |
| Volume / audio graph | libpipewire native (registry, node/link objects, metadata for defaults, stream taps for peaks) | PipeWire server |
| Media control | MPRIS2 DBus watcher + Player interface | any MPRIS player |
| Notifications | *provide* org.freedesktop.Notifications on DBus | none (must own the name) |
| System tray | SNI Watcher+Host DBus, DBusMenu for menus | tray apps |
| Screen lock auth | PAM conversation in forked subprocess | PAM + modules |
| Privilege prompts | polkit Authority DBus agent registration | polkit daemon |
| Login greeter | greetd socket JSON protocol | launched by greetd |
| Bluetooth | BlueZ ObjectManager DBus | bluetoothd |
| Network | NetworkManager DBus (backend trait for future impls) | NetworkManager |
| Taskbar / window list | zwlr_foreign_toplevel_management_v1 | wlroots-family compositor |
| Workspaces (generic) | ext-workspace-v1 | compositor support |
| Workspaces / dispatch (Hyprland) | IPC sockets + toplevel-mapping-v1 + hyprland-surface-v1 + focus-grab + global-shortcuts protocols | Hyprland |
| Workspaces / dispatch (i3/Sway) | i3 IPC unix socket framing | i3 or Sway |
| Panels / bars | wlr-layer-shell (anchors, exclusive zone, keyboard interactivity) | layer-shell compositor |
| Screen lock UI | ext-session-lock-v1 | compositor support |
| Screenshot / capture | wlr-screencopy or ext-image-copy-capture (+ DMA-BUF), hyprland-toplevel-export for windows | compositor support |
| Idle detection / inhibit | ext-idle-notify-v1, idle-inhibit-unstable-v1 | compositor support |
| Shortcut interception | keyboard-shortcuts-inhibit-unstable-v1 | compositor support |
| Window blur | ext-background-effect-v1 | compositor support |
| File watching / config state | inotify / FileView-style loaders + JSON adapter | none |
| Child processes / IPC | fork/exec, unix sockets, typed IPC protocol | none |
| App launcher data | XDG desktop entry scanning | none |
| Clipboard | Qt/Wayland clipboard (Wayland: focus required) | none |

Key architectural observations for the library:

1. **Three clean backend families**: (a) DBus services — pure DBus, no Qt needed
   conceptually; (b) native libraries — PipeWire (C API), PAM (subprocess);
   (c) Wayland protocols — need an event loop + registry, compositor-gated.
   A trait/hook per family keeps the library engine-free.
2. **Graceful degradation is a pattern**: quickshell's DBus singletons degrade to
   empty models / false flags when the daemon is absent; greetd is inert without
   `GREETD_SOCK`; `PanelWindow` is uncreatable without a backend. A hook library
   should expose `available`/`ready` state the same way.
3. **The ObjectModel + signal-per-property shape** is the universal exposure
   pattern: collections of live objects, each with change signals, plus
   `*Changed` on every scalar. Our hook API should mirror that (event streams /
   signal-style subscriptions) rather than polling.
4. **Some features are providers, not consumers**: notifications (own the DBus
   name), SNI watcher, polkit agent, PAM conversation — the shell is the service
   side. The hook library must support both directions.
5. **Compositor-specific quickshells types (Hyprland/I3) sit beside generic ones**
   (WindowManager, ToplevelManager): the same layering (generic abstraction +
   optional WM-specific extras) is worth copying.
