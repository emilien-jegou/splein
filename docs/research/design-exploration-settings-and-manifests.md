# design-exploration-settings-and-manifests.md — GSettings/dconf toolkit + application manifests

Two crates, one manifest, three consumers. A Riode application declares its
settings once, in a RON manifest; from that single declaration the toolkit
derives the typed runtime API (§1), the `.gschema.xml` schema sources that
`glib-compile-schemas` consumes (§3), and the flatpak-builder packaging that
ships it (§4). The dconf id is not configured anywhere a second time — it is
the app id, and every artifact inherits it.

```
app.ron ──► riode-settings (runtime, typed heads)      §1–§2
        ──► riode-manifest → out/*.gschema.xml         §3
                          → flatpak-builder manifest   §4
```

---

## 0. Research: what the platform actually does

Findings that shape the API, each traced to a decision below.

1. **GSettings schemas are compiled XML.** `glib-compile-schemas` takes a
   directory of `*.gschema.xml` and emits `gschemas.compiled`. Runtime lookup
   is `<XDG_DATA_DIR>/glib-2.0/schemas/`. Hand-writing XML is exactly the
   boilerplate a manifest eliminates; the XML stays the compile target because
   that is the only format glib accepts.
2. **Schema id and dconf path are coupled by convention, not enforced.** The id
   must be reverse-DNS (`org.example.app`); the relocatable `path` attribute
   must start and end with `/`. Flatpak requires the app id to be reverse-DNS
   too. Decision D1: the app id is declared once; the schema id equals it and
   the default dconf path is `/` + id.replace('.', '/') + `/`
   (`org.example.app` → `/org/example/app/`).
3. **The sandbox changes the backend, not the API.** Inside a flatpak without
   direct dconf access, GLib (≥ 2.60.5 runtime) transparently falls back to the
   **keyfile backend**: a plain keyfile at
   `~/.var/app/$FLATPAK_ID/config/glib-2.0/settings/keyfile`, same
   `org.example.app` group names, same GVariant serialization. An app that
   "pokes no hole in its sandbox" needs nothing special. Decision D2: two
   backends, same trait — host (dconf database) and sandbox (keyfile).
4. **dconf is a GVariant-serialized database (gvdb) plus a private D-Bus
   writer.** Reading the host database directly is cheap and stable — the
   `gvdb` crate reads `~/.config/dconf/user` without GLib. Writing over the
   `ca.desrt.dconf.Writer` private wire protocol is a reimplementation of dconf
   itself. Decision D3: host writes go through the `gsettings` CLI (v1) with a
   native writer as a follow-up; host reads and watches go through gvdb + file
   mtime. We never link glib/gio — they drag the GLib main loop into a
   signal-graph codebase that already forbids async runtimes.
5. **Flatpak migration is a finish-arg, not code.** Pre-keyfile-era apps pass
   `--metadata=X-DConf=migrate-path=/org/example/foo/` and the host dconf tree
   is copied into the sandbox. The manifest therefore just needs a place to
   carry finish-args; the settings section contributes the migrate path.
6. **Change notification on the host.** dconf is a single mmap'd file; the
   backend thread watches its mtime and re-reads changed keys, exactly how
   `riode-toolkit-desktop` polls XDG dirs. In the sandbox the keyfile is
   watched the same way. One polling interval, both backends.

---

## 1. `riode-toolkit-settings` — the runtime half

New crate under `crates/toolkit/`, in the application-toolkit family
(`more-toolkit-roadmap.md` constraints apply verbatim: no engine dep, no async
runtime, blocking backend thread + `Bridge` + reactive head, per-crate tests).

The manifest struct itself lives in `riode-manifest` (§5) and is re-exported;
the toolkit depends on it, never the reverse.

### 1.1 The head

```rust
// One schema, one head. The app declares its manifest at build time (§5) and
// the derive generates this call site:

let settings = use_settings::<App>(&runtime);

settings.font_size().get();          // Signal<i32> — 12 unless the user changed it
settings.font_size().set(14);        // queued to the backend thread
settings.font_size().reset();        // back to the schema default
settings.font_size().is_default();   // Signal<bool>
```

Per-key granularity, not per-schema: every key is its own signal so a
preference row subscribes to exactly its key. The signal value is the
**effective** value (user value when set, schema default otherwise) — the only
view the UI ever needs. `user_value()` exposes the raw user override for
pref-dialogs that render "unset" rows.

```rust
pub struct KeySignal<T> { /* … */ }
impl<T: VariantValue> KeySignal<T> {
    pub fn get(&self) -> Signal<T>;
    pub fn set(&self, value: T);
    pub fn reset(&self);
    pub fn is_default(&self) -> Signal<bool>;
    pub fn user_value(&self) -> Signal<Option<T>>;
}
```

Writes are **optimistic**: `set` updates the signal immediately and the backend
thread persists it; a failed write logs and reverts the signal. Reads never
block. This matches `riode-toolkit-store`'s write path.

### 1.2 Backend trait

```rust
// Responsibility: One read/write/watch contract, two platform implementations.

pub trait SettingsBackend: Send + 'static {
    fn read_all(&self, schema: &SchemaId) -> Result<HashMap<KeyName, Variant>>;
    fn write(&self, schema: &SchemaId, key: &KeyName, value: &Variant) -> Result<()>;
    fn reset(&self, schema: &SchemaId, key: &KeyName) -> Result<()>;
    /// Blocks until the database may have changed; the bridge loop re-reads.
    fn wait_change(&self) -> Result<()>;
}
```

- `HostBackend` — gvdb read of `~/.config/dconf/user`, `gsettings` CLI write,
  mtime watch. Feature `settings-backend-dconf` (default on Linux).
- `SandboxBackend` — the flatpak keyfile, read/write/watch. Feature
  `settings-backend-keyfile`.
- `use_settings` picks the backend once: `FLATPAK_ID` set → keyfile, else
  dconf; explicit override for tests via `use_settings_at`.
- `NullBackend` for tests and non-Linux: values live in the signal only.

`Variant` is a small own enum (`Bool`, `I32`, `U32`, `F64`, `String`, `Bytes`,
`Vec(Box<Variant>)`, `Dict`…, the GVariant core) — `riode-toolkit-store`'s
`value.rs` already solved this shape; reuse its design, not its types (store
values are JSON-shaped; GVariant types are declared, not inferred). The
manifest's `type:` field is the single source of truth for serialization.

### 1.3 Binding, not polling

The GTK precedent is `bind_property` with `G_SETTINGS_BIND_DEFAULT`. Riode's
equivalent is already just signals:

```rust
// a preferences row, declaratively
Fontsize { value: settings.font_size().get() }
    .on_change(|v| settings.font_size().set(v))
```

No two-way-binding machinery. If binding proves wanted it can be added as a
`bind(signal, key)` helper later; nothing here depends on it.

---

## 2. What the derive generates

The manifest at §5 is consumed at build time by `riode-manifest`'s proc crate
(companion to the elements macros) to emit:

```rust
pub struct App;                              // the marker the DSL names
impl SettingsSchema for App { const MANIFEST: &'static str = include_str!("app.ron"); }
// + one KeySignal per key, named snake_case: font_size()
```

The DSL surface stays one hook:

```rust
// dsl shorthand, matching riode-dsl.md conventions
settings = App
fontsize w=settings.font_size().get()
```

Keys not in the manifest do not compile — the type error names the key. That
is the whole point of typed settings over `settings.get("font-size")`.

---

## 3. Schema emission (`riode-manifest build-schemas`)

A subcommand, not a library feature the app wires up — build tooling:

```
rio manifest build-schemas --manifest app.ron --out target/schemas
```

Emits `<schema-id>.gschema.xml` per schema, byte-ordered for
`glib-compile-schemas` (which the packager then runs — see §4):

```xml
<schemalist>
  <schema id="org.example.app" path="/org/example/app/">
    <key name="font-size" type="i">
      <default>12</default>
      <summary>UI font size</summary>
      <description>Point size of the UI font, 6–72.</description>
      <range min="6" max="72"/>
    </key>
  </schema>
</schemalist>
```

The manifest's `summary`/`description` are optional-but-linted: `cargo lint`
level rule in `riode-project-lint` — a key without a `summary` is a warning,
matching Flathub's appstream expectations. Localization (`l10n` +
gettext-domain) is accepted in the manifest and emitted as attributes;
gettext itself stays out of scope.

Type strings are the GVariant ones (`i`, `u`, `d`, `s`, `b`, `as`, `(ii)`…)
verbatim from the manifest — no translation table to maintain.

---

## 4. Flatpak emission (`riode-manifest build-flatpak`)

The manifest's packaging section (§5) is close to flatpak-builder's shape on
purpose; the subcommand renders the final JSON/YAML so the format can evolve:

```
rio manifest build-flatpak --manifest app.ron --out flatpak
```

Defaults the tool fills in from the settings section:

- `finish-args += --metadata=X-DConf=migrate-path=<dconf path>` (only when
  `migrate_dconf = true` — new apps should not carry it, decision D2 makes it
  unnecessary);
- schema install module: install compiled schemas into
  `/app/share/glib-2.0/schemas/` and run `glib-compile-schemas` as the last
  module step;
- `id`, `runtime`, `sdk`, `command` from the packaging section.

Everything else (sources, modules, permissions) is authored in the manifest
and passed through — the tool is a generator, not a policy engine.

---

## 5. The manifest (RON)

One file, `app.ron`, in the app repo next to its DSL sources. RON because the
workspace already uses it (`riode-bench`, `riode-lint`, `riode-project-lint`)
and comments matter in a file humans maintain.

```ron
(
    // ---- identity (feeds everything below) ----
    id: "org.example.app",                 // reverse-DNS; schema id == this
    name: "Example",
    // dconf path defaults to /org/example/app/ — only set for a relocatable path
    path: None,

    // ---- settings (§1–§3) ----
    settings: Some((
        gettext_domain: None,              // Some("example") enables l10n defaults
        keys: [
            (
                name: "font-size",         // kebab-case; derive maps to font_size()
                type_: "i",
                default: I(12),
                range: Some(Range(min: I(6), max: I(72))),
                summary: Some("UI font size"),
                description: Some("Point size of the UI font, 6–72."),
                l10n: false,
            ),
            (
                name: "favorite-color",
                type_: "s",
                default: S("blue"),
                summary: Some("Favorite color"),
            ),
        ],
        // vendor overrides, serialized GVariant form, emitted as .gschema.override
        overrides: Some([("org.example.app", [("font-size", I(14))])]),
        migrate_dconf: false,              // §4: emit the X-DConf migrate-path finish-arg
    )),

    // ---- packaging (§4) ----
    packaging: Some((
        runtime: "org.gnome.Platform",
        runtime_version: "48",
        sdk: "org.gnome.Sdk",
        command: "example",
        finish_args: ["--socket=wayland", "--device=dri"],
        // sources/modules authored as raw RON passthrough; the generator adds
        // the schema-install module
        modules: Ron("modules.ron"),
    )),
)
```

Design notes:

- `default` is a tagged `Variant` enum, not a string — RON renders GVariant
  literals ambiguously and the type field already disambiguates; the emitter
  prints the GVariant serialization.
- Every section is `Option`-al: a library crate with no packaging and no
  settings still has an identity. Lint rules live in `riode-project-lint`
  (missing summary, non-reverse-DNS id, `path` not matching the id, key names
  that are not kebab-case).
- No `keywords`, `categories`, appstream content here — metainfo.xml stays a
  hand-authored Flathub concern; the flatpak step can reference it by path.

---

## 6. Crate layout and gates

```
crates/toolkit/riode-toolkit-settings/   # runtime: heads, KeySignal, backends
  src/lib.rs                             # facade + use_settings
  src/head.rs                            # per-schema head, bridge wiring
  src/key_signal.rs
  src/variant.rs                         # GVariant enum + (de)serialization
  src/backend/{mod,host,keyfile,null}.rs
  tests/                                 # per-backend + optimistic-write scenarios
crates/core/riode-manifest/              # the manifest type, RON parse, validation
  src/lib.rs
  src/schema.rs                          # settings section → gschema.xml emitter
  src/flatpak.rs                         # packaging section → flatpak-builder
  src/lint.rs                            # rules hoisted into riode-project-lint
crates/core/riode-manifest/macros/       # derive for §2 (include_str + codegen)
```

Cargo gates `tk-settings` and `manifest`; features
`settings-backend-dconf` (default), `settings-backend-keyfile`,
`settings-backend-null` (default). The manifest crate depends on nothing but
`serde`/`ron`/`thiserror` — it is usable by CI and Flathub tooling without the
toolkit. The toolkit depends on the manifest, `riode-core` reactivity, and
`riode-toolkit-common`; `gvdb` sits behind the dconf feature; the `gsettings`
CLI is spawned, not linked.

Open question for the core owner: none — settings need no runtime slot beyond
the existing `pump` registration.
