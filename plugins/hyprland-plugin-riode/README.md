# `hyprland-plugin-riode` — Hyprland plugin (IPC + desktop-backdrop glass rendering)

See `research-hyprland-plugin.md` §5 for the phased plan. The plugin renders:
load/unload-safe with a version/hash guard, `hyprctl riode status`, the
item-helper IPC (ABI 9, protocol v4), per-island backdrop blur (`GlassBlur`),
and the stage executor. The plugin holds **no material model**: a stage is a
complete WGSL module the client composed, plus the data that module reads, so a
change of look is a change of module and nothing here is revised for it.

Modules ride `set_stage` / `clear_stages`: the client sends its own composed
program verbatim (the engine's preludes, `FragmentPayload`/`ElementGeo`, and the
pass body) with the `ElementGeo` lanes it stages for that draw. Each is
transpiled by the embedded naga glue blob (`src/shader-glue/`, see
`ShaderGlue.cpp`), bound against the layout the module declares — the Ortho and
ElementGeo blocks, content and backdrop on texture units 0 and 1, the module's
own block — and drawn over the capture in stack order. The vertex stage is
derived from the module's own varying declarations, because GLSL ES 3.00 matches
varyings by name. No fallback: a module that does not transpile, link or reflect
is skipped with a once-per-hash log.

The retired v2–v3 requests (`set_glass`, `unset_glass`, `set_glass_stage`,
`set_effect`, `clear_effects`) stay accepted and ignored: a protocol version may
only add, and the material they carried no longer exists on either side.

## Build

Needs Hyprland dev headers (`pkg-config hyprland` — provided by `pkgs.hyprland`
in `devenv.nix`, or by `hyprpm` headers on a HyprlandOS/NixOS machine)
**and a Rust toolchain** (`make` builds the shader-glue cdylib with
cargo before embedding it):

```sh
cd plugins/hyprland-plugin-riode
make            # -> hyprland-plugin-riode.so (runs cargo for the glue blob)
```

### Embedded blobs: never reuse a `/proc/self/fd/N` path

Both embedded blobs (the item helper, the shader glue) are written to a
memfd and `dlopen`ed. **glibc's `dlopen` de-duplicates by path string**,
so if the loader closes the memfd, the fd number is recycled and the
next `dlopen("/proc/self/fd/3")` silently returns the **previous**
object — the shader glue ended up with the item helper's `.so`, and the
API symbol was "not found" (`undefined symbol:
riode_shader_glue_v1_api`). Fix (both loaders): unique memfd name per
load (`<kind>-<pid>-<seq>`) and the fd is **never closed**, so the path
string stays unique for the life of the object.

### Do not use `std::format` in this plugin

Hyprland links libstdc++ dynamically and **exports its weak
`std::__format` symbols** (93 of them). A plugin built against another
libstdc++ (this host: GCC 15 vs the compositor's GCC 16) binds its
`std::format` calls to the host's copies — mixed-version
`basic_format_arg`/`format_args` layout — and the **compositor segfaults
while loading the plugin** (see `src/Format.hpp` and the postmortem in
`ongoing-effect-work.md`, phase E5c). `std::string`/`std::vector` are
fine (C++11 ABI); `std::format` is C++20 and carries no ABI guarantee.

Format through `rfmt::format` (`src/Format.hpp`) instead: snprintf
backed, supports `{}`, `{:.Nf}`, `{:016x}`, `{{`/`}}`. Guard the tree
with:

```sh
nm -D hyprland-plugin-riode.so | grep __format   # must print nothing
```


Or via hyprpm (handles header provisioning + pinning itself):

```sh
hyprpm add /home/emilien/projects/splein/plugins/hyprland-plugin-riode
hyprpm enable hyprland-plugin-riode
hyprpm reload
```

## Testing scenario (human-eyes gate, per AGENTS.md)

1. `hyprpm reload` (or `hyprctl plugin load ./hyprland-plugin-riode.so` from this dir).
2. `hyprctl plugin list` — `hyprland-plugin-riode` listed, description is NOT "Paused (...)".
3. `hyprctl riode status` — one line: "plugin blur active" (or
   "rendering disabled (hook not installed)").
4. `hyprctl -j riode status` — JSON with plugin/version/built_for/rendering;
   with a live app, `items_detail` shows `glass:` islands latched at
   glass_version 5, effect-carrying islands as `+fx{N}@{glass_index}`
   (N stages latched, at the Glass slot; `@-1` = no glass). With the
   demo up, `glue_init` is `fresh` (first run) or `adopted`, and
   `stage_programs` counts compiled custom programs (`stage_failures`
   must stay 0 — a nonzero one is logged with its module hash).
5. `hyprctl plugin unload hyprland-plugin-riode` (or `hyprpm disable hyprland-plugin-riode && hyprpm reload`)
   — compositor survives, no crash; reload again — still clean (no duplicate-guard trip).
6. Negative control: `RIODE_GLASS_SKIP_VERSION_CHECK=1` is the only bypass; without
   it, a Hyprland update shows "Paused (hyprland_version)" instead of crashing.

## What's next (not this phase)

- renderLayer redirect ("3b") — the cure noted in `GlassBlur.hpp`; the
  current hook cannot hit every case.
- Node/layer blend and glass/shadow/DSL blend: `plan-blend-mode-full.md`.
- A frame through this executor. The producer exists now
  (`riode-platform-wayland`'s `stage::stages_for`, driven by
  `OverlayConfig::backdrop`), and the composed module is known to transpile
  and link against the vertex this plugin derives — what has not been seen is
  the picture it makes.
